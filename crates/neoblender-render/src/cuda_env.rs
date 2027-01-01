//! Spatially ordered importance sampling for the OptiX still renderer.
use crate::envmap::AliasEntry;

/// Recover the probability mass of each texel from the actual proposal, including
/// the solid angle already baked into the alias table. An alias index can jump
/// anywhere on the sphere. Inverting row and column CDFs instead keeps adjacent
/// Sobol strata spatially coherent without changing the MIS density.
///
/// Layout: row endpoints, per-row column endpoints, then the matching
/// coarse lookup tables (packed lower and upper indices in 8-byte words).
/// Keep double endpoints so small bins near the end of a bright HDR row survive.
pub(super) fn distribution(width: usize, alias: &[AliasEntry]) -> Vec<f64> {
    let height = alias.len() / width;
    let coarse = height.div_ceil(4) + height * width.div_ceil(4);
    let mut table = vec![0.0; height + alias.len() + coarse];
    let (cdf, bounds) = table.split_at_mut(height + alias.len());
    let (rows, texels) = cdf.split_at_mut(height);
    for (i, e) in alias.iter().enumerate() {
        texels[i] += f64::from(e.prob);
        texels[e.alias as usize] += 1.0 - f64::from(e.prob);
    }
    for (mass, row) in rows.iter_mut().zip(texels.chunks_exact_mut(width)) {
        *mass = cumulative(row);
    }
    cumulative(rows);
    let (y, x) = bounds.split_at_mut(height.div_ceil(4));
    lookup(rows, y);
    for (row, dst) in texels.chunks_exact(width).zip(x.chunks_exact_mut(width.div_ceil(4))) {
        lookup(row, dst);
    }
    table
}

// A uniform bucket only narrows the search. Final comparisons and the
// within-bin residual still use the exact same double-precision endpoints.
fn lookup(cdf: &[f64], dst: &mut [f64]) {
    let scale = dst.len() as f64;
    let mut first = 0;
    for (i, word) in dst.iter_mut().enumerate() {
        let mut last = first;
        while last + 1 < cdf.len() && cdf[last] * scale <= (i + 1) as f64 {
            last += 1;
        }
        *word = f64::from_bits(first as u64 | (((last + 1) as u64) << 32));
        first = last;
    }
}

fn cumulative(values: &mut [f64]) -> f64 {
    let mut sum = 0.0;
    for v in values.iter_mut() {
        sum += *v;
        *v = sum;
    }
    // A zero-mass row has no interval in the marginal distribution.
    if sum > 0.0 {
        for v in values {
            *v /= sum;
        }
    }
    sum
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::envmap::build_alias_table;

    #[test]
    fn conditional_bins_recover_texel_mass_with_dark_rows() {
        let weights = [0.0, 1.0, 2.0, 0.0, 0.0, 0.0, 3.0, 4.0, 0.0];
        let table = distribution(3, &build_alias_table(&weights));
        let (rows, cols) = table[..12].split_at(3);
        let mass = |cdf: &[f64], i: usize| cdf[i] - if i == 0 { 0.0 } else { cdf[i - 1] };
        assert_eq!(rows[2], 1.0);
        assert_eq!(rows[0], rows[1]);
        for (y, row) in cols.chunks_exact(3).enumerate() {
            for x in 0..3 {
                let p = mass(rows, y) * mass(row, x);
                assert!((p - f64::from(weights[3 * y + x]) / 10.0).abs() < 1e-7);
            }
        }
    }

    #[test]
    fn lookup_contains_nonempty_bins_even_across_plateaus() {
        let mut cdf = [0., 0., 1., 2., 0., 0., 0., 3., 2., 1., 0.];
        cumulative(&mut cdf);
        let mut guide = [0.; 3];
        lookup(&cdf, &mut guide);
        for i in 0..65536 {
            let u = i as f64 / 65536.;
            let word = guide[(u * 3.) as usize].to_bits();
            let range = (word as u32 as usize)..((word >> 32) as usize);
            assert!(range.contains(&cdf.partition_point(|&v| v <= u)));
        }
    }

    #[test]
    fn small_bins_survive_a_bright_texel() {
        let a = [AliasEntry { prob: 1.0, alias: 0 }, AliasEntry { prob: 1e-9, alias: 0 }];
        let table = distribution(2, &a);
        assert!(table[1] < 1.0 && table[1] > 0.99999999);
        assert_eq!(table[2], 1.0);
        assert_eq!(distribution(1, &a[..1])[..2], [1.0, 1.0]);
    }
}
