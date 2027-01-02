//! One resident reader, a bounded set of evaluated deltas, and independent,
//! atomically published PNGs. The MP4 can be rebuilt after an interrupted encode.
use super::*;
use std::collections::BTreeSet;
use std::io::{self, Write};
use std::process::Stdio;

pub(super) struct Session {
    worker: Scratch,
    previous: Option<Scratch>,
    template: Option<Value>,
    next: usize,
    warnings: BTreeSet<String>,
    #[cfg(target_os = "macos")]
    pub(super) gpu: neoblender_render::huge::instanced::Exposure,
}

fn error(e: io::Error) -> String {
    e.to_string()
}

impl Session {
    fn open(path: &Path, job: &Value) -> Result<(Self, Value), String> {
        let mut worker = Scratch::new(path).map_err(error)?;
        worker.start_reader("animation.py", job)?;
        let mut session = Self {
            worker,
            previous: None,
            template: None,
            next: 0,
            warnings: BTreeSet::new(),
            #[cfg(target_os = "macos")]
            gpu: Default::default(),
        };
        let meta = session.read()?;
        Ok((session, meta))
    }

    fn read(&mut self) -> Result<Value, String> {
        let path = self.worker.0.join("reply.json");
        self.worker.await_reader(&path)?;
        let bytes = fs::read(&path).map_err(|e| format!("animation reader stopped: {e}"))?;
        fs::remove_file(path).map_err(error)?;
        let reply: Value = serde_json::from_slice(&bytes).map_err(|e| e.to_string())?;
        if let Some(reason) = reply["error"].as_str() {
            return Err(format!("Blender: {reason}"));
        }
        Ok(reply)
    }

    pub(super) fn request(&mut self, task: &str, job: &Value) -> Result<(), String> {
        let input = self
            .worker
            .1
            .as_mut()
            .and_then(|c| c.stdin.as_mut())
            .ok_or("animation reader closed")?;
        writeln!(input, "{}", json!({"task":task, "job":job})).map_err(error)?;
        self.read().map(|_| ())
    }

    pub(super) fn warnings(&mut self, notes: &[String]) {
        let fresh: Vec<_> = notes
            .iter()
            .filter(|s| self.warnings.insert((*s).clone()))
            .cloned()
            .collect();
        if !crate::json_mode() {
            for msg in diagnostics::summary(&fresh) {
                eprintln!("render: {msg}");
            }
        }
    }

    pub(super) fn has_deltas(&self) -> bool {
        self.template.is_some() && self.previous.is_some()
    }

    pub(super) fn reset(&mut self) {
        self.previous = None;
        self.template = None;
        self.next = 0;
        #[cfg(target_os = "macos")]
        {
            self.gpu = Default::default();
        }
    }

    pub(super) fn take(&mut self, job: &mut Value) -> Option<(Scratch, Value)> {
        if let (Some(scratch), Some(template)) = (self.previous.take(), self.template.as_ref()) {
            if template["sequence_cache"]["frames"][self.next] == job["frame"] && job["sequence_frames"].is_array() {
                let mut details = template.clone();
                details["frame"] = job["frame"].clone();
                job["out"] = json!(scratch.0);
                return Some((scratch, details));
            }
        }
        self.reset();
        None
    }

    pub(super) fn prepare(&mut self, details: &Value, job: &Value) {
        if job["sequence_frames"].is_array() && details["sequence_cache"]["captures"] == 1 {
            if self.template.is_none() {
                self.template = Some(details.clone());
            }
            self.next += 1;
        }
    }

    pub(super) fn retain(&mut self, scratch: Scratch) {
        if self
            .template
            .as_ref()
            .is_some_and(|t| t["sequence_cache"]["frames"][self.next].is_number())
            && fs::remove_file(scratch.0.join("result.png")).is_ok()
        {
            self.previous = Some(scratch);
        } else {
            self.reset();
        }
    }
}

fn range(meta: &Value, job: &Value) -> Result<(Vec<i32>, f64), String> {
    let (a, b, step) = if let Some(pair) = job["range"].as_array() {
        (pair[0].as_i64(), pair[1].as_i64(), Some(1))
    } else {
        (meta["start"].as_i64(), meta["end"].as_i64(), meta["step"].as_i64())
    };
    let (Some(a), Some(b), Some(step)) = (a, b, step) else {
        return Err("missing animation range".into());
    };
    let fps = job["fps"].as_f64().or_else(|| meta["fps"].as_f64()).unwrap_or(0.);
    if a < -1_048_574 || b > 1_048_574 || a > b || step <= 0 || !fps.is_finite() || fps <= 0. {
        return Err("invalid animation range or frame rate".into());
    }
    Ok(((a as i32..=b as i32).step_by(step as usize).collect(), fps))
}

fn exists(path: &Path) -> Result<bool, String> {
    match path.symlink_metadata() {
        Ok(m) if m.is_file() => Ok(true),
        Ok(_) => Err(format!("expected a regular file: {}", path.display())),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(false),
        Err(e) => Err(error(e)),
    }
}

fn digest(path: &Path) -> Result<String, String> {
    snapshot::content(path, &mut vec![0; 1 << 20]).map_err(error)
}

// Link on the target volume, never overwrite an existing file. A receipt
// without a PNG is recoverable even when killed between the two links.
fn publish(work: &Scratch, path: &Path, data: &[u8]) -> Result<(), String> {
    let tmp = work.0.join("publish");
    fs::write(&tmp, data).map_err(error)?;
    fs::hard_link(&tmp, path).map_err(|e| format!("cannot publish {}: {e}", path.display()))?;
    fs::remove_file(tmp).map_err(error)
}

fn png(dir: &Path, n: i32) -> PathBuf {
    dir.join(format!("frame-{n:06}.png"))
}

fn encode(output: &Path, dir: &Path, frames: &[i32], fps: f64) -> Result<(), String> {
    let mut scratch = Scratch::new(output).map_err(error)?;
    let mp4 = scratch.0.join("finished.mp4");
    let log = scratch.0.join("encoder.log");
    let decoder = png::Decoder::new(fs::File::open(png(dir, frames[0])).map_err(error)?);
    let image = decoder.read_info().map_err(|e| e.to_string())?;
    let info = image.info();
    let format = if (info.width | info.height) & 1 != 0 {
        "yuv444p"
    } else {
        "yuv420p"
    };
    let mut cmd = Command::new("ffmpeg");
    cmd.args([
        "-nostdin",
        "-v",
        "error",
        "-f",
        "image2pipe",
        "-framerate",
        &fps.to_string(),
        "-vcodec",
        "png",
        "-i",
        "pipe:0",
        "-an",
        // Convert the display PNGs with the same matrix the player will
        // use. Tags alone would still leave the encoder's default 601 YUV.
        "-vf",
        // Some FFmpeg versions propagate unknown frame metadata despite
        // explicit output options. Tag the converted frames as well.
        "scale=out_color_matrix=bt709:out_range=tv,setparams=color_primaries=bt709:color_trc=bt709:colorspace=bt709:range=tv",
        "-colorspace",
        "bt709",
        "-color_primaries",
        "bt709",
        "-color_trc",
        "bt709",
        "-color_range",
        "tv",
        "-c:v",
        "libx264",
        "-threads",
        "3",
        "-pix_fmt",
        format,
        "-movflags",
        "+faststart",
    ])
    .arg(&mp4)
    .stdin(Stdio::piped())
    .stderr(fs::File::create(&log).map_err(error)?)
    .stdout(Stdio::null());
    scratch.1 = Some(
        scratch
            .spawn(&mut cmd)
            .map_err(|e| format!("cannot start ffmpeg: {e}"))?,
    );
    let mut pipe = scratch.1.as_mut().unwrap().stdin.take().unwrap();
    let feed = frames.iter().try_for_each(|&n| {
        #[cfg(windows)]
        interrupt::check()?;
        fs::File::open(png(dir, n))
            .and_then(|mut f| io::copy(&mut f, &mut pipe))
            .map(|_| ())
            .map_err(|e| format!("encoding frame {n}: {e}"))
    });
    drop(pipe);
    let status = scratch.1.as_mut().unwrap().wait().map_err(error)?;
    if !status.success() {
        return Err(format!(
            "ffmpeg {status}: {}",
            fs::read_to_string(log).unwrap_or_default()
        ));
    }
    feed?;
    fs::hard_link(mp4, output).map_err(|e| format!("cannot publish {}: {e}", output.display()))
}

pub(super) fn run(output: &Path, mut job: Value) -> Result<(), String> {
    let paths = job["animation"].take();
    let mp4 = paths["mp4"].as_str().map(PathBuf::from);
    let temporary = !paths["png"].is_string();
    let dir = paths["png"]
        .as_str()
        .map(PathBuf::from)
        .unwrap_or_else(|| output.with_extension("mp4.frames"));
    let resume = job["resume"].take() == true;
    let new = !dir.try_exists().map_err(error)?;
    if new {
        fs::create_dir_all(&dir).map_err(error)?;
    }
    if !dir.symlink_metadata().map_err(error)?.is_dir() {
        return Err("expected a PNG sequence directory".into());
    }
    let manifest = dir.join(".neoblender-sequence");
    let saved = exists(&manifest)?;
    if saved && !resume {
        return Err("sequence exists, use --resume or a new destination".into());
    }
    if !saved && fs::read_dir(&dir).map_err(error)?.next().is_some() {
        return Err("expected an empty directory or a matching --resume sequence".into());
    }
    let stage = Scratch::new(&manifest).map_err(error)?;
    let (session, meta) = Session::open(&manifest, &job)?;
    let (frames, fps) = range(&meta, &job)?;
    let identity =
        json!({"schema":1,"engine":digest(&env::current_exe().map_err(error)?)?,"settings":job,"project":meta});
    if !saved {
        publish(&stage, &manifest, identity.to_string().as_bytes())?;
    }
    let lock = fs::File::options()
        .read(true)
        .write(true)
        .open(&manifest)
        .map_err(error)?;
    lock.try_lock().map_err(|e| format!("sequence in use: {e}"))?;
    if fs::read(&manifest).map_err(error)? != identity.to_string().as_bytes() {
        return Err("project, dependencies, engine or settings changed; choose a new sequence".into());
    }
    let mut worker = Some(session);
    let mut stats = Vec::new();
    let mut skipped = 0;
    let mut fallback = false;
    let mut block_end = 0;
    for (index, &number) in frames.iter().enumerate() {
        #[cfg(windows)]
        interrupt::check()?;
        let path = png(&dir, number);
        let receipt = path.with_extension("png.digest");
        let result = (|| -> Result<(), String> {
            if exists(&path)? {
                if !resume || !exists(&receipt)? || fs::read_to_string(&receipt).map_err(error)? != digest(&path)? {
                    return Err("unverified existing frame, move it aside before resuming".into());
                }
                skipped += 1;
                worker.as_mut().unwrap().reset();
                return Ok(());
            }
            if exists(&receipt)? {
                if !resume {
                    return Err("unexpected frame receipt".into());
                }
                fs::remove_file(&receipt).map_err(error)?;
            }
            if !crate::json_mode() {
                eprintln!("render: frame {number} ({}/{})", index + 1, frames.len());
            }
            let mut frame_job = job.clone();
            frame_job["frame"] = json!(number);
            // Keep the evaluated working set bounded, including on long timelines.
            if cfg!(target_os = "macos") && !fallback {
                if index >= block_end {
                    block_end = (index + 24).min(frames.len());
                }
                frame_job["sequence_frames"] = json!(frames[index..block_end]);
            }
            let stage_file = stage.0.join("rendered.png");
            let start = std::time::Instant::now();
            let details = frame_output(&stage_file, frame_job, &mut worker)?;
            if let Some(reason) = details["sequence_cache"]["reason"].as_str() {
                fallback = true;
                worker
                    .as_mut()
                    .unwrap()
                    .warnings(&[format!("frame {number}: full evaluations required ({reason})")]);
            }
            let hash = digest(&stage_file)?;
            publish(&stage, &receipt, hash.as_bytes())?;
            fs::hard_link(&stage_file, &path).map_err(error)?;
            fs::remove_file(stage_file).map_err(error)?;
            if crate::json_mode() {
                stats.push(json!({"frame":number,"ms":start.elapsed().as_secs_f64()*1000.,
                    "sequence":details["sequence"],"capture":details["sequence_cache"],
                    "denoiser":details["denoiser"],"timings":details["timings"]}));
            }
            Ok(())
        })();
        result.map_err(|e| format!("frame {number}: {e}"))?;
    }
    if crate::json_mode() {
        crate::report_field("warnings", json!(worker.as_ref().unwrap().warnings));
    }
    drop(worker);
    let details = json!({"fps":fps,"start":frames[0],"end":frames.last(),"count":frames.len(),
        "skipped":skipped,"frames":stats,"samples":job["samples"], "seed":job["seed"]});
    if !temporary {
        crate::artifact(&dir, "png-sequence", details.clone());
    }
    if let Some(path) = mp4 {
        encode(&path, &dir, &frames, fps).map_err(|e| format!("{e}. Frames kept in {} for --resume", dir.display()))?;
        crate::artifact(&path, "mp4", details);
    }
    let _ = lock.unlock();
    drop(lock);
    if temporary {
        // Never remove unrelated files even after an interrupted render.
        for n in frames {
            let file = png(&dir, n);
            let _ = fs::remove_file(file.with_extension("png.digest"));
            let _ = fs::remove_file(file);
        }
        drop(stage);
        let _ = fs::remove_file(manifest);
        let _ = fs::remove_dir(dir);
    }
    if !crate::json_mode() {
        println!("Wrote {}", output.display());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn movie_round_trips_png_bars_as_limited_bt709() {
        if ["ffmpeg", "ffprobe"].iter().any(|name| {
            Command::new(name)
                .arg("-version")
                .output()
                .is_err_and(|e| e.kind() == io::ErrorKind::NotFound)
        }) {
            eprintln!("Skipping movie color test without FFmpeg and ffprobe");
            return;
        }
        let scratch = Scratch::new(&env::temp_dir().join("bars.mp4")).unwrap();
        let movie = scratch.0.join("bars.mp4");
        // Cover the usual HD 4:2:0 path and the odd-size 4:4:4 fallback.
        for (w, h) in [(1920_usize, 1080_usize), (321, 181)] {
            let path = png(&scratch.0, 1);
            let mut source = vec![0u8; w * h * 3];
            for (i, pixel) in source.chunks_exact_mut(3).enumerate() {
                let bar = i % w * 8 / w;
                for (channel, value) in pixel.iter_mut().enumerate() {
                    *value = if bar & (1 << channel) != 0 { 255 } else { 0 };
                }
            }
            let mut encoder = png::Encoder::new(fs::File::create(&path).unwrap(), w as u32, h as u32);
            encoder.set_color(png::ColorType::Rgb);
            encoder.write_header().unwrap().write_image_data(&source).unwrap();
            encode(&movie, &scratch.0, &[1], 24.).unwrap();
            let decoded = Command::new("ffmpeg")
                .args(["-v", "error", "-i"])
                .arg(&movie)
                .args([
                    "-frames:v",
                    "1",
                    "-vf",
                    "scale=in_color_matrix=bt709:in_range=tv",
                    "-f",
                    "rawvideo",
                    "-pix_fmt",
                    "rgb24",
                    "pipe:1",
                ])
                .output()
                .unwrap();
            assert!(decoded.status.success(), "{}", String::from_utf8_lossy(&decoded.stderr));
            assert_eq!(decoded.stdout.len(), source.len());
            // Compare interiors. Chroma subsampling mixes colors at boundaries.
            for bar in 0..8 {
                let at = (h / 2 * w + (2 * bar + 1) * w / 16) * 3;
                let a = &source[at..at + 3];
                let b = &decoded.stdout[at..at + 3];
                assert!(
                    a.iter().zip(b).all(|(x, y)| x.abs_diff(*y) <= 2),
                    "{w}x{h} bar {bar}: {a:?} -> {b:?}"
                );
            }
            let probe = Command::new("ffprobe")
                .args([
                    "-v",
                    "error",
                    "-select_streams",
                    "v:0",
                    "-show_entries",
                    "stream=color_space,color_primaries,color_transfer,color_range",
                    "-of",
                    "json",
                ])
                .arg(&movie)
                .output()
                .unwrap();
            assert!(probe.status.success());
            let info: Value = serde_json::from_slice(&probe.stdout).unwrap();
            let stream = &info["streams"][0];
            assert_eq!(stream["color_range"], "tv");
            for key in ["color_space", "color_primaries", "color_transfer"] {
                assert_eq!(stream[key], "bt709", "{key}");
            }
            fs::remove_file(&movie).unwrap();
        }
    }
}
