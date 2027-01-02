use crate::pathtracer::{AnimRenderStats, AnimSequenceRenderer, PendingAnimFrame, RenderDevice};
mod checkpoint;
#[cfg(test)]
mod delivery_tests;
mod encoder;
mod progress;
pub use progress::{estimate_timeline, Delivery, Estimate};
mod holds;
pub(crate) use holds::FilteredHolds;
mod movie_file;
pub use encoder::encode_rgba_video;
mod studio_clip;
use neoblender_ir::{EvaluatedFrame, Scene};
use std::io::Write;
use std::path::Path;
pub use studio_clip::render_studio_video;

// File-backed images may change during a movie. Embedded images share
// the lifetime of the immutable scene.
pub(crate) fn stable_movie_inputs(scene: &Scene) -> bool {
    scene.environment.hdri_path.is_none()
        && scene
            .surface_image_maps()
            .all(|image| scene.images.get(&image.path).is_some())
}

// The entire sampled scene/camera state must be exactly unchanged. A static
// primary surface alone is not proof that its indirect illumination or shadow
// visibility is unchanged, so partial dynamic regions are deliberately excluded.
pub(crate) fn same_radiance_state(scene: &Scene, a: &EvaluatedFrame, b: &EvaluatedFrame) -> bool {
    std::ptr::eq(a, b)
        || (a.camera_pos == b.camera_pos
            && a.camera_target == b.camera_target
            && a.camera_optics == b.camera_optics
            && scene
                .cameras
                .first()
                .is_none_or(|c| c.up_keys.is_empty() || c.up_at(a.frame) == c.up_at(b.frame))
            && a.scene_aabb == b.scene_aabb
            && a.object_world == b.object_world
            && a.object_aabb == b.object_aabb
            && a.bone_world == b.bone_world)
}

// Avoid calibrating on holds and two-frame glass oscillations. Slot changes
// preserve the same adjacent-frame sampling history on the trace queue.
pub(crate) fn continuous_refraction(scene: &Scene, frames: &[EvaluatedFrame]) -> bool {
    frames.len() >= 3
        && scene.objects.iter().any(|(name, obj)| {
            obj.visible
                && scene
                    .materials
                    .get(&obj.material_id)
                    .is_some_and(|m| m.transmission > 1e-5)
                && frames.windows(3).all(|f| {
                    match (
                        f[0].object_world.get(name),
                        f[1].object_world.get(name),
                        f[2].object_world.get(name),
                    ) {
                        (Some(a), Some(b), Some(c)) => a != b && b != c && a != c,
                        _ => false,
                    }
                })
        })
}

pub(crate) fn can_probe_geometry(scene: &Scene, frames: &[EvaluatedFrame]) -> bool {
    // A skin can change the flattened triangle count across poses.
    // Do not resume a dormant geometry buffer with a different layout.
    let skinned = scene
        .objects
        .values()
        .any(|o| o.visible && o.rig_attach.as_ref().is_some_and(|r| r.bone_name.is_none()));
    !skinned
        && frames.len() >= 3
        && (continuous_refraction(scene, frames)
            || (!scene.materials.values().any(|m| m.transmission > 1e-5)
                && frames.windows(2).all(|p| p[0].object_world != p[1].object_world)))
}

#[derive(Debug, Clone, Copy)]
pub enum VideoMode {
    Studio,
    PathTrace { samples: u32, denoise: bool },
}

/// Additional rendering controls for path-traced video sequences.
#[derive(Debug, Clone, Copy)]
pub struct VideoOptions {
    /// Shutter duration in frames (`0.0` = sharp instantaneous frame, `0.5` = 180-degree cinema motion blur).
    pub shutter: f32,
    /// Number of stratified poses for a positive shutter. Zero selects
    /// one pose per sample up to 16 on CPU, or the usual four GPU poses.
    /// A positive count overrides this (at most 64 on CPU or 16 on GPU).
    pub motion_steps: u32,
    /// Enable history where supported, and the default CPU four-seed cycle.
    /// For explicit CPU filtering choose [`VideoSampling::CpuReproject`]
    /// or [`VideoSampling::CpuCentered`].
    pub temporal_stability: bool,
}

impl VideoOptions {
    // Distribute the sample budget across the whole exposure even at low spp.
    fn gpu_steps(self, samples: u32) -> usize {
        self.pose_budget(false).min(samples.max(1) as usize)
    }

    // Resolve after device selection so automatic CPU fallback has the
    // same time coverage as an explicit CPU request. The CPU iterator
    // limits the number of poses to the actual sample budget.
    fn pose_budget(self, cpu_shutter: bool) -> usize {
        match (self.motion_steps, cpu_shutter) {
            (0, true) => 16,
            (0, false) => 4,
            (n, true) => n.min(64) as usize,
            (n, false) => n.min(16) as usize,
        }
    }
}

impl Default for VideoOptions {
    fn default() -> Self {
        Self {
            shutter: 0.0,
            motion_steps: 0,
            temporal_stability: true,
        }
    }
}

// In a path-traced pipe, frames arrive slowly enough to encode while
// tracing. A full encoder lookahead can hold an entire short film until
// EOF. Budget a quarter of the shot, with two to four groups of up to
// three B-frames plus a reference. Leave preview and GIF encoders alone.
fn pathtrace_lookahead(mode: VideoMode, frames: usize) -> Option<usize> {
    if !matches!(mode, VideoMode::PathTrace { .. }) || frames <= 8 {
        return None;
    }
    Some(frames.div_ceil(4).clamp(8, 16))
}

pub(crate) fn render_stills<F: std::borrow::Borrow<EvaluatedFrame>>(
    scene: &Scene,
    frames: impl IntoIterator<Item = F>,
    opts: &crate::PathTraceOptions,
    stdin: &mut dyn Write,
    anim_stats: &mut AnimRenderStats,
) -> Result<(), String> {
    frames.into_iter().try_for_each(|frame| {
        let frame = frame.borrow();
        let start = std::time::Instant::now();
        let (image, st) = crate::FilmBackground::Scene.render(scene, frame, opts)?;
        let ms = start.elapsed().as_secs_f64() * 1e3;
        anim_stats.frames_rendered += 1;
        anim_stats.denoiser = st.denoiser;
        anim_stats.filter_host_ms += st.denoise_ms;
        if st.device == "cpu" {
            anim_stats.cpu_frames += 1;
            anim_stats.render_cpu_ms += ms;
        } else {
            anim_stats.single_frame_gpu_frames += 1;
            anim_stats.single_frame_gpu_ms += ms;
        }
        let write = std::time::Instant::now();
        stdin
            .write_all(&image.rgba)
            .map_err(|e| format!("writing still frame: {e}"))?;
        anim_stats.write_ms += write.elapsed().as_secs_f64() * 1e3;
        Ok(())
    })
}
// The film benchmark can keep one rolling window while the downstream
// encoder uses exactly the same independent GOPs as the reference.
#[cfg(target_os = "macos")]
#[doc(hidden)]
pub use crate::metal_post::transport::render as render_transport_rgba;
#[cfg(target_os = "macos")]
mod choose;
#[cfg(target_os = "macos")]
pub use choose::render_auto_rgba;
#[cfg(target_os = "macos")]
mod coverage;
#[cfg(target_os = "macos")]
pub use coverage::shot_coverage;

/// Render an animation sequence to H.264 MP4 (or palette-optimized GIF if `.gif` extension)
/// by streaming raw RGBA frames directly into `ffmpeg` stdin.
pub fn render_video_mp4(
    scene: &Scene,
    frames: &[EvaluatedFrame],
    width: u32,
    height: u32,
    mode: VideoMode,
    out_path: &Path,
) -> Result<(), String> {
    let opts = VideoOptions {
        shutter: neoblender_ir::envvar::var("SHUTTER")
            .ok()
            .and_then(|v| v.parse().ok())
            .unwrap_or(0.0),
        motion_steps: neoblender_ir::envvar::var("MOTION_STEPS")
            .ok()
            .and_then(|v| v.parse::<u32>().ok())
            .map_or(0, |steps| steps.max(1)),
        temporal_stability: neoblender_ir::envvar::var("TEMPORAL").map_or(true, |v| v != "0"),
    };
    render_video_mp4_with_options(scene, frames, None, width, height, mode, opts, out_path).map(|_| ())
}

// Each time slice has the same duration. Sample its midpoint, even at
// one path per pixel, and never request more poses than we can trace.
fn pose_offset(shutter: f64, i: usize, count: usize) -> f64 {
    shutter * (i as f64 + 0.5) / count as f64
}

fn cpu_poses<'a>(
    frame: &'a EvaluatedFrame,
    next: Option<&'a EvaluatedFrame>,
    eval_at: Option<&'a dyn Fn(f64) -> EvaluatedFrame>,
    shutter: f64,
    steps: usize,
    samples: u32,
) -> impl ExactSizeIterator<Item = EvaluatedFrame> + 'a {
    let next = next.filter(|f| f.frame > frame.frame);
    let count = if eval_at.is_none() && next.is_none() {
        0
    } else {
        steps.clamp(1, 64).min(samples.max(1) as usize)
    };
    (0..count).map(move |i| {
        let t = pose_offset(shutter, i, count);
        if let Some(evaluate) = eval_at {
            return evaluate(frame.frame + t);
        }
        camera_pose(frame, next.expect("interval has an end camera"), t)
    })
}

// Metal and CUDA integrate equal-duration intervals. A camera cut inside
// one of those intervals must become a boundary, never a linear camera move.
struct GpuShutter {
    cuts: Vec<f64>,
    duration: f64,
    steps: usize,
    limit: usize,
}

impl GpuShutter {
    fn new(scene: &Scene, samples: u32, options: VideoOptions) -> Self {
        use neoblender_ir::{AnimChannel, Easing};
        // The public shutter is f32 but timeline keys are f64. Promote its
        // shortest round-tripping decimal (e.g. 0.6), not the binary tail
        // (0.6000000238…). Use this same duration for actual GPU poses.
        let width = options.shutter.clamp(0., 1.);
        let duration = width.to_string().parse::<f64>().unwrap_or(f64::from(width));
        let limit = samples.clamp(1, 16) as usize;
        let steps = options.gpu_steps(samples);
        let mut cuts = Vec::new();
        if duration > 1e-4 {
            let id = scene.cameras.first().map_or("main", |cam| cam.id.as_str());
            // The last track wins. As in kinematics::targets_camera, only
            // position and target accept the legacy active-camera alias.
            let mut seen = std::collections::HashSet::new();
            for track in scene.animations.iter().rev() {
                let vector = matches!(track.channel, AnimChannel::CameraPos | AnimChannel::CameraTarget);
                if !track.channel.is_camera()
                    || track.keyframes.is_empty()
                    || !(track.target_id == id || vector && track.target_id == "main")
                    || !seen.insert(&track.channel)
                {
                    continue;
                }
                for pair in track.keyframes.windows(2) {
                    let (a, b) = (&pair[0], &pair[1]);
                    if matches!(a.easing, Easing::Step)
                        && b.frame.is_finite()
                        && (a.value[0] != b.value[0] || vector && a.value != b.value)
                    {
                        cuts.push(b.frame);
                    }
                }
            }
            // Without an authored camera position, cam(frame=...) derives
            // both endpoints from subject bounds. Geometry, however, is
            // fixed within a GPU interval. Split at subject jumps as well.
            if !seen.contains(&AnimChannel::CameraPos) {
                if let Some(spec) = scene.active_camera().auto_frame {
                    let mut subjects = std::collections::HashSet::new();
                    for target in &spec.target_ids {
                        let mut parent = Some(target.as_str());
                        while let Some(name) = parent {
                            if !subjects.insert(name) {
                                break;
                            }
                            parent = scene.objects.get(name).and_then(|o| o.parent.as_deref());
                        }
                    }
                    // A constrained or rigged subject may follow an indirect
                    // target, so consider the entire transform graph then.
                    let indirect = subjects.is_empty() || !scene.rigs.is_empty() || !scene.constraints.is_empty();
                    for track in &scene.animations {
                        if track.channel.is_camera() || !(indirect || subjects.contains(track.target_id.as_str())) {
                            continue;
                        }
                        for pair in track.keyframes.windows(2) {
                            if matches!(pair[0].easing, Easing::Step)
                                && pair[1].frame.is_finite()
                                && pair[0].value != pair[1].value
                            {
                                cuts.push(pair[1].frame);
                            }
                        }
                    }
                }
            }
            cuts.sort_unstable_by(f64::total_cmp);
            cuts.dedup();
        }
        Self {
            cuts,
            duration,
            steps,
            limit,
        }
    }

    fn steps_at(&self, frame: f64) -> Result<usize, String> {
        let first = self.cuts.partition_point(|&t| t <= frame);
        let close = shutter_boundary(frame, self.duration, 1, 1);
        let end = self.cuts.partition_point(|&t| t < close);
        if first >= end {
            return Ok(self.steps);
        }
        let cuts = &self.cuts[first..end];
        // Use the exact same time arithmetic as the evaluator below. A
        // near miss would still put the two sides of a cut in one interval.
        for count in self.steps..=self.limit {
            if cuts
                .iter()
                .all(|&cut| (1..count).any(|i| shutter_boundary(frame, self.duration, i, count) == cut))
            {
                return Ok(count);
            }
        }
        Err(format!(
            "GPU shutter at frame {frame} cannot align camera cuts ({} total, first at {}) with {} to {} equal intervals. Adjust --motion-steps, samples or shutter, or use --device cpu.",
            cuts.len(), cuts[0], self.steps, self.limit
        ))
    }
}

fn shutter_boundary(frame: f64, shutter: f64, i: usize, steps: usize) -> f64 {
    // Round the decimal ratio only once. With shutters in (1e-4, 1],
    // the shortest f32 decimal has at most 12 fractional places. Even
    // at 16 steps both integer products fit exactly in the f64 mantissa.
    // This makes 0.3 / 3 land on the actual 0.1 key, without treating
    // nearby authored keys as equivalent by an arbitrary epsilon.
    const UNITS: f64 = 1_000_000_000_000.;
    let numerator = (shutter * UNITS).round() * i as f64;
    let denominator = UNITS * steps as f64;
    let estimate = frame + numerator / denominator;
    // Correct the extra rounding from adding the integer frame. For
    // example 1 + 0.14 rounds above the key parsed as 1.14. Compute the
    // division residual with a single rounding, without scaling a large
    // absolute frame or merging distinct nearby keys by tolerance.
    let residual = (frame - estimate).mul_add(denominator, numerator);
    estimate + residual / denominator
}

/// Validate the selected timeline before writing any companion outputs.
/// A shutter spans at most one frame, so only frames containing cuts matter.
pub fn validate_gpu_shutter(
    scene: &Scene,
    range: &VideoRange,
    mode: VideoMode,
    options: VideoOptions,
) -> Result<(), String> {
    if let VideoMode::PathTrace { samples, .. } = mode {
        let plan = GpuShutter::new(scene, samples, options);
        for &cut in &plan.cuts {
            let frame = cut.floor();
            if frame >= f64::from(*range.frames().start()) && frame <= f64::from(*range.frames().end()) {
                plan.steps_at(frame)?;
            }
        }
    }
    Ok(())
}

// Metal and CUDA interpolate the camera between consecutive shutter poses.
// The exposure is half-open. A stepped key at the cut belongs only to
// the next interval. Never use the right-hand pose as the preceding end.
fn gpu_shutter_poses(
    frame: f64,
    shutter: f64,
    steps: usize,
    evaluate: &dyn Fn(f64) -> EvaluatedFrame,
    camera_at: Option<&dyn Fn(f64) -> EvaluatedFrame>,
) -> (Vec<EvaluatedFrame>, Vec<EvaluatedFrame>) {
    let camera = camera_at.unwrap_or(evaluate);
    let at = |i: usize| shutter_boundary(frame, shutter, i, steps);
    let mut starts = Vec::with_capacity(steps);
    let mut ends = Vec::with_capacity(steps);
    for i in 0..steps {
        // A refit holds geometry fixed while rays interpolate the camera.
        // Holding the left pose here puts moving objects half a step behind
        // the CPU. Keep the left time for camera up keys, and the left lens,
        // eye and target, but evaluate transforms (including skinning) at
        // the same midpoint as cpu_poses. Never interpolate across a cut.
        let left = camera(at(i));
        starts.push(EvaluatedFrame {
            frame: left.frame,
            camera_pos: left.camera_pos,
            camera_target: left.camera_target,
            camera_optics: left.camera_optics,
            ..evaluate(frame + pose_offset(shutter, i, steps))
        });
        let mut end = camera(at(i + 1).next_down().max(at(i)));
        // Only the midpoint supplies geometry. Keep the full end pose for
        // auto-framing if the evaluator didn't resolve a camera direction.
        let mut len2 = 0.;
        for (p, t) in end.camera_pos.iter().zip(end.camera_target) {
            len2 += (p - t) * (p - t);
        }
        if len2 > 1e-10 {
            end.object_world.clear();
            end.object_aabb.clear();
            end.bone_world = Default::default();
        }
        ends.push(end);
    }
    (ends, starts)
}

fn camera_pose(frame: &EvaluatedFrame, to: &EvaluatedFrame, t: f64) -> EvaluatedFrame {
    // An evaluator-free clip supplies only an end camera. Keep
    // geometry fixed throughout this exposure.
    let mut pose = frame.clone();
    let fraction = (t / (to.frame - frame.frame)).min(1.);
    pose.frame += t;
    let blend = |a: Option<f64>, b: Option<f64>| match (a, b) {
        (Some(start), Some(end)) => Some(start + (end - start) * fraction),
        _ if fraction < 1. => a,
        _ => b,
    };
    let (a, b) = (frame.camera_optics, to.camera_optics);
    pose.camera_optics = neoblender_ir::CameraOptics {
        lens_mm: blend(a.lens_mm, b.lens_mm),
        fstop: blend(a.fstop, b.fstop),
        focus_distance: blend(a.focus_distance, b.focus_distance),
    };
    for k in 0..3 {
        pose.camera_pos[k] += (to.camera_pos[k] - frame.camera_pos[k]) * fraction;
        pose.camera_target[k] += (to.camera_target[k] - frame.camera_target[k]) * fraction;
    }
    pose
}

/// Render an animation sequence with explicit motion-blur shutter and temporal-stability controls.
/// With `eval_at` and a positive shutter, sample fractional object and camera poses.
/// CPU exposures share the per-pixel sample budget across equally spaced midpoints.
/// Without an evaluator, CPU geometry stays fixed and only the camera interpolates.
#[allow(clippy::too_many_arguments)]
pub fn render_video_mp4_with_options(
    scene: &Scene,
    frames: &[EvaluatedFrame],
    eval_at: Option<&dyn Fn(f64) -> EvaluatedFrame>,
    width: u32,
    height: u32,
    mode: VideoMode,
    vopts: VideoOptions,
    out_path: &Path,
) -> Result<AnimRenderStats, String> {
    render_video_mp4_on_device(
        scene,
        frames,
        eval_at,
        width,
        height,
        mode,
        vopts,
        RenderDevice::Auto,
        out_path,
    )
}

/// Like [`render_video_mp4_with_options`], with a per-render path-tracer device
/// preference. Studio previews always run on the CPU.
#[allow(clippy::too_many_arguments)]
pub fn render_video_mp4_on_device(
    scene: &Scene,
    frames: &[EvaluatedFrame],
    eval_at: Option<&dyn Fn(f64) -> EvaluatedFrame>,
    width: u32,
    height: u32,
    mode: VideoMode,
    vopts: VideoOptions,
    device: RenderDevice,
    out_path: &Path,
) -> Result<AnimRenderStats, String> {
    render_video_mp4_with_display(
        scene,
        frames,
        eval_at,
        width,
        height,
        mode,
        vopts,
        device,
        crate::ViewTransform::AgX,
        0.,
        out_path,
    )
}

/// Like [`render_video_mp4_on_device`] with an explicit still-compatible
/// display transform and exposure in stops for path-traced frames.
#[allow(clippy::too_many_arguments)]
pub fn render_video_mp4_with_display(
    scene: &Scene,
    frames: &[EvaluatedFrame],
    eval_at: Option<&dyn Fn(f64) -> EvaluatedFrame>,
    width: u32,
    height: u32,
    mode: VideoMode,
    vopts: VideoOptions,
    device: RenderDevice,
    view: crate::ViewTransform,
    exposure: f32,
    out_path: &Path,
) -> Result<AnimRenderStats, String> {
    render_video_mp4_with_sampling(
        scene,
        frames,
        eval_at,
        width,
        height,
        mode,
        vopts,
        device,
        view,
        exposure,
        VideoSampling::Full,
        out_path,
    )
}

/// Movie sample allocation and optional CPU display filtering.
/// Metal preview mode can borrow raw radiance from earlier observations.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VideoSampling {
    Full,
    Preview,
    /// Use this seed on every native GPU frame. Keep display history
    /// independent of the raw sample sequence and reject CPU fallback.
    GpuSeeded(u32),
    /// Trace glass pixels on the CPU at this total SPP over the whole shutter.
    CpuGlass(u32),
    /// Reuse the same sample pattern at each timeline position on the
    /// CPU. Glass samples count the total over the shutter (zero = uniform).
    CpuSeeded {
        seed: u32,
        glass_samples: u32,
    },
    /// Filter each spatially denoised CPU frame with the immediately
    /// preceding independent observation. Zero shutter only. Use `None`
    /// for the ordinary seed sequence and zero for uniform sampling.
    CpuReproject {
        seed: Option<u32>,
        glass_samples: u32,
    },
    /// Combine the immediately preceding and following independent
    /// observations. Delays output by one frame. At a timeline boundary
    /// only the available neighbour is used. Zero shutter only.
    CpuCentered {
        seed: Option<u32>,
        glass_samples: u32,
    },
}

impl VideoSampling {
    fn glass_samples(self) -> u32 {
        match self {
            Self::CpuGlass(n)
            | Self::CpuSeeded { glass_samples: n, .. }
            | Self::CpuReproject { glass_samples: n, .. }
            | Self::CpuCentered { glass_samples: n, .. } => n,
            _ => 0,
        }
    }

    fn seed(self) -> Option<u32> {
        match self {
            Self::CpuSeeded { seed, .. } | Self::GpuSeeded(seed) => Some(seed),
            Self::CpuReproject { seed, .. } | Self::CpuCentered { seed, .. } => seed,
            _ => None,
        }
    }

    fn filtered(self) -> bool {
        matches!(self, Self::CpuReproject { .. } | Self::CpuCentered { .. })
    }

    fn device(self, device: RenderDevice) -> RenderDevice {
        if self.filtered() || matches!(self, Self::CpuGlass(_) | Self::CpuSeeded { .. }) {
            RenderDevice::Cpu
        } else {
            device
        }
    }

    /// Reject conflicting sampling and device requests before producing companion assets.
    pub fn validate_filter(
        self,
        width: u32,
        height: u32,
        mode: VideoMode,
        options: VideoOptions,
        device: RenderDevice,
    ) -> Result<(), String> {
        self.validate_settings(width, height, mode, options, device)?;
        // Auto probes Metal lazily. An explicit GPU request must fail before
        // collecting the timeline, starting FFmpeg or writing companion assets.
        if device == RenderDevice::Gpu
            && matches!(mode, VideoMode::PathTrace { .. })
            && (!crate::pathtracer::gpu_backend_available() || crate::pathtracer::gpu_device_name().is_none())
        {
            return Err("no GPU backend available for path-traced video".into());
        }
        Ok(())
    }

    fn validate_settings(
        self,
        width: u32,
        height: u32,
        mode: VideoMode,
        options: VideoOptions,
        device: RenderDevice,
    ) -> Result<(), String> {
        if matches!(self, Self::GpuSeeded(_)) {
            if device != RenderDevice::Gpu || !matches!(mode, VideoMode::PathTrace { .. }) {
                return Err("GpuSeeded requires explicit GPU video path tracing".into());
            }
            if !options.temporal_stability {
                return Err("--seed cannot be combined with --no-temporal".into());
            }
            if neoblender_ir::envvar::var("VIDEO_DENOISE").as_deref() == Ok("temporal")
                || ["ANIM_TRANSPORT", "ANIM_SHOT", "ANIM_STABLE_SPP"]
                    .iter()
                    .any(|key| neoblender_ir::envvar::var_os(key).is_some())
            {
                return Err("--seed requires the native video sampler, without experimental history modes".into());
            }
        }
        if !self.filtered() {
            if device == RenderDevice::Gpu {
                match self {
                    Self::CpuGlass(_) => return Err("--glass-samples requires CPU video tracing".into()),
                    Self::CpuSeeded { .. } => {
                        return Err("--seed with CpuSeeded requires CPU tracing. Use GpuSeeded for GPU video.".into())
                    }
                    _ => {}
                }
            }
            return Ok(());
        }
        if device == RenderDevice::Gpu {
            return Err("--temporal-filter requires CPU path tracing".into());
        }
        if !matches!(mode, VideoMode::PathTrace { denoise: true, .. }) || crate::pathtracer::denoise_disabled_by_env() {
            return Err("--temporal-filter requires a denoised path-traced video".into());
        }
        if !options.temporal_stability || options.shutter != 0. {
            return Err("--temporal-filter requires a zero shutter and cannot be combined with --no-temporal".into());
        }
        if width < 4 || height < 4 {
            return Err("--temporal-filter requires a frame of at least 4x4".into());
        }
        Ok(())
    }

    fn reuse(self, setting: Option<&str>) -> bool {
        // Metal raw history switches to seed 42 and advances a Sobol offset.
        // It cannot represent a fixed sample sequence, even if forced by env.
        if matches!(self, Self::GpuSeeded(_)) {
            return false;
        }
        match setting {
            Some(value) => value == "1",
            None => self == Self::Preview,
        }
    }
}

/// Like [`render_video_mp4_with_display`], with an explicit preview policy.
/// An explicit NB_ANIM_TEMPORAL_REUSE overrides the policy. The separate
/// NB_VIDEO_DENOISE=temporal pass uses its own adaptive budgets.
#[allow(clippy::too_many_arguments)]
pub fn render_video_mp4_with_sampling(
    scene: &Scene,
    frames: &[EvaluatedFrame],
    eval_at: Option<&dyn Fn(f64) -> EvaluatedFrame>,
    width: u32,
    height: u32,
    mode: VideoMode,
    vopts: VideoOptions,
    device: RenderDevice,
    view: crate::ViewTransform,
    exposure: f32,
    sampling: VideoSampling,
    out_path: &Path,
) -> Result<AnimRenderStats, String> {
    sampling.validate_filter(width, height, mode, vopts, device)?;
    if matches!(mode, VideoMode::PathTrace { .. }) {
        crate::pathtracer::validate_gpu_visibility(scene, device)?;
    }
    render_clip(
        scene,
        FrameSource {
            ready: frames,
            count: frames.len(),
            first_index: 0,
            has_next: false,
            camera_at: None,
            eval_at,
        },
        width,
        height,
        mode,
        vopts,
        device,
        view,
        exposure,
        sampling,
        out_path,
        None,
    )
}

fn fixed_timeline(scene: &Scene) -> bool {
    scene.animations.is_empty() && scene.cameras.first().is_none_or(|c| c.up_keys.is_empty())
}

/// Stream the Studio preview for an inclusive range of scene times.
pub fn render_studio_timeline(
    scene: &Scene,
    range: std::ops::RangeInclusive<u32>,
    width: u32,
    height: u32,
    out_path: &Path,
) -> Result<AnimRenderStats, String> {
    if fixed_timeline(scene) {
        let first = neoblender_kernel::evaluate_frame(scene, f64::from(*range.start()));
        return render_studio_video(scene, range.map(|_| &first), width, height, out_path);
    }
    let mut sampler = neoblender_kernel::FrameSampler::new(scene);
    let frames = range.map(|i| sampler.sample(f64::from(i)).clone());
    render_studio_video(scene, frames, width, height, out_path)
}

/// Inclusive scene times for a movie. A bare range starts its own sample
/// sequence. [`VideoRange::on_timeline`] keeps the CPU seed and film grain
/// phases aligned with a full render of the source timeline.
#[derive(Debug, Clone)]
pub struct VideoRange {
    frames: std::ops::RangeInclusive<u32>,
    first_index: usize,
    has_next: bool,
}

impl From<std::ops::RangeInclusive<u32>> for VideoRange {
    fn from(frames: std::ops::RangeInclusive<u32>) -> Self {
        Self {
            frames,
            first_index: 0,
            has_next: false,
        }
    }
}

impl VideoRange {
    /// Hardware temporal sessions start a fresh history at the cut.
    pub fn on_timeline(
        timeline: &neoblender_ir::Timeline,
        frames: std::ops::RangeInclusive<u32>,
    ) -> Result<Self, String> {
        let start = timeline.start_frame;
        let end = timeline.end_frame.max(start);
        if frames.is_empty() || *frames.start() < start || *frames.end() > end {
            return Err(format!("movie range must be ordered and within {start}:{end}"));
        }
        Ok(Self {
            first_index: (*frames.start() - start) as usize,
            has_next: *frames.end() < end,
            frames,
        })
    }

    pub fn frames(&self) -> &std::ops::RangeInclusive<u32> {
        &self.frames
    }
}

/// Validate an opt-in Metal shot before publishing other outputs. Use the
/// evaluated camera poses and the actual atlas planner, including its guard
/// band and overscan. No encoder, textures or render targets are created.
pub fn validate_metal_shot(
    scene: &Scene,
    range: &VideoRange,
    width: u32,
    height: u32,
    shutter: f32,
    device: RenderDevice,
) -> Result<(), String> {
    #[cfg(target_os = "macos")]
    {
        if range.frames().is_empty() {
            return Err("Cannot render video: empty timeline range".into());
        }
        let frames: Vec<_> = range
            .frames()
            .clone()
            .map(|i| neoblender_kernel::evaluate_frame(scene, f64::from(i)))
            .collect();
        crate::metal_post::shot::plan(scene, &frames, width, height, shutter, device)?;
    }
    #[cfg(not(target_os = "macos"))]
    let _ = (scene, range, width, height, shutter, device);
    Ok(())
}

/// Render an inclusive range of scene times. Studio and CPU paths stream
/// the timeline. GPU paths keep random access for temporal reconstruction,
/// transport and shot planning. For custom poses use [`render_video_mp4_with_sampling`].
#[allow(clippy::too_many_arguments)]
pub fn render_timeline_mp4_with_sampling(
    scene: &Scene,
    range: impl Into<VideoRange>,
    width: u32,
    height: u32,
    mode: VideoMode,
    vopts: VideoOptions,
    device: RenderDevice,
    view: crate::ViewTransform,
    exposure: f32,
    sampling: VideoSampling,
    out_path: &Path,
) -> Result<AnimRenderStats, String> {
    render_timeline_with_delivery(
        scene, range, width, height, mode, vopts, device, view, exposure, sampling, out_path, None,
    )
}

/// Timeline writer with optional frame checkpoints, progress and per-frame failover.
#[allow(clippy::too_many_arguments)]
pub fn render_timeline_with_delivery(
    scene: &Scene,
    range: impl Into<VideoRange>,
    width: u32,
    height: u32,
    mode: VideoMode,
    vopts: VideoOptions,
    device: RenderDevice,
    view: crate::ViewTransform,
    exposure: f32,
    sampling: VideoSampling,
    out_path: &Path,
    delivery: Option<Delivery>,
) -> Result<AnimRenderStats, String> {
    sampling.validate_filter(width, height, mode, vopts, device)?;
    if matches!(mode, VideoMode::PathTrace { .. }) {
        crate::pathtracer::validate_gpu_visibility(scene, device)?;
    }
    let VideoRange {
        frames: range,
        first_index,
        has_next,
    } = range.into();
    if range.is_empty() {
        return Err("Cannot render video: empty timeline range".into());
    }
    if matches!(mode, VideoMode::Studio) {
        return render_studio_timeline(scene, range, width, height, out_path);
    }
    let count = usize::try_from(u64::from(*range.end() - *range.start()) + 1)
        .map_err(|_| "Video frame count exceeds addressable range")?;
    let device = sampling.device(device);
    let cpu = match device.resolve() {
        RenderDevice::Cpu => true,
        RenderDevice::Auto => !crate::pathtracer::gpu_backend_available(),
        RenderDevice::Gpu => false,
    };
    if !cpu {
        let eval = |f| neoblender_kernel::evaluate_frame(scene, f);
        let frames: Vec<_> = range.map(|i| eval(f64::from(i))).collect();
        return render_clip(
            scene,
            FrameSource {
                ready: &frames,
                count,
                first_index: 0,
                has_next: false,
                camera_at: Some(&|t| neoblender_kernel::evaluate_camera_endpoint(scene, t)),
                eval_at: Some(&eval),
            },
            width,
            height,
            mode,
            vopts,
            device,
            view,
            exposure,
            sampling,
            out_path,
            delivery,
        );
    }

    // The encoder can lag, but only the producer ever samples the scene.
    // Keep a short prefix for the camera-only and sparse-motion cost tests.
    let fixed = fixed_timeline(scene);
    let sampler = std::cell::RefCell::new(neoblender_kernel::FrameSampler::new(scene));
    let eval = |f| sampler.borrow_mut().sample(f).clone();
    let head: Vec<_> = range
        .take(if fixed { 2 } else { 3 })
        .map(|i| eval(f64::from(i)))
        .collect();
    let input = FrameSource {
        ready: &head,
        first_index,
        has_next,
        count,
        camera_at: None,
        eval_at: if fixed { None } else { Some(&eval) },
    };
    render_clip(
        scene,
        input,
        width,
        height,
        mode,
        vopts,
        RenderDevice::Cpu,
        view,
        exposure,
        sampling,
        out_path,
        delivery,
    )
}

/// A complete custom sequence, or a nonempty contiguous prefix followed
/// by lazily sampled scene times (a single repeated pose for a fixed scene).
#[derive(Clone, Copy)]
struct FrameSource<'a> {
    // Only the native timeline can evaluate cameras independently. Custom
    // callbacks may position the camera using arbitrary scene state.
    camera_at: Option<&'a dyn Fn(f64) -> EvaluatedFrame>,
    first_index: usize,
    has_next: bool,
    ready: &'a [EvaluatedFrame],
    count: usize,
    eval_at: Option<&'a dyn Fn(f64) -> EvaluatedFrame>,
}

impl FrameSource<'_> {
    fn iter(&self) -> impl ExactSizeIterator<Item = std::borrow::Cow<'_, EvaluatedFrame>> {
        use std::borrow::Cow;
        (0..self.count).map(move |i| {
            if let Some(frame) = self.ready.get(i) {
                Cow::Borrowed(frame)
            } else if let Some(eval) = self.eval_at {
                Cow::Owned(eval(self.ready[0].frame + i as f64))
            } else {
                Cow::Borrowed(&self.ready[0])
            }
        })
    }
}

#[allow(clippy::too_many_arguments)]
fn render_clip(
    scene: &Scene,
    input: FrameSource<'_>,
    width: u32,
    height: u32,
    mode: VideoMode,
    vopts: VideoOptions,
    device: RenderDevice,
    view: crate::ViewTransform,
    exposure: f32,
    sampling: VideoSampling,
    out_path: &Path,
    delivery: Option<Delivery>,
) -> Result<AnimRenderStats, String> {
    let metal = sampling.device(device).resolve() != RenderDevice::Cpu;
    // A reset rebuilds the session. Keep the selected filter across that
    // boundary even if the new device reports less available memory.
    let mut resident_filter = false;
    crate::recovery::run(metal, "video rendering", delivery.is_some_and(|d| d.json), |attempt| {
        render_clip_once(
            scene,
            input,
            width,
            height,
            mode,
            vopts,
            device,
            view,
            exposure,
            sampling,
            out_path,
            delivery,
            attempt,
            &mut resident_filter,
        )
    })
}

#[allow(clippy::too_many_arguments)]
fn render_clip_once(
    scene: &Scene,
    input: FrameSource<'_>,
    width: u32,
    height: u32,
    mode: VideoMode,
    vopts: VideoOptions,
    device: RenderDevice,
    view: crate::ViewTransform,
    exposure: f32,
    sampling: VideoSampling,
    out_path: &Path,
    delivery: Option<Delivery>,
    attempt: &mut crate::recovery::Attempt,
    resident_filter: &mut bool,
) -> Result<AnimRenderStats, String> {
    let mut device = sampling.device(device);
    let first_index = input.first_index;
    let frames = input.ready;
    let eval_at = input.eval_at;
    if frames.is_empty() {
        return Err("Cannot render video: frames slice is empty".to_string());
    }
    let VideoMode::PathTrace { samples, .. } = mode else {
        return render_studio_video(scene, frames, width, height, out_path);
    };
    // Validate every evaluated GPU exposure before starting the encoder.
    // A caller supplying discrete poses without an evaluator defines its
    // own camera interpolation, independent of the scene's keyframes.
    let mut camera_steps = Vec::new();
    let mut camera_duration = f64::from(vopts.shutter.clamp(0., 1.));
    if eval_at.is_some() && device != RenderDevice::Cpu && vopts.shutter > 1e-4 {
        let plan = GpuShutter::new(scene, samples, vopts);
        if !plan.cuts.is_empty() {
            camera_duration = plan.duration;
            for frame in frames {
                match plan.steps_at(frame.frame) {
                    Ok(count) => camera_steps.push(count),
                    Err(error) if device == RenderDevice::Gpu => return Err(error),
                    Err(error) => {
                        eprintln!("nb: {error} Using CPU for this clip.");
                        device = RenderDevice::Cpu;
                        break;
                    }
                }
            }
        }
    }
    let is_gif = encoder::destination(width, height, out_path)?;

    let path_traced = matches!(mode, VideoMode::PathTrace { .. });
    let paired = sampling.filtered();
    let centered = matches!(sampling, VideoSampling::CpuCentered { .. });
    // The explicit CPU filter also uses the still path tracer, including ray visibility.
    let stills = path_traced
        && !paired
        && vopts.shutter <= 1e-4
        && (neoblender_ir::envvar::var("VIDEO_DENOISE").as_deref() == Ok("still") || !scene.ray_visibility.is_empty());
    let temporal = cfg!(target_os = "macos")
        && vopts.shutter <= 1e-4
        && vopts.temporal_stability
        && device.resolve() != RenderDevice::Cpu
        && matches!(
            mode,
            VideoMode::PathTrace {
                samples: 8..,
                denoise: true
            }
        )
        && !crate::pathtracer::denoise_disabled_by_env()
        && neoblender_ir::envvar::var("VIDEO_DENOISE").as_deref() == Ok("temporal");
    let rgb = path_traced && (stills || temporal);
    #[cfg(target_os = "macos")]
    let shot = match mode {
        VideoMode::PathTrace { denoise: true, .. } if !is_gif && vopts.temporal_stability => {
            crate::metal_post::shot::plan(scene, frames, width, height, vopts.shutter, device)?
        }
        _ => None,
    };

    #[cfg(target_os = "macos")]
    let transport = match neoblender_ir::envvar::var("ANIM_TRANSPORT") {
        Ok(spec)
            if !is_gif
                && shot.is_none()
                && matches!(mode, VideoMode::PathTrace { denoise: true, .. })
                && device.resolve() != RenderDevice::Cpu
                && vopts.shutter == 0. =>
        {
            Some(spec)
        }
        Ok(_) => return Err("transport requires an isolated, denoised Metal video with zero shutter".into()),
        Err(_) => None,
    };
    #[cfg(target_os = "macos")]
    let shot_display = if shot.is_some() || transport.is_some() {
        crate::metal_post::MetalPost::display_params(view, exposure)
            .ok_or("selected experimental video path does not support this view transform")?
    } else {
        [1., 0., 0., 0.]
    };
    #[cfg(target_os = "macos")]
    if (stills || temporal) && (shot.is_some() || transport.is_some()) {
        return Err("select only one of NB_VIDEO_DENOISE, NB_ANIM_SHOT or NB_ANIM_TRANSPORT".into());
    }
    let first = frames[0].frame as u32;
    let gpu = device.resolve() != RenderDevice::Cpu && crate::pathtracer::gpu_backend_available();
    let reuse_samples = sampling.reuse(neoblender_ir::envvar::var("ANIM_TEMPORAL_REUSE").ok().as_deref());
    let native = !stills
        && !temporal
        && ["ANIM_TRANSPORT", "ANIM_SHOT", "ANIM_STABLE_SPP"]
            .iter()
            .all(|name| neoblender_ir::envvar::var_os(name).is_none());
    let mut checkpoint = None;
    let mut progress = None;
    let mut resumed = 0;
    let mut previous_fallbacks = Vec::new();
    if let Some(policy) = delivery {
        let mut times = Vec::new();
        let raw_history = gpu && reuse_samples && vopts.shutter <= 1e-4 && vopts.temporal_stability;
        if native && (!gpu || cfg!(target_os = "macos")) {
            let hardware = gpu.then(crate::pathtracer::gpu_device_name);
            let settings = format!("{first} {first_index} {} {} {width} {height} {mode:?} {vopts:?} {device:?} {hardware:?} {view:?} {exposure:?} {sampling:?} {}",
                input.count, input.has_next, policy.allow_cpu_fallback);
            // Older Metal movies ignored authored light paths. Don't
            // append newly lit frames to a prefix rendered with defaults.
            #[cfg(target_os = "macos")]
            let settings = if gpu
                && (scene.cycles.is_some()
                    || scene.render_settings.clamp_indirect.is_some()
                    || scene.render_settings.filter_glossy.is_some())
            {
                format!("{settings} metal-scene-transport-v1")
            } else {
                settings
            };
            // A prefix rendered with the phase cycle or the old UHD filter
            // cannot be continued under the new movie sampling policy.
            #[cfg(target_os = "macos")]
            let settings = {
                let pixels = width as usize * height as usize;
                let enabled = neoblender_ir::envvar::var("METAL_VIDEO_OIDN").ok();
                let candidate = matches!(mode, VideoMode::PathTrace { samples, denoise: true }
                    if pixels > crate::pathtracer::NN_MAX_PIXELS ||
                        (vopts.temporal_stability && crate::pathtracer::resident_movie(samples, pixels, enabled.as_deref(), || true)));
                if gpu && candidate {
                    format!("{settings} metal-movie-oidn-v3 {enabled:?}")
                } else {
                    settings
                }
            };
            let key = checkpoint::fingerprint(scene, &settings)?;
            let mut log = checkpoint::Checkpoint::open(
                out_path,
                key,
                width as usize * height as usize * 4,
                input.count,
                gpu,
                raw_history,
            )
            .map_err(|e| format!("open movie checkpoint: {e}"))?;
            resumed = log.done;
            times = std::mem::take(&mut log.times);
            for &i in &log.fallback {
                times[i] = 0.; // Do not price future GPU frames at the CPU's speed.
            }
            previous_fallbacks = log.fallback.iter().map(|&i| first + i as u32).collect();
            checkpoint = Some(log);
        } else {
            eprintln!("nb: frame checkpoints unavailable for this video backend/history mode");
        }
        let observed: Vec<_> = times.iter().copied().filter(|&s| s > 0.).collect();
        let estimate = if !observed.is_empty() || resumed == input.count {
            Estimate::flat(input.count, progress::rate(&observed).unwrap_or_default())
        } else {
            let range = VideoRange::from(first..=first.saturating_add((input.count - 1) as u32));
            match estimate_timeline(scene, &range, width, height, mode, vopts, device, sampling) {
                Ok(estimate) => estimate,
                Err(error) if device != RenderDevice::Gpu || policy.allow_cpu_fallback => {
                    attempt.check()?;
                    eprintln!("nb: movie probe failed ({error}), estimating on CPU");
                    estimate_timeline(scene, &range, width, height, mode, vopts, RenderDevice::Cpu, sampling)?
                }
                Err(error) => return Err(error),
            }
        };
        progress = Some(progress::Progress::new(
            policy.json,
            first,
            input.count,
            times,
            estimate,
        ));
    }
    attempt.check()?;
    let (encoder, mut stdin) = encoder::Encoder::start(
        scene.timeline.fps,
        (width, height),
        mode,
        input.count,
        is_gif,
        rgb,
        out_path,
    )?;

    let mut anim_stats = AnimRenderStats::default();
    let write_res: Result<(), String> = match mode {
        VideoMode::Studio => unreachable!("studio sequence already dispatched"),
        #[cfg(target_os = "macos")]
        VideoMode::PathTrace { samples, .. } if temporal => crate::pathtracer::video_temporal::render(
            scene,
            frames,
            &crate::PathTraceOptions {
                width,
                height,
                samples,
                device,
                view,
                exposure,
                ..Default::default()
            },
            &mut stdin,
            &mut anim_stats,
        ),
        VideoMode::PathTrace { samples, denoise } if stills => {
            let opts = crate::PathTraceOptions {
                width,
                height,
                samples,
                glass_samples: sampling.glass_samples(),
                seed: sampling
                    .seed()
                    .map_or_else(|| crate::PathTraceOptions::default().seed, u64::from),
                denoise,
                device,
                view,
                exposure,
                ..Default::default()
            };
            // Independent stills already own a per-image retry. A second retry
            // here would multiply that budget and re-render unrelated frames.
            attempt.disable();
            render_stills(scene, input.iter(), &opts, &mut stdin, &mut anim_stats)
        }
        #[cfg(target_os = "macos")]
        VideoMode::PathTrace { samples, .. } if transport.is_some() => {
            crate::metal_post::transport::render_with_display(
                scene,
                frames,
                [width, height],
                samples,
                transport.as_deref().unwrap(),
                shot_display,
                &mut stdin,
                &mut anim_stats,
            )
        }
        #[cfg(target_os = "macos")]
        VideoMode::PathTrace { samples, .. } if shot.is_some() => {
            let plan = shot.expect("checked shot plan");
            plan.render(scene, frames, samples.max(1), shot_display, &mut stdin, &mut anim_stats)
        }
        VideoMode::PathTrace { samples, denoise } => {
            let shutter = vopts.shutter.clamp(0.0, 1.0) as f64;
            // A checkpoint observes both the completed pixels and their exact
            // postprocess state. Never let a later frame rotate that state first.
            let configured_pipeline = neoblender_ir::envvar::var("ANIM_PIPELINE").map_or(true, |s| s != "0");
            let pipeline = configured_pipeline && checkpoint.is_none();
            let mode = neoblender_ir::envvar::var("ANIM_GPU_PIPELINE").unwrap_or_else(|_| "auto".into());
            let readback_batch = matches!(mode.as_str(), "1" | "batch" | "overlap");
            #[cfg(target_os = "macos")]
            let has_static_run = frames
                .windows(5)
                .any(|w| w.windows(2).all(|p| same_radiance_state(scene, &p[0], &p[1])));
            #[cfg(not(target_os = "macos"))]
            let has_static_run = false;
            let pixels = u64::from(width) * u64::from(height);
            let allow_zero_copy =
                configured_pipeline && !readback_batch && shutter <= 1e-4 && !has_static_run && pixels <= 1_048_576;
            let fused_batch = cfg!(target_os = "macos")
                && allow_zero_copy
                && (mode == "fused"
                    || (mode == "auto"
                        && denoise
                        && samples >= 8
                        && frames.len() >= crate::schedule::MIN_FRAMES
                        && pixels >= 65_536
                        && neoblender_ir::envvar::var("ANIM_GPU_POST").map_or(true, |v| v != "0")
                        && can_probe_geometry(scene, frames)));
            let gpu_pipeline = readback_batch || fused_batch;
            let gpu_steps = vopts.gpu_steps(samples);
            let make_renderer = || {
                // Build the acceleration structure at the first pose we
                // actually trace. Starting at the integer frame adds a full
                // refit before the first sample. Reopen at the same pose
                // on restart so the initial build stays deterministic.
                let initial = eval_at.filter(|_| gpu && shutter > 1e-4).map(|eval| {
                    let steps = camera_steps.first().copied().unwrap_or(gpu_steps);
                    eval(frames[0].frame + pose_offset(camera_duration, 0, steps))
                });
                let mut renderer = AnimSequenceRenderer::new_for_video(
                    scene,
                    initial.as_ref().unwrap_or(&frames[0]),
                    width,
                    height,
                    samples.max(1),
                    denoise,
                    vopts.temporal_stability,
                    pipeline && gpu_pipeline && frames.len() >= 2 && shutter <= 1e-4,
                    allow_zero_copy,
                    device,
                )
                .with_display(view, exposure)
                .with_sample_reuse(reuse_samples);
                renderer.glass_samples = sampling.glass_samples();
                renderer.locked_seed = sampling.seed();
                renderer
            };
            let mut renderer = make_renderer();
            if !attempt.retrying {
                *resident_filter = renderer.stats.used_gpu && renderer.uses_movie_oidn();
            }
            let replay_oidn = attempt.retrying && *resident_filter;
            if replay_oidn && !renderer.uses_movie_oidn() {
                return encoder.finish(stdin, Err("Metal OIDN unavailable on video replay".into()), anim_stats);
            }
            let failover =
                !replay_oidn && (device != RenderDevice::Gpu || delivery.is_some_and(|p| p.allow_cpu_fallback));
            if let Err(error) = attempt.check() {
                return encoder.finish(stdin, Err(error), anim_stats);
            }
            let require_gpu = device == RenderDevice::Gpu || attempt.retrying;
            if require_gpu && !renderer.stats.used_gpu {
                let error = renderer.gpu_session_error.unwrap_or_else(|| {
                    if scene.environment.bloom.is_some() {
                        "GPU animation does not support bloom".into()
                    } else {
                        "no compatible GPU session for path-traced video".into()
                    }
                });
                return encoder.finish(stdin, Err(error), anim_stats);
            }
            renderer.prepare_cpu_movie(scene, frames);
            if let Some(log) = &checkpoint {
                if let Err(e) = renderer.restore_movie_history(
                    &log.history,
                    scene,
                    resumed.checked_sub(1).and_then(|i| frames.get(i)),
                ) {
                    return encoder.finish(stdin, Err(e), anim_stats);
                }
                renderer.stats.frames_rendered = resumed;
                renderer.stats.resumed_frames = resumed;
                renderer.stats.cpu_frames = if renderer.stats.used_gpu {
                    previous_fallbacks.len()
                } else {
                    resumed
                };
                renderer.stats.fallback_frames = previous_fallbacks;
            }
            if paired {
                renderer.enable_cpu_reprojection();
                if first_index + resumed > 0 && resumed < input.count {
                    use std::borrow::Cow;
                    let prior = eval_at.map_or_else(
                        || Cow::Borrowed(&frames[0]),
                        |eval| Cow::Owned(eval(frames[0].frame + resumed as f64 - 1.)),
                    );
                    let warm =
                        renderer.trace_exposure(scene, prior.as_ref(), std::iter::empty(), first_index + resumed - 1);
                    let _ = renderer.resolve_cpu_observation(Some(warm), false);
                    renderer.stats.frames_rendered -= 1;
                    renderer.stats.cpu_frames -= 1;
                    renderer.stats.cpu_preroll_frames = 1;
                }
            }
            // Auto also uses the CPU fallback if no incremental GPU session was created.
            let cpu_shutter = shutter > 1e-4 && !renderer.stats.used_gpu;
            // Keep the full CPU budget even after a mid-clip Auto fallback.
            let cpu_steps = vopts.pose_budget(true);
            // Display history stays ordered on one post queue (or the CPU consumer). Two scene
            // slots can have GPU commands outstanding; the event-dependent NN
            // queue reads only an owned accumulation lease. The bounded channel
            // limits pending frames and prevents unbounded GPU allocations.
            let tune = mode == "auto" && fused_batch && renderer.stats.gpu_pipeline_slots == 2;
            let mut schedule = tune.then(|| crate::schedule::Scheduler::new(frames.len()));
            let mut post = pipeline.then(|| renderer.take_postprocess());
            let look = scene.environment.look;
            #[cfg(target_os = "macos")]
            let epoch = renderer.stats.used_gpu.then(crate::metal_work::Epoch::current);
            let check_device = || -> Result<(), String> {
                attempt.check()?;
                #[cfg(target_os = "macos")]
                if let Some(epoch) = epoch {
                    epoch.check()?;
                }
                Ok(())
            };
            let res = std::thread::scope(|scope| {
                let queue_capacity = if gpu_pipeline {
                    crate::schedule::PIPE_CAPACITY
                } else {
                    2
                };
                let (tx, rx) = std::sync::mpsc::sync_channel::<PendingAnimFrame>(queue_capacity);
                // The bounded frame pipe also bounds unread timing messages.
                // Never wait for a probe or an encoder acknowledgement.
                let (feedback, completed) = std::sync::mpsc::channel::<(usize, f64)>();
                let stdin = &mut stdin;
                let writer = scope.spawn(move || -> Result<(f64, f64, f64), String> {
                    let mut write_ms = 0.0;
                    let mut previous = std::time::Instant::now();
                    let mut presented = |i| {
                        if tune {
                            let now = std::time::Instant::now();
                            let _ = feedback.send((i, (now - previous).as_secs_f64() * 1000.));
                            previous = now;
                        }
                    };
                    for (i, pending) in rx.into_iter().enumerate() {
                        // A held CPU buffer can be written directly. A film
                        // look needs an independent writable frame per sample.
                        if let PendingAnimFrame::CpuHold(image) = &pending {
                            if look.is_none() {
                                let t = std::time::Instant::now();
                                stdin
                                    .write_all(&image.rgba)
                                    .map_err(|e| format!("Failed writing frame {i} to ffmpeg stdin: {e}"))?;
                                write_ms += t.elapsed().as_secs_f64() * 1e3;
                                presented(i);
                                continue;
                            }
                        }
                        #[cfg(target_os = "macos")]
                        if look.is_none() {
                            if let PendingAnimFrame::GpuRgba(mut frame) = pending {
                                write_ms += frame.write_rgba_to(stdin)?;
                                presented(i);
                                continue;
                            }
                        }
                        #[cfg(target_os = "macos")]
                        let pending = match pending {
                            PendingAnimFrame::GpuRgba(mut frame) => PendingAnimFrame::Ready(frame.finish_image()?),
                            other => other,
                        };
                        let mut img = match &mut post {
                            Some(post) => post.finish_for_video(pending, require_gpu)?,
                            None => match pending {
                                PendingAnimFrame::Ready(img) => img,
                                PendingAnimFrame::CpuHold(shared) => std::sync::Arc::unwrap_or_clone(shared),
                                #[cfg(target_os = "macos")]
                                PendingAnimFrame::Gpu(..)
                                | PendingAnimFrame::GpuRgba(..)
                                | PendingAnimFrame::GpuCache { .. } => {
                                    unreachable!("synchronous renderer returns RGBA")
                                }
                                #[cfg(feature = "cuda")]
                                PendingAnimFrame::Cuda(..) => unreachable!("synchronous renderer returns RGBA"),
                            },
                        };
                        if let Some(look) = &look {
                            // Grain differs on every frame, as on film.
                            crate::look::apply_look(&mut img, look, (first_index + i) as u64);
                        }
                        let t = std::time::Instant::now();
                        stdin
                            .write_all(&img.rgba)
                            .map_err(|e| format!("Failed writing frame {i} to ffmpeg stdin: {e}"))?;
                        write_ms += t.elapsed().as_secs_f64() * 1e3;
                        presented(i);
                    }
                    let (temporal_ms, tone_ms) = post.as_ref().map_or((0.0, 0.0), |p| (p.temporal_ms, p.tone_ms));
                    Ok((write_ms, temporal_ms, tone_ms))
                });
                let allow_holds = vopts.temporal_stability
                    && neoblender_ir::envvar::var("ANIM_STATIC_REUSE").map_or(true, |v| v != "0");
                #[cfg(target_os = "macos")]
                let reuse =
                    pipeline && renderer.stats.used_gpu && allow_holds && shutter <= 1e-4 && pixels <= 1_048_576;
                #[cfg(target_os = "macos")]
                let (mut run_start, mut run_end, mut cached_mask) = (0usize, 0usize, 0u8);
                // Equal endpoints alone say nothing about fractional motion.
                // Only a fixed timeline can omit exposure sampling altogether.
                let fixed = input.count > frames.len() && eval_at.is_none();
                let mut holds = if allow_holds && device.resolve() == RenderDevice::Cpu && (shutter <= 1e-4 || fixed) {
                    holds::Holds::new(scene, pixels, input.count, sampling.seed().is_some())
                } else {
                    None
                };
                let mut after_fallback = None;
                if let Some(log) = &mut checkpoint {
                    for i in 0..resumed {
                        let frame = log
                            .frame(i, width, height)
                            .map_err(|e| format!("read movie checkpoint: {e}"))?;
                        if tx.send(frame).is_err() {
                            drop(tx);
                            return writer.join().map_err(|_| "video writer thread panicked".to_string())?;
                        }
                    }
                }
                if let Some(p) = &mut progress {
                    p.reset_clock();
                }
                let mut timeline = input.iter().enumerate().skip(resumed).peekable();
                while let Some((i, sample)) = timeline.next() {
                    if require_gpu && writer.is_finished() {
                        // A failed asynchronous completion closes the reader.
                        // Join below to surface the original error.
                        break;
                    }
                    let fr = sample.as_ref();
                    #[cfg(target_os = "macos")]
                    if reuse && i >= run_end {
                        run_start = i;
                        run_end = i + 1;
                        while run_end < frames.len() && same_radiance_state(scene, fr, &frames[run_end]) {
                            run_end += 1;
                        }
                        cached_mask = 0;
                    }
                    #[cfg(target_os = "macos")]
                    let use_cache = reuse && run_end - run_start > 4;
                    #[cfg(target_os = "macos")]
                    if use_cache && cached_mask & (1u8 << (i & 3)) != 0 {
                        // The existing correlated seed sequence repeats every
                        // four frames. Same seed + exact same state = same
                        // Monte Carlo samples; preserve temporal processing.
                        renderer.stats.frames_rendered += 1;
                        renderer.stats.static_reuse_frames += 1;
                        if tx
                            .send(PendingAnimFrame::GpuCache {
                                epoch: run_start,
                                phase: i & 3,
                                source: None,
                            })
                            .is_err()
                        {
                            break;
                        }
                        continue;
                    }
                    let next_fr = frames.get(i + 1);
                    renderer.shutter_camera_ends.clear();
                    let (cam_end_owned, subframes): (Option<EvaluatedFrame>, Vec<EvaluatedFrame>) =
                        if !cpu_shutter && shutter > 1e-4 {
                            if let Some(ev_fn) = eval_at {
                                let steps = camera_steps.get(i).copied().unwrap_or(gpu_steps);
                                let (mut ends, subs) =
                                    gpu_shutter_poses(fr.frame, camera_duration, steps, ev_fn, input.camera_at);
                                let end = ends.pop();
                                renderer.shutter_camera_ends = ends;
                                (end, subs)
                            } else {
                                (
                                    next_fr
                                        .filter(|f| f.frame > fr.frame)
                                        .map(|f| camera_pose(fr, f, shutter)),
                                    Vec::new(),
                                )
                            }
                        } else {
                            (None, Vec::new())
                        };
                    if tune {
                        // Drain even after a mid-shot fallback. The writer can
                        // still send timings for frames already in flight.
                        for (frame, elapsed) in completed.try_iter() {
                            if let Some(scheduler) = &mut schedule {
                                scheduler.observe(frame, elapsed, i);
                            }
                        }
                        if let Some(scheduler) = &mut schedule {
                            renderer.set_interleaving(scheduler.submit());
                        }
                    }
                    let sample_index = first_index + i;
                    let seed = renderer.frame_seed(sample_index);
                    #[cfg(all(test, target_os = "macos"))]
                    delivery_tests::inject_at_frame(i);
                    let mut fallback = false;
                    let pending =
                        if require_gpu || (renderer.stats.used_gpu && (shutter > 1e-4 || checkpoint.is_some())) {
                            // Fail before either the single-frame renderer or the CPU
                            // shutter can retry a failed submission. Drain previously
                            // queued frames before handing the error to Encoder::finish.
                            match renderer
                                .try_gpu_frame(scene, fr, cam_end_owned.as_ref(), &subframes, sample_index, pipeline)
                                .and_then(|pending| {
                                    if replay_oidn
                                        && renderer.stats.denoiser != crate::pathtracer::movie_filter_name(samples)
                                    {
                                        Err("Metal OIDN changed during video replay".into())
                                    } else {
                                        Ok(pending)
                                    }
                                }) {
                                Ok(pending) => {
                                    // A successful native frame supersedes the previous CPU filter.
                                    if let Some(denoiser) = after_fallback.take() {
                                        renderer.stats.denoiser = denoiser;
                                    }
                                    pending
                                }
                                Err(error) if failover && check_device().is_ok() => {
                                    // Discard the failed session: its AS, sample buffers or
                                    // display history may have been only partially written.
                                    let number = fr.frame as u32;
                                    eprintln!("nb: GPU video frame {number} failed ({error}), CPU for this frame only");
                                    after_fallback.get_or_insert(renderer.stats.denoiser);
                                    renderer.switch_shutter_to_cpu(i);
                                    let poses = cpu_poses(fr, next_fr, eval_at, shutter, cpu_steps, samples);
                                    let image = renderer.trace_exposure(
                                        scene,
                                        fr,
                                        poses.map(std::borrow::Cow::Owned),
                                        sample_index,
                                    );
                                    renderer.stats.fallback_frames.push(number);
                                    fallback = true;
                                    // Free the failed session before allocating another full
                                    // scene. Carry counters, never its render state.
                                    #[cfg(target_os = "macos")]
                                    let previous = renderer.gpu.take().map(|g| g.profile());
                                    let stats = std::mem::take(&mut renderer.stats);
                                    renderer = make_renderer();
                                    #[cfg(target_os = "macos")]
                                    if let (Some(gpu), Some(profile)) = (&mut renderer.gpu, previous) {
                                        gpu.inherit_movie_profile(&profile);
                                    }
                                    renderer.stats = stats;
                                    image
                                }
                                Err(error) => {
                                    drop(tx);
                                    writer
                                        .join()
                                        .map_err(|_| "video writer thread panicked".to_string())??;
                                    return Err(format!("GPU video frame {i} failed: {error}"));
                                }
                            }
                        } else if let Some(image) = holds.as_ref().and_then(|cache| cache.get(seed)) {
                            renderer.stats.frames_rendered += 1;
                            renderer.stats.cpu_frames += 1;
                            renderer.stats.static_reuse_frames += 1;
                            PendingAnimFrame::CpuHold(image)
                        } else if cpu_shutter {
                            // Ready frames have no GPU post queue. The CPU finish
                            // step already applied the single display transform.
                            let poses = cpu_poses(fr, next_fr, eval_at, shutter, cpu_steps, samples);
                            renderer.trace_exposure(scene, fr, poses.map(std::borrow::Cow::Owned), sample_index)
                        } else if pipeline || paired {
                            renderer.trace_frame(scene, fr, cam_end_owned.as_ref(), &subframes, sample_index)
                        } else {
                            PendingAnimFrame::Ready(renderer.render_frame(
                                scene,
                                fr,
                                cam_end_owned.as_ref(),
                                &subframes,
                                sample_index,
                            ))
                        };
                    if tune && (renderer.stats.cpu_frames > 0 || renderer.stats.single_frame_gpu_frames > 0) {
                        // The incremental Metal session cannot resume. Discard
                        // partial counts so fallback frames never look dual.
                        schedule = None;
                    }
                    #[cfg(target_os = "macos")]
                    let pending = if use_cache {
                        match pending {
                            PendingAnimFrame::Gpu(frame, cam) => {
                                cached_mask |= 1u8 << (i & 3);
                                PendingAnimFrame::GpuCache {
                                    epoch: run_start,
                                    phase: i & 3,
                                    source: Some((frame, cam)),
                                }
                            }
                            p => p,
                        }
                    } else {
                        pending
                    };
                    let pending = if let Some(cache) = &mut holds {
                        let continues = timeline
                            .peek()
                            .is_some_and(|(_, next)| same_radiance_state(scene, fr, next.as_ref()));
                        cache.remember(seed, pending, continues)
                    } else {
                        pending
                    };
                    if let Some(frame) = renderer.resolve_cpu_observation(Some(pending), centered) {
                        if let Some(log) = &mut checkpoint {
                            renderer.save_movie_history(&mut log.history)?;
                            check_device()?;
                            commit_frame(log, &mut progress, &frame, fallback)?;
                        } else if let Some(p) = &mut progress {
                            p.record(i + 1, fallback);
                        }
                        if tx.send(frame).is_err() {
                            break;
                        }
                    }
                }
                if centered && resumed < input.count && !writer.is_finished() {
                    // An aligned cut gets the same right neighbour as the
                    // full sequence. A self-contained clip ends here.
                    let following = input.has_next.then(|| {
                        use std::borrow::Cow;
                        let next = eval_at.map_or_else(
                            || Cow::Borrowed(&frames[0]),
                            |eval| Cow::Owned(eval(frames[0].frame + input.count as f64)),
                        );
                        let frame = renderer.trace_exposure(
                            scene,
                            next.as_ref(),
                            std::iter::empty(),
                            first_index + input.count,
                        );
                        renderer.stats.frames_rendered -= 1;
                        renderer.stats.cpu_frames -= 1;
                        renderer.stats.cpu_postroll_frames = 1;
                        frame
                    });
                    if let Some(frame) = renderer.resolve_cpu_observation(following, true) {
                        if let Some(log) = &mut checkpoint {
                            commit_frame(log, &mut progress, &frame, false)?;
                        }
                        let _ = tx.send(frame);
                    }
                }
                drop(tx);
                writer.join().map_err(|_| "video writer thread panicked".to_string())?
            });
            renderer.sync_gpu_stats();
            renderer.stats.schedule = schedule.map(|s| s.stats);
            anim_stats = renderer.stats;
            // A reported device loss is not a frame-local interruption.
            // A successful CPU replacement cannot repair earlier history.
            #[cfg(target_os = "macos")]
            if let Err(fault) = check_device() {
                let mut reason = res.err().unwrap_or(fault);
                if let Some(log) = checkpoint.take().filter(|log| log.done > resumed) {
                    match log.discard_last() {
                        Ok(()) => reason.push_str("; previous frame invalidated, rerun to resume"),
                        Err(e) => {
                            // Never reopen a record we failed to invalidate.
                            attempt.disable();
                            reason.push_str(&format!("; could not invalidate previous checkpoint: {e}"));
                        }
                    }
                }
                return encoder.finish(stdin, Err(reason), anim_stats);
            }
            if let Ok((write_ms, temporal_ms, tone_ms)) = &res {
                anim_stats.write_ms = *write_ms;
                if pipeline && !paired {
                    anim_stats.temporal_ms = *temporal_ms;
                    anim_stats.tone_ms = *tone_ms;
                }
            }
            if neoblender_ir::envvar::var_os("DEBUG").is_some() {
                let total_possible = anim_stats.frames_rendered * anim_stats.total_tris.max(1);
                let pct = 100.0 * anim_stats.total_moved_tris as f64 / total_possible.max(1) as f64;
                eprintln!(
                    "hb: anim seq  frames={} gpu={} moved_tris={}/{} ({:.1}%) geometry={:.1}ms slot-wait={:.1}ms deferred-wait={:.1}ms trace-call={:.1}ms CPU-render={:.1}ms",
                    anim_stats.frames_rendered,
                    anim_stats.used_gpu,
                    anim_stats.total_moved_tris,
                    total_possible,
                    pct,
                    anim_stats.geometry_update_ms(),
                    anim_stats.slot_wait_ms,
                    anim_stats.deferred_wait_ms,
                    anim_stats.trace_ms,
                    anim_stats.render_cpu_ms
                );
                eprintln!(
                    "hb: anim GPU pipeline slots={} static-reuse frames={} trace/NN command-window overlap={:.2}ms (not hardware occupancy)",
                    anim_stats.gpu_pipeline_slots, anim_stats.static_reuse_frames, anim_stats.nn_overlap_window_ms
                );
                eprintln!(
                    "hb: anim stages GPU AS build={:.2}ms ({}) refit={:.2}ms ({}) trace={:.2}ms denoise/post={:.2}ms; host readback={:.2}ms CPU temporal={:.2}ms post-call={:.2}ms ffmpeg pipe={:.2}ms (stages may overlap)",
                    anim_stats.build_gpu_ms, anim_stats.builds, anim_stats.refit_gpu_ms, anim_stats.refits,
                    anim_stats.trace_gpu_ms, anim_stats.denoise_gpu_ms, anim_stats.readback_cpu_ms,
                    anim_stats.temporal_ms, anim_stats.tone_ms, anim_stats.write_ms
                );
            }
            res.map(|_| ())
        }
    };

    let stats = encoder.finish(stdin, write_res.and_then(|()| attempt.check()), anim_stats)?;
    if let Some(log) = checkpoint {
        log.finish();
    }
    Ok(stats)
}

fn commit_frame(
    log: &mut checkpoint::Checkpoint,
    progress: &mut Option<progress::Progress>,
    frame: &PendingAnimFrame,
    fallback: bool,
) -> Result<(), String> {
    let pixels = match frame {
        PendingAnimFrame::Ready(img) => &img.rgba,
        PendingAnimFrame::CpuHold(img) => &img.rgba,
        #[cfg(any(target_os = "macos", feature = "cuda"))]
        _ => return Err("cannot checkpoint an unfinished video frame".into()),
    };
    let p = progress.as_mut().expect("delivery progress");
    log.commit(pixels, fallback, p.seconds())
        .map_err(|e| format!("write movie checkpoint: {e}"))?;
    p.record(log.done, fallback);
    #[cfg(test)]
    delivery_tests::stop_at_commit(log.done)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn explicit_gpu_never_redirects_cpu_video_options() {
        let mode = VideoMode::PathTrace {
            samples: 4,
            denoise: true,
        };
        for (sampling, flag) in [
            (VideoSampling::CpuGlass(8), "--glass-samples"),
            (
                VideoSampling::CpuSeeded {
                    seed: 0,
                    glass_samples: 0,
                },
                "--seed",
            ),
            (
                VideoSampling::CpuReproject {
                    seed: None,
                    glass_samples: 0,
                },
                "--temporal-filter",
            ),
            (
                VideoSampling::CpuCentered {
                    seed: Some(0),
                    glass_samples: 0,
                },
                "--temporal-filter",
            ),
        ] {
            let err = sampling
                .validate_filter(32, 24, mode, VideoOptions::default(), RenderDevice::Gpu)
                .unwrap_err();
            assert!(err.contains(flag), "{err}");
            assert_eq!(sampling.device(RenderDevice::Auto), RenderDevice::Cpu);
        }
    }

    #[test]
    fn gpu_seed_keeps_the_requested_sequence_even_with_forced_raw_reuse() {
        for seed in [0, 31, u32::MAX] {
            let sampling = VideoSampling::GpuSeeded(seed);
            assert_eq!(sampling.seed(), Some(seed));
            assert_eq!(sampling.device(RenderDevice::Gpu), RenderDevice::Gpu);
            assert_eq!(sampling.glass_samples(), 0);
            assert!(!sampling.reuse(Some("1")));
            let mode = VideoMode::PathTrace {
                samples: 12,
                denoise: true,
            };
            assert!(sampling
                .validate_filter(16, 16, mode, VideoOptions::default(), RenderDevice::Cpu)
                .is_err());
            assert!(sampling
                .validate_settings(16, 16, mode, VideoOptions::default(), RenderDevice::Gpu)
                .is_ok());
        }
    }

    #[test]
    fn fixed_samples_are_independent_of_display_stabilization() {
        assert!(!VideoSampling::Full.reuse(None));
        assert!(VideoSampling::Preview.reuse(None));
        for mode in [VideoSampling::Full, VideoSampling::Preview] {
            assert!(!mode.reuse(Some("0")));
            assert!(mode.reuse(Some("1")));
            assert!(!mode.reuse(Some("invalid")));
        }
    }

    #[cfg(not(any(target_os = "macos", feature = "cuda")))]
    #[test]
    fn explicit_gpu_movie_fails_before_timeline_or_encoder_without_a_backend() {
        struct Unevaluated;
        impl From<Unevaluated> for VideoRange {
            fn from(_: Unevaluated) -> Self {
                panic!("backend must be checked before reading the timeline")
            }
        }
        let mode = VideoMode::PathTrace {
            samples: 4,
            denoise: false,
        };
        let scene = Scene::default();
        for sampling in [
            VideoSampling::Full,
            VideoSampling::Preview,
            VideoSampling::GpuSeeded(0),
            VideoSampling::GpuSeeded(u32::MAX),
        ] {
            let options = VideoOptions {
                shutter: 0.5,
                ..Default::default()
            };
            let expected = "no GPU backend available for path-traced video";
            let timeline = render_timeline_mp4_with_sampling(
                &scene,
                Unevaluated,
                8,
                8,
                mode,
                options,
                RenderDevice::Gpu,
                crate::ViewTransform::AgX,
                0.,
                sampling,
                Path::new(""),
            );
            assert_eq!(timeline.unwrap_err(), expected);
            let supplied = render_video_mp4_with_sampling(
                &scene,
                &[],
                None,
                8,
                8,
                mode,
                options,
                RenderDevice::Gpu,
                crate::ViewTransform::AgX,
                0.,
                sampling,
                Path::new(""),
            );
            assert_eq!(supplied.unwrap_err(), expected);
        }
        for device in [RenderDevice::Cpu, RenderDevice::Auto] {
            assert!(VideoSampling::Full
                .validate_filter(8, 8, mode, VideoOptions::default(), device)
                .is_ok());
        }
    }

    #[cfg(not(any(target_os = "macos", feature = "cuda")))]
    #[test]
    fn lost_gpu_session_never_retraces_the_frame_or_shutter_on_cpu() {
        let scene = Scene::default();
        let frame = EvaluatedFrame::default();
        let mut renderer =
            AnimSequenceRenderer::new_for_video(&scene, &frame, 8, 8, 2, false, true, false, false, RenderDevice::Gpu);
        // Model a previously active session disappearing between frames.
        renderer.stats.used_gpu = true;
        for pipeline in [false, true] {
            for seed in [None, Some(0)] {
                renderer.locked_seed = seed;
                for poses in [&[][..], &[frame.clone(), frame.clone()][..]] {
                    let result = renderer.try_gpu_frame(&scene, &frame, None, poses, 1, pipeline);
                    assert!(matches!(result, Err(e) if e.contains("GPU animation session lost")));
                    assert_eq!(renderer.stats.frames_rendered, 0);
                    assert_eq!(renderer.stats.cpu_frames, 0);
                    assert_eq!(renderer.stats.single_frame_gpu_frames, 0);
                }
            }
        }
    }

    fn moving_bead() -> Scene {
        let mut session = neoblender_dsl::SceneSession::new();
        session
            .eval_script(
                r#"timeline(start=0,end=1,fps=24)
a=sphere(.18)|mat("emissive_cyan",base_color=#ff0000,emission_color=#ff0000,emission_strength=2)
anim(a,0..1,from_pos=(0,0,-.3),to_pos=(0,0,.3),ease="linear")
cam("view",pos=(0,-3,0),target=(0,0,0),lens=45)"#,
                true,
            )
            .unwrap();
        session.scene
    }

    #[test]
    fn camera_endpoints_skip_unrelated_geometry_but_preserve_zoom_and_cuts() {
        let mut scene = moving_bead();
        let mut zoom = lens_cut_scene(0.5).animations.remove(0);
        zoom.target_id.clone_from(&scene.cameras[0].id);
        scene.animations.push(zoom);
        for time in [0., 0.5_f64.next_down(), 0.5, 0.9] {
            let full = neoblender_kernel::evaluate_frame(&scene, time);
            let camera = neoblender_kernel::evaluate_camera_endpoint(&scene, time);
            assert!(!full.object_world.is_empty());
            assert!(camera.object_world.is_empty());
            assert_eq!(camera.frame, full.frame);
            assert_eq!(camera.camera_pos, full.camera_pos);
            assert_eq!(camera.camera_target, full.camera_target);
            assert_eq!(camera.camera_optics, full.camera_optics);
        }
    }

    #[test]
    fn refits_match_cpu_midpoints_while_cameras_span_the_interval() {
        let scene = moving_bead();
        let eval = |t| {
            let mut pose = neoblender_kernel::evaluate_frame(&scene, t);
            pose.camera_pos[0] = t;
            pose
        };
        let frame = eval(0.);
        for steps in [1, 4, 16] {
            let (ends, starts) = gpu_shutter_poses(0., 1., steps, &eval, None);
            let cpu = cpu_poses(&frame, None, Some(&eval), 1., steps, 76);
            assert_eq!(cpu.len(), starts.len());
            for (i, (pose, reference)) in starts.iter().zip(cpu).enumerate() {
                assert_eq!(pose.object_world, reference.object_world);
                // The generated sphere's pivot is at its base.
                let expected = frame.scene_aabb.center().z + 0.6 * (i as f64 + 0.5) / steps as f64;
                assert!((pose.scene_aabb.center().z - expected).abs() < 1e-6);
                assert_eq!(pose.camera_pos[0], i as f64 / steps as f64);
                assert_eq!(ends[i].camera_pos[0], ((i + 1) as f64 / steps as f64).next_down());
            }
        }
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn gpu_matches_cpu_moving_bead_centroid() {
        if crate::metal_pt::device_name().is_none() {
            return;
        }
        let scene = moving_bead();
        let eval = |t| neoblender_kernel::evaluate_frame(&scene, t);
        let frame = eval(0.);
        // The bead moves 32 pixels during the exposure. A left-edge
        // refit at 16 steps shifts its centroid down by one full pixel.
        let renderer = |device| {
            AnimSequenceRenderer::new_for_video(&scene, &frame, 128, 128, 128, false, false, false, false, device)
        };
        let center = |pending| {
            let PendingAnimFrame::Ready(image) = pending else {
                panic!("expected a synchronous frame")
            };
            let mut total = 0.;
            let mut moment = 0.;
            for (i, p) in image.rgba.chunks_exact(4).enumerate() {
                let red = p[0].saturating_sub(p[1].max(p[2])) as f64;
                total += red;
                moment += red * (i / 128) as f64;
            }
            assert!(total > 1000.);
            moment / total
        };
        for steps in [16, 1] {
            let poses = cpu_poses(&frame, None, Some(&eval), 1., steps, 128);
            let cpu = center(renderer(RenderDevice::Cpu).trace_exposure(
                &scene,
                &frame,
                poses.map(std::borrow::Cow::Owned),
                0,
            ));
            let mut renderer = renderer(RenderDevice::Gpu);
            let (mut ends, poses) = gpu_shutter_poses(
                0.,
                1.,
                steps,
                &eval,
                Some(&|t| neoblender_kernel::evaluate_camera_endpoint(&scene, t)),
            );
            let last = ends.pop();
            renderer.shutter_camera_ends = ends;
            let gpu = center(
                renderer
                    .try_gpu_frame(&scene, &frame, last.as_ref(), &poses, 0, false)
                    .unwrap(),
            );
            assert_eq!(renderer.stats.cpu_frames, 0);
            assert!((cpu - gpu).abs() < 0.25, "{steps} steps: CPU y={cpu}, GPU y={gpu}");
        }
    }

    #[test]
    fn gpu_shutter_holds_a_cut_but_keeps_a_continuous_zoom() {
        use neoblender_ir::{AnimChannel, AnimTrack, Easing, Keyframe};
        for easing in [Easing::Step, Easing::Linear] {
            let track = AnimTrack {
                target_id: "hero".into(),
                channel: AnimChannel::CameraLens,
                keyframes: vec![
                    Keyframe {
                        frame: 0.,
                        value: [24.; 3],
                        easing,
                    },
                    Keyframe {
                        frame: 1.,
                        value: [96.; 3],
                        easing: Easing::Linear,
                    },
                ],
            };
            let evaluate = |frame| {
                let mut pose = EvaluatedFrame {
                    frame,
                    ..Default::default()
                };
                pose.camera_optics.sample_track(&track, frame);
                pose
            };
            for steps in [1, 4] {
                let (ends, poses) = gpu_shutter_poses(0., 1., steps, &evaluate, None);
                let end = ends.last().unwrap();
                assert_eq!(poses.len(), steps);
                for pose in poses.iter().chain(&ends) {
                    let expected = if matches!(easing, Easing::Step) {
                        24.
                    } else {
                        24. + 72. * pose.frame
                    };
                    assert!((pose.camera_optics.lens_mm.unwrap() - expected).abs() < 1e-10);
                }
                assert_eq!(evaluate(1.).camera_optics.lens_mm, Some(96.));
                assert!(end.frame < 1. && end.frame > 0.999999);
            }
        }
    }

    #[test]
    fn fallback_cpu_poses_recover_the_zoom_after_a_failed_single_step() {
        let evaluate = |frame| {
            let mut pose = EvaluatedFrame {
                frame,
                ..Default::default()
            };
            pose.camera_optics.lens_mm = Some(24. + 72. * frame);
            pose
        };
        for i in 0..2 {
            let frame = evaluate(i as f64);
            let (_, starts) = gpu_shutter_poses(frame.frame, 1., 1, &evaluate, None);
            let recovered = cpu_poses(&frame, None, Some(&evaluate), 1., 1, 16).next().unwrap();
            assert_eq!(starts[0].camera_optics.lens_mm, Some(24. + i as f64 * 72.));
            assert_eq!(recovered.camera_optics.lens_mm, Some(60. + i as f64 * 72.));
        }
    }

    fn lens_cut_scene(cut: f64) -> Scene {
        use neoblender_ir::{AnimChannel, AnimTrack, Camera, Easing, Keyframe};
        let mut scene = Scene::new();
        scene.cameras.push(Camera {
            id: "hero".into(),
            lens_mm: 24.,
            ..Default::default()
        });
        scene.animations.push(AnimTrack {
            target_id: "hero".into(),
            channel: AnimChannel::CameraLens,
            keyframes: vec![
                Keyframe {
                    frame: 0.,
                    value: [24.; 3],
                    easing: Easing::Step,
                },
                Keyframe {
                    frame: cut,
                    value: [96.; 3],
                    easing: Easing::Linear,
                },
            ],
        });
        scene
    }

    #[test]
    fn gpu_shutter_refines_one_step_without_interpolating_through_a_lens_cut() {
        let scene = lens_cut_scene(0.5);
        let evaluate = |t| neoblender_kernel::evaluate_frame(&scene, t);
        for (motion_steps, samples, expected) in [(1, 16, 2), (4, 16, 4), (1, 3, 2)] {
            let options = VideoOptions {
                shutter: 1.,
                motion_steps,
                ..Default::default()
            };
            let plan = GpuShutter::new(&scene, samples, options);
            let steps = plan.steps_at(0.).unwrap();
            assert_eq!(steps, expected);
            let (ends, starts) = gpu_shutter_poses(0., 1., steps, &evaluate, None);
            for (i, (start, end)) in starts.iter().zip(&ends).enumerate() {
                let lens = if i < steps / 2 { 24. } else { 96. };
                assert_eq!(start.camera_optics.lens_mm, Some(lens));
                assert_eq!(end.camera_optics.lens_mm, Some(lens));
            }
        }
    }

    #[test]
    fn decimal_exposures_use_the_same_cut_grid_for_planning_and_sampling() {
        for (shutter, cut, expected) in [(0.1, 0.1, 1), (0.6, 0.3, 2), (0.8, 0.4, 2)] {
            let scene = lens_cut_scene(cut);
            let options = VideoOptions {
                shutter,
                motion_steps: 1,
                ..Default::default()
            };
            let plan = GpuShutter::new(&scene, 16, options);
            let steps = plan.steps_at(0.).unwrap();
            assert_eq!(steps, expected);
            let sample = |t| neoblender_kernel::evaluate_frame(&scene, t);
            let (ends, starts) = gpu_shutter_poses(
                0.,
                plan.duration,
                steps,
                &sample,
                Some(&|t| neoblender_kernel::evaluate_camera_endpoint(&scene, t)),
            );
            for (i, (start, end)) in starts.iter().zip(ends).enumerate() {
                let lens = Some(if i == 0 { 24. } else { 96. });
                assert_eq!(start.camera_optics.lens_mm, lens);
                assert_eq!(end.camera_optics.lens_mm, lens);
            }
        }
    }

    #[test]
    fn thirds_reach_the_authored_key_without_swallowing_nearby_cuts() {
        for (shutter, cut, index) in [
            (0.3, 0.1, 1),
            (0.3, 0.2, 2),
            (0.6, 0.2, 1),
            (0.6, 0.4, 2),
            (0.9, 0.3, 1),
        ] {
            let scene = lens_cut_scene(cut);
            let sample = |t| neoblender_kernel::evaluate_frame(&scene, t);
            let options = VideoOptions {
                shutter,
                motion_steps: 1,
                ..Default::default()
            };
            for samples in [3, 16] {
                let plan = GpuShutter::new(&scene, samples, options);
                let steps = plan.steps_at(0.).unwrap();
                assert_eq!(steps, 3);
                let (ends, starts) = gpu_shutter_poses(
                    0.,
                    plan.duration,
                    steps,
                    &sample,
                    Some(&|t| neoblender_kernel::evaluate_camera_endpoint(&scene, t)),
                );
                assert_eq!(starts[index].frame, cut);
                assert_eq!(ends[index - 1].frame, cut.next_down());
                for (i, (start, end)) in starts.iter().zip(ends).enumerate() {
                    let lens = Some(if i < index { 24. } else { 96. });
                    assert_eq!(start.camera_optics.lens_mm, lens);
                    assert_eq!(end.camera_optics.lens_mm, lens);
                }
            }
        }
        let options = VideoOptions {
            shutter: 0.3,
            motion_steps: 1,
            ..Default::default()
        };
        for cut in [0.100001, 0.1_f64.next_up()] {
            assert!(GpuShutter::new(&lens_cut_scene(cut), 16, options).steps_at(0.).is_err());
        }
    }

    #[test]
    fn integer_frame_offsets_preserve_half_open_decimal_cuts() {
        for (frame, cut) in [
            (0., 0.14),
            (1., 1.14),
            (2., 2.14),
            (10., 10.14),
            (1_000_000., 1_000_000.14),
        ] {
            let mut scene = lens_cut_scene(cut);
            scene.animations[0].keyframes[0].frame = frame;
            let sample = |t| neoblender_kernel::evaluate_frame(&scene, t);
            for (shutter, count) in [(0.14, 1), (0.28, 2), (0.42, 3)] {
                let options = VideoOptions {
                    shutter,
                    motion_steps: 1,
                    ..Default::default()
                };
                let plan = GpuShutter::new(&scene, 16, options);
                assert_eq!(plan.steps_at(frame), Ok(count));
                let (ends, starts) = gpu_shutter_poses(frame, plan.duration, count, &sample, None);
                assert_eq!(ends[0].frame, cut.next_down());
                for (i, (start, end)) in starts.iter().zip(ends).enumerate() {
                    let expected = Some(if i == 0 { 24. } else { 96. });
                    assert_eq!(start.camera_optics.lens_mm, expected);
                    assert_eq!(end.camera_optics.lens_mm, expected);
                }
            }
        }
        let options = VideoOptions {
            shutter: 0.28,
            motion_steps: 1,
            ..Default::default()
        };
        for cut in [1.140001, 1.14_f64.next_up()] {
            assert!(GpuShutter::new(&lens_cut_scene(cut), 16, options).steps_at(1.).is_err());
        }
    }

    #[test]
    fn followed_subject_steps_move_the_camera_and_geometry_together() {
        let mut session = neoblender_dsl::SceneSession::new();
        session
            .eval_script(
                r#"a=cube(1)
anim(a,0..0.5,from_pos=(-3,0,0),to_pos=(3,0,0),ease="step")
cam("hero",frame=a,angle=(0,0),lens=36)"#,
                true,
            )
            .unwrap();
        let scene = &session.scene;
        let plan = GpuShutter::new(
            scene,
            16,
            VideoOptions {
                shutter: 1.,
                motion_steps: 1,
                ..Default::default()
            },
        );
        let steps = plan.steps_at(0.).unwrap();
        assert_eq!(steps, 2);
        let sample = |t| neoblender_kernel::evaluate_frame(scene, t);
        let (ends, starts) = gpu_shutter_poses(
            0.,
            plan.duration,
            steps,
            &sample,
            Some(&|t| neoblender_kernel::evaluate_camera_endpoint(scene, t)),
        );
        for (i, (start, end)) in starts.iter().zip(ends).enumerate() {
            let x = if i == 0 { -3. } else { 3. };
            assert_eq!(start.scene_aabb.center().x, x);
            assert_eq!(start.camera_pos[0], x);
            assert_eq!(end.camera_pos[0], x);
        }
    }

    #[test]
    fn gpu_cut_preflight_is_half_open_and_respects_the_selected_range_and_budget() {
        let mut scene = lens_cut_scene(0.5);
        let options = VideoOptions {
            shutter: 1.,
            motion_steps: 1,
            ..Default::default()
        };
        let first = (0u32..=0).into();
        let mode = VideoMode::PathTrace {
            samples: 1,
            denoise: false,
        };
        assert!(validate_gpu_shutter(&scene, &first, mode, options).is_err());
        validate_gpu_shutter(&scene, &(1u32..=2).into(), mode, options).unwrap();
        validate_gpu_shutter(
            &scene,
            &first,
            mode,
            VideoOptions {
                shutter: 0.5,
                ..options
            },
        )
        .unwrap();
        let many = VideoMode::PathTrace {
            samples: 64,
            denoise: false,
        };
        scene.animations[0].keyframes[1].frame = 0.31;
        assert!(validate_gpu_shutter(&scene, &first, many, options).is_err());
        // An unused optical track cannot veto a movie. The old "main"
        // alias applies to a position track, including a y-only jump.
        scene.animations[0].target_id = "main".into();
        validate_gpu_shutter(&scene, &first, many, options).unwrap();
        scene.animations[0].channel = neoblender_ir::AnimChannel::CameraPos;
        scene.animations[0].keyframes[1].value = [24., 96., 24.];
        assert!(validate_gpu_shutter(&scene, &first, many, options).is_err());
    }

    #[test]
    fn intermediate_cut_has_two_distinct_camera_limits() {
        let evaluate = |frame| {
            let mut p = EvaluatedFrame {
                frame,
                ..Default::default()
            };
            p.camera_optics.lens_mm = Some(if frame < 0.5 { 24. } else { 96. });
            p.camera_pos[0] = if frame < 0.5 { -2. } else { 5. };
            p
        };
        let (ends, starts) = gpu_shutter_poses(0., 1., 2, &evaluate, None);
        for (i, lens) in [24., 96.].into_iter().enumerate() {
            assert_eq!(starts[i].camera_optics.lens_mm, Some(lens));
            assert_eq!(ends[i].camera_optics.lens_mm, Some(lens));
            assert_eq!(starts[i].camera_pos, ends[i].camera_pos);
        }
        assert_eq!(ends[0].frame, 0.5_f64.next_down());
        assert_eq!(starts[1].frame, 0.5);
    }

    #[test]
    fn partial_shutter_interpolates_only_the_requested_camera_interval() {
        let mut frame = EvaluatedFrame::default();
        frame.camera_optics.lens_mm = Some(40.);
        let mut next = frame.clone();
        next.frame = 2.;
        next.camera_pos[0] = 8.;
        next.camera_optics.lens_mm = Some(80.);
        let end = camera_pose(&frame, &next, 0.5);
        assert_eq!(end.frame, 0.5);
        assert_eq!(end.camera_pos[0], 2.);
        assert_eq!(end.camera_optics.lens_mm, Some(50.));
    }

    #[test]
    fn automatic_shutter_covers_the_exposure_and_preserves_explicit_steps() {
        let frame = EvaluatedFrame::default();
        let at = |frame| EvaluatedFrame {
            frame,
            ..Default::default()
        };
        let opts = VideoOptions {
            shutter: 0.5,
            ..Default::default()
        };
        assert_eq!(opts.pose_budget(false), 4);
        // A zero sentinel must not collapse a default GPU exposure to a single
        // pose in the separate cut planner. The step at 0.25 divides the frame.
        let cut = lens_cut_scene(0.25);
        for (spp, expected) in [(2, 2), (4, 4), (16, 4)] {
            assert_eq!(opts.gpu_steps(spp), expected);
            assert_eq!(GpuShutter::new(&cut, spp, opts).steps_at(0.), Ok(expected));
        }
        for (choice, spp, count) in [
            (0, 1, 1),
            (0, 12, 12),
            (0, 16, 16),
            (0, 128, 16),
            (4, 16, 4),
            (12, 2, 2),
            (48, 64, 48),
            (100, 128, 64),
        ] {
            let v = VideoOptions {
                motion_steps: choice,
                ..opts
            };
            let poses = cpu_poses(&frame, None, Some(&at), 0.5, v.pose_budget(true), spp);
            assert_eq!(poses.len(), count);
            for (i, p) in poses.enumerate() {
                assert_eq!(p.frame, 0.5 * (i as f64 + 0.5) / count as f64);
            }
            if choice > 0 {
                assert_eq!(v.pose_budget(false), choice.min(16) as usize);
            }
        }
    }

    #[test]
    fn cpu_shutter_spans_the_requested_fraction_at_low_sample_counts() {
        let frame = EvaluatedFrame {
            frame: 2.,
            ..Default::default()
        };
        let through = |frame| EvaluatedFrame {
            frame,
            ..Default::default()
        };
        let samples: Vec<_> = cpu_poses(&frame, None, Some(&through), 0.5, 16, 2).collect();
        assert_eq!(samples.iter().map(|f| f.frame).collect::<Vec<_>>(), [2.125, 2.375]);
        let mut end = through(3.);
        end.camera_pos[0] = 4.;
        end.camera_target[1] = 2.;
        let samples: Vec<_> = cpu_poses(&frame, Some(&end), None, 0.5, 2, 4).collect();
        assert_eq!(samples[0].camera_pos[0], 0.5);
        assert_eq!(samples[1].camera_target[1], 0.75);
        assert_eq!(cpu_poses(&frame, None, None, 1., 1, 1).len(), 0);
        let calls = std::cell::Cell::new(0usize);
        let evaluate = |f| {
            calls.set(calls.get() + 1);
            through(f)
        };
        let mut many = cpu_poses(&frame, None, Some(&evaluate), 1., 4096, 500);
        assert_eq!(many.len(), 64);
        assert_eq!(calls.get(), 0);
        assert_eq!(many.next().unwrap().frame, 2. + 1. / 128.);
        assert_eq!(calls.get(), 1);
        assert_eq!(many.last().unwrap().frame, 3. - 1. / 128.);
        assert_eq!(calls.get(), 64);
    }

    #[test]
    fn timeline_takes_only_requested_poses_after_the_prefix() {
        let calls = std::cell::Cell::new(0u32);
        let eval = |frame| {
            calls.set(calls.get() + 1);
            EvaluatedFrame {
                frame,
                ..Default::default()
            }
        };
        let start = u32::MAX - 99;
        let first = [
            eval(f64::from(start)),
            eval(f64::from(start + 1)),
            eval(f64::from(start + 2)),
        ];
        let source = FrameSource {
            camera_at: None,
            ready: &first,
            count: 100,
            first_index: 0,
            has_next: false,
            eval_at: Some(&eval),
        };
        let mut it = source.iter();
        assert_eq!(it.len(), 100);
        for f in &first {
            assert!(std::ptr::eq(it.next().unwrap().as_ref(), f));
        }
        assert_eq!(calls.get(), 3);
        assert_eq!(it.next().unwrap().frame, f64::from(start + 3));
        assert_eq!(calls.get(), 4);
        assert_eq!(it.last().unwrap().frame, f64::from(u32::MAX));

        let hold = FrameSource {
            camera_at: None,
            ready: &first[..1],
            count: 100,
            first_index: 0,
            has_next: false,
            eval_at: None,
        };
        assert!(hold.iter().all(|p| std::ptr::eq(p.as_ref(), &first[0])));
    }

    #[test]
    fn supplied_poses_keep_their_own_fractional_scene_times() {
        let poses = [7., 3.75, 3.25, 1.].map(|frame| EvaluatedFrame {
            frame,
            ..Default::default()
        });
        let source = FrameSource {
            camera_at: None,
            ready: &poses,
            count: 4,
            first_index: 0,
            has_next: false,
            eval_at: Some(&|_| panic!("unexpected whole-frame evaluation")),
        };
        assert!(source.iter().zip(&poses).all(|(p, f)| std::ptr::eq(p.as_ref(), f)));
    }

    #[test]
    fn optics_change_the_radiance_state_even_with_a_fixed_camera() {
        use neoblender_ir::CameraOptics;
        let scene = Scene::default();
        let from = EvaluatedFrame {
            camera_optics: CameraOptics {
                lens_mm: Some(32.),
                focus_distance: Some(3.),
                fstop: Some(1.),
            },
            ..Default::default()
        };
        let mut to = from.clone();
        to.frame = 2.;
        for changed in [
            CameraOptics {
                lens_mm: Some(64.),
                ..from.camera_optics
            },
            CameraOptics {
                focus_distance: Some(5.),
                ..from.camera_optics
            },
            CameraOptics {
                fstop: Some(3.),
                ..from.camera_optics
            },
        ] {
            to.camera_optics = changed;
            assert!(!same_radiance_state(&scene, &from, &to));
        }
        to.camera_optics = CameraOptics {
            lens_mm: Some(64.),
            focus_distance: Some(5.),
            fstop: Some(3.),
        };
        let poses = cpu_poses(&from, Some(&to), None, 1., 2, 16).collect::<Vec<_>>();
        assert_eq!(poses.len(), 2);
        for (pose, time) in poses.iter().zip([0.25, 0.75]) {
            assert_eq!(pose.frame, time);
            assert_eq!(
                pose.camera_optics,
                CameraOptics {
                    lens_mm: Some(32. + 16. * time),
                    focus_distance: Some(3. + time),
                    fstop: Some(1. + time),
                }
            );
        }
    }

    #[test]
    fn repeating_a_frame_requires_identical_geometry_and_camera() {
        let scene = Scene::default();
        let from = EvaluatedFrame {
            frame: 179.,
            ..Default::default()
        };
        let mut to = from.clone();
        to.frame = 180.;
        assert!(same_radiance_state(&scene, &from, &to));
        to.camera_pos[0] += 1e-9;
        assert!(!same_radiance_state(&scene, &from, &to));
        to.camera_pos = from.camera_pos;
        to.object_aabb.insert("emitter".into(), to.scene_aabb);
        assert!(!same_radiance_state(&scene, &from, &to));
    }

    #[test]
    fn only_filters_requiring_linear_guides_leave_the_fast_animation_queue() {
        use crate::pathtracer::explicit_video_filter;
        for value in ["Quality", "oidn", "ATROUS", "a-trous", "Guided"] {
            assert!(explicit_video_filter(Some(value)));
        }
        for value in [None, Some("metal-nn"), Some("default"), Some("0"), Some("off")] {
            assert!(!explicit_video_filter(value));
        }
    }

    #[test]
    fn still_sequence_writes_the_displayed_bytes_once() {
        let scene = neoblender_ir::Scene::default();
        let frame = EvaluatedFrame::default();
        let opts = crate::PathTraceOptions {
            width: 12,
            height: 10,
            samples: 1,
            denoise: false,
            device: RenderDevice::Cpu,
            ..Default::default()
        };
        let (img, _) = crate::render_pathtrace_with_stats(&scene, &frame, &opts);
        let mut stats = AnimRenderStats::default();
        let mut buf = Vec::new();
        render_stills(&scene, &[frame.clone(), frame], &opts, &mut buf, &mut stats).unwrap();
        assert_eq!(buf, img.rgba.repeat(2));
        assert_eq!(stats.frames_rendered, 2);
        assert_eq!(stats.cpu_frames, 2);
    }

    #[test]
    fn lookahead_is_bounded_only_for_pathtraced_movies() {
        let path = VideoMode::PathTrace {
            samples: 24,
            denoise: true,
        };
        assert_eq!(pathtrace_lookahead(VideoMode::Studio, 96), None);
        assert_eq!(pathtrace_lookahead(path, 8), None);
        assert_eq!(pathtrace_lookahead(path, 9), Some(8));
        assert_eq!(pathtrace_lookahead(path, 32), Some(8));
        assert_eq!(pathtrace_lookahead(path, 33), Some(9));
        assert_eq!(pathtrace_lookahead(path, 192), Some(16));
    }
}
