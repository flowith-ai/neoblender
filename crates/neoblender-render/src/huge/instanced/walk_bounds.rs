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

#[cfg(test)]
mod tests {
    use super::super::Shape;
    use super::build;

    fn bytes<const N: usize>(rows: &[[f32; N]]) -> Vec<u8> {
        rows.iter().flatten().flat_map(|x| x.to_le_bytes()).collect()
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
        assert!(b[0] < 6. && b[3] > 18. && b[15] < 10.01);
        assert!(build(&assets, &bytes(&p), &points[..32]).is_none());
        p[2][15] = 0.;
        assert!(build(&assets, &bytes(&p), &points).is_none());
    }
}
