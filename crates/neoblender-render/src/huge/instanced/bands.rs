//! Schedule wavefront work independently of sample selection and storage.
//! Absolute pixel addresses and sample lanes are unchanged by partitioning.

pub(super) fn project_paths(wave: bool, shadow_vm: bool, dense: bool) -> u32 {
    // A serial path has no continuation buffers. Small strips leave
    // nearly all lanes idle while the slowest transparency stack drains.
    // The feedback controller starts at 16K and can grow to 32K on
    // ordinary scenes. The independent dense grid check also caps waves.
    match (wave, shadow_vm, dense) {
        (true, true, true) => 1 << 12,
        (true, true, false) => 1 << 13,
        (_, _, true) => 1 << 14,
        (_, _, false) => 1 << 15,
    }
}

/// A short queue can spend most of its time walking transparent
/// intersections in any one stage. Measure each separately until a prior
/// sample group has demonstrated that the whole strip is inexpensive.
pub(super) fn wave_head(short_curves: bool, measured_fast: bool) -> usize {
    if measured_fast {
        4
    } else if short_curves {
        1
    } else {
        2
    }
}

/// The dense part of a transparent groom can remain expensive after
/// cutting a neighbouring band in half. Probe unseen rows at 4K paths,
/// shrink hot rows locally, and use only measured headroom to expand.
/// A prefix without a complete measurement must fail the predicate.
pub(super) fn short_wave_rows(stride: u32, remaining: u32, pressure: bool, below: impl Fn(u32, f64) -> bool) -> u32 {
    let probe = (4096 / stride).max(1).min(remaining);
    if pressure {
        return probe.div_ceil(2);
    }
    if !below(probe, f64::INFINITY) {
        return probe;
    }
    if !below(probe, 88.) {
        return probe.div_ceil(2);
    }
    let mut lo = probe;
    let mut hi = (12288 / stride).max(1).min(remaining);
    while lo < hi {
        let row = lo + (hi - lo).div_ceil(2);
        if below(row, 70.) {
            lo = row;
        } else {
            hi = row - 1;
        }
    }
    lo
}

/// Long curve waves are split by hard fences. Charging the sum of
/// every submitted command to a single launch makes the next strip
/// unnecessarily narrow. Allow at most three command budgets per band
/// and always charge the slowest command in full. Keep full accounting
/// on incomplete measurements and under device pressure.
pub(super) fn fenced_cost(total: f64, peak: f64) -> f64 {
    if peak.is_finite() && peak > 0. && peak <= total && total.is_finite() {
        peak.max(total / 3.)
    } else {
        total
    }
}

/// Count active lanes per scanline after the convergence filter. The
/// CPU may inspect the shared mask only at a complete sample-group fence.
pub(super) fn active_widths(width: u32, counts: &[u32]) -> Vec<u32> {
    counts
        .chunks_exact(width as usize)
        .map(|row| row.iter().filter(|&&n| n & crate::camera_sampling::PAUSED == 0).count() as u32)
        .collect()
}

/// A camera path may enqueue at most one continuation at each stage.
/// Bound storage by the actual number of active lanes, independently
/// of the scheduler's time limit. Include blank rows in the film span.
pub(super) fn fit(widths: &[u32], first: u32, wanted: u32, capacity: u32) -> (u32, u32) {
    let mut pixels = 0;
    for y in first..first + wanted {
        let width = widths[y as usize];
        if width > capacity - pixels {
            return (y - first, pixels);
        }
        pixels += width;
    }
    (wanted, pixels)
}

/// Every live lane can enqueue at most one successor. Once a project
/// band has fenced the head of its queue, pack a sparse tail into the
/// work of at most one full stage. Preserve the two-stage base case.
pub(super) fn tail_stages(primary: u32, alive: u32, remaining: usize) -> usize {
    primary
        .checked_div(alive)
        .map_or(0, |n| remaining.min(n.max(2) as usize))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn serial_shadow_bands_fit_the_grid_and_wave_queues_retain_their_bounds() {
        for vm in [true, false] {
            assert_eq!(project_paths(false, vm, false), 32768);
            assert_eq!(project_paths(false, vm, true), 16384);
        }
        assert_eq!(project_paths(true, true, true), 4096);
        assert_eq!(project_paths(true, true, false), 8192);
        assert_eq!(project_paths(true, false, true), 16384);
        assert_eq!(project_paths(true, false, false), 32768);
    }

    #[test]
    fn unseen_short_transparency_queues_fence_each_stage() {
        assert_eq!(wave_head(true, false), 1);
        assert_eq!(wave_head(false, false), 2);
        assert_eq!(wave_head(true, true), 4);
        assert_eq!(wave_head(false, true), 4);
    }

    #[test]
    fn short_waves_do_not_expand_across_an_unseen_or_expensive_boundary() {
        let rows =
            |known, ms: f64| short_wave_rows(1024, 16, false, |n, limit| n <= known && ms * f64::from(n) < limit);
        assert_eq!(rows(0, 0.), 4);
        assert_eq!(rows(5, 0.5), 5);
        assert_eq!(rows(16, 0.5), 12);
        assert_eq!(rows(16, 8.), 8);
        assert_eq!(rows(16, 20.), 4);
        assert_eq!(rows(16, 24.), 2);
        assert_eq!(short_wave_rows(1024, 16, true, |_, _| true), 2);
        assert_eq!(short_wave_rows(8192, 1, false, |_, _| false), 1);
        assert_eq!(short_wave_rows(1024, 0, false, |_, _| true), 0);
    }

    #[test]
    fn measured_wave_cost_never_hides_a_slow_command() {
        assert_eq!(fenced_cost(90., 22.), 30.);
        assert_eq!(fenced_cost(90., 64.), 64.);
        assert_eq!(fenced_cost(150., 112.), 112.);
        for bad in [0., -1., f64::NAN, f64::INFINITY, 91.] {
            assert_eq!(fenced_cost(90., bad), 90.);
        }
        assert!(fenced_cost(f64::NAN, 32.).is_nan());
    }

    #[test]
    fn fenced_tail_never_adds_more_work_than_the_dense_head() {
        assert_eq!(tail_stages(8192, 0, 11), 0);
        assert_eq!(tail_stages(8192, 1, 11), 11);
        assert_eq!(tail_stages(8192, 8100, 11), 2);
        for lanes in 1..=8192 {
            let stages = tail_stages(8192, lanes, 11);
            assert!(stages <= 11 && (stages <= 2 || stages * lanes as usize <= 8192));
        }
    }

    #[test]
    fn sparse_spans_respect_partial_rows_and_inactive_pixels() {
        let p = crate::camera_sampling::PAUSED;
        let widths = active_widths(3, &[p | 4, 8, 8, p | 8, p | 8, p | 8, 4, 4, 4]);
        assert_eq!(widths, [2, 0, 3]);
        assert_eq!(fit(&widths, 0, 3, 3), (2, 2));
        assert_eq!(fit(&widths, 1, 2, 3), (2, 3));
    }

    #[test]
    fn each_adaptive_path_fits_a_single_queue_slot_even_on_a_slow_device() {
        let (w, h, lanes) = (253, 89, 2);
        let budgets: Vec<u32> = (0..(w * h) as usize).map(|i| 4 + 2 * (i * 13 % 23) as u32).collect();
        let mut total = 0;
        let mut counts = vec![];
        for cost in [1., 3.] {
            let mut s = crate::metal_budget::Bands::new(h, w * lanes, true, false, false);
            let mut submitted = 0;
            let mut bands = 0;
            for start in (0..48).step_by(lanes as usize) {
                let widths = active_widths(
                    w,
                    &budgets
                        .iter()
                        .map(|&n| {
                            if n > start {
                                n
                            } else {
                                n | crate::camera_sampling::PAUSED
                            }
                        })
                        .collect::<Vec<_>>(),
                );
                let mut y = 0;
                while y < h {
                    let (rows, pixels) = fit(&widths, y, s.next(y, h - y), 19 * w);
                    assert!(rows >= 1 && pixels <= 19 * w);
                    let expected = (y..y + rows)
                        .map(|j| (0..w).filter(|x| budgets[(j * w + x) as usize] > start).count() as u32)
                        .sum::<u32>();
                    assert_eq!(expected, pixels);
                    submitted += pixels * lanes;
                    s.record(y, rows, cost * (f64::from(pixels) / 120. + 1.));
                    bands += 1;
                    y += rows;
                }
            }
            if total != 0 {
                assert_eq!(total, submitted);
            }
            total = submitted;
            counts.push(bands);
        }
        assert!(counts[1] > counts[0]);
    }
}
