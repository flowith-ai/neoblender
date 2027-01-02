//! The render thread may be inside a blocking Metal or Blender call.
//! Only store a number in the handler. The watcher owns shutdown, including
//! every layer and shutter reader. Never scan the output's other siblings.
use std::{
    collections::BTreeMap,
    fs, io,
    os::unix::fs::MetadataExt,
    path::{Path, PathBuf},
    process::{Child, Command},
    sync::{
        atomic::{AtomicI32, Ordering},
        Mutex,
    },
    thread,
    time::Duration,
};

struct Active {
    device: u64,
    inode: u64,
    child: Option<libc::pid_t>,
}

static ACTIVE: Mutex<BTreeMap<PathBuf, Active>> = Mutex::new(BTreeMap::new());
static INTERRUPTED: AtomicI32 = AtomicI32::new(0);
const SIGNALS: [i32; 3] = [libc::SIGINT, libc::SIGTERM, libc::SIGHUP];

extern "C" fn record(signal: i32) {
    INTERRUPTED.store(signal, Ordering::Release);
}

pub(super) fn created(dir: &Path) -> io::Result<()> {
    let meta = fs::symlink_metadata(dir)?;
    let entry = Active {
        device: meta.dev(),
        inode: meta.ino(),
        child: None,
    };
    ACTIVE.lock().unwrap().insert(dir.to_owned(), entry);
    Ok(())
}

pub(super) fn spawn(dir: &Path, cmd: &mut Command) -> io::Result<Child> {
    let mut active = ACTIVE.lock().unwrap();
    let reader = active.get_mut(dir).expect("registered project directory");
    let child = cmd.spawn()?;
    reader.child = Some(child.id() as libc::pid_t);
    Ok(child)
}

impl Active {
    fn remove(&self, dir: &Path) -> io::Result<()> {
        let meta = fs::symlink_metadata(dir)?;
        if meta.dev() != self.device || meta.ino() != self.inode || !meta.is_dir() {
            return Err(io::Error::other("project directory replaced"));
        }
        fs::remove_dir_all(dir)
    }
}

// Keep the child and directory registered through the normal Drop
// implementation. In particular, waiting for Blender must be interruptible.
pub(super) struct Retire<'a>(pub(super) &'a Path);

impl Drop for Retire<'_> {
    fn drop(&mut self) {
        ACTIVE.lock().unwrap().remove(self.0);
    }
}

fn cancel(signal: i32) -> ! {
    let active = ACTIVE.lock().unwrap_or_else(|e| e.into_inner());
    for pid in active.values().filter_map(|s| s.child) {
        // SAFETY: only a positive PID returned by our child spawn enters
        // the registry. WNOHANG returns zero only for a live child of this
        // process. It may have already been reaped by the render thread.
        unsafe {
            if libc::waitpid(pid, std::ptr::null_mut(), libc::WNOHANG) == 0 {
                libc::kill(pid, libc::SIGKILL);
                libc::waitpid(pid, std::ptr::null_mut(), 0);
            }
        }
    }
    for (path, entry) in active.iter() {
        if let Err(e) = entry.remove(path) {
            eprintln!("could not remove interrupted render {}: {e}", path.display());
        }
    }
    // SAFETY: all tracked children and scratch directories were dealt
    // with above. No process exit handlers may race the blocked thread.
    unsafe { libc::_exit(128 + signal) }
}

pub(super) struct Guard {
    thread: Option<thread::JoinHandle<()>>,
    saved: [libc::sighandler_t; 3],
}

pub(super) fn watch() -> io::Result<Guard> {
    let watcher = thread::Builder::new().name("blend-cancel".into()).spawn(|| loop {
        let signal = INTERRUPTED.load(Ordering::Acquire);
        if signal < 0 {
            break;
        }
        if signal != 0 {
            cancel(signal);
        }
        thread::park_timeout(Duration::from_millis(20));
    })?;
    // SAFETY: this is the standalone CLI command. The handler has the
    // C signal ABI, uses a lock-free atomic and owns no captured state.
    let saved = SIGNALS.map(|s| unsafe { libc::signal(s, record as *const () as libc::sighandler_t) });
    Ok(Guard {
        thread: Some(watcher),
        saved,
    })
}

impl Drop for Guard {
    fn drop(&mut self) {
        for (sig, handler) in SIGNALS.into_iter().zip(self.saved) {
            if handler != libc::SIG_ERR {
                // SAFETY: restore the handler saved by the same call above.
                unsafe { libc::signal(sig, handler) };
            }
        }
        let _ = INTERRUPTED.compare_exchange(0, -1, Ordering::AcqRel, Ordering::Acquire);
        if let Some(watcher) = self.thread.take() {
            watcher.thread().unpark();
            let _ = watcher.join();
        }
        INTERRUPTED.store(0, Ordering::Release);
    }
}
