//! Short, sharp animation previews. A pose has no temporal dependencies:
//! a changed key must never make its neighbours depend on stale history.
use super::{still_camera, AnimSequenceRenderer, RenderDevice, ViewTransform};
use crate::{cache_dir, ImageBuffer};
use neoblender_ir::{Aabb, EvaluatedFrame, Scene, Vec3};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::{Path, PathBuf};

/// The same perspective and thin lens as the traced image, in scene units.
#[derive(Clone, Copy)]
pub struct Lens {
    pub eye: Vec3,
    pub forward: Vec3,
    pub right: Vec3,
    pub up: Vec3,
    pub half_width: f64,
    pub half_height: f64,
    pub aperture: f64,
    pub focus: f64,
}

impl Lens {
    pub fn at(scene: &Scene, pose: &EvaluatedFrame, aspect: f64) -> Self {
        let (r, aperture, focus) = still_camera(scene, pose, aspect);
        let v = |a: [f32; 3]| Vec3::from_array(a.map(f64::from));
        Self {
            eye: v(r.eye),
            forward: v(r.fwd),
            right: v(r.right),
            up: v(r.up),
            half_width: r.half_w.into(),
            half_height: r.half_h.into(),
            aperture: aperture.into(),
            focus: focus.into(),
        }
    }
}

#[derive(Default, serde::Serialize)]
pub struct Counts {
    pub cached: usize,
    pub held: usize,
    pub rendered: usize,
    pub cpu_frames: usize,
    pub simplified: usize,
    pub denoiser: Option<&'static str>,
}

/// Keep at most the latest image for each frame slot. Do not persist
/// anything when a file could change beneath a scene (e.g. loose HDRIs).
struct Cache {
    dir: PathBuf,
    inputs: u64,
}

impl Cache {
    fn new(scene: &Scene, source: &Path, size: (u32, u32), spp: u32, device: RenderDevice) -> Option<Self> {
        if !crate::video::stable_movie_inputs(scene) || !scene.external_blends.is_empty() {
            return None;
        }
        let mut id = DefaultHasher::new();
        std::path::absolute(source).ok()?.hash(&mut id);
        spp.hash(&mut id);
        let dir = cache_dir::neoblender_cache_dir()
            .join("preview")
            .join(format!("{:016x}", id.finish()));
        let mut h = DefaultHasher::new();
        size.hash(&mut h);
        spp.hash(&mut h);
        let exe = std::env::current_exe().ok()?;
        exe.hash(&mut h);
        exe.metadata().ok()?.modified().ok()?.hash(&mut h);
        for (key, value) in std::env::vars_os() {
            if key
                .to_str()
                .is_some_and(|k| k.starts_with("NB_") || k.starts_with("HB_"))
            {
                (key, value).hash(&mut h);
            }
        }
        (device as u8).hash(&mut h);
        if device != RenderDevice::Cpu {
            super::gpu_device_name().hash(&mut h);
        }
        // Camera and animation tracks are accounted for by the sampled
        // world transforms and lens below, not by the entire key list.
        let fixed = (
            &scene.units,
            &scene.cycles,
            &scene.objects,
            &scene.meshes,
            &scene.materials,
            &scene.rigs,
            &scene.lights,
            &scene.environment,
            &scene.ray_visibility,
            &scene.render_settings,
            &scene.constraints,
        );
        serde_json::to_writer(Digest(&mut h), &fixed).ok()?;
        for map in scene.surface_image_maps() {
            let pixels = scene.images.get(&map.path)?;
            (pixels.width, pixels.height, &pixels.rgba).hash(&mut h);
        }
        Some(Self {
            dir,
            inputs: h.finish(),
        })
    }

    fn read(&self, index: usize, key: u64, (width, height): (u32, u32)) -> Option<ImageBuffer> {
        let file = self.dir.join(index.to_string());
        let mut tag = [0; 16];
        let mut rgba = vec![0; width as usize * height as usize * 4];
        cache_dir::read_table(&file, &mut [&mut tag, &mut rgba])?;
        (tag[..8] == self.inputs.to_le_bytes() && tag[8..] == key.to_le_bytes()).then_some(ImageBuffer {
            width,
            height,
            rgba,
        })
    }

    fn write(&self, index: usize, key: u64, image: &ImageBuffer) {
        let file = self.dir.join(index.to_string());
        cache_dir::write_table(&file, &[&self.inputs.to_le_bytes(), &key.to_le_bytes(), &image.rgba]);
    }
}

// Stream large scenes into the fingerprint without duplicating the meshes.
struct Digest<'a>(&'a mut DefaultHasher);
impl std::io::Write for Digest<'_> {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        self.0.write(bytes);
        Ok(bytes.len())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

fn pose_key(frame: &EvaluatedFrame, lens: Lens) -> u64 {
    let mut h = DefaultHasher::new();
    for v in [lens.eye, lens.forward, lens.right, lens.up] {
        h.write(bytemuck::bytes_of(&v.to_array()));
    }
    h.write(bytemuck::bytes_of(&[
        lens.half_width,
        lens.half_height,
        lens.focus,
        lens.aperture,
    ]));
    for (id, world) in &frame.object_world {
        id.hash(&mut h);
        h.write(bytemuck::bytes_of(&world.cols));
    }
    for (id, (world, head, tail)) in &frame.bone_world {
        id.hash(&mut h);
        h.write(bytemuck::bytes_of(&world.cols));
        h.write(bytemuck::bytes_of(head));
        h.write(bytemuck::bytes_of(tail));
    }
    h.finish()
}

/// Fast shots often introduce glass by scaling it up from a tiny dot.
/// A dense closed dielectric shrunk below the ray epsilon can be much
/// more expensive to pair for contact than the same mesh at full size.
/// Bound its entire pinhole projection, including objects off the axis.
fn subpixel(bounds: &Aabb, lens: Lens, height: u32) -> bool {
    let radius = bounds.diagonal() * 0.5;
    let center = bounds.center() - lens.eye;
    let depth = center.dot(lens.forward);
    if depth <= radius || lens.half_height <= 0. {
        return false;
    }
    let slope = (center.dot(lens.right)).hypot(center.dot(lens.up)) / depth;
    let pixels = height as f64 * radius * (1. + slope) / ((depth - radius) * lens.half_height);
    pixels < 0.25
}

#[derive(Clone, Copy, PartialEq)]
pub enum Quality {
    Fast,
    Accurate,
}

impl Quality {
    pub fn samples(self) -> u32 {
        match self {
            Self::Fast => 8,
            Self::Accurate => 16,
        }
    }
}

/// A single incremental geometry session, opened only at the first cache miss.
pub struct Clip<'a> {
    scene: &'a Scene,
    size: (u32, u32),
    spp: u32,
    device: RenderDevice,
    renderer: Option<AnimSequenceRenderer>,
    glass: Vec<&'a str>,
    omitted: Vec<&'a str>,
    reduced: Option<Box<Scene>>,
    cache: Option<Cache>,
    last: Option<(u64, ImageBuffer)>,
    stable: bool,
    pub counts: Counts,
}

impl<'a> Clip<'a> {
    pub fn new(scene: &'a Scene, size: (u32, u32), quality: Quality, source: Option<&Path>) -> Self {
        let spp = quality.samples();
        let mut glass = vec![];
        if quality == Quality::Fast {
            for (id, obj) in &scene.objects {
                if obj.visible
                    && scene
                        .materials
                        .get(&obj.material_id)
                        .is_some_and(|m| m.transmission > 0. && m.emission_strength == 0.)
                    && scene.meshes.get(&obj.mesh_id).is_some_and(|m| m.indices.len() >= 1024)
                {
                    glass.push(id.as_str());
                }
            }
        }
        let device = RenderDevice::Auto.resolve();
        let device = if device != RenderDevice::Cpu
            && (!super::gpu_backend_available() || super::validate_gpu_visibility(scene, RenderDevice::Gpu).is_err())
        {
            RenderDevice::Cpu
        } else {
            device
        };
        let bytes = u64::from(size.0) * u64::from(size.1) * 4;
        let cache = source
            .filter(|_| bytes.saturating_mul(scene.timeline.frame_count_u64()) <= 256 << 20)
            .and_then(|p| Cache::new(scene, p, size, spp, device));
        Self {
            scene,
            size,
            spp,
            device,
            renderer: None,
            glass,
            omitted: Vec::new(),
            reduced: None,
            cache,
            last: None,
            stable: crate::video::stable_movie_inputs(scene),
            counts: Counts::default(),
        }
    }

    pub fn caching(&self) -> bool {
        self.cache.is_some()
    }

    pub fn frame(&mut self, pose: &EvaluatedFrame, index: usize) -> ImageBuffer {
        let (w, h) = self.size;
        let lens = Lens::at(self.scene, pose, w as f64 / h as f64);
        let key = pose_key(pose, lens);
        if let Some((_, last)) = self.last.as_ref().filter(|(k, _)| self.stable && *k == key) {
            self.counts.held += 1;
            return last.clone();
        }
        let image = if let Some(hit) = self.cache.as_ref().and_then(|c| c.read(index, key, self.size)) {
            self.counts.cached += 1;
            hit
        } else {
            let omitted: Vec<_> = self
                .glass
                .iter()
                .copied()
                .filter(|id| pose.object_aabb.get(*id).is_some_and(|b| subpixel(b, lens, h)))
                .collect();
            if omitted != self.omitted {
                // A change to the set of triangles invalidates the incremental layout.
                self.renderer = None;
                self.reduced = (!omitted.is_empty()).then(|| {
                    let mut copy = Box::new(self.scene.clone());
                    for id in &omitted {
                        copy.objects.get_mut(*id).unwrap().visible = false;
                    }
                    copy
                });
                self.omitted = omitted;
            }
            self.counts.simplified += usize::from(self.reduced.is_some());
            let scene = self.reduced.as_deref().unwrap_or(self.scene);
            let engine = self.renderer.get_or_insert_with(|| {
                let grade = scene.environment.grade.as_ref();
                let view = grade
                    .and_then(|g| g.view.as_deref())
                    .and_then(ViewTransform::from_str_loose)
                    .unwrap_or(ViewTransform::AgX);
                let exposure = grade.and_then(|g| g.exposure).unwrap_or_default();
                let mut r = AnimSequenceRenderer::new_for_video(
                    scene,
                    pose,
                    w,
                    h,
                    self.spp,
                    true,
                    false,
                    false,
                    false,
                    self.device,
                )
                .with_display(view, exposure)
                .with_sample_reuse(false);
                r.locked_seed = Some(42);
                if !r.stats.used_gpu {
                    let head: Vec<_> = (0..3)
                        .map(|i| neoblender_kernel::evaluate_frame(scene, pose.frame + i as f64))
                        .collect();
                    r.prepare_cpu_movie(scene, &head);
                }
                r
            });
            let cpu = engine.stats.cpu_frames;
            let mut image = engine.render_frame(scene, pose, None, &[], index);
            if let Some(look) = &scene.environment.look {
                crate::apply_look(&mut image, look, 42);
            }
            self.counts.rendered += 1;
            self.counts.cpu_frames += engine.stats.cpu_frames - cpu;
            self.counts.denoiser = Some(engine.stats.denoiser);
            // A transient fallback must not poison a later GPU render.
            if let Some(cache) = &self.cache {
                if self.device == RenderDevice::Cpu || (engine.stats.used_gpu && engine.stats.cpu_frames == cpu) {
                    cache.write(index, key, &image);
                }
            }
            image
        };
        self.last = Some((key, image.clone()));
        image
    }
}

/// Snapshot loose texture maps for the CLI invocation. Honour the renderer's
/// working-directory paths first, then look beside the scene for a portable kit.
pub fn bind_images(scene: &mut Scene, input: &Path) -> Result<(), String> {
    let paths: std::collections::BTreeSet<_> = scene.surface_image_maps().map(|m| m.path.clone()).collect();
    for name in paths {
        if scene.images.get(&name).is_some() {
            continue;
        }
        let local = Path::new(&name);
        let path = if local.is_relative() && !local.exists() {
            input.parent().unwrap_or(Path::new(".")).join(local)
        } else {
            local.to_owned()
        };
        let pixels = neoblender_image::load_image_file(path.to_str().ok_or("Invalid texture path")?)?;
        if pixels.rgba.len() > neoblender_ir::SceneImages::MAX_BYTES {
            if local == path {
                continue;
            }
            return Err(format!("Texture {name} too large to snapshot. Run beside the scene."));
        }
        if let Err(error) = scene
            .images
            .insert(&name, pixels.width, pixels.height, pixels.rgba.clone())
        {
            if local != path {
                return Err(error);
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tiny_projection_accounts_for_scale_distance_and_off_axis() {
        let lens = Lens {
            eye: Vec3::ZERO,
            forward: Vec3::Z,
            up: Vec3::Y,
            right: Vec3::X,
            half_width: 0.5,
            half_height: 0.5,
            aperture: 0.,
            focus: 1.,
        };
        let tiny = |p| Aabb {
            min: p - Vec3::new(1e-4, 1e-4, 1e-4),
            max: p + Vec3::new(1e-4, 1e-4, 1e-4),
        };
        assert!(subpixel(&tiny(Vec3::Z), lens, 300));
        assert!(!subpixel(&tiny(Vec3::Z), lens, 1024));
        assert!(!subpixel(&tiny(Vec3::Z * 0.1), lens, 300));
        assert!(!subpixel(&tiny(Vec3::Z + Vec3::X * 3.), lens, 300));
        assert!(!subpixel(&tiny(Vec3::ZERO), lens, 300));
    }
}
