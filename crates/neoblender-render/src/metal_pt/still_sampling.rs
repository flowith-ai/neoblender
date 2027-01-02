//! Sampling shared by Metal stills and resident OIDN movies. The environment keeps the
//! original mass of every texel. The panel proposal changes its selection
//! probability in both the forward draw and the reverse MIS weight.
use crate::{
    adaptive::{Adaptive, DEFAULT_THRESHOLD},
    envmap::AliasEntry,
};
// Low three bits of Params.env_solid already describe the background.
// Other pass types leave these sampling flags zero.
pub(super) const ORDERED: u32 = 8;
pub(super) const RECEIVER: u32 = 16;
pub(super) const QUALITY: u32 = 32;

pub(super) const ALL: u32 = QUALITY | ORDERED | RECEIVER;

// An automatic 0.01 minimum of 64 delays the first check until 80.
// Check at 32 instead, using the identical threshold and neighbour test.
// Reconstruct from the input settings because at 64 spp the original
// schedule has already collapsed to None (no useful checks).
pub(crate) fn quality_adaptive(spp: u32, original: Option<Adaptive>) -> Option<Adaptive> {
    let threshold = neoblender_ir::envvar::var("ADAPTIVE").ok();
    let minimum = neoblender_ir::envvar::var("ADAPTIVE_MIN").ok();
    if automatic(threshold.as_deref(), minimum.as_deref()) {
        Adaptive::new(spp, DEFAULT_THRESHOLD, 16)
    } else {
        original
    }
}

fn automatic(threshold: Option<&str>, minimum: Option<&str>) -> bool {
    threshold.is_none_or(|s| s.trim().parse::<f32>() == Ok(DEFAULT_THRESHOLD))
        && minimum.is_none_or(|s| s.trim().parse::<u32>() == Ok(0))
}

// Ordered row and column draws like the OptiX still sampler. Reconstruct
// texel mass from the actual alias proposal, which includes solid angle.
// Apple GPU arithmetic has no f64. Upload the endpoint and its residual as
// two f32s, so dim texels next to a very bright light do not disappear.
// Each guide word bounds an inverse lookup in the corresponding CDF.
pub(super) fn distribution(width: usize, alias: &[AliasEntry]) -> Vec<[u32; 2]> {
    let height = alias.len() / width;
    let mut mass = vec![0.0; alias.len()];
    for (i, a) in alias.iter().enumerate() {
        mass[i] += f64::from(a.prob);
        mass[a.alias as usize] += 1. - f64::from(a.prob);
    }
    let mut rows: Vec<_> = mass.chunks_exact_mut(width).map(cumulative).collect();
    cumulative(&mut rows);
    let ny = height.div_ceil(4);
    let nx = width.div_ceil(4);
    let mut data = Vec::with_capacity(height + mass.len() + ny + nx * height);
    data.extend(rows.iter().chain(&mass).map(|&v| {
        let hi = v as f32;
        [hi.to_bits(), ((v - f64::from(hi)) as f32).to_bits()]
    }));
    guides(&rows, ny, &mut data);
    for row in mass.chunks_exact(width) {
        guides(row, nx, &mut data);
    }
    data
}

fn cumulative(mass: &mut [f64]) -> f64 {
    let mut total = 0.;
    for v in mass.iter_mut() {
        total += *v;
        *v = total;
    }
    if total > 0. {
        for x in mass {
            *x /= total;
        }
    }
    total
}

fn guides(cdf: &[f64], bins: usize, dst: &mut Vec<[u32; 2]>) {
    let mut first = 0;
    for i in 0..bins {
        let mut last = first;
        while last + 1 < cdf.len() && cdf[last] * bins as f64 <= (i + 1) as f64 {
            last += 1;
        }
        // Include the shared boundary texel in both adjacent spans.
        dst.push([first as u32, (last + 1) as u32]);
        first = last;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_automatic_default_threshold_can_start_early() {
        assert!(automatic(None, None));
        assert!(automatic(Some("0.01"), Some("0")));
        for s in ["off", "auto", "0", "0.001", "1"] {
            assert!(!automatic(Some(s), None));
        }
        assert!(!automatic(None, Some("64")));
        assert_eq!(Adaptive::new(64, DEFAULT_THRESHOLD, 16).unwrap().first_check(), 32);
        assert!(Adaptive::new(32, DEFAULT_THRESHOLD, 16).is_none());
    }

    fn decode(pair: [u32; 2]) -> f64 {
        pair.map(|v| f64::from(f32::from_bits(v))).iter().sum()
    }

    #[test]
    fn ordered_table_preserves_mass_empty_rows_and_dim_texels() {
        // Odd width, an empty middle row and a nonzero last texel much
        // dimmer than an f32 ulp at the end of the conditional CDF.
        let weights = [1., 0., 0., 3., 1e-8, 0., 0., 0., 0., 0., 0., 2., 1., 1., 0.];
        let table = distribution(5, &crate::envmap::build_alias_table(&weights));
        assert_eq!(table.len(), 3 + 15 + 1 + 3 * 2);
        let prefix = |base: usize, i: usize| if i == 0 { 0. } else { decode(table[base + i - 1]) };
        for (i, &v) in weights.iter().enumerate() {
            let (y, x) = (i / 5, i % 5);
            let row = prefix(0, y + 1) - prefix(0, y);
            let base = 3 + 5 * y;
            let p = row * (prefix(base, x + 1) - prefix(base, x));
            assert!((p - f64::from(v) / 8.).abs() < 1e-6);
        }
        assert_eq!(decode(table[1]), decode(table[0]));
        assert!(decode(table[6]) < decode(table[7]));
        assert_eq!(decode(table[7]), 1.);
    }

    #[test]
    fn guide_spans_include_every_inverse_even_at_a_boundary() {
        let cdf = [0., 0.1, 0.25, 0.25, 0.48, 0.75, 0.94, 1., 1.];
        for bins in 1..=5 {
            let mut spans = Vec::new();
            guides(&cdf, bins, &mut spans);
            for u in (0..2048).map(|i| f64::from(i) / 2048.) {
                let i = cdf.partition_point(|&v| v <= u) as u32;
                let [lo, hi] = spans[(u * bins as f64) as usize];
                assert!((lo..hi).contains(&i));
            }
        }
    }
}
