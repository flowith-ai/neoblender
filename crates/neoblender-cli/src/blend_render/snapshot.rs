//! Bounded, data-only cache of validated Blender exports. Every hit is
//! restored into a new private scratch directory and traced normally.
//! Never execute code, read arbitrary file names or restore renderer state
//! from an entry. Failure to verify an input always falls back to Blender.
#[path = "snapshot_blocks.rs"]
mod blocks;
#[path = "snapshot_space.rs"]
mod space;

use crate::fetch::sha256::{hex, Sha256};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::{
    collections::BTreeMap,
    env,
    fs::{self, File},
    io::{self, Read},
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

const DEFAULT_MIB: u64 = 4096;
const OWNER: &[u8] = b"NeoBlender evaluated scene v1\n";
const MAX_MANIFEST: u64 = 16 << 20;
const CHUNK: usize = 4 << 20;

fn ensure(ok: bool) -> io::Result<()> {
    if ok {
        Ok(())
    } else {
        Err(io::ErrorKind::InvalidData.into())
    }
}

fn digest(bytes: &[u8]) -> [u8; 32] {
    #[cfg(target_os = "macos")]
    if let Ok(len) = u32::try_from(bytes.len()) {
        unsafe extern "C" {
            fn CC_SHA256(input: *const u8, len: u32, digest: *mut u8) -> *mut u8;
        }
        let mut out = [0; 32];
        // SAFETY: CommonCrypto reads exactly len bytes during this call
        // and writes one SHA-256 digest into the fixed-size output.
        if !unsafe { CC_SHA256(bytes.as_ptr(), len, out.as_mut_ptr()) }.is_null() {
            return out;
        }
    }
    let mut hasher = Sha256::new();
    hasher.update(bytes);
    hasher.finish()
}

// Hash a framed sequence of fixed-size digests. Avoid mapping mutable
// source files (a concurrent truncation must not terminate the renderer).
pub(super) fn content(path: &Path, buf: &mut [u8]) -> io::Result<String> {
    let mut f = File::open(path)?;
    let mut remaining = f.metadata()?.len();
    let mut root = Sha256::new();
    root.update(&remaining.to_le_bytes());
    while remaining > 0 {
        let n = remaining.min(buf.len() as u64) as usize;
        f.read_exact(&mut buf[..n])?;
        root.update(&digest(&buf[..n]));
        remaining -= n as u64;
    }
    ensure(f.read(&mut [0; 1])? == 0)?;
    Ok(hex(&root.finish()))
}

#[derive(Serialize, Deserialize, PartialEq, Debug)]
struct Identity {
    target: PathBuf,
    size: u64,
    modified: u64,
    #[cfg(unix)]
    change: (u64, u64, i64, i64),
    #[cfg(windows)]
    created: u64,
}

fn identity(path: &Path) -> io::Result<Identity> {
    #[cfg(unix)]
    use std::os::unix::fs::MetadataExt;
    #[cfg(windows)]
    use std::os::windows::fs::MetadataExt;
    ensure(path.is_absolute())?;
    let meta = fs::metadata(path)?;
    ensure(meta.is_file())?;
    let ns = meta
        .modified()?
        .duration_since(UNIX_EPOCH)
        .map_err(io::Error::other)?
        .as_nanos();
    Ok(Identity {
        target: path.canonicalize()?,
        size: meta.len(),
        modified: ns.try_into().map_err(io::Error::other)?,
        #[cfg(unix)]
        change: (meta.dev(), meta.ino(), meta.ctime(), meta.ctime_nsec()),
        #[cfg(windows)]
        created: meta.creation_time(),
    })
}

#[derive(Serialize, Deserialize, PartialEq, Debug)]
struct Stamp {
    id: Identity,
    hash: String,
}

fn stamp(path: &Path, buf: &mut [u8]) -> io::Result<Stamp> {
    let id = identity(path)?;
    let hash = content(path, buf)?;
    ensure(identity(path)? == id)?;
    Ok(Stamp { id, hash })
}

#[derive(Serialize, Deserialize)]
struct Manifest {
    key: String,
    // None only when Blender did not consult the sample count at export.
    shutter_samples: Option<u64>,
    version: Vec<u32>,
    build: String,
    sources: BTreeMap<PathBuf, Stamp>,
    missing: Vec<PathBuf>,
    streams: BTreeMap<String, String>,
    packed: BTreeMap<String, u64>,
    post: Option<(String, String)>,
}

fn plain(path: &Path) -> io::Result<u64> {
    let meta = path.symlink_metadata()?;
    ensure(meta.is_file())?;
    Ok(meta.len())
}

fn read_manifest(path: &Path) -> io::Result<Manifest> {
    let file = path.join("manifest.json");
    ensure(plain(&file)? <= MAX_MANIFEST)?;
    let bytes = fs::read(file)?;
    let check = path.join("manifest.sha256");
    ensure(plain(&check)? == 64 && fs::read_to_string(check)? == hex(&digest(&bytes)))?;
    Ok(serde_json::from_slice(&bytes)?)
}

// Only renderer data. In particular never accept a Python, source, log,
// output, dylib, path component or command-control file from the cache.
fn stream(name: &str) -> bool {
    let numbered = |prefix: &str, suffix: &str| {
        name.strip_prefix(prefix)
            .and_then(|s| s.strip_suffix(suffix))
            .is_some_and(|id| !id.is_empty() && id.bytes().all(|v| v.is_ascii_digit()))
    };
    matches!(
        name,
        "summary.json"
            | "native.json"
            | "shutter-cache"
            | "arcs.bin"
            | "channels.bin"
            | "corners.bin"
            | "instances.bin"
            | "points.bin"
            | "roots.bin"
            | "world.rgb"
            | "camera-world.rgb"
    ) || numbered("node", ".rgba")
        || numbered("attr", ".rgba")
        || numbered("lamp-", ".rgb")
        || numbered("step-", ".bin")
        || numbered("step-", ".json")
}

fn owned(path: &Path) -> bool {
    let mark = path.join("format");
    path.symlink_metadata().is_ok_and(|meta| meta.is_dir())
        && plain(&mark).ok() == Some(OWNER.len() as u64)
        && fs::read(mark).is_ok_and(|s| s == OWNER)
        && fs::read_dir(path).is_ok_and(|mut files| {
            files.all(|entry| {
                entry.is_ok_and(|item| {
                    item.file_type().is_ok_and(|kind| kind.is_file())
                        && item.file_name().to_str().is_some_and(|name| {
                            stream(name) || matches!(name, "format" | "manifest.json" | "manifest.sha256" | "post.png")
                        })
                })
            })
        })
}

fn folder_size(dir: &Path) -> io::Result<u64> {
    fs::read_dir(dir)?.try_fold(0u64, |n, f| {
        n.checked_add(plain(&f?.path())?)
            .ok_or(io::ErrorKind::InvalidData.into())
    })
}

#[derive(Debug)]
struct Store {
    root: PathBuf,
    limit: u64,
}

// On Unix the lock belongs to the open file description. A concurrent
// fork can retain a duplicate until exec, even with close-on-exec set.
struct CacheLock(File);

impl Drop for CacheLock {
    fn drop(&mut self) {
        let _ = self.0.unlock();
    }
}

impl Store {
    fn configured() -> Option<Self> {
        let mib = match env::var_os("NEOBLENDER_EXPORT_CACHE_MB") {
            Some(s) => s.to_str()?.parse::<u64>().ok()?,
            None => DEFAULT_MIB,
        };
        if mib == 0 {
            return None;
        }
        let base = env::var_os("NEOBLENDER_EXPORT_CACHE_DIR")
            .map(PathBuf::from)
            .or_else(|| {
                #[cfg(windows)]
                return env::var_os("LOCALAPPDATA").map(|s| PathBuf::from(s).join("NeoBlender"));
                #[cfg(target_os = "macos")]
                return env::var_os("HOME").map(|s| PathBuf::from(s).join("Library/Caches/NeoBlender"));
                #[cfg(not(any(windows, target_os = "macos")))]
                return env::var_os("XDG_CACHE_HOME")
                    .map(PathBuf::from)
                    .or_else(|| env::var_os("HOME").map(|s| PathBuf::from(s).join(".cache")))
                    .map(|p| p.join("neoblender"));
            })?;
        if !base.is_absolute() {
            return None;
        }
        Some(Self {
            root: base.join("exports-v1"),
            limit: mib.checked_mul(1 << 20)?,
        })
    }

    fn lock(&self) -> io::Result<CacheLock> {
        let mut builder = fs::DirBuilder::new();
        #[cfg(unix)]
        {
            use std::os::unix::fs::DirBuilderExt;
            builder.mode(0o700);
        }
        builder.recursive(true).create(&self.root)?;
        let meta = self.root.symlink_metadata()?;
        ensure(meta.is_dir())?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            ensure(meta.permissions().mode() & 0o077 == 0)?;
        }
        let file = File::options()
            .create(true)
            .truncate(false)
            .write(true)
            .open(self.root.join(".write.lock"))?;
        file.try_lock()?;
        Ok(CacheLock(file))
    }

    // The write lock covers restore, eviction and the atomic rename, never
    // mesh evaluation or tracing. A contended cache can simply be bypassed.
    fn trim(&self, incoming: u64) -> io::Result<()> {
        self.trim_for(incoming, space::available(&self.root)?)
    }

    fn trim_for(&self, incoming: u64, available: u64) -> io::Result<()> {
        ensure(incoming <= self.limit)?;
        let mut entries = Vec::new();
        let mut used = incoming;
        for item in fs::read_dir(&self.root)? {
            let item = item?;
            let name = item.file_name();
            if !name
                .to_str()
                .is_some_and(|x| x.len() == 64 && x.bytes().all(|b| b.is_ascii_hexdigit()))
            {
                continue;
            }
            let path = item.path();
            if !owned(&path) {
                continue;
            }
            let size = folder_size(&path)?;
            used = used.checked_add(size).ok_or(io::ErrorKind::InvalidData)?;
            entries.push((path.join("format").metadata()?.modified()?, size, path));
        }
        // Incoming data has already been staged on this filesystem.
        let limit = space::ceiling(available, used, self.limit);
        // A single oversized export must not evict every smaller project.
        ensure(incoming <= limit)?;
        entries.sort_unstable();
        for (_, size, path) in entries {
            if used <= limit {
                break;
            }
            fs::remove_dir_all(path)?;
            used -= size;
        }
        ensure(available > space::RESERVE && used <= limit)
    }
}

#[derive(Deserialize)]
struct Inputs {
    sample_dependent: bool,
    missing: Vec<PathBuf>,
    files: BTreeMap<PathBuf, (PathBuf, u64, u64, i64)>,
    binary: PathBuf,
    version: Vec<u32>,
    build: String,
}

fn key_for(job: &Value, exe: &Path, app: &Path) -> io::Result<String> {
    // Runtime is part of the key, including the embedded exporter. The
    // Blender executable is also content-checked as a source on each hit.
    let mut args = job.clone();
    let options = args.as_object_mut().ok_or(io::ErrorKind::InvalidInput)?;
    // Seeds select tracing streams only. A sample-dependent shutter
    // is validated against the manifest before restoring any data.
    for key in ["out", "layer_paths", "track_inputs", "seed", "samples"] {
        options.remove(key);
    }
    let environment = env::vars_os()
        .filter_map(|(k, v)| {
            let s = k.to_string_lossy();
            (s.starts_with("BLENDER_")
                || s.starts_with("PYTHON")
                || s.starts_with("NB_") && s != "NB_INSTANCED_ARCHIVES")
                .then(|| (s.into_owned(), v.to_string_lossy().into_owned()))
        })
        .collect::<BTreeMap<_, _>>();
    let bytes = serde_json::to_vec(&(options, identity(exe)?, identity(app)?, environment))?;
    Ok(hex(&digest(&bytes)))
}

enum Staged {
    Ready(Manifest),
    Skipped(String),
}

pub(super) struct Ticket {
    worker: Option<std::thread::JoinHandle<io::Result<Staged>>>,
    store: Store,
    key: String,
    input: PathBuf,
    samples: u64,
    blender: PathBuf,
    start: SystemTime,
    pub(super) hit: bool,
    post: Option<(String, String)>,
    bytes: u64,
    status: String,
}

impl Drop for Ticket {
    fn drop(&mut self) {
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}

impl Ticket {
    pub(super) fn new(job: &Value, exe: &Path) -> Option<Self> {
        if job["export-cache"] == false
            || job["still"] == true
            || job.get("bake_fields").is_some()
            || job["shutter_index"].as_u64().unwrap_or(0) != 0
            || env::var_os("OCIO").is_some()
        {
            return None;
        }
        let store = Store::configured()?;
        let app = env::current_exe().ok()?;
        let input = PathBuf::from(job["blend"].as_str()?);
        let key = key_for(job, exe, &app).ok()?;
        Some(Self {
            store,
            key,
            input,
            samples: job["samples"].as_u64()?,
            blender: exe.to_owned(),
            start: SystemTime::now(),
            hit: false,
            post: None,
            bytes: 0,
            worker: None,
            status: "miss".into(),
        })
    }

    fn entry(&self) -> PathBuf {
        self.store.root.join(&self.key)
    }

    // Indicate a partial restore by returning Err. The caller discards
    // the whole scratch directory before asking Blender for a new export.
    pub(super) fn restore(&mut self, scratch: &Path) -> io::Result<()> {
        let _lock = self.store.lock()?;
        let available = space::available(&self.store.root)?;
        if available <= space::RESERVE {
            self.status = "low disk space".into();
            let _ = self.store.trim_for(0, available);
            return Ok(());
        }
        self.store.trim_for(0, available)?;
        let entry = self.entry();
        if !owned(&entry) {
            return Ok(());
        }
        let manifest = read_manifest(&entry)?;
        ensure(
            manifest.key == self.key
                && manifest.version.starts_with(&[5, 3])
                && manifest.sources.contains_key(&self.blender)
                && manifest.sources.contains_key(&self.input),
        )?;
        if manifest.shutter_samples.is_some_and(|n| n != self.samples) {
            self.status = "shutter sample count changed".into();
            return Ok(());
        }
        let mut buf = vec![0; CHUNK];
        for (p, expected) in &manifest.sources {
            ensure(identity(p)? == expected.id && stamp(p, &mut buf)? == *expected)?;
        }
        for name in ["summary.json", "native.json", "corners.bin", "instances.bin"] {
            ensure(manifest.streams.contains_key(name))?;
        }
        let mut remaining = self.store.limit;
        for (name, hash) in &manifest.streams {
            ensure(stream(name))?;
            let src = entry.join(name);
            let dst = scratch.join(name);
            let size = plain(&src)?;
            let decoded = manifest.packed.get(name).copied().unwrap_or(size);
            ensure(!dst.try_exists()? && size <= self.store.limit && decoded <= remaining)?;
            remaining -= decoded;
            if manifest.packed.contains_key(name) {
                ensure(space::can_stage(space::available(scratch)?, decoded))?;
                blocks::unpack(&src, &dst, decoded, &mut buf)?;
            } else {
                fs::copy(src, &dst)?;
            }
            ensure(content(&dst, &mut buf)? == *hash)?;
        }
        if let Some((_, hash)) = &manifest.post {
            let src = entry.join("post.png");
            let dst = scratch.join("previous.png");
            plain(&src)?;
            fs::copy(src, &dst)?;
            ensure(content(&dst, &mut buf)? == *hash)?;
        }
        // Guard against edits while reading large atlases or another source.
        for (p, expected) in &manifest.sources {
            ensure(identity(p)? == expected.id)?;
        }
        for p in &manifest.missing {
            ensure(p.is_absolute() && !p.try_exists()?)?;
        }
        self.bytes = folder_size(&entry)?;
        File::options()
            .write(true)
            .open(entry.join("format"))?
            .set_modified(SystemTime::now())?;
        self.post = manifest.post;
        self.hit = true;
        self.status = "hit".into();
        Ok(())
    }

    /// Only sealed, read-only export streams are consumed during tracing.
    /// The worker never publishes. Drop fences it on all failure paths.
    pub(super) fn begin(&mut self, scratch: &Path) {
        if self.hit || self.worker.is_some() || self.status == "low disk space" {
            return;
        }
        let scratch = scratch.to_owned();
        let (key, input, blender) = (self.key.clone(), self.input.clone(), self.blender.clone());
        let (start, limit, samples) = (self.start, self.store.limit, self.samples);
        let root = self.store.root.clone();
        self.worker = std::thread::Builder::new()
            .name("export-check".into())
            .spawn(move || Self::stage(&scratch, key, &input, &blender, start, limit, &root, samples))
            .ok();
    }

    fn stage(
        scratch: &Path,
        key: String,
        input: &Path,
        executable: &Path,
        started: SystemTime,
        limit: u64,
        root: &Path,
        samples: u64,
    ) -> io::Result<Staged> {
        let inputs: Value = serde_json::from_slice(&fs::read(scratch.join("inputs.json"))?)?;
        if !space::can_stage(space::available(root)?, MAX_MANIFEST) {
            return Ok(Staged::Skipped("low disk space".into()));
        }
        if let Some(reason) = inputs["reason"].as_str() {
            return Ok(Staged::Skipped(reason.to_owned()));
        }
        let inputs: Inputs = serde_json::from_value(inputs)?;
        ensure(
            inputs.binary.canonicalize()? == executable.canonicalize()?
                && inputs.version.starts_with(&[5, 3])
                && inputs.files.contains_key(input),
        )?;
        let mut sources = BTreeMap::new();
        let mut buf = vec![0; CHUNK];
        let start = started.duration_since(UNIX_EPOCH).map_err(io::Error::other)?.as_nanos();
        for (p, (target, size, mtime, _ctime)) in inputs.files {
            let s = stamp(&p, &mut buf)?;
            ensure(
                s.id.size == size
                    && s.id.modified == mtime
                    && u128::from(mtime) < start
                    && s.id.target == target.canonicalize()?,
            )?;
            #[cfg(unix)]
            {
                let (_, _, sec, nano) = s.id.change;
                let ns = sec.saturating_mul(1_000_000_000).saturating_add(nano);
                ensure(ns == _ctime && ns >= 0 && (ns as u128) < start)?;
            }
            sources.insert(p, s);
        }
        let blender = stamp(executable, &mut buf)?;
        ensure(u128::from(blender.id.modified) < start)?;
        sources.insert(executable.to_owned(), blender);
        // Stage inside the render scratch. Its existing interrupt guard
        // also owns this unpublished cache on cancellation.
        let pending = scratch.join(".snapshot");
        let mut builder = fs::DirBuilder::new();
        #[cfg(unix)]
        {
            use std::os::unix::fs::DirBuilderExt;
            builder.mode(0o700);
        }
        builder.create(&pending)?;
        let mut streams = BTreeMap::new();
        let mut plan = Vec::new();
        let mut packed = BTreeMap::new();
        let mut size = 0u64;
        for item in fs::read_dir(scratch)? {
            let item = item?;
            let name = item.file_name().into_string().map_err(|_| io::ErrorKind::InvalidData)?;
            if !stream(&name) {
                // Animated environment maps are separate subdirectories.
                ensure(!name.starts_with("world-"))?;
                continue;
            }
            size = size.saturating_add(plain(&item.path())?);
            if size > limit {
                return Ok(Staged::Skipped("over limit".into()));
            }
            plan.push((name, item.path()));
        }
        for (name, path) in plan {
            // Scratch can be on a different volume. Check again between
            // copies because a renderer or another app may still be writing.
            if !space::can_stage(space::available(scratch)?, size.saturating_add(MAX_MANIFEST)) {
                return Ok(Staged::Skipped("low disk space".into()));
            }
            let dst = pending.join(&name);
            // Multi-layer scenes often share huge interpolated attribute
            // arrays. Bound each decoder allocation and leave small streams
            // on the fast filesystem copy path.
            let bytes = plain(&path)?;
            let hash = if name == "channels.bin" && bytes >= 256 << 20 {
                blocks::pack(&path, &dst, &mut buf)?;
                packed.insert(name.clone(), bytes);
                content(&path, &mut buf)?
            } else {
                ensure(fs::copy(path, &dst)? == bytes)?;
                content(&dst, &mut buf)?
            };
            size = size.saturating_sub(bytes);
            streams.insert(name, hash);
        }
        Ok(Staged::Ready(Manifest {
            key,
            shutter_samples: inputs.sample_dependent.then_some(samples),
            version: inputs.version,
            build: inputs.build,
            sources,
            missing: inputs.missing,
            streams,
            packed,
            post: None,
        }))
    }

    fn publish(&mut self, scratch: &Path, film: Option<&str>) -> io::Result<()> {
        let mut m = match self
            .worker
            .take()
            .ok_or(io::ErrorKind::Other)?
            .join()
            .map_err(|_| io::ErrorKind::Other)??
        {
            Staged::Skipped(reason) => {
                self.status = reason;
                return Ok(());
            }
            Staged::Ready(m) => m,
        };
        let pending = scratch.join(".snapshot");
        let output = if film.is_some() {
            plain(&scratch.join("result.png"))?
        } else {
            0
        };
        if !space::can_stage(space::available(scratch)?, output.saturating_add(MAX_MANIFEST)) {
            self.status = "low disk space".into();
            return Ok(());
        }
        m.post = if let Some(film) = film {
            let target = pending.join("post.png");
            fs::copy(scratch.join("result.png"), &target)?;
            Some((film.to_owned(), content(&target, &mut vec![0; CHUNK])?))
        } else {
            None
        };
        for (p, s) in &m.sources {
            ensure(identity(p)? == s.id)?;
        }
        for p in &m.missing {
            ensure(p.is_absolute() && !p.try_exists()?)?;
        }
        let bytes = serde_json::to_vec(&m)?;
        ensure(bytes.len() <= MAX_MANIFEST as usize)?;
        fs::write(pending.join("manifest.sha256"), hex(&digest(&bytes)))?;
        fs::write(pending.join("manifest.json"), bytes)?;
        fs::write(pending.join("format"), OWNER)?;
        let size = folder_size(&pending)?;
        if size > self.store.limit {
            self.status = "over limit".into();
            return Ok(());
        }
        let _lock = self.store.lock()?;
        let target = self.entry();
        let free = space::available(&self.store.root)?;
        if free <= space::RESERVE {
            self.status = "low disk space".into();
            return Ok(());
        }
        if owned(&target) {
            fs::remove_dir_all(&target)?;
        }
        if self.store.trim_for(size, free).is_err() {
            self.status = "cache budget unavailable".into();
            return Ok(());
        }
        fs::rename(pending, target)?;
        self.bytes = size;
        self.status = "stored".into();
        Ok(())
    }

    pub(super) fn finish(&mut self, scratch: &Path, complete: bool, film: Option<&str>) -> Value {
        if !self.hit && self.status != "low disk space" {
            if !complete {
                self.status = "incomplete evaluation".into();
            } else if self.publish(scratch, film).is_err() {
                self.status = "unverified or unavailable".into();
            }
        }
        if self.status == "low disk space" {
            if let Ok(_lock) = self.store.lock() {
                let _ = self.store.trim(0);
            }
        }
        json!({"status":self.status,"hit":self.hit,"bytes":self.bytes,"limit_bytes":self.store.limit})
    }

    pub(super) fn post_matches(&self, hash: &str) -> bool {
        self.hit && self.post.as_ref().is_some_and(|(key, _)| key == hash)
    }
}

// Memoize only Blender's last deterministic operation. The GPU has already
// traced *every* requested layer, exposure and guide. A one-bit difference,
// missing input or changed setting requires the real color/compositor writer.
pub(super) fn film_key<'a>(layers: impl Iterator<Item = (&'a Ticket, &'a Path)>) -> io::Result<String> {
    let mut buf = vec![0; CHUNK];
    let mut hasher = Sha256::new();
    for (ticket, folder) in layers {
        hasher.update(ticket.key.as_bytes());
        // finish.py divides accumulated radiance by the current sample count.
        hasher.update(&ticket.samples.to_le_bytes());
        for f in [
            "summary.json",
            "combined-0.film",
            "denoised.rgb",
            "albedo.rgb",
            "normal.rgb",
        ] {
            let p = folder.join(f);
            if p.try_exists()? {
                plain(&p)?;
                hasher.update(content(&p, &mut buf)?.as_bytes());
            } else {
                ensure(!matches!(f, "summary.json" | "combined-0.film"))?;
                hasher.update(&[0; 64]);
            }
        }
    }
    Ok(hex(&hasher.finish()))
}

#[cfg(test)]
mod tests {
    use super::*;
    struct Fixture(PathBuf);
    impl Fixture {
        fn new() -> Self {
            use std::sync::atomic::{AtomicU64, Ordering};
            static NEXT: AtomicU64 = AtomicU64::new(0);
            let serial = NEXT.fetch_add(1, Ordering::Relaxed);
            let id = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
            let path = env::temp_dir().join(format!("nb-snapshot-{}-{id}-{serial}", std::process::id()));
            fs::create_dir(&path).unwrap();
            let path = path.canonicalize().unwrap();
            for name in ["scene.blend", "lib.blend", "tex.png", "app"] {
                fs::write(path.join(name), name).unwrap();
            }
            Self(path)
        }
        fn ticket(&self) -> Ticket {
            let exe = self.0.join("app");
            Ticket {
                store: Store {
                    root: self.0.join("cache"),
                    limit: 1 << 20,
                },
                input: self.0.join("scene.blend"),
                samples: 8,
                blender: exe,
                key: "a".repeat(64),
                start: SystemTime::now() + std::time::Duration::from_secs(1),
                hit: false,
                post: None,
                bytes: 0,
                worker: None,
                status: String::new(),
            }
        }
        fn save(&self) -> String {
            self.save_with_shutter(false)
        }
        fn save_with_shutter(&self, motion: bool) -> String {
            let src = self.0.join("scratch");
            fs::create_dir(&src).unwrap();
            let files = ["scene.blend", "lib.blend", "tex.png"]
                .into_iter()
                .map(|name| {
                    let path = self.0.join(name);
                    let id = identity(&path).unwrap();
                    #[cfg(unix)]
                    let ns = id.change.2 * 1_000_000_000 + id.change.3;
                    #[cfg(not(unix))]
                    let ns = 0;
                    (path, json!([id.target, id.size, id.modified, ns]))
                })
                .collect::<BTreeMap<_, _>>();
            let mut t = self.ticket();
            let info = json!({"sample_dependent":motion,"files":files,"missing":[self.0.join("missing.png")],"version":[5,3,0],"build":"fixture","binary":t.blender});
            fs::write(src.join("inputs.json"), info.to_string()).unwrap();
            for name in [
                "summary.json",
                "native.json",
                "corners.bin",
                "instances.bin",
                "node2.rgba",
                "combined-0.film",
                "denoised.rgb",
                "finish.py",
                "result.png",
            ] {
                fs::write(src.join(name), name).unwrap();
            }
            t.restore(&src).unwrap();
            t.begin(&src);
            let film = film_key([(&t, src.as_path())].into_iter()).unwrap();
            assert_eq!(t.finish(&src, true, Some(&film))["status"], "stored");
            film
        }
    }
    impl Drop for Fixture {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn one_changed_source_corrupt_stream_or_new_dependency_requires_evaluation() {
        for name in [
            "scene.blend",
            "lib.blend",
            "tex.png",
            "app",
            "missing.png",
            "node2.rgba",
        ] {
            let fx = Fixture::new();
            fx.save();
            let mut t = fx.ticket();
            let path = if name.ends_with(".rgba") {
                t.entry().join(name)
            } else {
                fx.0.join(name)
            };
            let dir = fx.0.join("fresh");
            fs::create_dir(&dir).unwrap();
            let old = path.metadata().ok().and_then(|m| m.modified().ok());
            fs::write(&path, vec![1u8; name.len()]).unwrap();
            if let Some(stamp) = old {
                File::options()
                    .write(true)
                    .open(&path)
                    .unwrap()
                    .set_modified(stamp)
                    .unwrap();
            }
            assert!(t.restore(&dir).is_err(), "{name}");
            assert!(!t.hit);
        }
    }
    #[test]
    fn dropping_the_guard_releases_the_lock_even_with_a_duplicate_handle() {
        let fx = Fixture::new();
        let t = fx.ticket();
        let held = t.store.lock().unwrap();
        let duplicate = held.0.try_clone().unwrap();
        assert!(t.store.lock().is_err());
        drop(held);
        let _next = t.store.lock().unwrap();
        drop(duplicate);
    }

    #[test]
    fn restores_only_data_and_requires_all_new_film_inputs_to_match() {
        let fx = Fixture::new();
        let expected = fx.save();
        let mut t = fx.ticket();
        let dst = fx.0.join("new");
        fs::create_dir(&dst).unwrap();
        t.restore(&dst).unwrap();
        assert!(t.hit && t.post_matches(&expected));
        assert_eq!(fs::read(dst.join("corners.bin")).unwrap(), b"corners.bin");
        for f in ["finish.py", "combined-0.film", "denoised.rgb", "result.png"] {
            assert!(!dst.join(f).exists());
        }
        let src = fx.0.join("scratch");
        fs::write(src.join("denoised.rgb"), "new film").unwrap();
        assert!(!t.post_matches(&film_key([(&t, src.as_path())].into_iter()).unwrap()));
        for name in [
            "../native.json",
            "node-3.rgba",
            "scripts.py",
            "world/../native.json",
            "../x.bin",
        ] {
            assert!(!stream(name));
        }
    }
    #[test]
    fn options_and_settings_partition_entries() {
        let fx = Fixture::new();
        let exe = fx.0.join("app");
        let args = ["--out", "example.png", "--no-export-cache"].map(str::to_owned);
        let (_, job) = super::super::options(&args).unwrap();
        assert!(Ticket::new(&job, &exe).is_none());
        let key = |args: Value| key_for(&args, &exe, &exe).unwrap();
        let base = key(json!({"height":20}));
        assert_eq!(base, key(json!({"height":20,"out":"elsewhere"})));
        assert_eq!(base, key(json!({"height":20,"seed":3,"samples":256})));
        for changed in [
            json!({"height":21}),
            json!({"height":20,"frame":1}),
            json!({"height":20,"strict":true}),
            json!({"height":20,"layer":"foreground"}),
        ] {
            assert_ne!(base, key(changed));
        }
    }
    #[test]
    fn changing_samples_reuses_static_exports_but_never_shutter_plans_or_post() {
        for motion in [false, true] {
            let fx = Fixture::new();
            let previous = fx.save_with_shutter(motion);
            let mut t = fx.ticket();
            t.samples = 64;
            let dst = fx.0.join("new");
            fs::create_dir(&dst).unwrap();
            t.restore(&dst).unwrap();
            assert_eq!(t.hit, !motion);
            assert_eq!(dst.join("native.json").exists(), !motion);
            let film = film_key([(&t, fx.0.join("scratch").as_path())].into_iter()).unwrap();
            assert_ne!(film, previous);
            assert!(!t.post_matches(&film));
        }
    }

    #[test]
    fn packed_streams_preserve_partial_blocks_and_reject_invalid_lengths() {
        let fx = Fixture::new();
        let mut buf = vec![0; CHUNK];
        let source = fx.0.join("channels.bin");
        let packed = fx.0.join("blocks");
        let output = fx.0.join("restored");
        let data = vec![43; CHUNK + 3];
        fs::write(&source, &data).unwrap();
        blocks::pack(&source, &packed, &mut buf).unwrap();
        assert!(plain(&packed).unwrap() < CHUNK as u64);
        blocks::unpack(&packed, &output, data.len() as u64, &mut buf).unwrap();
        assert_eq!(fs::read(output).unwrap(), data);
        fs::write(&packed, u32::MAX.to_le_bytes()).unwrap();
        assert!(blocks::unpack(&packed, &fx.0.join("bad"), CHUNK as u64, &mut buf).is_err());
    }

    #[test]
    fn low_space_declines_staging_and_reclaims_only_old_owned_data() {
        let fx = Fixture::new();
        let ticket = fx.ticket();
        let store = &ticket.store;
        let _lock = store.lock().unwrap();
        let old = store.root.join("a".repeat(64));
        let new = store.root.join("b".repeat(64));
        let other = store.root.join("c".repeat(64));
        for path in [&old, &new, &other] {
            fs::create_dir(path).unwrap();
            fs::write(path.join("format"), OWNER).unwrap();
        }
        fs::write(other.join("keep"), b"unrelated").unwrap();
        File::options()
            .write(true)
            .open(old.join("format"))
            .unwrap()
            .set_modified(UNIX_EPOCH)
            .unwrap();
        assert!(!space::can_stage(space::RESERVE + 1023, 1024));
        assert!(space::can_stage(space::RESERVE + 1024, 1024));
        assert!(store.trim_for(store.limit, space::RESERVE + 100).is_err());
        assert!(old.exists() && new.exists());
        assert!(store.trim_for(0, space::RESERVE).is_err());
        assert!(!old.exists() && new.exists() && other.join("keep").exists());
        assert!(store.trim_for(0, 1).is_err());
        assert!(!new.exists() && other.join("keep").exists());
    }

    #[test]
    fn least_recently_used_entries_alone_are_evicted() {
        let fx = Fixture::new();
        let t = fx.ticket();
        let store = &t.store;
        let _lock = store.lock().unwrap();
        let old = store.root.join("a".repeat(64));
        let new = store.root.join("b".repeat(64));
        let other = store.root.join("c".repeat(64));
        for path in [&old, &new, &other] {
            fs::create_dir(path).unwrap();
            fs::write(
                path.join("format"),
                if path == &other { b"unrelated".as_slice() } else { OWNER },
            )
            .unwrap();
        }
        File::options()
            .write(true)
            .open(old.join("format"))
            .unwrap()
            .set_modified(UNIX_EPOCH + std::time::Duration::from_secs(86400))
            .unwrap();
        store.trim(store.limit - OWNER.len() as u64).unwrap();
        assert!(!old.exists() && new.exists() && other.exists());
        assert!(store.trim(store.limit + 1).is_err());
        fs::write(new.join("notes.txt"), "not a cache file").unwrap();
        store.trim(store.limit).unwrap();
        assert!(new.join("notes.txt").exists());
    }
}
