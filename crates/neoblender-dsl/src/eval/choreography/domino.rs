use super::{key, path::Rail, vector, AnimChannel, EvalArgs, SceneSession, Start, Value, Vec3};
use crate::eval::MeshPart;
use neoblender_ir::{Mat4, Material};
use std::collections::HashMap;
use std::f64::consts::{FRAC_PI_2, TAU};

const TILE_TAG: &str = "dominoes:tile";

impl SceneSession {
    pub(super) fn dominoes(&mut self, a: EvalArgs, start: f64, end: f64) -> Result<(), String> {
        let n = a.count_or(0, "count", 1)? as usize;
        let Vec3 { x: d, y: w, z: h } = a.point("size", Vec3::new(0.018, 0.05, 0.10))?;
        let pitch = a.f64_or(99, "pitch", h * 0.48)?;
        let origin = a.point("origin", Vec3::ZERO)?;
        let yaw = a.f64_or(99, "yaw", 0.)?;
        let prefix = a.str_or(99, "prefix", "tile")?;
        let mat = a.str_or(99, "mat", "white_ceramic")?;
        let rows = a.count_or(99, "rows", 1)? as usize;
        let delay = a.f64_or(99, "delay", 0.)?;
        let curved = ["points", "arc", "spiral"].iter().any(|k| a.kw.contains_key(*k));
        if !(2..=512).contains(&n)
            || rows > 4096 / n
            || delay < 0.
            || end + delay * (rows - 1) as f64 > u32::MAX as f64
            || d < 1e-6
            || w < 1e-6
            || h <= d
            || (!curved && (pitch <= d || pitch.hypot(d) >= h))
        {
            return Err("dominoes: use 2..512 per row, up to 4096 tiles, positive size, nonnegative delay, thickness < pitch and hypot(pitch,thickness) < height".into());
        }
        // Each predecessor has 12 new keys plus the full suffix of its
        // successor. Limit the quadratic allocation before instancing.
        if rows * n * (97 + 6 * (n - 1)) > 2_000_000 {
            return Err("dominoes: over two million keys, reduce row length or count".into());
        }
        if !Material::is_preset(&mat) && !self.scene.materials.contains_key(&mat) {
            return Err(format!("dominoes: unknown material '{mat}'"));
        }
        let size = Vec3::new(d, w, h);
        let path = route(&a, n, pitch, size)?;
        let joints = path
            .windows(2)
            .map(|v| Joint::new(v[0], v[1], size))
            .collect::<Result<Vec<_>, _>>()?;
        let motion = make_motion(&joints, start, end, if curved { None } else { Some(pitch) });
        if curved {
            check_turns(&path, size, &motion)?;
        }
        let existing: Vec<_> = self
            .scene
            .objects
            .values()
            .filter(|o| o.tags.iter().any(|tag| tag == TILE_TAG))
            .filter_map(|o| {
                let size = self.scene.meshes.get(&o.mesh_id)?.aabb().size();
                let (s, c) = o.transform.rotation_deg[2].to_radians().sin_cos();
                let foot = Foot {
                    pos: Vec3::from_array(o.transform.translation),
                    forward: Vec3::new(c, s, 0.),
                };
                Some((&o.id, Sweep::new(foot, size)))
            })
            .collect();
        let mut feet = Vec::with_capacity(n * rows);
        let mut first = Vec::with_capacity(n);
        for row in 0..rows {
            let angle = yaw.to_radians() + TAU * row as f64 / rows as f64;
            let rotated: Vec<_> = path.iter().map(|p| p.rotated(angle, origin)).collect();
            // Compare one row with every relative rotation. All remaining
            // pairs are congruent to a pair that includes the first row.
            for (i, &foot) in rotated.iter().enumerate() {
                let sweep = Sweep::new(foot, size);
                if let Some((id, _)) = existing.iter().find(|(_, other)| sweep.overlaps(other)) {
                    let idx = row * n + i;
                    return Err(format!(
                        "dominoes: swept footprints of {id} and {prefix}_{idx} overlap. Move the rows apart or reduce their width"
                    ));
                }
                if row == 0 {
                    first.push(sweep);
                } else if let Some(j) = first.iter().position(|other| sweep.overlaps(other)) {
                    return Err(format!("dominoes: swept footprints overlap at row 0 tile {j} and row {row} tile {i}. Reduce width or rows, or increase the inner radius"));
                }
            }
            feet.extend(rotated);
        }
        let ids: Vec<_> = (0..feet.len()).map(|i| format!("{prefix}_{i}")).collect();
        let headings: Vec<_> = feet
            .iter()
            .map(|p| p.forward.y.atan2(p.forward.x).to_degrees())
            .collect();
        // Put the local origin exactly on the leading foot. No interpolated
        // translations, so every subframe pivots about the same contact edge.
        let mut block = neoblender_kernel::make_box(d, w, h);
        block.transform(&Mat4::from_translation(Vec3::new(-0.5 * d, 0., 0.5 * h)));
        let points = Value::List(feet.iter().map(|p| vector(p.pos)).collect());
        let mut tile = MeshPart::from_mesh(block);
        tile.tags.push(TILE_TAG.into());
        self.instantiate(EvalArgs {
            pos: vec![Value::Mesh(tile), points],
            kw: HashMap::from([
                ("pivot".into(), Value::String("origin".into())),
                ("mat".into(), Value::String(mat)),
                ("prefix".into(), Value::String(prefix)),
                (
                    "names".into(),
                    Value::List(ids.iter().cloned().map(Value::String).collect()),
                ),
                (
                    "rot".into(),
                    Value::List(headings.iter().map(|&v| vector(Vec3::Z * v)).collect()),
                ),
            ]),
        })?;

        for (i, angles) in motion.into_iter().enumerate().rev() {
            for row in 0..rows {
                let idx = row * n + i;
                let keys = angles
                    .iter()
                    .map(|&(frame, v)| key(frame + delay * row as f64, Vec3::new(0., v.to_degrees(), headings[idx])))
                    .collect();
                self.put_keys(&ids[idx], AnimChannel::RotationDeg, keys, Start::Explicit);
            }
        }
        self.extend_timeline(end + delay * (rows - 1) as f64);
        Ok(())
    }
}

fn make_motion(joints: &[Joint], start: f64, end: f64, pitch: Option<f64>) -> Vec<Vec<(f64, f64)>> {
    let n = joints.len() + 1;
    let (h, d) = (joints[0].h, joints[0].d);
    // Run a common angular clock until contact. Variations in local
    // spacing and turn angle change both the hit angle and trigger time.
    let hits: Vec<_> = joints.iter().map(|j| j.limit(0.)).collect();
    let mean = hits.iter().sum::<f64>() / (n - 1) as f64;
    let release = (FRAC_PI_2 / mean).clamp(2., 8.) * mean;
    let speed = (end - start) / (hits.iter().sum::<f64>() + release);
    let mut times = vec![start];
    for hit in &hits {
        times.push(times.last().unwrap() + hit * speed);
    }
    times.push(end);
    let mut motion: Vec<Vec<(f64, f64)>> = vec![Vec::new(); n];
    for i in (0..n).rev() {
        let last = i == n - 1;
        let next = motion.get(i + 1).map_or(&[][..], Vec::as_slice);
        let steps = if last { 96 } else { 12 };
        let mut angles = Vec::with_capacity(steps + next.len() + 1);
        for step in 0..steps {
            let t = step as f64 / steps as f64;
            let angle = if last {
                FRAC_PI_2 * t * (0.7 + 0.3 * t)
            } else {
                hits[i] * t * (0.86 + 0.14 * t)
            };
            angles.push((times[i] + (times[i + 1] - times[i]) * t, angle));
        }
        if last {
            angles.push((end, FRAC_PI_2));
        } else if let Some(pitch) = pitch {
            for (j, &(frame, b)) in next.iter().enumerate() {
                let after = next.get(j + 1).map_or(b, |&(_, v)| v);
                angles.push((frame, contact_angle(b, after, pitch, d, h)));
            }
        } else {
            angles.extend(joints[i].resting_angles(next));
        }
        motion[i] = angles;
    }
    motion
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

#[derive(Clone, Copy)]
struct Foot {
    pos: Vec3,
    forward: Vec3,
}

impl Foot {
    fn side(self) -> Vec3 {
        Vec3::Z.cross(self.forward)
    }

    fn rotated(self, angle: f64, origin: Vec3) -> Self {
        let (s, c) = angle.sin_cos();
        let turn = |v: Vec3| Vec3::new(c * v.x - s * v.y, s * v.x + c * v.y, v.z);
        Self {
            pos: origin + turn(self.pos),
            forward: turn(self.forward),
        }
    }
}

// Coordinates of the next leading foot and tangent in this tile's frame.
// Mirror right turns, so that the tight side is always +Y.
struct Joint {
    x: f64,
    y: f64,
    c: f64,
    s: f64,
    d: f64,
    half: f64,
    h: f64,
}

impl Joint {
    fn new(a: Foot, b: Foot, size: Vec3) -> Result<Self, String> {
        let r = b.pos - a.pos;
        let c = a.forward.dot(b.forward);
        let s = a.side().dot(b.forward);
        let j = Self {
            x: r.dot(a.forward),
            y: r.dot(a.side()) * s.signum(),
            c,
            s: s.abs(),
            d: size.x,
            half: size.y * 0.5,
            h: size.z,
        };
        if r.z.abs() > 1e-8
            || c <= 0.
            || j.x <= size.x
            || r.length().hypot(j.d) >= j.h
            || j.y.abs() + j.s * j.d >= j.half * (1. + c)
            || j.x - c * j.d - j.s * j.half <= 0.
            || (j.y > j.half && j.x + j.s * (j.y - j.half) / c >= j.h)
        {
            return Err("dominoes: adjacent tiles must stand apart, overlap laterally and be within reach on a level path; adjust size, count or curvature".into());
        }
        Ok(j)
    }

    // Clip the neighbour's back face against our two side planes.
    // At height t along its back, its closest point in that slab is
    // either its own inside edge or the intersection with our side.
    // The two projected segments in XZ are affine. Their polar angle
    // is monotone on each segment, so only their ends and the cut at
    // our tip radius H can be first contact. This also covers a last
    // tile settling on the floor, where the contact moves to its foot.
    fn limit(&self, beta: f64) -> f64 {
        let (sn, cs) = beta.sin_cos();
        let base = -self.d * cs;
        let point = |t: f64| {
            let along = base + t * sn;
            let inside = (self.half - self.y - self.s * along) / self.c;
            let x = self.x + self.c * along - self.s * inside.min(self.half);
            (x, self.d * sn + t * cs)
        };
        let mut end = self.h;
        let mut corner = 0.;
        if self.s * sn > 1e-14 {
            end = end.min((self.half * (1. + self.c) - self.y - self.s * base) / (self.s * sn));
            corner = ((self.half * (1. - self.c) - self.y - self.s * base) / (self.s * sn)).clamp(0., end);
        }
        let (mut x, mut z) = point(0.);
        let mut limit = x.atan2(z);
        for t in [corner, end] {
            let (u, v) = point(t);
            if u * u + v * v >= self.h * self.h {
                let (dx, dz) = (u - x, v - z);
                let r = self.h * self.h - x * x - z * z;
                let k = x * dx + z * dz;
                let f = r / (k + (k * k + r * (dx * dx + dz * dz)).sqrt());
                return limit.min((x + f * dx).atan2(z + f * dz));
            }
            limit = limit.min(u.atan2(v));
            (x, z) = (u, v);
        }
        limit
    }

    // The tight edge can change within a key interval. At a side
    // boundary the neighbour's longitudinal coordinate l is fixed.
    // Intersect it with the foot, top and our tip circle explicitly:
    // z sin(beta) - l cos(beta) = d on the neighbour's back face.
    fn edge_changes(&self) -> Vec<f64> {
        let mut changes = Vec::new();
        if self.s < 1e-14 {
            return changes;
        }
        for y in [self.half, -self.half] {
            let l = (self.half - self.y - self.c * y) / self.s;
            if !(-self.d..self.h).contains(&l) {
                continue;
            }
            if l < 0. {
                changes.push((-l / self.d).acos());
            }
            changes.push(self.d.atan2(self.h) + (l / self.h.hypot(self.d)).asin());
            let x = self.x + self.c * l - self.s * y;
            if x.abs() < self.h {
                let z = (self.h * self.h - x * x).sqrt();
                if l.hypot(z) >= self.d {
                    let angle = (self.d / l.hypot(z)).asin();
                    changes.push(l.atan2(z) + angle);
                    changes.push(l.atan2(z) + std::f64::consts::PI - angle);
                }
            }
        }
        changes
    }

    fn resting_angles(&self, next: &[(f64, f64)]) -> Vec<(f64, f64)> {
        let mut out: Vec<_> = next.iter().map(|&(t, b)| (t, self.limit(b))).collect();
        // An interpolated chord can cut across a convex part of the
        // contact envelope. Back both endpoints away by the measured
        // sag plus a guard, retaining exact initial contact.
        let changes = self.edge_changes();
        let mut margin = vec![0.; next.len()];
        for i in 1..next.len() {
            let (b0, b1) = (next[i - 1].1, next[i].1);
            if b1 == b0 {
                continue;
            }
            let (a0, a1) = (out[i - 1].1, out[i].1);
            let mut error: f64 = 0.;
            let corners = changes
                .iter()
                .map(|&b| (b - b0) / (b1 - b0))
                .filter(|&t| t > 1e-8 && t < 1. - 1e-8);
            for t in (1..8).map(|k| k as f64 / 8.).chain(corners) {
                // Leave the first and final poses exactly on the contact
                // envelope. At those ends only one key can absorb the sag.
                let weight = if i == 1 {
                    t
                } else if i + 1 == next.len() {
                    1. - t
                } else {
                    1.
                };
                let sag = a0 + (a1 - a0) * t - self.limit(b0 + (b1 - b0) * t);
                error = error.max(sag / weight);
            }
            let gap = error * 1.5 + 1e-11;
            margin[i - 1] = gap.max(margin[i - 1]);
            margin[i] = gap;
        }
        for i in 1..out.len() - 1 {
            out[i].1 -= margin[i];
        }
        out
    }
}

// During the entire fall each tile stays in [-thickness,height] along
// its local X, retaining its full width. Test these oriented envelopes
// independently of row timing, including rows made by earlier calls.
struct Sweep {
    foot: Foot,
    center: Vec3,
    along: f64,
    across: f64,
    height: f64,
}

impl Sweep {
    fn new(foot: Foot, size: Vec3) -> Self {
        Self {
            foot,
            center: foot.pos + foot.forward * ((size.z - size.x) * 0.5),
            along: (size.z + size.x) * 0.5,
            across: size.y * 0.5,
            height: size.x.hypot(size.z),
        }
    }

    fn radius(&self, n: Vec3) -> f64 {
        self.along * self.foot.forward.dot(n).abs() + self.across * self.foot.side().dot(n).abs()
    }

    fn overlaps(&self, other: &Self) -> bool {
        let delta = other.center - self.center;
        if delta.z >= self.height || -delta.z >= other.height {
            return false;
        }
        let (a, b) = (self.foot, other.foot);
        [a.forward, a.side(), b.forward, b.side()]
            .into_iter()
            .all(|n| delta.dot(n).abs() < self.radius(n) + other.radius(n))
    }
}

// Non-neighbours can reach each other on a hairpin or a tight S bend,
// even with every adjacent pair in contact. Their keys have a common
// suffix. Pad the later start with zero tilt and test the whole interval.
fn check_turns(path: &[Foot], size: Vec3, motion: &[Vec<(f64, f64)>]) -> Result<(), String> {
    let sweeps: Vec<_> = path.iter().map(|&p| Sweep::new(p, size)).collect();
    for i in 0..path.len() {
        for j in i + 2..path.len() {
            if !sweeps[i].overlaps(&sweeps[j]) {
                continue;
            }
            let a = &motion[i];
            let b = &motion[j];
            let pad = a.len() - b.len();
            let poses: Vec<_> = a
                .iter()
                .enumerate()
                .map(|(k, &(_, v))| [v, if k < pad { 0. } else { b[k - pad].1 }])
                .collect();
            if !separated([path[i], path[j]], size, &poses, 8) {
                return Err(format!(
                    "dominoes: cannot keep tiles {i} and {j} apart on this bend. Open the turn or increase spacing"
                ));
            }
        }
    }
    Ok(())
}

// Bound both boxes about the midpoint of their angle ranges. Every point
// stays within (pivot radius * angular excursion) of that pose. A single
// separating axis with more clearance certifies the entire interval.
fn separated(feet: [Foot; 2], size: Vec3, poses: &[[f64; 2]], depth: u8) -> bool {
    let mut lo = poses[0];
    let mut hi = lo;
    for p in &poses[1..] {
        for i in 0..2 {
            lo[i] = lo[i].min(p[i]);
            hi[i] = hi[i].max(p[i]);
        }
    }
    let axes = |i: usize| {
        let (s, c) = ((lo[i] + hi[i]) * 0.5).sin_cos();
        let a = feet[i];
        [a.forward * c - Vec3::Z * s, a.side(), a.forward * s + Vec3::Z * c]
    };
    let (u, v) = (axes(0), axes(1));
    let half = size * 0.5;
    let delta = feet[1].pos - feet[0].pos - (v[0] - u[0]) * half.x + (v[2] - u[2]) * half.z;
    let pad = (hi[0] - lo[0] + hi[1] - lo[1]) * half.x.hypot(half.z);
    let radius =
        |a: [Vec3; 3], n: Vec3| half.x * a[0].dot(n).abs() + half.y * a[1].dot(n).abs() + half.z * a[2].dot(n).abs();
    for n in u
        .into_iter()
        .chain(v)
        .chain(u.into_iter().flat_map(|a| v.map(|b| a.cross(b))))
    {
        if delta.dot(n).abs() > radius(u, n) + radius(v, n) + pad * n.length() {
            return true;
        }
    }
    if poses.len() > 2 {
        let mid = poses.len() / 2;
        return separated(feet, size, &poses[..=mid], depth) && separated(feet, size, &poses[mid..], depth);
    }
    if depth == 0 {
        return false;
    }
    let mid = [(lo[0] + hi[0]) * 0.5, (lo[1] + hi[1]) * 0.5];
    separated(feet, size, &[poses[0], mid], depth - 1) && separated(feet, size, &[mid, poses[1]], depth - 1)
}

fn route(a: &EvalArgs, n: usize, pitch: f64, size: Vec3) -> Result<Vec<Foot>, String> {
    if ["points", "arc", "spiral", "pitch"]
        .iter()
        .filter(|k| a.kw.contains_key(**k))
        .count()
        > 1
    {
        return Err("dominoes: choose one of points, arc, spiral or pitch".into());
    }
    let u = |i: usize| i as f64 / (n - 1) as f64;
    if a.kw.contains_key("points") {
        let rail = Rail::new(a)?;
        if !rail.is_level() {
            return Err("dominoes: give a level path".into());
        }
        let dt = 0.01 / (n - 1) as f64;
        let feet: Vec<_> = (0..n)
            .map(|i| {
                let t = u(i);
                Foot {
                    pos: rail.at(t),
                    forward: (rail.at(t + dt) - rail.at(t - dt)).normalized(),
                }
            })
            .collect();
        return Ok(feet);
    }
    let (start, end, degrees) = if let Some(Value::Tuple(v)) = a.kw.get("arc").or_else(|| a.kw.get("spiral")) {
        match v.as_slice() {
            [r, sweep] if a.kw.contains_key("arc") => {
                (r.as_f64("radius")?, r.as_f64("radius")?, sweep.as_f64("sweep")?)
            }
            [r0, r1, sweep] if a.kw.contains_key("spiral") => {
                (r0.as_f64("r0")?, r1.as_f64("r1")?, sweep.as_f64("sweep")?)
            }
            _ => return Err("dominoes: use arc=(radius,degrees) or spiral=(radius0,radius1,degrees)".into()),
        }
    } else if a.kw.contains_key("arc") || a.kw.contains_key("spiral") {
        return Err("dominoes: expected an arc or spiral tuple".into());
    } else {
        return Ok((0..n)
            .map(|i| Foot {
                pos: Vec3::X * (pitch * i as f64),
                forward: Vec3::X,
            })
            .collect());
    };
    if start <= 0. || end <= 0. || degrees == 0. || degrees.abs() >= 360. * (n - 1) as f64 {
        return Err("dominoes: use positive radii and a nonzero sweep smaller than one turn per tile".into());
    }
    // On a logarithmic spiral ds/dr is constant. Linear radius steps
    // give equal arc lengths. Equal radii give a circular arc.
    let mut span = degrees.to_radians();
    if start == end && degrees.abs() == 360. {
        // Keep a full circle open at the landing. Projecting the two
        // sweeps onto the closing chord gives tan(gap/2) >= (h+d)/(2r-w).
        if 2. * start <= size.y {
            return Err("dominoes: circle diameter must exceed tile width".into());
        }
        let gap = 2. * (size.z + 1.5 * size.x).atan2(2. * start - size.y);
        span -= gap.copysign(span);
    }
    let growth = ((end - start) / start).ln_1p();
    Ok((0..n)
        .map(|i| {
            let dr = (end - start) * u(i);
            let r = start + dr;
            let (angle, radial, angular) = if growth == 0. {
                (span * u(i), 0., span)
            } else {
                (
                    span * (dr / start).ln_1p() / growth,
                    end - start,
                    span * (end - start) / growth,
                )
            };
            let (s, c) = angle.sin_cos();
            let unit = Vec3::new(c, s, 0.);
            Foot {
                pos: unit * r,
                forward: (unit * radial + Vec3::Z.cross(unit) * angular).normalized(),
            }
        })
        .collect())
}
