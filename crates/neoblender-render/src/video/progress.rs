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
    let start = eval(first as f64);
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
                gpu_shutter_poses(t, options.shutter.min(1.) as f64 / steps as f64, 1, &eval)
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
    fn forecast(&self, times: &[f64]) -> f64 {
        let done = times.len();
        if done >= self.count {
            return 0.;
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
            return remaining;
        }
        if self.costs.len() == 1 {
            return remaining * rate(&scales).unwrap_or(1.);
        }
        let i = scales.len().saturating_sub(5);
        let recent = median(&scales[i..]);
        let typical = median(&scales);
        let projected = recent * remaining;
        let shifted = scales[i..]
            .iter()
            .filter(|&&r| r < 0.85 * typical || r > 1.15 * typical)
            .count();
        if shifted < 3 {
            return projected;
        }
        let flat = median(&elapsed[i..]) * (self.count - done) as f64;
        if recent < typical {
            // A newly cheaper pose has already arrived.
            flat
        } else {
            // A slowdown may be transient. Limit its projection to the two
            // measured rates rather than extrapolating an isolated peak.
            flat.clamp(typical * remaining, projected)
        }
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
        let eta = self.estimate.forecast(&self.times);
        let frame = self.first + (done - 1) as u32;
        if self.json {
            eprintln!(
                "{}",
                serde_json::json!({"event":"video_frame","frame":frame,"done":done,"total":self.count,
                "frame_seconds":seconds,"eta_seconds":eta,"cpu_fallback":fallback})
            );
        } else {
            let label = if fallback { " · CPU fallback" } else { "" };
            eprintln!(
                "Frame {frame} · {done}/{} · {seconds:.2}s · {eta:.1}s remaining{label}",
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
        assert!((profile.forecast(&elapsed) / expected - 1.).abs() < 0.15);
        elapsed.push(if i == 22 { 0. } else { 2. });
    }
    assert_eq!(profile.forecast(&elapsed), 0.);
}
