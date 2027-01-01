use super::*;
use std::time::Instant;

/// Delivery controls for the native timeline writer. JSON events go to stderr:
/// stdout remains a single CLI result, including when restarted.
#[derive(Clone, Copy, Debug, Default)]
pub struct Delivery {
    pub json: bool,
    /// Permit an explicit GPU request to deliver an isolated failed frame on CPU.
    pub allow_cpu_fallback: bool,
}

/// Time a small, separate sample of the requested timeline. Nothing is sent to
/// the movie encoder or reused as production radiance or postprocess history.
#[allow(clippy::too_many_arguments)]
pub fn estimate_timeline(
    scene: &Scene,
    range: &VideoRange,
    width: u32,
    height: u32,
    mode: VideoMode,
    options: VideoOptions,
    device: RenderDevice,
    sampling: VideoSampling,
) -> Result<Estimate, String> {
    let VideoMode::PathTrace { samples, .. } = mode else {
        return Err("movie estimate requires --mp4-pathtrace".into());
    };
    if width == 0 || height == 0 || range.frames.is_empty() {
        return Err("invalid movie dimensions or range".into());
    }
    let first = *range.frames.start();
    let count = u64::from(*range.frames.end() - first) + 1;
    let device = sampling.device(device);
    let gpu = device.resolve() != RenderDevice::Cpu && crate::pathtracer::gpu_backend_available();
    let scale = ((width as f64 * height as f64) / if gpu { 960_000. } else { 160_000. })
        .sqrt()
        .max(1.);
    let w = ((width as f64 / scale) as u32).max(1);
    let h = ((height as f64 / scale) as u32).max(1);
    // Probe one representative interval, including its geometry update.
    let steps = if gpu && options.shutter > 1e-4 {
        options.gpu_steps(samples) as u32
    } else {
        1
    };
    let spp = samples.div_ceil(steps).clamp(1, 4);
    let eval = |t| neoblender_kernel::evaluate_frame(scene, t);
    // Match the initial acceleration structure to the first trace just
    // as in the full renderer. A one-frame pilot has no warm-up pass.
    let interval = options.shutter.min(1.) as f64 / steps as f64;
    let start = eval(
        first as f64
            + if gpu && options.shutter > 1e-4 {
                pose_offset(interval, 0, 1)
            } else {
                0.
            },
    );
    let mut probe = AnimSequenceRenderer::new_for_video(scene, &start, w, h, spp, false, false, false, false, device);
    probe.locked_seed = sampling.seed();
    if device == RenderDevice::Gpu && !probe.stats.used_gpu {
        return Err(probe
            .gpu_session_error
            .unwrap_or_else(|| "no GPU for movie estimate".into()));
    }
    let n = count.div_ceil(4).min(if gpu { 13 } else { 3 });
    // Spread measurements of the same pose over different passes, so a
    // momentary clock change or a busy desktop cannot distort an entire shot.
    let passes = if gpu && count >= 24 && samples >= 8 { 3 } else { 1 };
    let mut elapsed = Vec::new();
    // Discard a cold launch before estimating the cost profile. The measured
    // locations include both ends so that a late zoom changes the forecast.
    let warm = u64::from(n > 1);
    for j in 0..n * passes + warm {
        let bin = j.saturating_sub(warm) % n;
        let t = first as f64 + (bin * (count - 1) / (n - 1).max(1)) as f64;
        let frame = eval(t);
        let timer = Instant::now();
        if probe.stats.used_gpu {
            let (mut ends, poses) = if options.shutter > 1e-4 {
                gpu_shutter_poses(
                    t,
                    interval,
                    1,
                    &eval,
                    Some(&|at| neoblender_kernel::evaluate_camera_endpoint(scene, at)),
                )
            } else {
                (Vec::new(), Vec::new())
            };
            let end = ends.pop();
            probe.shutter_camera_ends = ends;
            probe.try_gpu_frame(scene, &frame, end.as_ref(), &poses, j as usize, false)?;
        } else {
            let poses = cpu_poses(
                &frame,
                None,
                Some(&eval),
                options.shutter as f64,
                options.pose_budget(true),
                spp,
            );
            probe.trace_exposure(scene, &frame, poses.map(std::borrow::Cow::Owned), j as usize);
        }
        if j >= warm {
            let work = width as f64 * height as f64 * samples as f64 / (w as f64 * h as f64 * spp as f64);
            elapsed.push(timer.elapsed().as_secs_f64().max(1e-6) * work);
        }
    }
    let costs = if passes == 3 {
        let n = n as usize;
        (0..n)
            .map(|i| {
                let mut group = [elapsed[i], elapsed[n + i], elapsed[2 * n + i]];
                group.sort_by(f64::total_cmp);
                group[1]
            })
            .collect()
    } else {
        elapsed
    };
    Ok(Estimate {
        count: count as usize,
        costs,
    })
}

/// Sparse time profile, in seconds per frame at evenly spaced scene times.
pub struct Estimate {
    count: usize,
    costs: Vec<f64>,
}

struct Forecast {
    seconds: f64,
    low: f64,
    high: f64,
}

impl Forecast {
    // Show the spread of observed rates as well as the 15% planning
    // tolerance. This is a range of scenarios, not a confidence interval.
    fn new(seconds: f64, low: f64, high: f64) -> Self {
        Self {
            seconds,
            low: seconds.min(low) / 1.15,
            high: seconds.max(high) / 0.85,
        }
    }
}

impl Estimate {
    pub fn seconds(&self) -> f64 {
        self.remaining(0)
    }

    pub(super) fn flat(count: usize, seconds: f64) -> Self {
        Self {
            count,
            costs: vec![seconds.max(1e-6)],
        }
    }

    fn cost(&self, i: usize) -> f64 {
        let x = i as f64 * (self.costs.len() - 1) as f64 / (self.count - 1).max(1) as f64;
        let a = self.costs[x.floor() as usize];
        a + (self.costs[x.ceil() as usize] - a) * x.fract()
    }

    // The pilot predicts relative cost, while delivered frames measure the
    // current backend speed. A sharp transition can start between probes:
    // avoid applying a drop twice, once in the measured rate and again in
    // the future cost curve. Ignore CPU substitutions without shifting time.
    fn forecast(&self, times: &[f64]) -> Forecast {
        let done = times.len();
        if done >= self.count {
            return Forecast::new(0., 0., 0.);
        }
        let remaining = self.remaining(done);
        let mut elapsed = Vec::with_capacity(60);
        let mut scales = Vec::with_capacity(60);
        let from = done.saturating_sub(60).max(usize::from(done > 3));
        for (k, &seconds) in times[from..].iter().enumerate() {
            if seconds > 0. {
                elapsed.push(seconds);
                scales.push(seconds / self.cost(from + k));
            }
        }
        if scales.is_empty() {
            return Forecast::new(remaining, remaining, remaining);
        }
        let i = scales.len().saturating_sub(5);
        let recent = median(&scales[i..]);
        let projected = recent * remaining;
        let seconds = if self.costs.len() == 1 {
            remaining * rate(&scales).unwrap_or(1.)
        } else {
            let typical = median(&scales);
            let shifted = scales[i..]
                .iter()
                .filter(|&&r| r < 0.85 * typical || r > 1.15 * typical)
                .count();
            let flat = median(&elapsed[i..]) * (self.count - done) as f64;
            if shifted < 3 {
                projected
            } else if recent < typical {
                // A newly cheaper pose has already arrived.
                flat
            } else {
                // Avoid projecting a short expensive passage over the
                // whole movie. Near the end the local rate matters more.
                let baseline = typical * remaining;
                let local = flat.clamp(baseline, projected);
                baseline + (local - baseline) * done as f64 / self.count as f64
            }
        };
        // Include both the fast/slow deciles and the current pace, even
        // when a cut has just moved that pace outside the historical band.
        scales.sort_by(f64::total_cmp);
        let trim = scales.len() / 10;
        Forecast::new(
            seconds,
            projected.min(remaining * scales[trim]),
            projected.max(remaining * scales[scales.len() - 1 - trim]),
        )
    }

    // Integrate the remaining piecewise-linear segments. Bounded by the
    // number of probes even for very long, lazily evaluated CPU timelines.
    fn remaining(&self, done: usize) -> f64 {
        if self.costs.len() == 1 {
            return self.costs[0] * (self.count - done) as f64;
        }
        let mut a = done;
        let mut total = 0.;
        for j in 1..self.costs.len() {
            let b = (j * (self.count - 1) / (self.costs.len() - 1)) + 1;
            if b > a {
                total += (b - a) as f64 * (self.cost(a) + self.cost(b - 1)) * 0.5;
                a = b;
            }
        }
        total
    }
}

pub(super) struct Progress {
    json: bool,
    first: u32,
    count: usize,
    last: Instant,
    times: Vec<f64>,
    estimate: Estimate,
}

impl Progress {
    pub fn new(json: bool, first: u32, count: usize, times: Vec<f64>, estimate: Estimate) -> Self {
        let resumed = times.len();
        let seconds = estimate.remaining(resumed);
        if json {
            eprintln!(
                "{}",
                serde_json::json!({"event":"video_start","total":count,"resumed":resumed,
                "first_frame":first,"eta_seconds":seconds,"probe_seconds":estimate.costs})
            );
        } else {
            eprintln!("Movie {count} frames · {resumed} resumed · estimated {seconds:.1}s remaining");
        }
        Self {
            json,
            first,
            count,
            last: Instant::now(),
            times,
            estimate,
        }
    }

    pub fn reset_clock(&mut self) {
        self.last = Instant::now();
    }

    pub fn seconds(&self) -> f64 {
        self.last.elapsed().as_secs_f64()
    }

    pub fn record(&mut self, done: usize, fallback: bool) {
        let seconds = self.seconds();
        self.reset_clock();
        self.times.push(if fallback { 0. } else { seconds });
        let Forecast {
            seconds: eta,
            low,
            high,
        } = self.estimate.forecast(&self.times);
        let frame = self.first + (done - 1) as u32;
        if self.json {
            eprintln!(
                "{}",
                serde_json::json!({"event":"video_frame","frame":frame,"done":done,"total":self.count,
                "frame_seconds":seconds,"eta_seconds":eta,"eta_min_seconds":low,"eta_max_seconds":high,
                "cpu_fallback":fallback})
            );
        } else {
            let label = if fallback { " · CPU fallback" } else { "" };
            eprintln!(
                "Frame {frame} · {done}/{} · {seconds:.2}s · {eta:.1}s remaining ({low:.1}–{high:.1}s){label}",
                self.count
            );
        }
    }
}

fn median(values: &[f64]) -> f64 {
    let mut sorted = values.to_vec();
    sorted.sort_by(f64::total_cmp);
    (sorted[(sorted.len() - 1) / 2] + sorted[sorted.len() / 2]) / 2.
}

// Discard cold start once warm. Limit the effect of a single long OS stall,
// then adapt to sustained cost changes over the latest completed frames.
pub(super) fn rate(times: &[f64]) -> Option<f64> {
    let times = if times.len() > 3 { &times[1..] } else { times };
    let recent = &times[times.len().saturating_sub(12)..];
    if recent.is_empty() {
        return None;
    }
    let mut sorted = recent.to_vec();
    sorted.sort_by(f64::total_cmp);
    let median = sorted[sorted.len() / 2];
    Some(recent.iter().map(|&t| t.min(median * 1.5)).sum::<f64>() / recent.len() as f64)
}

#[test]
fn eta_tracks_cost_changes_without_charging_a_stall_to_every_frame() {
    for count in [2, 9, 54, 90] {
        let profile = Estimate {
            count,
            costs: vec![1., 1.4, 2., 3., 3.1, 3., 2.5],
        };
        for i in 0..count {
            let exact = (i..count).map(|k| profile.cost(k)).sum::<f64>();
            assert!((profile.remaining(i) - exact).abs() < 1e-8);
        }
        assert_eq!(profile.remaining(count), 0.);
    }
    let costs = [9., 1., 1., 1., 1., 6., 1., 1.];
    assert!((rate(&costs).unwrap() - 1.).abs() < 0.15);
}

#[test]
fn forecast_handles_a_cost_drop_between_pilot_locations() {
    let profile = Estimate {
        count: 41,
        costs: vec![4., 4., 4., 4., 2., 2., 2., 2., 2.],
    };
    let mut elapsed = vec![4.; 11];
    elapsed.extend([2., 2., 2., 2., 2.]);
    // The cut happened several frames ahead of the interpolated probe.
    // A zero duration is the marker for a one-off CPU substitution.
    for i in 16..41 {
        let expected = 2. * (41 - i) as f64;
        assert!((profile.forecast(&elapsed).seconds / expected - 1.).abs() < 0.15);
        elapsed.push(if i == 22 { 0. } else { 2. });
    }
    let end = profile.forecast(&elapsed);
    assert_eq!((end.low, end.seconds, end.high), (0., 0., 0.));
}

#[test]
fn short_slowdown_widens_the_range_without_repricing_the_whole_movie() {
    let profile = Estimate {
        count: 80,
        costs: vec![2., 2., 2.],
    };
    let mut elapsed = vec![2.; 15];
    elapsed.extend([3., 3., 0., 3., 3.]); // One CPU frame has no GPU timing.
    let eta = profile.forecast(&elapsed);
    assert!((120.0..=138.0).contains(&eta.seconds));
    assert!(eta.low <= 120. && eta.high >= 180.);
    let unknown = profile.forecast(&[0., 0.]);
    assert_eq!(unknown.seconds, 156.);
}
