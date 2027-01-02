/// Preserve all six regular ray bits and never resurrect hidden geometry.
/// The two spare bits partition distinct owners, with collisions allowed.
pub(super) fn visibility(mask: u32, index: usize) -> u32 {
    if mask == 0 {
        0
    } else {
        mask | (64 << (index & 1))
    }
}

/// Conservative world bounds, including every material slot of the
/// originating object. Never use texture-space bounds for geometry.
pub(super) fn build(assets: &[super::Shape], places: &[u8], corners: &[u8]) -> Option<Vec<f32>> {
    let f = |r: &[u8], i: usize| f32::from_le_bytes(r[i * 4..i * 4 + 4].try_into().unwrap());
    let blank = [f32::MAX, f32::MAX, f32::MAX, -f32::MAX, -f32::MAX, -f32::MAX];
    let mut local = Vec::new();
    for shape in assets {
        let begin = shape.base as usize * 32;
        if shape.stride != 0 || shape.count == 0 {
            return None;
        }
        let mut b = blank;
        for v in corners.get(begin..begin + shape.count as usize * 96)?.chunks_exact(32) {
            for i in 0..3 {
                b[i] = b[i].min(f(v, i));
                b[i + 3] = b[i + 3].max(f(v, i));
            }
        }
        local.push(b);
    }
    let mut bounds = vec![blank; places.len() / 64];
    let mut ids = Vec::new();
    for (j, p) in places.chunks_exact(64).enumerate() {
        let key = f(p, 15);
        if key.fract() != 0. || key < 1. || key > bounds.len() as f32 {
            return None;
        }
        let owner = key as usize - 1;
        ids.push(owner);
        let target = bounds.get_mut(owner)?;
        let b = local.get(f(p, 12) as usize)?;
        for i in 0..3 {
            let mut lo = f(p, 9 + i);
            let mut hi = lo;
            let mut scale = 1. + lo.abs();
            for k in 0..3 {
                let a = f(p, k * 3 + i) * b[k];
                let z = f(p, k * 3 + i) * b[k + 3];
                lo += a.min(z);
                hi += a.max(z);
                scale += a.abs().max(z.abs());
            }
            if !scale.is_finite() || owner > j {
                return None;
            }
            // Include accumulated rounding from transformed corners, the
            // ray endpoints and the hardware intersection tests.
            let pad = scale * 1e-4;
            target[i] = target[i].min(lo - pad);
            target[i + 3] = target[i + 3].max(hi + pad);
        }
    }
    Some(ids.into_iter().flat_map(|id| bounds[id]).collect())
}

// A thin, tilted sheet occupies little of its world AABB. Bound it
// between two parallel planes too. The axis only affects tightness:
// project *every* corner, including extrema away from the fitted plane.
// Require one mesh per object here. Shared material slots still use
// the union computed by build(). Never scan a large instanced forest.
pub(super) fn with_slabs(assets: &[super::Shape], places: &[u8], corners: &[u8], boxes: &[f32]) -> Option<Vec<f32>> {
    let read = |r: &[u8], i: usize| f32::from_le_bytes(r[i * 4..i * 4 + 4].try_into().unwrap()) as f64;
    let mut remaining = 200_000usize;
    let mut out = Vec::with_capacity(places.len() / 64 * 11);
    let mut vertices = Vec::new();
    for (index, p) in places.chunks_exact(64).enumerate() {
        if read(p, 15) != (index + 1) as f64 {
            return None;
        }
        let shape = assets.get(read(p, 12) as usize)?;
        remaining = remaining.checked_sub(shape.count as usize)?;
        vertices.clear();
        let start = shape.base as usize * 32;
        let mut scale = 1.;
        for row in corners.get(start..start + shape.count as usize * 96)?.chunks_exact(32) {
            vertices.push(std::array::from_fn(|i| {
                let mut x = read(p, 9 + i);
                let mut sum = x.abs();
                for j in 0..3 {
                    let y = read(p, j * 3 + i) * read(row, j);
                    x += y;
                    sum += y.abs();
                }
                scale = f64::max(scale, sum);
                x
            }));
        }
        // Account for rounding even when large terms in the transform cancel.
        if !scale.is_finite() || scale >= f32::MAX as f64 / 4. {
            return None;
        }
        out.extend_from_slice(&boxes[6 * index..6 * index + 6]);
        out.extend_from_slice(&slab(&vertices, scale * 0.0004));
    }
    Some(out)
}

fn slab(points: &[[f64; 3]], pad: f64) -> [f32; 5] {
    let dot = |a: [f64; 3], b: [f64; 3]| a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
    // Pick a long edge, then the point farthest from its line. For a
    // degenerate triangle a zero axis gives a vacuous, conservative test.
    let farthest = |axis: [f64; 3]| {
        let mut m = 0.;
        let mut best = [0.; 3];
        for x in points {
            let delta = std::array::from_fn(|i| x[i] - points[0][i]);
            let d = dot(delta, delta) - dot(delta, axis).powi(2);
            if d > m {
                m = d;
                best = delta;
            }
        }
        let s = dot(best, best).sqrt().max(1e-20);
        best.map(|x| x / s)
    };
    let a = farthest([0.; 3]);
    let b = farthest(a);
    let axis = [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ];
    let mut lo = f64::MAX;
    let mut hi = -lo;
    for &p in points {
        let t = dot(axis, p);
        lo = lo.min(t);
        hi = hi.max(t);
    }
    [
        axis[0] as f32,
        axis[1] as f32,
        axis[2] as f32,
        (lo - pad) as f32,
        (hi + pad) as f32,
    ]
}

#[cfg(test)]
mod tests {
    use super::super::Shape;
    use super::build;

    fn bytes<const N: usize>(rows: &[[f32; N]]) -> Vec<u8> {
        rows.iter().flatten().flat_map(|x| x.to_le_bytes()).collect()
    }

    #[test]
    fn placement_filter_preserves_existing_visibility() {
        for mask in 0..64 {
            for id in 0..8 {
                let encoded = super::visibility(mask, id);
                assert_eq!(encoded & 63, mask);
                assert_eq!(encoded & (64 << (id & 1)) != 0, mask != 0);
                assert_eq!(encoded & (64 << ((id + 1) & 1)), 0);
            }
        }
    }

    #[test]
    fn oblique_slab_includes_bowed_corners_but_rejects_empty_box_space() {
        let pts = [[0., 0., 0.], [1., 0., 1.], [0., 1., 0.], [0.4, 0.5, 0.41]];
        let [x, y, z, lo, hi] = super::slab(&pts, 0.001);
        let inside = |p: [f64; 3]| (lo..=hi).contains(&(x * p[0] as f32 + y * p[1] as f32 + z * p[2] as f32));
        assert!(pts.into_iter().all(inside));
        assert!(!inside([0.2, 0.7, 0.8]));
        assert!(super::slab(&[[0.; 3]; 3], 0.1).iter().all(|v| v.is_finite()));
    }

    #[test]
    fn reflected_siblings_share_the_union_but_another_instance_does_not() {
        let assets = [0, 3].map(|base| Shape {
            base,
            count: 1,
            stride: 0,
            channel: 0,
            mat: 0,
            shadow_terminator_geometry_offset: 0.,
        });
        let mut points = [[0.; 8]; 6];
        points[1][0] = 2.;
        points[3][0] = -4.;
        let points = bytes(&points);
        let mut p = [[0.; 16]; 3];
        for row in &mut p {
            row[0] = -2.;
            row[5] = 1.;
            row[10] = 1.;
            row[9] = 10.;
            row[15] = 1.;
        }
        p[1][12] = 1.;
        p[2][15] = 3.;
        let b = build(&assets, &bytes(&p), &points).unwrap();
        assert_eq!(&b[..6], &b[6..12]);
        assert!(super::with_slabs(&assets, &bytes(&p), &points, &b).is_none());
        assert!(b[0] < 6. && b[3] > 18. && b[15] < 10.01);
        assert!(build(&assets, &bytes(&p), &points[..32]).is_none());
        p[2][15] = 0.;
        assert!(build(&assets, &bytes(&p), &points).is_none());
    }
}
