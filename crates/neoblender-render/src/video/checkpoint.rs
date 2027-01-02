//! A prefix of pre-look RGBA frames and two alternating postprocess states.
//! The next state never overwrites the one a restart currently needs. Each
//! commit record is written last. A torn suffix is safe to replace.
use super::*;
use std::{
    fs::{self, File, OpenOptions},
    hash::{DefaultHasher, Hash, Hasher},
    io::{self, Read, Seek, SeekFrom},
    path::PathBuf,
};

const MAGIC: &[u8; 8] = b"NBMOVIE1";
const HEADER: u64 = 16;
const RECORD: u64 = 32;

pub(super) fn fingerprint(scene: &Scene, settings: &str) -> Result<u64, String> {
    let mut key = DefaultHasher::new();
    settings.hash(&mut key);
    serde_json::to_vec(scene).map_err(|e| e.to_string())?.hash(&mut key);
    // The serialized scene only references image names. Include replacements
    // under the same path and in-memory host bindings as well.
    let paths = scene
        .image_maps()
        .map(|map| &map.path)
        .chain(scene.environment.hdri_path.iter())
        .collect::<std::collections::BTreeSet<_>>();
    for name in paths {
        name.hash(&mut key);
        if let Some(image) = scene.images.get(name) {
            (image.width, image.height, &image.rgba).hash(&mut key);
        } else {
            hash_file(Path::new(name), &mut key)?;
        }
    }
    let vars = std::env::vars_os()
        .filter(|(k, _)| {
            let name = k.to_string_lossy();
            name.starts_with("NB_") || name.starts_with("HB_") || name.starts_with("OIDN_")
        })
        .collect::<std::collections::BTreeMap<_, _>>();
    vars.hash(&mut key);
    hash_file(&std::env::current_exe().map_err(|e| e.to_string())?, &mut key)?;
    Ok(key.finish())
}

fn hash_file(path: &Path, key: &mut DefaultHasher) -> Result<(), String> {
    let fail = |e| format!("movie input {}: {e}", path.display());
    let mut file = match File::open(path) {
        Ok(f) => f,
        Err(e) if e.kind() == io::ErrorKind::NotFound => {
            "missing".hash(key);
            return Ok(());
        }
        Err(e) => return Err(fail(e)),
    };
    let meta = file.metadata().map_err(fail)?;
    if !meta.is_file() {
        return Err(format!("movie input is not a file: {}", path.display()));
    }
    meta.len().hash(key);
    let mut buf = vec![0; 128 * 1024];
    loop {
        let n = file.read(&mut buf).map_err(fail)?;
        if n == 0 {
            return Ok(());
        }
        key.write(&buf[..n]);
    }
}

pub(super) struct Checkpoint {
    file: File,
    path: PathBuf,
    bytes: usize,
    slot: u64,
    pub done: usize,
    pub history: Vec<u8>,
    pub fallback: Vec<usize>,
    pub times: Vec<f64>,
}

impl Checkpoint {
    pub fn open(out: &Path, key: u64, bytes: usize, count: usize, temporal: bool, raw: bool) -> io::Result<Self> {
        let mut name = out.as_os_str().to_owned();
        name.push(format!(".{key:016x}.nb-frames"));
        let path = PathBuf::from(name);
        let mut opts = OpenOptions::new();
        opts.read(true).write(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            opts.mode(0o600);
        }
        let (mut file, created) = match opts.create_new(true).open(&path) {
            Ok(file) => (file, true),
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {
                if !path.symlink_metadata()?.is_file() {
                    return Err(io::Error::other("refusing a non-regular movie checkpoint"));
                }
                (opts.create_new(false).open(&path)?, false)
            }
            Err(e) => return Err(e),
        };
        file.try_lock()
            .map_err(|e| io::Error::other(format!("lock {}: {e}", path.display())))?;
        let header = [MAGIC.as_slice(), &key.to_le_bytes()].concat();
        // A crash immediately after exclusive creation can leave no bytes or
        // just a prefix. Only complete our own header, never replace another.
        if !created {
            let mut actual = Vec::with_capacity(HEADER as usize);
            (&mut file).take(HEADER).read_to_end(&mut actual)?;
            if !header.starts_with(&actual) {
                return Err(io::Error::other("invalid movie checkpoint header"));
            }
        }
        let written = file.stream_position()? as usize;
        if written < header.len() {
            file.write_all(&header[written..])?;
            file.sync_data()?;
        }
        // 3 RGB float planes + Z and a camera/lens header per history.
        let slot = if temporal {
            bytes as u64 * (if raw { 18 } else { 10 }) + 128
        } else {
            0
        };
        let mut log = Self {
            file,
            path,
            bytes,
            slot,
            done: 0,
            history: Vec::new(),
            fallback: Vec::new(),
            times: Vec::new(),
        };
        log.recover(count)?;
        Ok(log)
    }

    fn offset(&self, i: usize) -> u64 {
        HEADER + 2 * self.slot + (self.bytes as u64 + RECORD) * i as u64
    }

    fn state(&self, i: usize) -> u64 {
        HEADER + (i % 2) as u64 * self.slot
    }

    fn recover(&mut self, count: usize) -> io::Result<()> {
        let end = self.file.metadata()?.len();
        let mut buf = vec![0; self.bytes];
        let mut states = [(0, 0); 2];
        for i in 0..count {
            if self.offset(i + 1) > end {
                break;
            }
            self.file.seek(SeekFrom::Start(self.offset(i)))?;
            let mut record = [0; RECORD as usize];
            self.file.read_exact(&mut record)?;
            let word = |k: usize| u32::from_le_bytes(record[k..k + 4].try_into().unwrap());
            if word(28) != crc32fast::hash(&record[..28]) || word(0) as usize != i || word(8) as u64 > self.slot {
                break;
            }
            self.file.read_exact(&mut buf)?;
            if crc32fast::hash(&buf) != word(4) {
                break;
            }
            states[i % 2] = (word(8) as usize, word(12));
            if word(16) != 0 {
                self.fallback.push(i);
            }
            self.times.push(f64::from_le_bytes(record[20..28].try_into().unwrap()));
            self.done += 1;
        }
        if self.done < count {
            // If the newest state tore, the other slot can still anchor the
            // previous commit. Older frames no longer have their own state.
            let latest = self.done;
            self.done = 0;
            for i in (0..latest).rev().take(2) {
                let (length, checksum) = states[i % 2];
                self.history.resize(length, 0);
                if length != 0 {
                    self.file.seek(SeekFrom::Start(self.state(i)))?;
                    self.file.read_exact(&mut self.history)?;
                    if crc32fast::hash(&self.history) != checksum {
                        eprintln!("nb: invalid movie history at offset {i}, checking previous commit");
                        self.history.clear();
                        continue;
                    }
                }
                self.done = i + 1;
                break;
            }
            self.times.truncate(self.done);
            self.fallback.retain(|&i| i < self.done);
        }
        if self.offset(self.done) < end {
            self.file.set_len(self.offset(self.done))?;
        }
        Ok(())
    }

    pub fn frame(&mut self, i: usize, width: u32, height: u32) -> io::Result<PendingAnimFrame> {
        self.file.seek(SeekFrom::Start(self.offset(i) + RECORD))?;
        let mut rgba = vec![0; self.bytes];
        self.file.read_exact(&mut rgba)?;
        Ok(PendingAnimFrame::Ready(crate::ImageBuffer { width, height, rgba }))
    }

    pub fn commit(&mut self, rgba: &[u8], fallback: bool, seconds: f64) -> io::Result<()> {
        if self.history.len() as u64 > self.slot || rgba.len() != self.bytes {
            return Err(io::Error::other("movie checkpoint size mismatch"));
        }
        let i = self.done;
        let mut record = Vec::with_capacity(RECORD as usize);
        for n in [
            i as u32,
            crc32fast::hash(rgba),
            self.history.len() as u32,
            crc32fast::hash(&self.history),
            fallback as u32,
        ] {
            record.extend(n.to_le_bytes());
        }
        record.extend(seconds.to_le_bytes());
        record.extend(crc32fast::hash(&record).to_le_bytes());
        if !self.history.is_empty() {
            self.file.seek(SeekFrom::Start(self.state(i)))?;
            self.file.write_all(&self.history)?;
        }
        self.file.seek(SeekFrom::Start(self.offset(i) + RECORD))?;
        self.file.write_all(rgba)?;
        self.file.sync_data()?;
        self.file.seek(SeekFrom::Start(self.offset(i)))?;
        self.file.write_all(&record)?;
        self.file.sync_data()?;
        self.done += 1;
        Ok(())
    }

    /// A driver can report a device fault one frame after the first
    /// corrupt pixels. Keep the alternate history slot and force a fresh
    /// read through recover() before any more frames can be appended.
    #[cfg(target_os = "macos")]
    pub fn discard_last(self) -> io::Result<()> {
        self.file.set_len(self.offset(self.done.saturating_sub(1)))?;
        self.file.sync_data()
    }

    pub fn finish(self) {
        if let Err(e) = fs::remove_file(&self.path) {
            eprintln!("nb: cannot remove completed checkpoint {}: {e}", self.path.display());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn restart_keeps_only_verified_frames_and_previous_history() {
        let dir = std::env::temp_dir().join(format!("nb-checkpoint-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let out = dir.join("film.mp4");
        let open = |key| Checkpoint::open(&out, key, 8, 8, true, false).unwrap();
        let mut log = open(1);
        assert_eq!(log.done, 0);
        assert!(Checkpoint::open(&out, 1, 8, 8, true, false).is_err());
        log.history = vec![9; 23];
        log.commit(&[1; 8], false, 2.).unwrap();
        log.history = vec![8; 23];
        log.commit(&[2; 8], true, 3.).unwrap();
        log.history = vec![7; 23];
        log.commit(&[3; 8], false, 4.).unwrap();
        // Simulate power loss during the latest RGBA record.
        log.file.set_len(log.offset(3) - 2).unwrap();
        drop(log);
        let other = open(2);
        assert_eq!(other.done, 0);
        other.file.set_len(5).unwrap();
        drop(other);
        let other = open(2);
        assert_eq!(other.done, 0);
        other.finish();
        let mut log = open(1);
        assert_eq!(log.done, 2);
        assert_eq!(log.history, [8; 23]);
        assert_eq!(log.times, [2., 3.]);
        assert_eq!(log.fallback, [1]);
        let PendingAnimFrame::Ready(second) = log.frame(1, 2, 1).unwrap() else {
            panic!()
        };
        assert_eq!(second.rgba, [2; 8]);
        log.commit(&[4; 8], false, 1.).unwrap();
        // Same length, different bytes: the stale frame cannot be delivered.
        log.file.seek(SeekFrom::End(-1)).unwrap();
        log.file.write_all(&[0]).unwrap();
        drop(log);
        let mut log = open(1);
        assert_eq!(log.done, 2);
        log.history = vec![6; 23];
        log.commit(&[4; 8], true, 5.).unwrap();
        log.file.seek(SeekFrom::Start(log.state(2))).unwrap();
        log.file.write_all(&[0]).unwrap();
        drop(log);
        let log = open(1);
        assert_eq!(log.done, 2);
        assert_eq!(log.fallback, [1]);
        assert_eq!(log.history, [8; 23]);
        log.finish();
        fs::remove_dir(dir).unwrap();
    }

    #[test]
    fn changed_scene_settings_or_external_pixels_get_an_independent_film() {
        let path = std::env::temp_dir().join(format!("nb-world-{}.hdr", std::process::id()));
        fs::write(&path, b"one").unwrap();
        let mut scene = Scene::default();
        scene.environment.hdri_path = Some(path.to_str().unwrap().into());
        let original = fingerprint(&scene, "seed=1").unwrap();
        assert_eq!(original, fingerprint(&scene, "seed=1").unwrap());
        assert_ne!(original, fingerprint(&scene, "seed=2").unwrap());
        fs::write(&path, b"two").unwrap();
        let changed = fingerprint(&scene, "seed=1").unwrap();
        assert_ne!(original, changed);
        scene.environment.strength += 1.;
        assert_ne!(changed, fingerprint(&scene, "seed=1").unwrap());
        fs::remove_file(path).unwrap();
    }
}
