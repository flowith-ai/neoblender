//! GPU work in **expanded paths**, independent of sample selection. Metal
//! cannot revoke a committed buffer. Bound its grid before submission, then
//! use the untrimmed GPU interval (never CPU wait time) to size the next one.
//! The 100 ms interaction threshold is an audit limit, not a watchdog value.

#[cfg(any(feature = "huge-scenes", test))]
pub(crate) const SERIAL_PATHS: usize = 1 << 16;
pub(crate) const LIMIT_MS: f64 = 100.0;

// A status error may leave arbitrary partial writes. Only a caller with
// a clean replay boundary may use this classification. Never infer a
// desktop interruption from latency or a generic driver timeout.
fn desktop_interruption(description: &str) -> bool {
    let lower = description.to_ascii_lowercase();
    let mut callbacks = description
        .split(|c: char| !c.is_ascii_alphanumeric() && c != '_')
        .filter(|name| name.starts_with("kIOGPUCommandBufferCallbackError"));
    callbacks.next() == Some("kIOGPUCommandBufferCallbackErrorImpactingInteractivity")
        && callbacks.next().is_none()
        && ![
            "device removed",
            "device lost",
            "gpu hang",
            "innocentvictim",
            "page fault",
        ]
        .iter()
        .any(|word| lower.contains(word))
}

#[cfg(target_os = "macos")]
pub(crate) fn interrupted(cb: &objc2::runtime::ProtocolObject<dyn objc2_metal::MTLCommandBuffer>) -> bool {
    use objc2_metal::{MTLCommandBuffer, MTLCommandBufferError, MTLCommandBufferStatus};
    if cb.status() != MTLCommandBufferStatus::Error {
        return false;
    }
    let Some(error) = cb.error() else {
        return false;
    };
    // SAFETY: this framework constant is a process-lifetime NSString.
    let metal = unsafe { objc2_metal::MTLCommandBufferErrorDomain };
    &*error.domain() == metal
        && error.code() == MTLCommandBufferError::Internal.0 as isize
        && desktop_interruption(&error.localizedDescription().to_string())
}

/// Keep one instance per submission stream. Check command status first.
/// Work sizing remains local to each path so this never increases a cap.
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct Pressure {
    consecutive: u8,
}

impl Pressure {
    pub(crate) fn observe(&mut self, [start, end]: [f64; 2], soft_ms: f64) -> Result<bool, String> {
        if !start.is_finite() || start <= 0. || !end.is_finite() || end <= start {
            return Err(format!("invalid Metal command timestamps [{start}, {end}]"));
        }
        self.observe_ms((end - start) * 1e3, soft_ms)
    }

    pub(crate) fn observe_ms(&mut self, ms: f64, soft_ms: f64) -> Result<bool, String> {
        let Some(pause) = self.step(ms, soft_ms)? else {
            return Ok(false);
        };
        eprintln!(
            "Metal command slow: {ms:.6} ms, target {soft_ms} ms, streak {}, yield {pause} ms",
            self.consecutive
        );
        if pause != 0 {
            std::thread::sleep(std::time::Duration::from_millis(pause));
        }
        Ok(true)
    }

    // None: ordinary completion. Some(0): reduce work without sleeping.
    fn step(&mut self, ms: f64, soft_ms: f64) -> Result<Option<u64>, String> {
        if !ms.is_finite() || ms <= 0. {
            return Err(format!("invalid Metal command duration {ms} ms"));
        }
        if ms < soft_ms.min(LIMIT_MS) {
            self.consecutive = 0;
            return Ok(None);
        }
        self.consecutive = self.consecutive.saturating_add(1);
        // Yield on a streak, but never turn valid work into an error or
        // let exponential backoff consume the rest of the frame.
        Ok(Some(if self.consecutive < 2 { 0 } else { 2 }))
    }
}

pub(crate) struct Budget {
    cap: usize,
    goal: f64,
    next: usize,
    // `next` is the nominal grant. A trial never permanently lowers it.
    trial: Option<f64>,
    cooldown: u8,
    // Guarded queues have separate growth and refill ceilings.
    guarded: bool,
    grow: bool,
    fast: u8,
}

impl Budget {
    fn new(start: usize, cap: usize, goal: f64) -> Self {
        Self {
            next: start.min(cap),
            cap,
            goal,
            trial: None,
            cooldown: 0,
            guarded: false,
            grow: true,
            fast: 0,
        }
    }

    pub(crate) fn guarded(cap: usize, grow: bool) -> Self {
        Self {
            guarded: true,
            grow,
            ..Self::new(cap, cap, 6.)
        }
    }

    pub(crate) fn use_glass_target(&mut self) {
        debug_assert!(self.guarded);
        self.goal = 4.;
    }

    pub(crate) fn wave(transmission: bool) -> Self {
        // Legacy stills often run 4 samples over a full HD queue. Keep the
        // film reduction group intact even when a single pass needs strips.
        if transmission {
            Self::new(1 << 18, 1 << 20, 18.)
        } else {
            Self::new(1 << 20, 1 << 22, 32.)
        }
    }

    pub(crate) fn fused(preview_band: Option<usize>) -> Self {
        // The ordinary opaque kernel already plans complete 8-row tiles.
        // Start at that grant, not a second ramp through partial groups.
        // Keep the normal 20 ms feedback and hard path ceiling.
        Self::new(preview_band.unwrap_or(1 << 16), 1 << 19, 20.)
    }

    pub(crate) fn check_row(&self, stride: usize) -> Result<(), String> {
        if stride == 0 || stride > self.cap {
            return Err(format!(
                "Metal trace row of {stride} paths does not fit the {} path limit",
                self.cap
            ));
        }
        Ok(())
    }

    pub(crate) fn paths(&self, stride: usize) -> usize {
        if self.trial.is_some() {
            // One halving only. Never turn a viable two-row launch into
            // a one-row launch, even for a wide film or sample group.
            (self.next / 2).max(stride.saturating_mul(2)).min(self.next).max(stride)
        } else {
            self.next.max(stride)
        }
        // A whole row is a scheduling preference, never a license to
        // exceed a hard limit. Dense and compact callers check real lanes.
        .min(self.cap)
    }

    pub(crate) fn restrict(&mut self, cap: usize) {
        self.next = self.next.min(cap);
    }

    pub(crate) fn after(&mut self, current: usize, row: usize, paths: usize, ms: f64) -> usize {
        if self.trial.is_none() || current < self.paths(row) {
            self.restrict(current);
        }
        self.observe(paths, ms);
        self.paths(row)
    }

    pub(crate) fn observe(&mut self, paths: usize, ms: f64) {
        if !ms.is_finite() || ms <= 0. || paths == 0 {
            self.next = self.next.min(1 << 15);
            self.fast = 0;
            self.grow = false;
            self.trial = None;
            return;
        }
        let fit = (paths as f64 * self.goal / ms) as usize;
        if let Some(before) = self.trial.take() {
            // A command remained expensive even after the reduction. This
            // is consistent with contention, but not evidence of its cause.
            // Pause and restore the nominal size before more submissions.
            if ms >= before {
                std::thread::yield_now();
            }
            self.cooldown = if ms >= before { 6 } else { 2 };
            return;
        }
        self.cooldown = self.cooldown.saturating_sub(1);
        if self.guarded {
            if ms > self.goal {
                self.fast = 0;
                if self.cooldown == 0 && self.next > 32_768 {
                    self.trial = Some(ms);
                }
            } else if self.grow && self.next < self.cap && paths * 4 >= self.next * 3 && ms <= 2.5 {
                self.fast += 1;
                if self.fast == 4 {
                    self.fast = 0;
                    self.next = (self.next + self.next / 4).min(self.cap);
                }
            } else {
                self.fast = 0;
            }
        } else if ms > self.goal * 1.12 {
            if self.cooldown == 0 {
                self.trial = Some(ms);
            }
        } else if self.grow && ms < self.goal * 0.82 && paths >= self.next * 3 / 4 {
            // A partial tail and an almost empty active list never provide
            // evidence to double the size of a full command.
            self.next = fit.clamp(self.next, self.next.saturating_mul(2).min(self.cap));
        }
    }
}

/// One predictor per phase. The previous sample group's row map sees a
/// boundary *before* the current group's traversal arrives there. Keep
/// storage capacity and launch size independent, even for sparse work.
#[cfg(any(feature = "huge-scenes", test))]
pub(crate) struct Bands {
    rate: Budget,
    stride: usize,
    history: Vec<f32>,
    // Predictions, dense-scene and queue limits can each reduce the
    // actual grant. Retain it for a trial and bounded recovery only.
    limited_rows: Option<u32>,
}

#[cfg(any(feature = "huge-scenes", test))]
impl Bands {
    pub(crate) fn new(height: u32, stride: u32, wave: bool, costly: bool, visibility: bool) -> Self {
        let rate = if visibility {
            Budget::new(1 << 16, 1 << 20, 20.)
        } else if !wave {
            Budget::new(1 << 14, SERIAL_PATHS, 12.)
        } else if costly {
            // Start small and grow only on measured GPU intervals. A fixed
            // 32 Ki path ceiling left 5-14 ms commands on a 40-core GPU, so
            // most of a wide frame was launch overhead and an idle device.
            Budget::new(1 << 14, 1 << 18, 24.)
        } else {
            // A band crossing into geometry can cost several times as much
            // as the preceding sky band before feedback becomes available.
            Budget::new(1 << 15, 3 << 17, 16.)
        };
        Self {
            rate,
            stride: stride as usize,
            history: vec![0.; height as usize],
            limited_rows: None,
        }
    }

    /// Probe unfamiliar rows at the original conservative groom size.
    /// Keep the ordinary dense-grid ceiling on later groups.
    pub(crate) fn start_groom(&mut self) {
        self.rate.goal = 32.;
    }

    pub(crate) fn measured_below(&self, first: u32, rows: u32, ms: f64) -> bool {
        let mut total = 0.;
        for &cost in &self.history[first as usize..(first + rows) as usize] {
            if cost <= 0. {
                return false;
            }
            total += f64::from(cost);
        }
        total < ms
    }

    pub(crate) fn groom_rows(&self, first: u32, remaining: u32, pressure: bool) -> u32 {
        let probe = (4096 / self.stride).max(1) as u32;
        let probe = probe.min(remaining);
        if pressure {
            return probe.div_ceil(2);
        }
        // Cost is not proportional to width for divergent walks. The same
        // long path can occupy an entire command even in a one-row strip.
        // Repeatedly shrinking from such a per-row estimate starves later
        // samples. Probe the *local* 4K strip, at most halve it if slow,
        // and let cheap neighbours grow under their own measured budget.
        let rows = &self.history[first as usize..][..remaining as usize];
        let initial = &rows[..probe as usize];
        if initial.contains(&0.) {
            return probe;
        }
        let mut ms = f64::from(initial.iter().sum::<f32>());
        if ms > 1.6 * self.target() {
            return probe.div_ceil(2);
        }
        let ceiling = remaining.min((16384 / self.stride).max(1) as u32);
        for i in probe..ceiling {
            let cost = f64::from(rows[i as usize]);
            ms += cost;
            if cost <= 0. || ms > self.target() {
                return i;
            }
        }
        ceiling
    }

    /// Serial paths with a long tail can cost nearly as much at half
    /// occupancy. Leave room for a full trial before reducing the band.
    /// The initial grid, hard path limit and reset backoff stay unchanged.
    #[cfg(any(feature = "huge-scenes", test))]
    pub(crate) fn allow_serial_tail(&mut self) {
        self.rate.goal = 32.;
    }

    pub(crate) fn camera(height: u32, stride: u32, wave: bool, costly: bool, scattering: bool) -> Self {
        let mut bands = Self::new(height, stride, wave, costly, false);
        if wave && !costly && scattering {
            // Medium segments add work at each crossing. Keep a smaller
            // ceiling even when the first rows only see the background.
            bands.rate.cap = 1 << 18;
        }
        bands
    }

    // An optical work row represents one lane, not a whole sample group.
    // Budget by expanded paths, including when the film is almost empty.
    pub(crate) fn optical_capacity(width: u32, lanes: u32) -> u32 {
        ((1 << 13) / width).clamp(1, lanes)
    }

    pub(crate) fn optical(lanes: u32, width: u32) -> Self {
        Self {
            rate: Budget::new(1 << 11, 1 << 13, 9.),
            stride: width as usize,
            history: vec![0.; lanes as usize],
            limited_rows: None,
        }
    }

    pub(crate) fn start_group(&mut self, height: u32, packed: bool) {
        // A packed rectangle is dense again. Its job rows no longer
        // correspond to the same locations in the camera's cost map.
        if packed {
            self.rate.restrict(1 << 16);
            self.history.clear();
            self.limited_rows = None;
        }
        self.history.resize(height as usize, 0.);
    }

    pub(crate) fn check_row(&self) -> Result<(), String> {
        self.rate.check_row(self.stride)
    }

    pub(crate) fn trial_pending(&self) -> bool {
        self.rate.trial.is_some()
    }

    pub(crate) fn target(&self) -> f64 {
        self.rate.goal
    }

    pub(crate) fn next(&self, first: u32, remaining: u32) -> u32 {
        let max_rows = remaining.min((self.rate.paths(self.stride) / self.stride) as u32);
        if let Some(rows) = self.limited_rows {
            let trial = self.rate.trial.is_some();
            return max_rows.min(if trial { rows.div_ceil(2).max(2) } else { rows });
        }
        // Do not stack a fresh prediction on an existing probe.
        if self.rate.trial.is_some() || self.rate.cooldown != 0 {
            return max_rows;
        }
        let mut predicted = 0.;
        for i in 0..max_rows {
            predicted += f64::from(self.history[(first + i) as usize]);
            if predicted > self.target() * 1.1 {
                return i.max(2).min(max_rows);
            }
        }
        max_rows
    }

    pub(crate) fn record(&mut self, first: u32, rows: u32, ms: f64) {
        self.record_completed(first, rows, ms, false);
    }

    pub(crate) fn record_completed(&mut self, first: u32, rows: u32, ms: f64, queued: bool) {
        let cost = if ms.is_finite() && ms > 0. { ms } else { LIMIT_MS };
        self.history[first as usize..(first + rows) as usize].fill((cost / rows as f64) as f32);
        // Overlap is disabled during a trial. A queued completion here
        // was therefore encoded at the previous size, before the trial.
        if queued && self.trial_pending() {
            return;
        }
        let remaining = self.history.len() as u32 - first;
        // Base the trial on rows actually dispatched, including any
        // downstream cap. Exclude the final partial strip of a group.
        let limited = self.rate.trial.is_none()
            && ms > self.target() * 1.12
            && rows < remaining
            && (rows as usize) < self.rate.next / self.stride;
        let paths = rows as usize * self.stride;
        // A wide full row can occupy barely over half of a path budget.
        // Use the launchable (whole row) budget to judge a full band.
        if self.rate.trial.is_none() && paths <= self.rate.next && self.rate.next - paths < self.stride {
            self.rate.restrict(paths);
        }
        let trial = self.rate.trial;
        self.rate.observe(paths, ms);
        if self.trial_pending() {
            self.limited_rows = limited.then_some(rows);
        } else if let Some(before) = trial {
            // A capacity-limited trial can cut cost substantially and still
            // overshoot. Start the refill from its measured row rate instead
            // of repeatedly restoring an over-budget strip during cooldown.
            // Keep the nominal ceiling and ignore partial tails or stalls.
            if self.limited_rows.is_some()
                && rows >= 2
                && rows < remaining
                && ms > self.target() * 1.12
                && ms < before * 0.75
            {
                let grant = (rows as f64 * self.target() / ms) as u32;
                self.limited_rows = Some(grant.clamp(2, rows));
            }
        } else {
            // The first refill restores at most the pre-probe grant. The
            // cooldown only delays new trials. Finishing it must not jump
            // directly from a few rows to the nominal full queue.
            self.limited_rows = self.limited_rows.and_then(|n| {
                let next = n.saturating_mul(2);
                ((next as usize) < self.rate.next / self.stride).then_some(next)
            });
        }
    }

    // When an expense prediction already restricted the previous launch
    // to two rows, a stage split is the remaining dimension for a trial.
    pub(crate) fn stage_capacity(&self, capacity: u32) -> u32 {
        capacity.min(self.limited_rows.unwrap_or(capacity))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dense_curve_history_expands_only_previously_cheap_strips() {
        let mut b = Bands::camera(64, 256, false, false, false);
        b.start_groom();
        assert_eq!(b.groom_rows(0, 64, false), 16);
        assert!(!b.measured_below(0, 16, 16.));
        b.record(0, 16, 2.);
        b.record(16, 16, 2.);
        assert!(b.measured_below(0, 32, 16.));
        assert!(b.groom_rows(0, 32, false) > 16);
        assert!(b.groom_rows(32, 32, false) <= 16);
        b.record(0, 16, 64.);
        assert!(!b.measured_below(0, 16, 16.));
        assert_eq!(b.groom_rows(0, 32, false), 8);
        assert_eq!(b.groom_rows(16, 16, false), 16);
        assert_eq!(b.groom_rows(16, 16, true), 8);
        assert_eq!(b.groom_rows(63, 1, false), 1);
    }

    #[test]
    fn dense_curve_wave_stays_in_measured_rows_and_respects_pressure() {
        let mut b = Bands::camera(48, 1024, true, false, false);
        b.start_groom();
        assert_eq!(b.groom_rows(0, 48, false), 4);
        b.record(0, 12, 6.);
        assert_eq!(b.groom_rows(0, 48, false), 12);
        b.record(12, 4, 60.);
        assert_eq!(b.groom_rows(12, 36, false), 2);
        assert_eq!(b.groom_rows(16, 32, false), 4);
        assert_eq!(b.groom_rows(0, 48, true), 2);
        assert_eq!(b.groom_rows(0, 0, false), 0);
    }

    #[test]
    fn serial_tail_keeps_the_launch_limits_and_still_backs_off() {
        let mut b = Bands::camera(1024, 512, false, false, false);
        let launch = (b.rate.next, b.rate.cap);
        b.allow_serial_tail();
        assert_eq!(launch, (b.rate.next, b.rate.cap));
        assert!(b.rate.cap <= SERIAL_PATHS && b.target() < LIMIT_MS);
        let first = b.next(0, 1024);
        b.record(0, first, 90.);
        // A trial halves the actual grant and keeps the nominal budget
        // so that the next completed interval can restore it.
        let reduced = b.next(first, 1024 - first);
        assert!(b.trial_pending());
        assert_eq!(reduced, first / 2);
        b.record(first, reduced, 26.);
        assert!(!b.trial_pending());
        assert_eq!(b.next(first + reduced, 1024 - first - reduced), first);
    }

    #[test]
    fn queued_completion_cannot_consume_the_next_probe() {
        for a in [24., 150.] {
            for b in [15., 150.] {
                let mut camera = Bands::camera(1024, 4096, true, false, true);
                assert_eq!(camera.next(0, 1024), 8);
                assert_eq!(camera.next(8, 1016), 8);
                camera.record_completed(0, 8, a, true);
                assert!(camera.trial_pending());
                camera.record_completed(8, 8, b, true);
                assert_eq!(camera.history[8], (b / 8.) as f32);
                assert!(camera.trial_pending());
                assert_eq!(camera.next(16, 1008), 4);
                camera.record(16, 4, 15.);
                assert!(!camera.trial_pending());
                assert_eq!(camera.next(20, 1004), 8);
            }
        }
    }

    #[test]
    fn wave_and_optical_strides_cannot_raise_a_hard_cap() {
        for (costly, scattering, width) in [(false, false, 98304), (true, false, 65536), (false, true, 65536)] {
            let camera = |w: u32| Bands::camera(8, w * 4, true, costly, scattering);
            assert!(camera(width).check_row().is_ok());
            assert!(camera(width + 1).check_row().is_err());
            assert!(camera(131072).check_row().is_err());
        }
        assert!(Bands::optical(8, 8192).check_row().is_ok());
        assert!(Bands::optical(8, 8193).check_row().is_err());
        for (transmissive, cap) in [(true, 1 << 20), (false, 1 << 22)] {
            let mut wave = Budget::wave(transmissive);
            assert_eq!(wave.paths(cap), cap);
            assert_eq!(wave.paths(cap + 1), cap);
            wave.observe(cap, 150.);
            assert_eq!(wave.paths(cap + 1), cap);
        }
    }

    #[test]
    fn fused_path_limit_must_fit_a_whole_row() {
        let b = Budget::fused(None);
        assert!(b.check_row(16_384 * 32).is_ok());
        assert!(b.check_row(16_384 * 64).is_err());
        assert!(b.check_row(0).is_err());
    }

    #[test]
    fn opaque_preview_starts_aligned_and_still_backs_off() {
        let stride = 800 * 12;
        let mut b = Budget::fused(Some(40 * stride));
        assert_eq!(b.paths(stride) / stride, 40);
        b.observe(40 * stride, 26.);
        assert_eq!(b.paths(stride) / stride, 20);
        b.observe(20 * stride, 16.);
        assert_eq!(b.paths(stride) / stride, 40);
        assert_eq!(Budget::fused(Some(usize::MAX)).paths(1), 524_288);
        assert_eq!(Budget::fused(None).paths(1), 65_536);
    }

    #[test]
    fn dense_cap_below_the_nominal_budget_still_gets_a_smaller_trial() {
        let mut b = Bands::camera(1024, 1024 * 4, true, false, true);
        let mut y = 0;
        for expected in [4, 2, 4, 4, 4, 4, 4, 4, 2, 4, 4, 4] {
            let n = b.next(y, 1024 - y).min(4);
            assert_eq!(n, expected);
            b.record(y, n, 150.);
            y += n;
        }
    }

    #[test]
    fn expensive_capacity_limited_probe_recovers_from_measured_work() {
        for (cost, grant) in [(48., 3), (96., 18), (8., 18)] {
            let mut s = Bands::camera(128, 512, true, false, false);
            assert!(s.next(0, 128) > 18);
            s.record(0, 18, 96.);
            assert_eq!(s.next(18, 110), 9);
            s.record(18, 9, cost);
            assert_eq!(s.next(27, 101), grant);
            s.record(27, grant, 8.);
            assert_eq!(s.next(27 + grant, 101 - grant), 2 * grant);
        }
    }

    #[test]
    fn short_cooldown_does_not_skip_the_recovery_ramp() {
        let mut b = Bands::camera(128, 2048, false, false, false);
        for group in [
            [(8, 160.), (4, 1.), (8, 1.), (16, 1.), (32, 1.), (32, 1.), (28, 1.)],
            [
                (2, 120.),
                (2, 110.),
                (2, 120.),
                (4, 13.),
                (8, 13.),
                (16, 13.),
                (32, 13.),
            ],
        ] {
            b.start_group(128, false);
            let mut y = 0;
            for (expected, ms) in group {
                let n = b.next(y, 128 - y);
                assert_eq!(n, expected, "unexpected grant at row {y}");
                b.record(y, n, ms);
                y += n;
            }
        }
    }

    #[test]
    fn history_limited_probe_and_recovery_use_the_actual_slow_band() {
        let mut b = Bands::camera(128, 1024, false, false, false);
        b.start_group(128, false);
        let mut y = 0;
        for (ms, expected) in [(160., 16), (90., 8), (1., 16), (1., 32), (1., 56)] {
            let n = b.next(y, 128 - y);
            assert_eq!(n, expected);
            b.record(y, n, ms);
            y += n;
        }
        b.start_group(128, false);
        assert_eq!(b.next(0, 128), 2);
        b.record(0, 2, 120.);
        assert_eq!(b.next(2, 126), 2);
        assert_eq!(b.stage_capacity(64), 2);
        b.record(2, 2, 150.);
        assert_eq!(b.next(4, 124), 2);
        // Recovery is temporary. Once past the expensive region, a full
        // grant is still available even without a long streak of fast work.
        for y in (4..16).step_by(2) {
            b.record(y, 2, 10.);
        }
        assert!(b.next(24, 104) > 2);
        assert_eq!(b.stage_capacity(64), 64);
    }

    #[test]
    fn history_limited_trial_halves_the_grant_but_a_short_tail_does_not_reset_it() {
        let mut b = Bands::camera(128, 1024, false, false, false);
        b.history[..16].fill(2.);
        let n = b.next(0, 128);
        assert_eq!(n, 6);
        b.record(0, n, 120.);
        assert_eq!(b.next(6, 122), 3);
        assert_eq!(b.stage_capacity(64), 6);
        b.record(6, 3, 150.);
        assert_eq!(b.next(9, 119), 6);

        let mut tail = Bands::camera(128, 1024, false, false, false);
        tail.record(126, 2, 120.);
        assert_eq!(tail.next(0, 128), 8);
    }

    #[test]
    fn busy_desktop_can_finish_without_a_single_row_spiral() {
        let mut p = Pressure::default();
        let mut bands = Bands::camera(1080, 4320, true, false, false);
        for pass in 0..4 {
            let mut y = 0;
            let mut commands = 0;
            while y < 1080 {
                let n = bands.next(y, 1080 - y);
                let ms = if pass == 0 && y == 0 { 1508. } else { 115. };
                assert!(p.step(ms, LIMIT_MS).is_ok());
                assert!(n >= (1080 - y).min(2));
                assert!(n * 4320 <= 393216);
                bands.record(y, n, ms);
                y += n;
                commands += 1;
            }
            assert_eq!(y, 1080);
            assert!(commands < 240, "never stay at the trial width");
        }
    }

    #[test]
    fn a_failed_reduction_reverts_even_before_the_desktop_clears() {
        let mut bands = Bands::camera(1080, 1024, true, false, false);
        let start = bands.next(0, 1080);
        let mut y = 0;
        for ms in [40., 41., 38., 35., 11., 10., 9.] {
            let n = bands.next(y, 1080 - y);
            if ms == 41. {
                assert!(n < start);
            } else if ms <= 38. {
                assert!(n >= start);
            }
            bands.record(y, n, ms);
            y += n;
        }
        assert!(bands.next(0, 1080) >= start);
    }

    #[test]
    fn glass_probes_respect_the_tighter_target_and_the_live_queue_ceiling() {
        let mut g = Budget::guarded(65536, false);
        g.use_glass_target();
        let probe = g.after(65536, 2048, 65536, 5.);
        assert_eq!(probe, 32768);
        assert_eq!(g.after(probe, 2048, probe, 5.), 65536);
        g.restrict(16384);
        for _ in 0..32 {
            assert!(g.after(16384, 2048, 16384, 50.) <= 16384);
        }
    }

    #[test]
    fn slow_completion_keeps_the_remaining_work_but_uses_smaller_groups() {
        for (goal, elapsed) in [(LIMIT_MS, 193.86), (20., 27.), (12., 15.)] {
            let mut pressure = Pressure::default();
            let mut work = Budget::guarded(65536, true);
            let mut done = 0;
            let mut sizes = vec![];
            while done < 131072 {
                let n = work.paths(1).min(131072 - done);
                let ms = if done == 0 { elapsed } else { 2. };
                let slow = pressure.observe([1., 1. + ms / 1000.], goal).unwrap();
                assert_eq!(slow, done == 0);
                work.observe(n, ms);
                done += n;
                sizes.push(n);
            }
            assert_eq!(sizes, [65536, 32768, 32768]);
        }
    }

    #[test]
    fn bad_receipts_stop_before_any_more_submissions() {
        for bad in [
            Err("device removed".to_owned()),
            Err("command failed".to_owned()),
            Ok([0., 1.]),
            Ok([1., 1.]),
            Ok([1., 0.9]),
            Ok([1., f64::NAN]),
            Ok([f64::INFINITY, f64::INFINITY]),
        ] {
            let mut pressure = Pressure::default();
            let mut issued = 0;
            let result: Result<(), String> =
                [Ok([1., 1.11]), bad, Ok([2., 2.001])]
                    .into_iter()
                    .try_for_each(|receipt| {
                        issued += 1;
                        pressure.observe(receipt?, LIMIT_MS).map(|_| ())
                    });
            assert!(result.is_err());
            assert_eq!(issued, 2);
        }
    }

    #[test]
    fn only_the_exact_interactivity_callback_qualifies() {
        let marker = "kIOGPUCommandBufferCallbackErrorImpactingInteractivity";
        assert!(desktop_interruption(&format!("interrupted ({marker})")));
        for msg in [
            "timeout",
            "GPU hang",
            "device lost",
            "kIOGPUCommandBufferCallbackErrorHang",
            "kIOGPUCommandBufferCallbackErrorInnocentVictim",
        ] {
            assert!(!desktop_interruption(msg));
            if msg != "timeout" {
                assert!(!desktop_interruption(&format!("{marker} {msg}")));
            }
        }
        assert!(!desktop_interruption(&format!("{marker}Extra")));
    }

    #[test]
    fn pressure_yields_without_rejecting_completed_work() {
        for goal in [12., 20., 100.] {
            let mut p = Pressure::default();
            assert_eq!(p.step(goal, goal).unwrap(), Some(0));
            for ms in [125., 250., 500., 1508., 30_000.].into_iter().cycle().take(500) {
                assert_eq!(p.step(ms, goal).unwrap(), Some(2));
            }
            assert_eq!(p.step(4., goal).unwrap(), None);
            assert_eq!(p.step(500., goal).unwrap(), Some(0));
        }
        for ms in [f64::NAN, f64::INFINITY, -1., 0.] {
            assert!(Pressure::default().step(ms, 12.).is_err());
        }
    }

    #[test]
    fn only_costly_waves_grow_to_the_new_measured_budget() {
        let mut costly = Bands::camera(1024, 1024, true, true, false);
        assert_eq!(costly.target(), 24.);
        for expected in [16, 32, 64, 128, 256, 256] {
            assert_eq!(costly.next(0, 1024), expected);
            costly.record(0, expected, 2.);
        }
        costly.record(0, 256, 48.);
        assert!(costly.next(0, 1024) <= 128);

        let ordinary = Bands::camera(1024, 1024, true, false, false);
        assert_eq!(ordinary.target(), 16.);
        assert_eq!(ordinary.next(0, 1024), 32);
        assert_eq!(ordinary.rate.cap, 384 << 10);
        assert_eq!(Bands::camera(1024, 1024, false, true, false).target(), 12.);
    }

    #[test]
    fn optical_work_splits_lane_rows_without_losing_samples() {
        for (w, h, group) in [(1, 1, 2), (481, 79, 4), (1920, 1080, 4), (8192, 3, 1)] {
            let total = h * group;
            let capacity = Bands::optical_capacity(w, total);
            let mut bands = Bands::optical(total, w);
            let mut i = 0;
            while i < total {
                let n = bands.next(i, total - i);
                assert!(n >= 1 && n <= capacity && n * w <= 8192);
                if i == 0 {
                    assert!(n * w <= 2048.max(w));
                }
                bands.record(i, n, if i % 2 == 0 { 27. } else { 1. });
                i += n;
            }
            assert_eq!(i, total);
        }
    }

    #[test]
    fn feedback_does_not_grow_on_partial_or_invalid_samples() {
        let mut b = Budget::wave(false);
        let start = b.paths(100);
        b.observe(10, 0.02);
        assert_eq!(b.paths(100), start);
        b.observe(start, 3.);
        assert_eq!(b.paths(100), 2 * start);
        b.observe(2 * start, 90.);
        assert_eq!(b.paths(100), start);
        for bad in [0., -1., f64::NAN, f64::INFINITY] {
            b.observe(start, bad);
            assert_eq!(b.paths(100), 1 << 15);
        }
    }

    #[test]
    fn costly_rows_are_seen_in_advance_and_reset_on_a_new_frame() {
        let mut s = Bands::new(100, 1024, true, false, false);
        s.record(32, 8, 80.);
        for _ in 0..6 {
            s.record(0, 32, 2.);
        }
        assert!(s.next(26, 74) <= 10);
        assert!(Bands::new(100, 1024, true, false, false).next(26, 74) > 10);
    }

    #[test]
    fn whole_wide_rows_can_grow_but_short_tails_cannot() {
        let mut s = Bands::new(65, 9000, false, false, false);
        assert_eq!(s.next(0, 65), 1);
        s.record(0, 1, 1.);
        assert_eq!(s.next(1, 64), 2);
        s.record(64, 1, 0.1);
        assert_eq!(s.next(1, 64), 2);
        let mut f = Bands::camera(130, 8192, true, false, true);
        for _ in 0..6 {
            let rows = f.next(0, 130);
            f.record(0, rows, 0.5);
        }
        assert_eq!(f.next(0, 130), 32);
    }

    #[test]
    fn dense_packed_jobs_forget_sparse_camera_positions() {
        let mut b = Bands::new(1080, 4096, true, false, false);
        for _ in 0..5 {
            let rows = b.next(0, 1080);
            b.record(0, rows, 1.);
        }
        assert!(b.next(0, 1080) > 16);
        b.start_group(1088, true);
        assert_eq!(b.next(0, 1088), 16);
        assert_eq!(b.next(1081, 7), 7);
        b.record(0, 16, 80.);
        let limit = b.next(0, 1088);
        b.start_group(128, true);
        assert!(b.next(0, 128) <= limit);
    }

    #[test]
    fn strip_bounds_cover_ragged_frames_and_every_sample_group() {
        for (wave, costly, visibility) in [
            (true, false, false),
            (true, true, false),
            (false, false, false),
            (false, false, true),
        ] {
            for stride in [1, 141, 7680, 1 << 20] {
                let mut s = Bands::new(1081, stride, wave, costly, visibility);
                if stride > s.rate.cap as u32 {
                    assert!(s.check_row().is_err());
                    assert_eq!(s.next(0, 1081), 0);
                    continue;
                }
                s.check_row().unwrap();
                for _ in 0..3 {
                    let mut y = 0;
                    while y < 1081 {
                        let n = s.next(y, 1081 - y);
                        assert!(n >= 1 && n * stride <= s.rate.cap as u32);
                        s.record(y, n, n as f64 * if y < 330 { 0.05 } else { 2. });
                        y += n;
                    }
                    assert_eq!(y, 1081);
                }
            }
        }
    }
}
