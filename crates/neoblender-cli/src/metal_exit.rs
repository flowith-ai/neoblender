//! Standalone CLI only. Embedders own their signal dispositions.
use std::io::{self, Read};
use std::os::fd::{AsRawFd, IntoRawFd};
use std::os::unix::net::UnixStream;
use std::sync::atomic::{AtomicI32, Ordering};

static WRITE_FD: AtomicI32 = AtomicI32::new(-1);
static SIGNAL: AtomicI32 = AtomicI32::new(0);

extern "C" fn interrupt(sig: libc::c_int) {
    // Signal context: no allocation, locks, unwinding, logging or Metal.
    // The reader is a normal thread. A full socket already has a wakeup.
    unsafe {
        let errno = *libc::__error();
        SIGNAL.store(sig, Ordering::Release);
        let fd = WRITE_FD.load(Ordering::Acquire);
        while libc::write(fd, (&sig as *const libc::c_int).cast(), 1) < 0 && *libc::__error() == libc::EINTR {}
        *libc::__error() = errno;
    }
}

pub(super) fn install() -> io::Result<()> {
    // UnixStream::pair creates close-on-exec descriptors. Never let a
    // Blender or ffmpeg child keep the notification channel open.
    let (mut reader, writer) = UnixStream::pair()?;
    writer.set_nonblocking(true)?;
    WRITE_FD.store(writer.as_raw_fd(), Ordering::Release);
    std::thread::Builder::new()
        .name("metal-shutdown".into())
        .spawn(move || {
            if reader.read_exact(&mut [0]).is_ok() {
                shutdown();
            }
        })?;
    // The handler needs this descriptor for the entire process lifetime.
    let _ = writer.into_raw_fd();
    for sig in [libc::SIGINT, libc::SIGTERM] {
        // SAFETY: only replace default actions. In particular don't change
        // signals ignored by the caller when launching a background job.
        unsafe {
            let mut action: libc::sigaction = std::mem::zeroed();
            if libc::sigaction(sig, std::ptr::null(), &mut action) != 0 {
                return Err(io::Error::last_os_error());
            }
            if action.sa_sigaction == libc::SIG_DFL {
                action.sa_sigaction = interrupt as *const () as libc::sighandler_t;
                action.sa_flags = libc::SA_RESTART;
                libc::sigemptyset(&mut action.sa_mask);
                if libc::sigaction(sig, &action, std::ptr::null_mut()) != 0 {
                    return Err(io::Error::last_os_error());
                }
            }
        }
    }
    Ok(())
}

pub(super) fn shutdown() {
    neoblender_render::metal_work::shutdown();
    let sig = SIGNAL.load(Ordering::Acquire);
    if sig != 0 {
        // Never run foreign exit hooks concurrently with the interrupted
        // render. The ordinary main path may also be here after an error.
        unsafe { libc::_exit(128 + sig) };
    }
}
