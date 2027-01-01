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
    faults: u64,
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

    fn finish(&self, job: Job, failed: bool) {
        let mut s = self.state.lock().unwrap_or_else(|e| e.into_inner());
        s.faults += u64::from(failed);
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
        let faults = self.state.lock().unwrap_or_else(|e| e.into_inner()).faults;
        #[cfg(test)]
        let faults = faults.wrapping_add(TEST_FAULTS.get());
        Epoch(faults)
    }
}

static WORK: Work = Work {
    state: Mutex::new(State {
        closing: false,
        workers: 0,
        producer: None,
        commands: 0,
        faults: 0,
    }),
    idle: Condvar::new(),
};

/// An operation spanning several queues cannot rely solely on the last
/// buffer reporting success. A fresh render may retry after a fault.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) struct Epoch(u64);

impl Epoch {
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
    failed: bool,
}

impl Worker {
    pub(crate) fn device_error(&mut self) {
        self.failed = true;
    }
}

pub(crate) fn worker() -> Result<Worker, String> {
    start(Job::Worker)?;
    Ok(Worker { failed: false })
}

impl Drop for Worker {
    fn drop(&mut self) {
        WORK.finish(Job::Worker, self.failed);
    }
}

type Command = ProtocolObject<dyn MTLCommandBuffer>;

block2::global_block! {
    static FINISHED = |ptr: NonNull<Command>| -> () {
        // SAFETY: Metal passes the live buffer to its completion handlers.
        let cb = unsafe { ptr.as_ref() };
        // A typed desktop interruption has its own checked rollback point.
        // Its submitter still has to validate or replay the failed command.
        let failed = cb.status() != MTLCommandBufferStatus::Completed && !crate::metal_budget::interrupted(cb);
        WORK.finish(Job::Command, failed);
    };
}

// Simulate only the host notification, on the test's own thread. Metal
// runs normal rendering commands and other concurrent tests see no fault.
#[cfg(test)]
thread_local! {
    static TEST_FAULTS: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
    pub(crate) static FAULT_ON_SUBMIT: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

pub(crate) fn commit(cb: &Command) -> Result<(), String> {
    start(Job::Command)?;
    // SAFETY: static, capture-free and thread safe. Installed before commit,
    // exactly once per admitted buffer, including on driver errors.
    unsafe { cb.addCompletedHandler(std::ptr::from_ref(&*FINISHED).cast_mut()) };
    cb.commit();
    #[cfg(test)]
    if FAULT_ON_SUBMIT.replace(false) {
        TEST_FAULTS.set(TEST_FAULTS.get() + 1);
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
            work.finish(Job::Command, true);
            assert!(!closing.is_finished());
            work.finish(Job::Command, false);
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
                work.finish(Job::Command, false);
            });
            assert_eq!(rx.recv().unwrap(), "started");
            work.finish(Job::Command, false);
            assert_eq!(
                rx.recv_timeout(std::time::Duration::from_millis(20)),
                Err(mpsc::RecvTimeoutError::Timeout)
            );
            work.finish(Job::Command, false);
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
        work.finish(Job::Command, true);
        work.finish(Job::Command, false);
        work.wait(false);
        assert!(frame.check_in(&work).is_err());
        let retry = work.epoch();
        work.start(Job::Command).unwrap();
        work.finish(Job::Command, false);
        retry.check_in(&work).unwrap();
    }
}
