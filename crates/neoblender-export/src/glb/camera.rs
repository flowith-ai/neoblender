//! Camera channels use the same clip clock as node transforms. A linear
//! change in millimetres gives a nonlinear change in vertical field of view.
use super::{animation, view_pose};
use neoblender_ir::{AnimTrack, Camera, CameraOptics, Easing, Keyframe, Quat, Scene, Timeline, Vec3};
use neoblender_kernel::{camera_at, FrameSampler};
use serde_json::{json, Value};

pub(crate) const DEFAULT_ASPECT: f64 = 4. / 3.;
pub(crate) const POINTER: &str = "KHR_animation_pointer";

pub(crate) struct Zoom {
    pub step: bool,
    pub points: Vec<(f32, f32)>,
}

pub(crate) struct Shot<'a> {
    camera: &'a Camera,
    position: Option<&'a AnimTrack>,
    target: Option<&'a AnimTrack>,
    optics: [Option<&'a AnimTrack>; 3],
    auto: bool,
    pub moving: bool,
}

impl<'a> Shot<'a> {
    pub fn new(scene: &Scene, camera: &'a Camera, clip: &'a animation::Plan<'_>) -> Result<Self, String> {
        // Roll keys live on the camera, outside the clip's track checks.
        if camera
            .up_keys
            .iter()
            .any(|k| !k.frame.is_finite() || !k.value.iter().all(|v| v.is_finite()))
            || camera.up_keys.windows(2).any(|pair| pair[0].frame >= pair[1].frame)
        {
            return Err(format!("invalid up keys for camera '{}'", camera.id));
        }
        let [position, target, lens, focus, fstop] = clip.camera(camera);
        let auto = camera.auto_frame.is_some() && position.is_none();
        let moving = scene.timeline.is_animated()
            && (position.is_some()
                || target.is_some()
                || camera.up_keys.len() > 1
                || auto
                    && clip
                        .tracks
                        .iter()
                        .any(|t| !t.channel.is_camera() && t.keyframes.len() > 1));
        Ok(Self {
            camera,
            position,
            target,
            optics: [lens, focus, fstop],
            auto,
            moving,
        })
    }

    /// Only automatic framing needs evaluated geometry. Zoom must leave
    /// the original lens in place while the kernel computes the distance.
    fn eye_target(&self, scene: &Scene, frames: &mut FrameSampler<'_>, f: f64) -> ([f64; 3], [f64; 3]) {
        let c = self.camera;
        if self.auto {
            let evaluated = camera_at(scene, frames.sample(f), Some(&c.id)).expect("camera belongs to the scene");
            (evaluated.position, evaluated.target)
        } else {
            (
                self.position.and_then(|tr| tr.sample(f)).unwrap_or(c.position),
                self.target.and_then(|tr| tr.sample(f)).unwrap_or(c.target),
            )
        }
    }

    pub fn pose(&self, scene: &Scene, frames: &mut FrameSampler<'_>, f: f64) -> ([f64; 3], [f64; 4]) {
        let (p, t) = self.eye_target(scene, frames, f);
        (p, view_pose(p, t, self.camera.up_at(f)))
    }

    fn has_roll(&self) -> bool {
        !self.camera.up_keys.is_empty() || self.camera.up != [0., 0., 1.]
    }

    pub fn pose_times(
        &self,
        clip: &animation::Plan<'_>,
        scene: &Scene,
        frames: &mut FrameSampler<'_>,
    ) -> Result<Vec<(f32, f64)>, String> {
        let mut points = times(
            clip,
            &scene.timeline,
            [self.position, self.target].into_iter().flatten(),
            &self.camera.up_keys,
            false,
        )?;
        // Even world-up shots can roll abruptly when the renderer switches
        // reference axes overhead. Test the closest approach to the Z axis
        // between samples, without retiming ordinary unrolled camera paths.
        let mut crosses_pole = || {
            let mut previous = None;
            points.iter().any(|&(_, f)| {
                let (p, t) = self.eye_target(scene, frames, f);
                let v = Vec3::from_array(p) - Vec3::from_array(t);
                let a = previous.replace(v).unwrap_or(v);
                let xy = Vec3::new(v.x - a.x, v.y - a.y, 0.);
                let closest = a.lerp(v, (-a.dot(xy) / xy.length_sq().max(1e-30)).clamp(0., 1.));
                closest.z * closest.z > 0.998001 * closest.length_sq()
            })
        };
        if self.has_roll() || crosses_pole() {
            // glTF SLERPs orientations. The IR interpolates eye, target and
            // up separately. A symmetric roll can agree at the midpoint
            // but disagree on both sides, so probe the quarters as well.
            let mut rotation = |frame| {
                let [x, y, z, w] = self.pose(scene, frames, frame).1;
                Quat { x, y, z, w }
            };
            refine(clip, &mut points, |a, b| {
                let (qa, qb) = (rotation(a), rotation(b));
                [0.25, 0.5, 0.75].into_iter().any(|t| {
                    let p = qa.slerp(qb, t);
                    let q = rotation(a + (b - a) * t);
                    // Absolute dot is cos(half the angular error), independent of sign.
                    (p.x * q.x + p.y * q.y + p.z * q.z + p.w * q.w).abs() < 0.002_f64.to_radians().cos()
                })
            })?;
        }
        Ok(points)
    }

    /// Keep core glTF usable without KHR_animation_pointer and retain the
    /// authored scalar keys, including focus and aperture, for editing.
    pub(super) fn definition(
        &self,
        timeline: &Timeline,
        unit_scale: f64,
        spec: Option<[f64; 3]>,
    ) -> Result<Value, String> {
        let [aspect, near, far] = spec.unwrap_or([DEFAULT_ASPECT, 0.01, 1000.]);
        if !aspect.is_finite() || aspect <= 0. || !near.is_finite() || near <= 0. || !far.is_finite() || far <= near {
            return Err("invalid source camera projection".into());
        }
        let mut camera = self.camera.clone();
        let mut optics = CameraOptics::default();
        for tr in self.optics.into_iter().flatten() {
            optics.sample_track(tr, timeline.start_frame as f64);
        }
        optics.apply(&mut camera);
        let mut projection = json!({"yfov":yfov(&camera, aspect)?,"znear":near,"zfar":far});
        if spec.is_some() {
            projection["aspectRatio"] = json!(aspect);
        }
        let mut definition = json!({"name":camera.id,"type":"perspective","perspective":projection});
        if self.optics.iter().any(Option::is_some) {
            definition["extras"]["neoblenderOptics"] = json!({
                "timeline": timeline, "metersPerUnit": unit_scale, "sensorWidthMm": camera.sensor_width_mm,
                "lensMm": camera.lens_mm, "focusDistance": camera.dof_focus_dist, "fstop": camera.dof_fstop,
                "tracks": (self.optics.into_iter().flatten().collect::<Vec<_>>()),
            });
        }
        Ok(definition)
    }

    pub fn zoom(&self, clip: &animation::Plan<'_>, timeline: &Timeline, aspect: f64) -> Result<Option<Zoom>, String> {
        let Some(lens) = self.optics[0] else { return Ok(None) };
        let keys = &lens.keyframes;
        if !timeline.is_animated()
            || keys[0].frame >= timeline.end_frame as f64
            || keys.last().unwrap().frame <= timeline.start_frame as f64
            || keys.iter().all(|k| k.value[0] == keys[0].value[0])
        {
            return Ok(None);
        }
        let step = keys.windows(2).all(|pair| matches!(pair[0].easing, Easing::Step));
        let mut times = times(clip, timeline, [lens], &[], step)?;
        let mut camera = self.camera.clone();
        let focal = |frame| {
            let mut optics = CameraOptics::default();
            optics.sample_track(lens, frame);
            optics.lens_mm.unwrap_or(self.camera.lens_mm)
        };
        if self.has_roll() && !step {
            // Keep a simultaneous zoom in sync at shutter samples. Linear
            // interpolation of yfov is nonlinear in millimetres.
            let half = camera.sensor_width_mm / (2. * aspect);
            refine(clip, &mut times, |a, b| {
                let (x, y) = ((half / focal(a)).atan(), (half / focal(b)).atan());
                [0.25, 0.5, 0.75]
                    .into_iter()
                    .any(|t| (half / (x + (y - x) * t).tan() - focal(a + (b - a) * t)).abs() > 0.0001)
            })?;
        }
        let mut points = Vec::with_capacity(times.len());
        for (time, frame) in times {
            camera.lens_mm = focal(frame);
            points.push((time, yfov(&camera, aspect)? as f32));
        }
        // Clipping may leave only a constant hold. Avoid allocating any
        // accessors or declaring a glTF extension in that case.
        Ok(points
            .iter()
            .any(|p| p.1 != points[0].1)
            .then_some(Zoom { step, points }))
    }
}

fn yfov(camera: &Camera, aspect: f64) -> Result<f64, String> {
    let value = camera.fov_y_rad(aspect);
    if !value.is_finite() || value as f32 <= 0. {
        return Err(format!("invalid vertical field of view for camera '{}'", camera.id));
    }
    Ok(value)
}

/// Subdivide only where glTF interpolation diverges. Never split
/// adjacent f32 times (in particular the two sides of a cut).
fn refine(
    clip: &animation::Plan<'_>,
    points: &mut Vec<(f32, f64)>,
    mut split: impl FnMut(f64, f64) -> bool,
) -> Result<(), String> {
    let mut pending = std::mem::take(points);
    pending.reverse();
    while let Some((t, f)) = pending.pop() {
        if let Some(&(next, end)) = pending.last() {
            let mid = (f + end) * 0.5;
            let time = clip.seconds(mid)?;
            if t < time && time < next && split(f, end) {
                if points.len() + pending.len() + 1 >= animation::MAX_CAMERA_SAMPLES {
                    return Err("too many GLB camera samples. Shorten the timeline or simplify the keys".into());
                }
                pending.push((time, mid));
                pending.push((t, f));
                continue;
            }
        }
        points.push((t, f));
    }
    Ok(())
}

/// Keep exact integer frames, clipped ends, and subframe key boundaries.
/// One sampler cannot mix STEP and LINEAR. On a mixed track hold the
/// outgoing value until the last representable instant before each cut.
fn times<'a>(
    clip: &animation::Plan<'_>,
    timeline: &Timeline,
    tracks: impl IntoIterator<Item = &'a AnimTrack>,
    up_keys: &[Keyframe],
    step: bool,
) -> Result<Vec<(f32, f64)>, String> {
    let n = animation::camera_samples(timeline)?;
    let mut points = Vec::with_capacity(n);
    for f in timeline.start_frame..=timeline.end_frame {
        points.push((clip.seconds(f as f64)?, f as f64));
    }
    let start = timeline.start_frame as f64;
    let end = timeline.end_frame as f64;
    let mut add = |time: f32, frame: f64| -> Result<(), String> {
        if points.len() >= animation::MAX_CAMERA_SAMPLES {
            return Err("too many GLB camera samples. Shorten the timeline or simplify the keys".into());
        }
        points.push((time, frame));
        Ok(())
    };
    let tracks = tracks.into_iter().map(|t| (t.keyframes.as_slice(), !step));
    // up_at always interpolates linearly.
    for (keys, holds) in tracks.chain([(up_keys, false)]) {
        for (i, key) in keys.iter().enumerate() {
            let f = key.frame;
            if f <= start || f > end {
                continue;
            }
            if f.fract() != 0. {
                add(clip.seconds(f)?, f)?;
            }
            if holds && i > 0 && matches!(keys[i - 1].easing, Easing::Step) {
                let time = f32::from_bits(clip.seconds(f)?.to_bits() - 1);
                let before = (start + time as f64 * timeline.fps).min(f64::from_bits(f.to_bits() - 1));
                add(time, before)?;
            }
        }
    }
    if points.len() > n {
        points.sort_unstable_by(|a, b| a.0.total_cmp(&b.0).then_with(|| a.1.total_cmp(&b.1)));
    }
    // The binary clock is f32. If two keys collapse onto the same
    // instant, retain the later value as for ordinary node animations.
    points.dedup_by(|later, earlier| {
        if earlier.0 == later.0 {
            earlier.1 = later.1;
            true
        } else {
            false
        }
    });
    Ok(points)
}
