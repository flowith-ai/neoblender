use super::{key, AnimChannel, Easing, EvalArgs, SceneSession, Start, Vec3};
use crate::eval::{parse_vec3_list, Value};
use neoblender_ir::Quat;

/// Chord-length parameterization of a cubic Hermite rail. Limit each
/// endpoint tangent to the current chord to handle uneven point spacing.
pub(super) struct Rail {
    samples: Vec<(f64, Vec3)>,
    length: f64,
}

impl Rail {
    pub(super) fn new(a: &EvalArgs) -> Result<Self, String> {
        let points = parse_vec3_list(a.kw.get("points").ok_or("provide points=[...]")?, "points")?;
        if !(2..=4096).contains(&points.len()) {
            return Err("points: give 2..4096 control points".into());
        }
        let p: Vec<_> = points.into_iter().map(Vec3::from_array).collect();
        let tangent = |i: usize| (p[(i + 1).min(p.len() - 1)] - p[i.saturating_sub(1)]).normalized();
        let mut samples = vec![(0., p[0])];
        let mut length = 0.;
        for i in 0..p.len() - 1 {
            let delta = p[i + 1] - p[i];
            let span = delta.length();
            if span <= 1e-10 {
                return Err("points: consecutive positions must differ".into());
            }
            let m0 = tangent(i) * span;
            let m1 = tangent(i + 1) * span;
            for j in 1..=32 {
                let t = j as f64 / 32.;
                let pos = p[i] + delta * (t * t * (3. - 2. * t)) + (m0 * (1. - t) - m1 * t) * (t * (1. - t));
                length += (pos - samples.last().unwrap().1).length();
                samples.push((length, pos));
            }
        }
        if !length.is_finite() {
            return Err("points: rail length overflow".into());
        }
        Ok(Self { samples, length })
    }

    pub(super) fn is_level(&self) -> bool {
        self.samples
            .iter()
            .all(|(_, p)| (p.z - self.samples[0].1.z).abs() < 1e-8)
    }

    pub(super) fn at(&self, t: f64) -> Vec3 {
        let d = t.clamp(0., 1.) * self.length;
        let i = self.samples.partition_point(|s| s.0 < d).max(1);
        let (a, p) = self.samples[i - 1];
        let (b, q) = self.samples[i];
        p.lerp(q, (d - a) / (b - a))
    }
}

/// Sample the same curve for tube geometry. Offsets are measured along
/// the local side and normal, rather than along fixed world axes.
pub(in crate::eval) fn rail_points(mut a: EvalArgs, argc: usize) -> Result<Value, String> {
    if a.pos.len() != 1 || argc != 1 + a.kw.len() || a.kw.keys().any(|k| !matches!(k.as_str(), "side" | "drop" | "up"))
    {
        return Err("rail_points: give a point list and optional side, drop and up".into());
    }
    a.kw.insert("points".into(), a.pos.pop().unwrap());
    let path = Rail::new(&a)?;
    let up = a.point("up", Vec3::Z)?.normalized();
    let side = a.f64_or(99, "side", 0.)?;
    let drop = a.f64_or(99, "drop", 0.)?;
    if path.samples.len() > 16384 {
        return Err("rail_points: at most 512 controls".into());
    }
    let mut out = Vec::new();
    for (i, &(_, p)) in path.samples.iter().enumerate() {
        let delta = path.samples[(i + 1).min(path.samples.len() - 1)].1 - path.samples[i.saturating_sub(1)].1;
        let dir = delta.normalized();
        let left = up.cross(dir).normalized();
        if left.length_sq() < 0.5 && (side != 0. || drop != 0.) {
            return Err("rail_points: choose an up direction across the path".into());
        }
        out.push(super::vector(p + left * side - dir.cross(left) * drop));
    }
    Ok(Value::List(out))
}

impl SceneSession {
    pub(super) fn roll_path(&mut self, a: EvalArgs, start: f64, end: f64) -> Result<(), String> {
        let id = a.pos[0].as_str("roll_path")?;
        let obj = self.scene.objects.get(&id).ok_or("roll_path: unknown object")?;
        let radius = a.f64_or(99, "radius", 0.)?;
        let up = a.point("up", Vec3::Z)?.normalized();
        let path = Rail::new(&a)?;
        let ease = a.timing("linear")?;
        // Bound each arc to about 1.5 degrees, including the fastest part
        // of the easing curve. Even a bottom pivot then has <0.01% sag.
        let speed = match ease {
            Easing::Linear => 1.,
            Easing::CubicInOut => 3.,
            _ => 2.,
        };
        let count = (speed * path.length / radius * 40.)
            .max((end - start) * 2.)
            .max((path.samples.len() - 1) as f64)
            .ceil();
        if radius <= 0. || count > 65536. || up.length_sq() < 0.5 {
            return Err("roll_path: need positive radius, nonzero up and at most 65536 steps".into());
        }
        let mut rot = Quat::from_euler_xyz_deg(obj.transform.rotation_deg);
        let bounds = self.scene.meshes[&obj.mesh_id].aabb();
        let center = if bounds.is_valid() { bounds.center() } else { Vec3::ZERO };
        let [sx, sy, sz] = obj.transform.scale;
        let pivot = Vec3::new(center.x * sx, center.y * sy, center.z * sz);
        let mut pos = Vec::new();
        let mut rotations = Vec::new();
        let mut prev = path.at(0.);
        for i in 0..=count as usize {
            let u = i as f64 / count;
            let frame = if i == count as usize {
                end
            } else {
                start + (end - start) * u
            };
            let p = path.at(ease.eval(u));
            let step = p - prev;
            if step.length() > 1e-12 {
                let axis = up.cross(step.normalized());
                if axis.length_sq() < 1e-12 {
                    return Err("roll_path: up is parallel to the path".into());
                }
                rot = Quat::from_axis_angle(axis, step.length() / radius)
                    .mul(rot)
                    .normalized();
            }
            pos.push(key(frame, p - rot.rotate_vec3(pivot)));
            let mut k = key(frame, Vec3::from_array(rot.to_euler_xyz_deg()));
            k.easing = Easing::Slerp;
            rotations.push(k);
            prev = p;
        }
        self.put_keys(&id, AnimChannel::Translation, pos, Start::Explicit);
        self.put_keys(&id, AnimChannel::RotationDeg, rotations, Start::Explicit);
        Ok(())
    }
}
