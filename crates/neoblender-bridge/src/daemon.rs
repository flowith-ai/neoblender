//! Discovery and cold-start coordination for the Unix Blender worker.
use super::BlenderBridge;
use std::fs::{self, File, OpenOptions};
use std::hash::{BuildHasher, Hash, Hasher};
use std::io::{self, ErrorKind};
use std::os::unix::fs::{DirBuilderExt, FileTypeExt, MetadataExt, OpenOptionsExt};
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

fn executable(path: &Path, h: &mut impl Hasher) -> io::Result<()> {
    // Keep the invocation path too: two venvs can symlink the same interpreter.
    std::path::absolute(path)?.hash(h);
    let m = path.metadata()?;
    (
        m.dev(),
        m.ino(),
        m.size(),
        m.mtime(),
        m.mtime_nsec(),
        m.ctime(),
        m.ctime_nsec(),
    )
        .hash(h);
    Ok(())
}

// A running CLI (including an MCP server) belongs to its original build even
// if an upgrade later replaces the executable on disk.
fn build_id() -> io::Result<u64> {
    static BUILD: OnceLock<u64> = OnceLock::new();
    if let Some(&id) = BUILD.get() {
        return Ok(id);
    }
    let mut h = foldhash::fast::FixedState::default().build_hasher();
    env!("CARGO_PKG_VERSION").hash(&mut h);
    executable(&std::env::current_exe()?, &mut h)?;
    Ok(*BUILD.get_or_init(|| h.finish()))
}

pub(super) fn socket_path(dir: &Path, runtime: &Path, bpy: bool) -> io::Result<PathBuf> {
    let mut h = foldhash::fast::FixedState::with_seed(build_id()?).build_hasher();
    executable(runtime, &mut h)?;
    bpy.hash(&mut h);
    // Homebrew's blender can be a shell wrapper unchanged by an in-place app update.
    #[cfg(target_os = "macos")]
    if runtime == Path::new("/opt/homebrew/bin/blender") {
        let app = Path::new("/Applications/Blender.app/Contents/MacOS/Blender");
        if app.is_file() {
            executable(app, &mut h)?;
        }
    }

    // A checkout can change without rebuilding (even within one timestamp tick).
    dir.hash(&mut h);
    // These are the worker and the modules it imports. compat.py runs separately
    // in the native bpy adapter, and tests never run in a resident process.
    for name in ["worker.py", "compiler.py", "inspector.py"] {
        let path = dir.join(name);
        match fs::read(path) {
            Ok(bytes) => bytes.hash(&mut h),
            Err(e) if e.kind() == io::ErrorKind::NotFound => name.hash(&mut h),
            Err(e) => return Err(e),
        }
    }
    let uid = unsafe { libc::geteuid() };
    // Keep sun_path short even under macOS' per-user TMPDIR.
    let tmp = std::path::absolute(std::env::temp_dir())?;
    let name = format!("nbb-{uid}/{:016x}.sock", h.finish());
    let path = tmp.join(&name);
    if path.as_os_str().len() > super::SOCKET_LIMIT || tmp.components().any(|c| c == std::path::Component::ParentDir) {
        return Ok(tmp.canonicalize()?.join(name));
    }
    Ok(path)
}

impl BlenderBridge {
    pub(super) fn prepare_parent(&self) -> io::Result<()> {
        let Some(parent) = self.socket_path.parent() else {
            return Ok(());
        };
        if !self.managed {
            return fs::create_dir_all(parent);
        }
        // The worker accepts arbitrary bpy scripts. Never share a namespace with other users.
        let m = match parent.symlink_metadata() {
            Err(e) if e.kind() == ErrorKind::NotFound => {
                fs::DirBuilder::new().recursive(true).mode(0o700).create(parent)?;
                parent.symlink_metadata()?
            }
            result => result?,
        };
        if !m.is_dir() || m.uid() != unsafe { libc::geteuid() } || m.mode() & 0o077 != 0 {
            return Err(io::Error::new(
                ErrorKind::PermissionDenied,
                "unsafe Blender worker directory",
            ));
        }
        Ok(())
    }

    /// A connected but busy worker is live even if it cannot answer a ping for minutes.
    pub(super) fn listening(&self) -> io::Result<bool> {
        if !self.socket_path.try_exists()? {
            return Ok(false);
        }
        match UnixStream::connect(&self.socket_path) {
            Ok(_) => Ok(true),
            Err(e) if matches!(e.kind(), ErrorKind::NotFound | ErrorKind::ConnectionRefused) => Ok(false),
            Err(e) => Err(e),
        }
    }

    /// Only the cold path waits. Keep the lock file (and thus its inode) across generations.
    /// The OS drops the lock even if the starter dies.
    pub(super) fn startup_lock(&self) -> io::Result<Option<File>> {
        self.prepare_parent()?;
        if self.listening()? {
            return Ok(None);
        }
        let lock = OpenOptions::new()
            .create(true)
            .truncate(false)
            .write(true)
            .mode(0o600)
            .custom_flags(libc::O_NOFOLLOW)
            .open(self.socket_path.with_added_extension("lock"))?;
        lock.lock()?;
        if self.listening()? {
            return Ok(None);
        }
        match self.socket_path.symlink_metadata() {
            Ok(m) if m.file_type().is_socket() => fs::remove_file(&self.socket_path)?,
            Ok(_) => return Err(io::Error::new(ErrorKind::AlreadyExists, "not a socket")),
            Err(e) if e.kind() == ErrorKind::NotFound => {}
            Err(e) => return Err(e),
        }
        Ok(Some(lock))
    }
}
