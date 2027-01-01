//! Temporal checks run at the source frame rate, including cache hits.
use neoblender_ir::{EvaluatedFrame, Mat4, Scene, Vec3};
use neoblender_render::{pathtracer::playblast::Lens, ImageBuffer};
use std::collections::{BTreeSet, HashMap};

#[derive(serde::Serialize)]
pub(super) struct Finding {
    pub frame: u32,
    pub end_frame: u32,
    pub kind: &'static str,
    pub object: String,
    pub other: Option<String>,
    pub detail: String,
}

#[derive(Default)]
pub(super) struct Findings {
    pub list: Vec<Finding>,
    last: HashMap<(&'static str, String, Option<String>), usize>,
}

impl Findings {
    pub fn add(&mut self, frame: u32, kind: &'static str, object: &str, other: Option<&str>, detail: &str) {
        let key = (kind, object.to_owned(), other.map(str::to_owned));
        if let Some(&i) = self.last.get(&key) {
            if frame <= self.list[i].end_frame.saturating_add(1) {
                self.list[i].end_frame = frame;
                return;
            }
        }
        self.last.insert(key.clone(), self.list.len());
        self.list.push(Finding {
            frame,
            end_frame: frame,
            kind,
            object: key.1,
            other: key.2,
            detail: detail.to_owned(),
        });
    }
}

#[derive(Default)]
struct Track {
    last: Option<Mat4>,
    speed: Option<f64>,
    radius: f64,
}

fn speed(previous: &mut Option<f64>, current: f64, scale: f64, frame: u32, id: &str, issues: &mut Findings) {
    if let Some(old) = previous.replace(current) {
        // Compare both intervals in the same units. A dolly past the
        // object can change apparent scale even at constant world speed.
        let (old, current) = (old / scale, current / scale);
        let high = old.max(current);
        let low = old.min(current);
        // Ignore sub-pixel ease-in and settling near a hold.
        if high > 0.08 && high > 6. * low.max(0.01) {
            issues.add(
                frame,
                "speed_change",
                id,
                None,
                &format!("Motion per frame changed from {old:.3} to {current:.3} (relative to view)"),
            );
        }
    }
}

pub(super) struct Motion<'a> {
    camera: String,
    last: Option<Lens>,
    speed: Option<f64>,
    tracks: Vec<(&'a str, Track)>,
}

impl<'a> Motion<'a> {
    pub fn new(scene: &'a Scene) -> Self {
        let tracked: BTreeSet<_> = scene
            .animations
            .iter()
            .map(|a| a.target_id.as_str())
            .filter(|id| scene.objects.contains_key(*id))
            .collect();
        Self {
            camera: scene.active_camera().id,
            last: None,
            speed: None,
            tracks: tracked
                .into_iter()
                .map(|id| {
                    let radius = scene
                        .meshes
                        .get(&scene.objects[id].mesh_id)
                        .map_or(0., |m| m.aabb().diagonal() * 0.5);
                    (
                        id,
                        Track {
                            radius,
                            ..Default::default()
                        },
                    )
                })
                .collect(),
        }
    }

    pub fn inspect(&mut self, pose: &EvaluatedFrame, lens: Lens, issues: &mut Findings) {
        let frame = pose.frame as u32;
        let distance = (Vec3::from_array(pose.camera_target) - lens.eye).length().max(1e-8);
        let span = 2. * distance * lens.half_height;
        if let Some(old) = self.last.replace(lens) {
            let angle = |a: Vec3, b: Vec3| a.dot(b).clamp(-1., 1.).acos();
            let turn = angle(old.forward, lens.forward).max(angle(old.up, lens.up));
            let movement = (old.eye - lens.eye).length() / span;
            let zoom = (lens.half_height / old.half_height).ln().abs();
            if turn.to_degrees() > 100. {
                issues.add(
                    frame,
                    "camera_flip",
                    &self.camera,
                    None,
                    &format!("Camera basis flipped {:.1} degrees in one frame", turn.to_degrees()),
                );
            } else if turn.to_degrees() > 32.
                || zoom > 0.45
                || (movement > 0.4 && self.speed.is_none_or(|s| movement > 3. * s))
            {
                issues.add(
                    frame,
                    "camera_jump",
                    &self.camera,
                    None,
                    &format!(
                        "One-frame shift {movement:.2} view heights, turn {:.1} degrees, zoom ratio {:.2}",
                        turn.to_degrees(),
                        zoom.exp()
                    ),
                );
            }
            speed(
                &mut self.speed,
                movement.max(turn).max(zoom),
                1.,
                frame,
                &self.camera,
                issues,
            );
        }
        for (id, t) in &mut self.tracks {
            let Some(&m) = pose.object_world.get(*id) else { continue };
            if let Some(old) = t.last.replace(m) {
                let center = m.transform_point(Vec3::ZERO);
                // An off-screen pivot passing the camera plane can have
                // arbitrarily large apparent speed. Test the four side
                // planes with the mesh's bounding sphere, or just the pivot
                // for an animated empty.
                let (at, radius) = pose
                    .object_aabb
                    .get(*id)
                    .filter(|b| b.is_valid())
                    .map_or((center, 0.), |b| (b.center(), 0.5 * b.diagonal()));
                let offset = at - lens.eye;
                let depth = offset.dot(lens.forward);
                let outside = |axis, half: f64| offset.dot(axis).abs() > half * depth + radius * half.hypot(1.);
                if depth <= 0. || outside(lens.right, lens.half_width) || outside(lens.up, lens.half_height) {
                    t.speed = None;
                    continue;
                }
                let view = 2. * depth * lens.half_height;
                let translation = (center - old.transform_point(Vec3::ZERO)).length();
                // An expanding small accent should not be as disruptive as a
                // full-frame object changing scale by the same factor.
                let edge = [Vec3::X, Vec3::Y, Vec3::Z]
                    .map(|axis| (m.transform_vector(axis) - old.transform_vector(axis)).length())
                    .into_iter()
                    .fold(0., f64::max)
                    * t.radius;
                speed(&mut t.speed, translation.max(edge), view, frame, id, issues);
            }
        }
    }
}

// One-frame pulses in the displayed image, including changes from shading,
// visibility and sampling. A cut that stays bright/dark is not a pulse.
#[derive(Default)]
pub(super) struct Flicker {
    oldest: Option<[f64; 64]>,
    prior: Option<[f64; 64]>,
}

fn luma(image: &ImageBuffer) -> [f64; 64] {
    let w = image.width as usize;
    let h = image.height as usize;
    let mut bins = [0.; 64];
    let mut counts = [0usize; 64];
    for (y, row) in image.rgba.chunks_exact(w * 4).enumerate() {
        for (x, p) in row.chunks_exact(4).enumerate() {
            let i = 8 * (y * 8 / h) + x * 8 / w;
            bins[i] += (54. * p[0] as f64 + 183. * p[1] as f64 + 19. * p[2] as f64) / 256.;
            counts[i] += 1;
        }
    }
    std::array::from_fn(|i| bins[i] / counts[i].max(1) as f64)
}

impl Flicker {
    /// Return anomalous tiles of the preceding frame, once both neighbours exist.
    pub fn pulses(&mut self, image: &ImageBuffer) -> Vec<usize> {
        let now = luma(image);
        let previous = self.prior.replace(now);
        let older = std::mem::replace(&mut self.oldest, previous);
        let (Some(a), Some(b)) = (older, previous) else {
            return vec![];
        };
        let pulses: Vec<_> = (0..64)
            .filter(|&i| (a[i] - now[i]).abs() < 14. && (b[i] - (a[i] + now[i]) * 0.5).abs() > 42.)
            .collect();
        // Fast pans can move a bright edge through several cells.
        // Require a similar view on either side, or a global pulse.
        let drift = (0..64).map(|i| (a[i] - now[i]).abs()).sum::<f64>() / 64.;
        if pulses.len() >= 4 && (drift < 8. || pulses.len() >= 24) {
            pulses
        } else {
            vec![]
        }
    }
}
