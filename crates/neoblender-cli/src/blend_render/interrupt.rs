//! Cooperative Windows console cancellation for one CLI project render.
//! Returning to Rust allows Scratch to close the writer pipe and reap Blender.
use std::sync::atomic::{AtomicBool, Ordering};

static STOP: AtomicBool = AtomicBool::new(false);

pub(super) extern "C" fn cancelled() -> i32 {
    i32::from(STOP.load(Ordering::Relaxed))
}

pub(super) fn check() -> Result<(), String> {
    if cancelled() != 0 {
        Err("render interrupted".to_string())
    } else {
        Ok(())
    }
}

#[link(name = "kernel32")]
unsafe extern "system" {
    fn SetConsoleCtrlHandler(handler: extern "system" fn(u32) -> i32, add: i32) -> i32;
}

extern "system" fn signal(event: u32) -> i32 {
    match event {
        // CTRL_C_EVENT and CTRL_BREAK_EVENT. Do no I/O on the console thread.
        0 | 1 => {
            STOP.store(true, Ordering::Relaxed);
            1
        }
        _ => 0,
    }
}

pub(super) struct Guard(bool);

pub(super) fn watch() -> Guard {
    STOP.store(false, Ordering::Relaxed);
    // A detached CLI has no console events and can still render normally.
    // SAFETY: the handler has static lifetime and only writes an atomic flag.
    Guard(unsafe { SetConsoleCtrlHandler(signal, 1) } != 0)
}

impl Drop for Guard {
    fn drop(&mut self) {
        if self.0 {
            // SAFETY: unregister only the handler installed for this command.
            unsafe {
                SetConsoleCtrlHandler(signal, 0);
            }
        }
    }
}
