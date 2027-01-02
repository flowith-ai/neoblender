//! Process boundary for NeoBlender's own Metal queues. A fence on the
//! tracing queue alone misses animation, post, independent scene builds
//! and OIDN. Account at submission, not when the owner remembers to wait.
use objc2::runtime::ProtocolObject;
use objc2_metal::{MTLCommandBuffer, MTLCommandBufferStatus};
use std::ptr::NonNull;
use std::sync::{Condvar, Mutex, OnceLock};
use std::thread::{self, ThreadId};

#[derive(Clone, Copy, PartialEq)]
enum Job {
    Worker,
    Command,
}

#[derive(Default)]
struct State {
    closing: bool,
    workers: usize,
    producer: Option<ThreadId>,
    commands: usize,
    epoch: Epoch,
}

#[derive(Default)]
struct Work {
    state: Mutex<State>,
    idle: Condvar,
}

impl Work {
    fn start(&self, job: Job) -> Result<(), String> {
        // A per-render command budget doesn't bound a shared queue if
        // independent callers all fill it at once. Keep one producer's
        // pipeline intact, including its event signals, but don't admit
        // another until those commands have retired. Never hold the mutex
        // during commit, completion waits, rendering or data transfers.
        let producer = (job == Job::Command).then(|| thread::current().id());
        let mut s = self.state.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(id) = producer {
            while !s.closing && s.producer.is_some_and(|active| active != id) {
                s = self.idle.wait(s).unwrap_or_else(|e| e.into_inner());
            }
        }
        if s.closing {
            return Err("Metal renderer is shutting down".into());
        }
        if producer.is_some() {
            s.producer = producer;
            s.commands += 1;
        } else {
            s.workers += 1;
        }
        Ok(())
    }

    fn finish(&self, job: Job, outcome: Outcome) {
        let mut s = self.state.lock().unwrap_or_else(|e| e.into_inner());
        s.epoch.record(outcome);
        match job {
            Job::Worker => s.workers -= 1,
            Job::Command => s.commands -= 1,
        }
        if s.commands == 0 {
            s.producer = None;
            self.idle.notify_all();
        }
    }

    fn wait(&self, close: bool) {
        let mut s = self.state.lock().unwrap_or_else(|e| e.into_inner());
        if close {
            s.closing = true;
            self.idle.notify_all();
        }
        while s.commands != 0 || s.workers != 0 {
            s = self.idle.wait(s).unwrap_or_else(|e| e.into_inner());
        }
    }

    fn epoch(&self) -> Epoch {
        let epoch = self.state.lock().unwrap_or_else(|e| e.into_inner()).epoch;
        #[cfg(test)]
        let epoch = Epoch {
            faults: epoch.faults.wrapping_add(TEST_EPOCH.get().faults),
            resets: epoch.resets.wrapping_add(TEST_EPOCH.get().resets),
        };
        epoch
    }
}

static WORK: Work = Work {
    state: Mutex::new(State {
        closing: false,
        workers: 0,
        producer: None,
        commands: 0,
        epoch: Epoch { faults: 0, resets: 0 },
    }),
    idle: Condvar::new(),
};

/// An operation spanning several queues cannot rely solely on the last
/// buffer reporting success. A fresh render may retry after a fault.
#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct Epoch {
    faults: u64,
    resets: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Outcome {
    Complete,
    Failed,
    Reset,
}

impl Epoch {
    fn record(&mut self, outcome: Outcome) {
        self.faults = self.faults.wrapping_add(u64::from(outcome != Outcome::Complete));
        self.resets = self.resets.wrapping_add(u64::from(outcome == Outcome::Reset));
    }

    pub(crate) fn reset(self) -> bool {
        self.resets != Self::current().resets
    }

    pub(crate) fn current() -> Self {
        WORK.epoch()
    }

    pub(crate) fn check(self) -> Result<(), String> {
        self.check_in(&WORK)
    }

    fn check_in(self, work: &Work) -> Result<(), String> {
        if self != work.epoch() {
            return Err("Metal command failed during rendering, discarding GPU output".into());
        }
        Ok(())
    }
}

extern "C" fn at_exit() {
    shutdown();
}

fn start(job: Job) -> Result<(), String> {
    // Also covers libtest, examples and library clients returning from main.
    static REGISTERED: OnceLock<bool> = OnceLock::new();
    // SAFETY: a process-lifetime C function accessing only static state.
    if !REGISTERED.get_or_init(|| unsafe { libc::atexit(at_exit) == 0 }) {
        return Err("cannot install Metal shutdown handler".into());
    }
    WORK.start(job)
}

/// Register *before* spawning a worker. For third-party synchronous APIs
/// hold this guard through their own fence and error/readback checks.
pub(crate) struct Worker {
    outcome: Outcome,
}

impl Worker {
    pub(crate) fn device_error(&mut self, message: &str) {
        self.outcome = if reset_description(message) {
            Outcome::Reset
        } else {
            Outcome::Failed
        };
    }
}

pub(crate) fn worker() -> Result<Worker, String> {
    start(Job::Worker)?;
    Ok(Worker {
        outcome: Outcome::Complete,
    })
}

impl Drop for Worker {
    fn drop(&mut self) {
        WORK.finish(Job::Worker, self.outcome);
    }
}

type Command = ProtocolObject<dyn MTLCommandBuffer>;

// Apple reports both the faulting process and innocent victims through
// command buffer errors. Some drivers use Internal for all three callbacks
// (including ordinary desktop interruptions). Never infer a reset from
// elapsed time, an output path, or a render/encoder error string.
fn reset_description(message: &str) -> bool {
    message
        .split(|c: char| !c.is_ascii_alphanumeric() && c != '_')
        .any(|part| {
            matches!(
                part,
                "kIOGPUCommandBufferCallbackErrorHang"
                    | "kIOGPUCommandBufferCallbackErrorInnocentVictim"
                    | "kIOGPUCommandBufferCallbackErrorTimeout"
            )
        })
        || {
            let text = message.to_ascii_lowercase();
            [
                "device lost",
                "device removed",
                "gpu hang",
                "gpu reset",
                "device was reset",
            ]
            .iter()
            .any(|what| text.contains(what))
        }
}

// A failed OIDN device or filter setup can return before a plan exists.
// Keep ordinary availability failures eligible for the usual fallback.
pub(crate) fn setup_error(message: &str) {
    if reset_description(message) {
        let mut state = WORK.state.lock().unwrap_or_else(|e| e.into_inner());
        state.epoch.record(Outcome::Reset);
    }
}

fn command_outcome(cb: &Command) -> Outcome {
    use objc2_metal::MTLCommandBufferError as Code;
    if cb.status() == MTLCommandBufferStatus::Completed || crate::metal_budget::interrupted(cb) {
        return Outcome::Complete;
    }
    if let Some(error) = cb.error() {
        // SAFETY: Metal owns the error domain for the life of the process.
        let metal = unsafe { objc2_metal::MTLCommandBufferErrorDomain };
        if &*error.domain() == metal
            && (matches!(Code(error.code() as usize), Code::Timeout | Code::DeviceRemoved)
                || reset_description(&error.localizedDescription().to_string()))
        {
            return Outcome::Reset;
        }
    }
    Outcome::Failed
}

block2::global_block! {
    static FINISHED = |ptr: NonNull<Command>| -> () {
        // SAFETY: Metal passes the live buffer to its completion handlers.
        let cb = unsafe { ptr.as_ref() };
        // A typed desktop interruption has its own checked rollback point.
        // Its submitter still has to validate or replay the failed command.
        WORK.finish(Job::Command, command_outcome(cb));
    };
}

// Simulate only the host notification, on the test's own thread. Metal
// runs normal rendering commands and other concurrent tests see no fault.
#[cfg(test)]
thread_local! {
    static TEST_EPOCH: std::cell::Cell<Epoch> = const { std::cell::Cell::new(Epoch { faults: 0, resets: 0 }) };
    pub(crate) static RESET_ON_SUBMIT: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    pub(crate) static FAULT_ON_SUBMIT: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

#[cfg(test)]
fn simulate(outcome: Outcome) {
    let mut epoch = TEST_EPOCH.get();
    epoch.record(outcome);
    TEST_EPOCH.set(epoch);
}

pub(crate) fn commit(cb: &Command) -> Result<(), String> {
    start(Job::Command)?;
    // SAFETY: static, capture-free and thread safe. Installed before commit,
    // exactly once per admitted buffer, including on driver errors.
    unsafe { cb.addCompletedHandler(std::ptr::from_ref(&*FINISHED).cast_mut()) };
    cb.commit();
    #[cfg(test)]
    if RESET_ON_SUBMIT.replace(false) {
        simulate(Outcome::Reset);
    } else if FAULT_ON_SUBMIT.replace(false) {
        simulate(Outcome::Failed);
    }
    Ok(())
}

pub(crate) fn checked_rgb(pixels: Vec<[f32; 3]>) -> Result<Vec<[f32; 3]>, String> {
    // Keep the common case vectorizable even on 4K films.
    let finite = pixels.as_flattened().iter().fold(true, |ok, v| ok & v.is_finite());
    if !finite {
        return Err("Metal denoiser returned non-finite pixels".into());
    }
    Ok(pixels)
}

/// Retry a self-contained CLI layer once on a *typed* device reset. The
/// caller must allocate new scratch, film, guides and motion state for each
/// call. A successful last command alone does not validate other queues.
pub fn project_layer<T>(mut render: impl FnMut(bool) -> Result<T, String>) -> Result<T, String> {
    crate::recovery::run(true, "project layer rendering", false, |attempt| {
        let result = render(attempt.retrying);
        // No renderer workers or buffers are held across attempts. Retire
        // late completion notifications before accepting even a successful film.
        drain();
        let layer = result?;
        attempt.check()?;
        Ok(layer)
    })
}

/// Wait between serial daemon requests before restoring the environment.
pub fn drain() {
    WORK.wait(false);
}

/// Stop accepting submissions and wait for all admitted work. Idempotent.
/// Call from a normal thread, never from an asynchronous signal handler.
pub fn shutdown() {
    WORK.wait(true);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn project_reset_discards_all_planes_and_starts_a_fresh_exposure() {
        let mut tries = 0;
        let film = project_layer(|retry| {
            tries += 1;
            assert_eq!(retry, tries == 2);
            let mut layer = [[0u32; 6]; 9];
            for sample in 1..=5 {
                for (pixel, channels) in layer.iter_mut().enumerate() {
                    for (pass, value) in channels.iter_mut().enumerate() {
                        *value += (pixel + pass + sample) as u32;
                    }
                }
                if !retry && sample == 3 {
                    // Even a successful return with a half-written film must
                    // be rejected when the completion handler observed reset.
                    simulate(Outcome::Reset);
                    return Ok(layer);
                }
            }
            Ok(layer)
        })
        .unwrap();
        assert_eq!(tries, 2);
        for (i, pixel) in film.iter().enumerate() {
            for (p, &value) in pixel.iter().enumerate() {
                assert_eq!(value, (5 * (i + p) + 15) as u32);
            }
        }
        let mut failed = 0;
        assert!(project_layer::<()>(|_| {
            failed += 1;
            simulate(Outcome::Reset);
            Err("partial write".into())
        })
        .is_err());
        assert_eq!(failed, 2);
        assert_eq!(
            project_layer::<()>(|retry| {
                assert!(!retry);
                Err("Caused GPU Hang Error".into())
            })
            .unwrap_err(),
            "Caused GPU Hang Error"
        );
    }

    #[test]
    fn reset_replays_once_and_ignores_unrelated_failures() {
        for event in [
            "Caused GPU Hang Error (00000003:kIOGPUCommandBufferCallbackErrorHang)",
            "kIOGPUCommandBufferCallbackErrorInnocentVictim",
            "OIDN Metal: device lost",
        ] {
            assert!(reset_description(event));
        }
        for event in [
            "kIOGPUCommandBufferCallbackErrorImpactingInteractivity",
            "out of memory",
            "bad argument",
        ] {
            assert!(!reset_description(event));
        }
        let mut calls = 0;
        let error = crate::recovery::run(true, "still rendering", false, |attempt| {
            assert_eq!(attempt.retrying, calls == 1);
            calls += 1;
            simulate(Outcome::Reset);
            attempt.check()
        })
        .unwrap_err();
        assert_eq!(calls, 2);
        assert!(
            error.contains("macOS reset the GPU") && error.contains("run the render again"),
            "{error}"
        );

        let mut calls = 0;
        let error: Result<(), _> = crate::recovery::run(true, "still rendering", false, |_| {
            calls += 1;
            simulate(Outcome::Failed);
            // Even a filename containing a driver message cannot trigger the retry.
            Err("cannot write gpu hang.png".to_string())
        });
        assert_eq!(calls, 1);
        assert_eq!(error.unwrap_err(), "cannot write gpu hang.png");
    }

    #[test]
    fn shutdown_rejects_late_submissions_and_waits_for_every_owner() {
        let work = Work::default();
        work.start(Job::Command).unwrap();
        work.start(Job::Command).unwrap();
        std::thread::scope(|scope| {
            let closing = scope.spawn(|| work.wait(true));
            while !work.state.lock().unwrap().closing {
                std::thread::yield_now();
            }
            assert!(work.start(Job::Command).is_err());
            work.finish(Job::Command, Outcome::Failed);
            assert!(!closing.is_finished());
            work.finish(Job::Command, Outcome::Complete);
            closing.join().unwrap();
        });
        work.wait(true);
        assert!(work.start(Job::Command).is_err());
    }

    #[test]
    fn one_producer_can_pipeline_but_the_next_waits_for_the_whole_burst() {
        use std::sync::mpsc;
        let work = Work::default();
        work.start(Job::Command).unwrap();
        work.start(Job::Command).unwrap();
        let (tx, rx) = mpsc::channel();
        std::thread::scope(|scope| {
            scope.spawn(|| {
                tx.send("started").unwrap();
                work.start(Job::Command).unwrap();
                tx.send("admitted").unwrap();
                work.finish(Job::Command, Outcome::Complete);
            });
            assert_eq!(rx.recv().unwrap(), "started");
            work.finish(Job::Command, Outcome::Complete);
            assert_eq!(
                rx.recv_timeout(std::time::Duration::from_millis(20)),
                Err(mpsc::RecvTimeoutError::Timeout)
            );
            work.finish(Job::Command, Outcome::Complete);
            assert_eq!(rx.recv().unwrap(), "admitted");
        });
        work.wait(false);
    }

    #[test]
    fn process_exit_includes_work_admitted_before_worker_start() {
        // Run in isolation: closing the process-wide gate is irreversible.
        // A host-only stand-in for the background OIDN worker also covers
        // machines without Metal hardware. No GPU commands are submitted.
        const CHILD: &str = "NB_TEST_METAL_EXIT_CHILD";
        if std::env::var_os(CHILD).is_some() {
            let owner = worker().unwrap();
            std::thread::spawn(move || {
                while !WORK.state.lock().unwrap().closing {
                    std::thread::yield_now();
                }
                println!("owner retired");
                drop(owner);
            });
            std::process::exit(17);
        }
        let child = std::process::Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "metal_work::tests::process_exit_includes_work_admitted_before_worker_start",
                "--nocapture",
            ])
            .env(CHILD, "1")
            .output()
            .unwrap();
        assert_eq!(child.status.code(), Some(17));
        assert!(String::from_utf8_lossy(&child.stdout).contains("owner retired"));
    }

    #[test]
    fn invalid_denoiser_values_never_reach_tonemapping() {
        assert!(checked_rgb(vec![[0., 1., 8.]]).is_ok());
        for invalid in [f32::INFINITY, f32::NEG_INFINITY, f32::NAN] {
            assert!(checked_rgb(vec![[1., 1., 1.], [1., invalid, 0.]]).is_err());
        }
    }

    #[test]
    fn failed_producer_invalidates_successful_consumer_but_not_a_new_render() {
        let work = Work::default();
        let frame = work.epoch();
        work.start(Job::Command).unwrap();
        work.start(Job::Command).unwrap();
        work.finish(Job::Command, Outcome::Failed);
        work.finish(Job::Command, Outcome::Complete);
        work.wait(false);
        assert!(frame.check_in(&work).is_err());
        let retry = work.epoch();
        work.start(Job::Command).unwrap();
        work.finish(Job::Command, Outcome::Complete);
        retry.check_in(&work).unwrap();
    }
}
