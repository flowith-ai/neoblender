//! Author ordinary tracks at edit time. Build the object motion before a
//! camera that follows it, and a moving camera before its optical effects.
use super::{EvalArgs, MeshPart, SceneSession, Start, Value};
use neoblender_ir::{AnimChannel, Easing, Keyframe, Mat4, Material, Vec3};
use std::collections::{HashMap, HashSet};

mod camera;
mod path;
pub(super) use path::rail_points;

fn vector(v: Vec3) -> Value {
    Value::Tuple(v.to_array().into_iter().map(Value::Number).collect())
}

fn key(frame: f64, v: Vec3) -> Keyframe {
    Keyframe {
        frame,
        value: v.to_array(),
        easing: Easing::Linear,
    }
}

impl EvalArgs {
    fn point(&self, name: &str, fallback: Vec3) -> Result<Vec3, String> {
        self.kw
            .get(name)
            .map(|v| v.as_vec3(name).map(Vec3::from_array))
            .unwrap_or(Ok(fallback))
    }

    fn timing(&self, default: &str) -> Result<Easing, String> {
        let ease = self.str_or(99, "ease", default)?;
        match Easing::try_from_name(&ease) {
            Some(e @ (Easing::Linear | Easing::EaseIn | Easing::EaseOut | Easing::EaseInOut | Easing::CubicInOut)) => {
                Ok(e)
            }
            _ => Err("ease: use linear, ease_in, ease_out, smooth or cubic_in_out".into()),
        }
    }
}

impl SceneSession {
    pub(super) fn choreograph(&mut self, name: &str, a: EvalArgs, argc: usize) -> Result<Value, String> {
        let options: &[&str] = match name {
            "grid" => &["spacing", "center"],
            "dominoes" => &["size", "pitch", "origin", "yaw", "mat", "prefix"],
            "stagger" => &[
                "delay", "spread", "order", "origin", "seed", "move", "rot", "scale", "ease",
            ],
            "roll_path" => &["points", "radius", "up", "ease"],
            "follow_cam" => &["target", "offset", "lag", "bank", "roll"],
            "rail_cam" => &["points", "target", "bank", "roll", "ease"],
            "rack_focus" => &["from", "to", "fstop", "ease"],
            "dolly_zoom" => &["factor", "ease"],
            _ => unreachable!(),
        };
        if a.pos.len() != 2 || argc != 2 + a.kw.len() {
            return Err(format!(
                "{name}: expected two positional arguments and unique named options"
            ));
        }
        if let Some(bad) = a.kw.keys().filter(|k| !options.contains(&k.as_str())).min() {
            return Err(format!("{name}: unknown option '{bad}'"));
        }
        if name == "grid" {
            return grid(a);
        }
        let (start, end) = a.pos[1].as_range(name)?;
        if start < 0. || end <= start {
            return Err(format!("{name}: give a positive duration starting at frame 0 or later"));
        }
        match name {
            "stagger" => self.stagger(a, start, end)?,
            "dominoes" => self.dominoes(a, start, end)?,
            "roll_path" => self.roll_path(a, start, end)?,
            _ => self.camera_move(name, a, start, end)?,
        }
        self.extend_timeline(end);
        Ok(Value::Unit)
    }

    fn stagger(&mut self, a: EvalArgs, start: f64, end: f64) -> Result<(), String> {
        let mut ids = match &a.pos[0] {
            Value::List(items) => items
                .iter()
                .map(|v| v.as_str("stagger"))
                .collect::<Result<Vec<_>, _>>()?,
            Value::String(pattern) if pattern.ends_with('*') => {
                let prefix = &pattern[..pattern.len() - 1];
                let mut names: Vec<_> = self
                    .scene
                    .objects
                    .iter()
                    .filter(|(id, o)| {
                        id.starts_with(prefix) && o.visible && !o.tags.iter().any(|t| t.starts_with(super::PART_TAG))
                    })
                    .map(|(id, _)| id.clone())
                    .collect();
                // Numeric suffixes from inst() are not padded.
                names.sort_by_cached_key(|id| {
                    let base = id.trim_end_matches(|c: char| c.is_ascii_digit());
                    (base.to_owned(), id[base.len()..].parse::<u64>().unwrap_or(0))
                });
                names
            }
            _ => return Err("stagger: pass an object list or a quoted prefix ending in *".into()),
        };
        let mut seen = HashSet::new();
        if ids.is_empty()
            || ids
                .iter()
                .any(|id| !self.scene.objects.contains_key(id) || !seen.insert(id))
        {
            return Err("stagger: expected a nonempty group of distinct existing objects".into());
        }
        let last = (ids.len() - 1) as f64;
        if a.kw.contains_key("delay") && a.kw.contains_key("spread") {
            return Err("stagger: choose delay or spread".into());
        }
        let spread = a.f64_or(99, "spread", last * a.f64_or(99, "delay", 1.)?)?;
        if spread < 0. || end + spread > u32::MAX as f64 {
            return Err("stagger: offsets must fit the timeline".into());
        }
        let order = a.str_or(99, "order", "sequence")?;
        let offsets: Vec<f64> = match order.as_str() {
            "distance" => {
                let origin = a.point("origin", Vec3::ZERO)?;
                let distances: Vec<_> = ids
                    .iter()
                    .map(|id| (self.scene.object_world(id).transform_point(Vec3::ZERO) - origin).length())
                    .collect();
                let lo = distances.iter().copied().fold(f64::INFINITY, f64::min);
                let hi = distances.iter().copied().fold(0., f64::max);
                distances
                    .into_iter()
                    .map(|d| if hi == lo { 0. } else { (d - lo) / (hi - lo) * spread })
                    .collect()
            }
            "sequence" | "random" => {
                if order == "random" {
                    let seed = a.f64_or(99, "seed", 1.)?;
                    if seed.fract() != 0. || !(0.0..=u32::MAX as f64).contains(&seed) {
                        return Err("stagger: use an unsigned 32-bit seed".into());
                    }
                    // Fisher-Yates with a local generator independent of the renderer.
                    let mut state = seed as u64;
                    for i in (1..ids.len()).rev() {
                        state = state
                            .wrapping_mul(6364136223846793005)
                            .wrapping_add(1442695040888963407);
                        ids.swap(i, ((state >> 32) as usize) % (i + 1));
                    }
                }
                (0..ids.len()).map(|i| spread * (i as f64 / last.max(1.))).collect()
            }
            _ => return Err("stagger: order must be sequence, distance or random".into()),
        };
        a.timing("cubic_in_out")?;
        let mut leg = EvalArgs {
            pos: vec![Value::Unit; 2],
            kw: a
                .kw
                .into_iter()
                .filter(|(k, _)| matches!(k.as_str(), "move" | "rot" | "scale" | "ease"))
                .collect(),
        };
        for (id, offset) in ids.into_iter().zip(offsets) {
            leg.pos[0] = Value::ObjectRef(id);
            leg.pos[1] = Value::Range(start + offset, end + offset);
            self.animate_object(&leg, 2 + leg.kw.len())?;
        }
        Ok(())
    }

    fn dominoes(&mut self, a: EvalArgs, start: f64, end: f64) -> Result<(), String> {
        let n = a.count_or(0, "count", 1)? as usize;
        let Vec3 { x: d, y: w, z: h } = a.point("size", Vec3::new(0.018, 0.05, 0.10))?;
        let pitch = a.f64_or(99, "pitch", h * 0.48)?;
        let origin = a.point("origin", Vec3::ZERO)?;
        let yaw = a.f64_or(99, "yaw", 0.)?;
        let prefix = a.str_or(99, "prefix", "tile")?;
        let mat = a.str_or(99, "mat", "white_ceramic")?;
        if !(2..=512).contains(&n) || d < 1e-6 || w < 1e-6 || pitch <= d || pitch.hypot(d) >= h {
            return Err("dominoes: use 2..512 blocks, size=(thickness,width,height), thickness < pitch and hypot(pitch,thickness) < height".into());
        }
        if !Material::is_preset(&mat) && !self.scene.materials.contains_key(&mat) {
            return Err(format!("dominoes: unknown material '{mat}'"));
        }
        let (s, c) = yaw.to_radians().sin_cos();
        let forward = Vec3::new(c, s, 0.);
        let ids: Vec<_> = (0..n).map(|i| format!("{prefix}_{i}")).collect();
        // Put the local origin exactly on the leading foot. No interpolated
        // translations, so every subframe pivots about the same contact edge.
        let mut block = neoblender_kernel::make_box(d, w, h);
        block.transform(&Mat4::from_translation(Vec3::new(-0.5 * d, 0., 0.5 * h)));
        let points = Value::List((0..n).map(|i| vector(origin + forward * (pitch * i as f64))).collect());
        self.instantiate(EvalArgs {
            pos: vec![Value::Mesh(MeshPart::from_mesh(block)), points],
            kw: HashMap::from([
                ("pivot".into(), Value::String("origin".into())),
                ("mat".into(), Value::String(mat)),
                ("prefix".into(), Value::String(prefix)),
                (
                    "names".into(),
                    Value::List(ids.iter().cloned().map(Value::String).collect()),
                ),
                ("rot".into(), Value::List(vec![vector(Vec3::Z * yaw); n])),
            ]),
        })?;

        let hit = ((pitch - d) / h).asin();
        let lay = std::f64::consts::FRAC_PI_2;
        let release = (lay / hit).clamp(2., 8.);
        let interval = (end - start) / ((n - 1) as f64 + release);
        // Work backwards. Each row of samples starts with a freely rotating
        // block and continues on the same time grid as its moving neighbour.
        let mut next: Vec<(f64, f64)> = Vec::new();
        for (index, id) in ids.iter().enumerate().rev() {
            let last = next.is_empty();
            let steps = if last { 96 } else { 12 };
            let mut angles = Vec::with_capacity(steps + next.len() + 1);
            for step in 0..steps {
                let t = step as f64 / steps as f64;
                let phase = index as f64 + if last { t * release } else { t };
                let angle = if last {
                    lay * t * (0.7 + 0.3 * t)
                } else {
                    hit * t * (0.86 + 0.14 * t)
                };
                angles.push((start + phase * interval, angle));
            }
            if last {
                angles.push((end, lay));
            } else {
                for (i, &(frame, b)) in next.iter().enumerate() {
                    let after = next.get(i + 1).map_or(b, |&(_, v)| v);
                    angles.push((frame, contact_angle(b, after, pitch, d, h)));
                }
            }
            let keys = angles
                .iter()
                .map(|&(frame, v)| key(frame, Vec3::new(0., v.to_degrees(), yaw)))
                .collect();
            self.put_keys(id, AnimChannel::RotationDeg, keys, Start::Explicit);
            next = angles;
        }
        Ok(())
    }
}

fn grid(a: EvalArgs) -> Result<Value, String> {
    let nx = a.count_or(0, "columns", 1)?;
    let ny = a.count_or(1, "rows", 1)?;
    let [dx, dy] =
        a.kw.get("spacing")
            .map(|v| v.as_vec2("spacing"))
            .transpose()?
            .unwrap_or([1.; 2]);
    let center = a.point("center", Vec3::ZERO)?;
    if nx as u64 * ny as u64 > 16384 || dx <= 0. || dy <= 0. {
        return Err("grid: up to 16384 points with positive spacing".into());
    }
    let mut points = Vec::new();
    for j in 0..ny {
        for i in 0..nx {
            points.push(vector(
                center
                    + Vec3::new(
                        (i as f64 - 0.5 * (nx - 1) as f64) * dx,
                        (j as f64 - 0.5 * (ny - 1) as f64) * dy,
                        0.,
                    ),
            ));
        }
    }
    Ok(Value::List(points))
}

// The leading foot is fixed. Project the leading tip on the neighbour's
// back plane until their faces are parallel, H sin(a-b) = p cos(b) - d.
// Beyond that point the neighbour's trailing foot rests on our front
// plane, (p - d cos b) cos a = d sin b. Using the tip throughout would
// drive the last few blocks through each other as the final one lands.
fn contact_angle(b: f64, after: f64, p: f64, d: f64, h: f64) -> f64 {
    let limit = if p * b.cos() >= d {
        b + ((p * b.cos() - d) / h).asin()
    } else {
        (p - d * b.cos()).atan2(d * b.sin())
    };
    // The tip branch is concave: a chord between safe keys stays safe.
    // The foot branch is convex. Bound the incoming segment by its tangent
    // at the right endpoint. This also bounds the chord at the switch.
    if p * after.cos() >= d {
        return limit;
    }
    let slope = (d * d - p * d * after.cos()) / (p * p + d * d - 2. * p * d * after.cos());
    let tangent = (p - d * after.cos()).atan2(d * after.sin()) - slope * (after - b);
    limit.min(tangent)
}
