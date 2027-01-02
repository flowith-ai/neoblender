//! Follow camera intent, not whichever object just crossed the center ray.
//! With a stationary target and focus the original subject stays selected,
//! including when it leaves the frame or disappears behind another object.
use super::{
    checks::Findings,
    geometry::{sensor_blur, visibility, Body, Visibility, BLUR_LIMIT, REFERENCE_ASPECT},
};
use neoblender_ir::{EvaluatedFrame, Vec3};
use neoblender_render::pathtracer::playblast::Lens;

#[derive(serde::Serialize)]
pub(super) struct Subject {
    pub frame: u32,
    pub end_frame: u32,
    pub object: String,
}

#[derive(Clone, Copy)]
struct Aim {
    target: Vec3,
    rack: f64,
}

impl Aim {
    fn at(lens: Lens, pose: &EvaluatedFrame) -> Self {
        let target = Vec3::from_array(pose.camera_target);
        // A dolly with the focus tracking the same target is not a rack.
        let depth = (target - lens.eye).dot(lens.forward);
        let rack = if lens.aperture > 0. && lens.focus > 0. {
            lens.focus - depth
        } else {
            0.
        };
        // Honor a sharp aim point. A camera imported from a rotation can
        // use a direction marker far outside the depth of field instead.
        // In that case select around the center of the focus plane.
        let target = if sensor_blur(lens, depth) > BLUR_LIMIT {
            lens.eye + lens.forward * lens.focus
        } else {
            target
        };
        Self { target, rack }
    }
}

#[derive(Default)]
pub(super) struct Subjects {
    fixed: Option<String>,
    anchor: Option<Aim>,
    pub spans: Vec<Subject>,
    pending: Option<(String, Visibility, Visibility)>,
}

impl Subjects {
    pub fn new(fixed: Option<String>) -> Self {
        Self {
            fixed,
            ..Default::default()
        }
    }

    pub fn current(&self) -> Option<&str> {
        self.spans.last().map(|s| s.object.as_str())
    }

    fn pick(&self, parts: &[Body], lens: Lens, aim: Aim) -> Option<(String, Visibility)> {
        let height = (2. * lens.half_width / REFERENCE_ASPECT * (aim.target - lens.eye).length()).max(1e-8);
        let changed = self
            .anchor
            .is_none_or(|a| (a.target - aim.target).length().max((a.rack - aim.rack).abs()) > 0.02 * height);
        let check = |id: &str| (id.to_owned(), visibility(parts, lens, id));
        if let Some(id) = &self.fixed {
            return Some(check(id));
        }
        if !changed {
            return self.current().map(check);
        }
        let mut candidates = Vec::new();
        for part in parts {
            let b = part.bounds;
            if !b.is_valid() {
                continue;
            }
            let p = b.center() - lens.eye;
            let z = p.dot(lens.forward);
            let radius = b.diagonal() * 0.5;
            if z + radius <= 0. || radius <= 0. {
                continue;
            }
            // Distance to the aim and focus plane in view heights.
            // A large floor or a tiny trimmed edge near the optical
            // axis is a weaker candidate than a centered moving part.
            let size = radius / height;
            let aim_distance = (b.min - aim.target).max(aim.target - b.max).max(Vec3::ZERO).length();
            let offset = p.dot(lens.right).hypot(p.dot(lens.up));
            // Use the same optical blur scale as the focus test. With
            // shallow focus a sharp off-axis subject can carry the shot
            // even if the center of the image never moves.
            let focus = (sensor_blur(lens, z) / BLUR_LIMIT).min(1.);
            let mut score = (aim_distance + 0.5 * offset) / height + focus;
            score += 0.1 * size.min(10.) + (0.001 / size).min(1.);
            if part.object.moving {
                score -= 0.12;
            }
            if self.current() == Some(part.object.group) {
                score -= 0.08;
            }
            if score.is_finite() {
                candidates.push((score, part.object.group));
            }
        }
        // Skip hidden inserts on acquisition. After acquisition a blocker
        // must be reported even when it becomes the nearest visible object.
        let mut fallback = None;
        for _ in 0..4 {
            let Some(&(_, id)) = candidates.iter().min_by(|a, b| a.0.total_cmp(&b.0)) else {
                break;
            };
            let hit = check(id);
            if self.current() == Some(id) || matches!(hit.1, Visibility::Clear | Visibility::Blurred(_)) {
                return Some(hit);
            }
            fallback.get_or_insert(hit);
            candidates.retain(|&(_, other)| other != id);
        }
        self.current().map(check).or(fallback)
    }

    pub fn follow(&mut self, parts: &[Body], lens: Lens, pose: &EvaluatedFrame, end: u32, issues: &mut Findings) {
        let frame = pose.frame as u32;
        let aim = Aim::at(lens, pose);
        let Some((id, view)) = self.pick(parts, lens, aim) else {
            return;
        };
        let mut start = frame;
        if let Some(last) = self.spans.last_mut() {
            if let Some((pending, prior, next)) = self.pending.take() {
                if pending == id {
                    start = frame - 1;
                    last.end_frame = frame - 2;
                    next.report(issues, start, &id);
                } else {
                    prior.report(issues, frame - 1, &last.object);
                }
            }
            if last.object == id {
                last.end_frame = frame;
                view.report(issues, frame, &id);
                return;
            }
            if start == frame {
                // Confirm for two frames. Keep both observations until we
                // know whether this was a handoff or a single bad focus key.
                let previous = visibility(parts, lens, &last.object);
                if frame < end {
                    self.pending = Some((id, previous, view));
                } else {
                    previous.report(issues, frame, &last.object);
                }
                last.end_frame = frame;
                return;
            }
        }
        self.anchor = Some(aim);
        view.report(issues, frame, &id);
        self.spans.push(Subject {
            frame: start,
            end_frame: frame,
            object: id,
        });
    }
}
