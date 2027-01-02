//! Render evaluated .blend frames. Blender runs only as the dependency
//! graph reader, optional UV field baker, compositor and color-managed PNG writer.
use serde_json::{json, Value};
use std::path::{Path, PathBuf};

#[cfg(any(target_os = "macos", feature = "cuda", test))]
mod diagnostics;
#[cfg(all(windows, feature = "cuda"))]
mod interrupt;
#[cfg(target_os = "macos")]
mod interrupt_macos;
#[cfg(any(target_os = "macos", feature = "cuda", test))]
mod packed;
#[cfg(any(target_os = "macos", feature = "cuda", test))]
mod snapshot;
#[cfg(target_os = "macos")]
use interrupt_macos as interrupt;

pub(crate) fn is_blend(name: &str) -> bool {
    extension(Path::new(name), "blend")
}

fn extension(path: &Path, expected: &str) -> bool {
    path.extension().is_some_and(|v| v.eq_ignore_ascii_case(expected))
}

fn frame(value: &str, flag: &str) -> Result<i32, String> {
    value
        .parse::<i32>()
        .ok()
        .filter(|n| (-1_048_574..=1_048_574).contains(n))
        .ok_or_else(|| format!("invalid value for {flag}: {value}"))
}

fn options(args: &[String]) -> Result<(PathBuf, Value), String> {
    let mut output = None;
    let mut sequence = None;
    let mut movie = None;
    let mut job = json!({
        "project": true, "samples": 96, "seed": 17431, "height": null, "frame": null, "layer": null
    });
    let mut seen = std::collections::HashSet::new();
    let mut args = args.iter();
    while let Some(option) = args.next() {
        let flag = option.as_str();
        if !seen.insert(flag) {
            return Err(format!("duplicate option {flag}"));
        }
        if matches!(flag, "--strict" | "--resume" | "--mp4-pathtrace") {
            job[&flag[2..]] = json!(true);
            continue;
        }
        if matches!(flag, "--no-denoise" | "--no-compositor" | "--no-export-cache") {
            job[&flag[5..]] = json!(false);
            continue;
        }
        let value = args
            .next()
            .filter(|s| !s.is_empty() && !s.starts_with("--"))
            .ok_or_else(|| format!("missing value for {flag}"))?;
        let invalid = || format!("invalid value for {flag}: {value}");
        match flag {
            "--out" => output = Some(PathBuf::from(value)),
            "--samples" | "--height" | "--seed" => {
                let n: u32 = value.parse().map_err(|_| invalid())?;
                if (flag == "--samples" && !(1..=8192).contains(&n))
                    || (flag == "--height" && !(4..=65536).contains(&n))
                {
                    return Err(invalid());
                }
                job[&flag[2..]] = json!(n);
            }
            "--frame" => job["frame"] = json!(frame(value, flag)?),
            "--mp4" => {
                let path = PathBuf::from(value);
                if !extension(&path, "mp4") {
                    return Err("--mp4 requires a .mp4 path".into());
                }
                movie = Some(path);
            }
            "--png-sequence" => sequence = Some(PathBuf::from(value)),
            "--mp4-range" => {
                let (a, b) = value.split_once(':').ok_or_else(invalid)?;
                let (a, b) = (frame(a, flag)?, frame(b, flag)?);
                if b < a {
                    return Err(invalid());
                }
                job["range"] = json!([a, b]);
            }
            "--fps" => {
                let fps = value.parse::<f64>().map_err(|_| invalid())?;
                if !(0.001..=32767.).contains(&fps) {
                    return Err(invalid());
                }
                job["fps"] = json!(fps);
            }
            "--layer" => job["layer"] = json!(value),
            _ => return Err(format!("unknown option for .blend render: {flag}")),
        }
    }
    if movie.is_some() || sequence.is_some() {
        if output.is_some() || !job["frame"].is_null() {
            return Err("use --mp4-range START:END for animation, without --out or --frame".into());
        }
        let dest = movie.as_ref().or(sequence.as_ref()).unwrap().clone();
        if movie.as_ref() == sequence.as_ref() {
            return Err("choose distinct movie and sequence paths".into());
        }
        job["animation"] = json!({"mp4":movie,"png":sequence});
        // A sequence owns a private live capture, never a still cache entry.
        job["export-cache"] = json!(false);
        return Ok((dest, job));
    }
    if let Some(option) = ["--resume", "--mp4-range", "--mp4-pathtrace", "--fps"]
        .into_iter()
        .find(|flag| seen.contains(flag))
    {
        return Err(format!("{option} requires --mp4 or --png-sequence"));
    }
    let output = output.ok_or("usage: neoblender render scene.blend --out new.png")?;
    if !extension(&output, "png") {
        return Err("render .blend requires --out with a .png extension".into());
    }
    Ok((output, job))
}

pub(crate) fn run(input: &Path, args: &[String]) -> Result<(), String> {
    let (output, mut job) = options(args)?;
    if !input.is_file() {
        return Err(format!("input file '{}' does not exist", input.display()));
    }
    if (job["animation"].is_null() || job["animation"]["mp4"].is_string()) && output.symlink_metadata().is_ok() {
        return Err(format!(
            "output '{}' already exists, choose a new path",
            output.display()
        ));
    }
    job["blend"] = json!(project_path(input).map_err(|e| e.to_string())?);
    #[cfg(all(windows, feature = "cuda"))]
    let _interrupt = interrupt::watch();
    render(&output, job)
}

// A verbatim Windows path (\\?\...) bypasses Blender's relative asset resolution.
fn project_path(path: &Path) -> std::io::Result<PathBuf> {
    if cfg!(windows) {
        std::path::absolute(path)
    } else {
        path.canonicalize()
    }
}

#[cfg(not(any(target_os = "macos", feature = "cuda")))]
fn render(_: &Path, _: Value) -> Result<(), String> {
    Err("rendering .blend projects currently requires Blender 5.3 and a Metal or CUDA/OptiX build".into())
}

#[cfg(any(target_os = "macos", feature = "cuda"))]
use project::render;

#[cfg(any(target_os = "macos", feature = "cuda"))]
mod project {
    use super::*;
    #[cfg(unix)]
    use std::os::unix::fs::DirBuilderExt;
    use std::{env, fs, process::Command};

    // Installed binaries must also work outside the checkout. Embed only
    // the reader and conversion modules, never a benchmark or a reference.
    macro_rules! bridge {
        ($($source:literal),+ $(,)?) => {
            [$(($source, include_str!(concat!("../../../", $source)))),+]
        };
    }

    const MODULES: &[(&str, &str)] = &bridge![
        "bench/huge/instanced.py",
        "bench/first_frame/bulk_mesh.py",
        "neoblender_bridge/blend_render/recapture.py",
        "neoblender_bridge/blend_render/animation.py",
        "neoblender_bridge/blend_render/export_dependencies.py",
        "bench/huge/atlas_surface.py",
        "bench/huge/export_cache.py",
        "bench/huge/strand_cache.py",
        "bench/huge/render_tangent.py",
        "bench/huge/bridge/config.py",
        "bench/huge/bridge/material_inputs.py",
        "bench/huge/bridge/node_graph.py",
        "bench/huge/bridge/displacement.py",
        "bench/integrated/compat/compat_math.py",
        "neoblender_bridge/blend_render/project_capture.py",
        "neoblender_bridge/blend_render/preflight.py",
        "neoblender_bridge/blend_render/light_links.py",
        "neoblender_bridge/blend_render/shutter.py",
        "neoblender_bridge/blend_render/temporal.py",
        "neoblender_bridge/blend_render/finish.py",
        "neoblender_bridge/blend_render/compositor.py",
        "neoblender_bridge/blend_render/displacement_values.py",
        "neoblender_bridge/blend_render/displacement_field.py",
        "neoblender_bridge/blend_render/surfaces.py",
        "neoblender_bridge/blend_render/fragments.py",
        "neoblender_bridge/blend_render/pencil.py",
        "neoblender_bridge/blend_render/fallback_camera.py",
        "neoblender_bridge/blend_render/generated_coords.py",
        "neoblender_bridge/blend_render/instance_fields.py",
        "neoblender_bridge/blend_render/light_range.py",
        "neoblender_bridge/blend_render/lamp_texture.py",
        "neoblender_bridge/blend_render/world.py",
        "neoblender_bridge/blend_render/directional_world.py",
        "neoblender_bridge/blend_render/hosek.py",
        "neoblender_bridge/blend_render/atmosphere.py",
        "neoblender_bridge/blend_render/sky_field.py",
        "neoblender_bridge/blend_render/hosek_xyz.csv",
    ];

    mod animation;
    use animation::Session;
    struct Scratch(
        PathBuf,
        Option<std::process::Child>,
        Option<snapshot::Ticket>,
        packed::Batch,
    );
    impl Scratch {
        fn new(output: &Path) -> std::io::Result<Self> {
            let parent = output
                .parent()
                .filter(|p| !p.as_os_str().is_empty())
                .unwrap_or(Path::new("."));
            fs::create_dir_all(parent)?;
            let parent = project_path(parent)?;
            // Exclusive creation even if a previous invocation was interrupted.
            for n in 0..128 {
                let dir = parent.join(format!(".neoblender-{}-{n}", std::process::id()));
                let builder = &mut fs::DirBuilder::new();
                #[cfg(unix)]
                builder.mode(0o700);
                match builder.create(&dir) {
                    Ok(()) => {
                        #[cfg(target_os = "macos")]
                        interrupt::created(&dir)?;
                        let scratch = Self(dir, None, None, packed::Batch::default());
                        for (file, source) in MODULES {
                            fs::write(scratch.0.join(Path::new(file).file_name().unwrap()), source)?;
                        }
                        return Ok(scratch);
                    }
                    Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
                    Err(e) => return Err(e),
                }
            }
            Err(std::io::ErrorKind::AlreadyExists.into())
        }

        fn spawn(&self, command: &mut Command) -> std::io::Result<std::process::Child> {
            #[cfg(target_os = "macos")]
            return interrupt::spawn(&self.0, command);
            #[cfg(not(target_os = "macos"))]
            command.spawn()
        }

        fn command(&self, script: &str, job: &Value) -> Command {
            let exe = env::var_os("NEOBLENDER_BLENDER")
                .or_else(|| env::var_os("HYPERBLEND_BLENDER"))
                .unwrap_or_else(|| {
                    #[cfg(windows)]
                    let app = PathBuf::from(env::var_os("ProgramFiles").unwrap_or_default())
                        .join("Blender Foundation/Blender 5.3/blender.exe");
                    #[cfg(not(windows))]
                    let app = Path::new("/Applications/Blender.app/Contents/MacOS/Blender");
                    if app.is_file() {
                        app.into()
                    } else {
                        "blender".into()
                    }
                });
            let mut cmd = Command::new(&exe);
            // On Windows even an exception handler inherited from Blender can
            // pin its working directory after the writer exits. All project
            // paths are absolute. Use the executable's directory when known,
            // never the untrusted input file's directory.
            #[cfg(windows)]
            let cwd = Path::new(&exe)
                .parent()
                .filter(|dir| dir.is_absolute())
                .unwrap_or(&self.0);
            #[cfg(not(windows))]
            let cwd = &self.0;
            // Use the same large-project boundary as check_file. Loading
            // lazily lets configure() reject unsupported cameras and layers
            // before evaluation without first importing a second scene.
            let large = job["blend"]
                .as_str()
                .and_then(|p| fs::metadata(p).ok())
                .is_some_and(|m| m.len() >= 128 << 20);
            cmd.args(["-b", "--factory-startup", "--disable-autoexec"]);
            if large && matches!(script, "instanced.py" | "animation.py") && job["strict"] != true {
                cmd.arg("--disable-depsgraph-on-file-load");
            }
            // Extra workers help procedural evaluation. Keep the original
            // budget for heavy snapshots and their compositor, where more
            // workers can change stroke ordering and increase peak memory.
            let threads = if large || script == "finish.py" {
                3
            } else {
                std::thread::available_parallelism().map_or(3, |n| n.get().min(10))
            };
            cmd.args(["-t", &threads.to_string(), "--python-exit-code", "1", "-P"])
                .arg(self.0.join(script))
                .arg("--")
                .arg(job.to_string())
                .env("NB_PACK_IMAGES", "1")
                .current_dir(cwd);
            cmd
        }

        fn blender(&self, script: &str, job: &Value) -> Result<(), String> {
            let mut cmd = self.command(script, job);
            #[cfg(windows)]
            interrupt::check()?;
            use std::process::Stdio;
            cmd.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
            let result = self
                .spawn(&mut cmd)
                .and_then(std::process::Child::wait_with_output)
                .map_err(|e| {
                    format!(
                        "could not start Blender {:?}: {e}. Set NEOBLENDER_BLENDER to Blender 5.3",
                        cmd.get_program()
                    )
                })?;
            self.check(script, result)
        }

        // A single-layer still can hand its immutable snapshot to the
        // tracer and wait on stdin in the very same Blender process. Spool
        // both logs to a private file: a full stdout pipe must never block
        // the ready signal. Scratch owns the child on every error path.
        fn read_project(&mut self, job: &Value) -> Result<(), String> {
            if job["shutter_index"].as_u64().is_some_and(|i| i != 0) {
                return self.blender("instanced.py", job);
            }
            let retain = !job["layer"].is_string()
                && !job["blend"]
                    .as_str()
                    .and_then(|p| fs::metadata(p).ok())
                    .is_some_and(|m| m.len() > 256 << 20);
            if !retain && !cfg!(target_os = "macos") {
                return self.blender("instanced.py", job);
            }
            let mut args = job.clone();
            args["retain_writer"] = json!(retain);
            args["native_png"] = json!(job["native_png"] != false);
            let ready = if cfg!(target_os = "macos") {
                args["compile_ahead"] = json!(true);
                "program-ready"
            } else {
                "writer-ready"
            };
            self.start_reader("instanced.py", &args)?;
            self.await_reader(&self.0.join(ready))
        }

        fn preparing(&self) -> bool {
            cfg!(target_os = "macos") && self.1.is_some() && self.0.join("program-ready").is_file()
        }

        // The early fence never authorizes cache publication, film reuse or
        // sample submission. Only the final fence (or clean reader exit) does.
        fn sealed(&mut self, details: &mut Value) {
            if self.1.is_some() {
                details["retained_writer"] = json!(true);
            }
            if let Some(ticket) = &mut self.2 {
                ticket.begin(&self.0);
            }
        }

        fn start_reader(&mut self, script: &str, args: &Value) -> Result<(), String> {
            use std::process::Stdio;
            let log = fs::File::create(self.0.join("reader.log")).map_err(|e| e.to_string())?;
            let mut cmd = self.command(script, args);
            cmd.stdin(Stdio::piped())
                .stdout(log.try_clone().map_err(|e| e.to_string())?)
                .stderr(log);
            let child = self
                .spawn(&mut cmd)
                .map_err(|e| format!("could not start Blender: {e}. Set NEOBLENDER_BLENDER to Blender 5.3"))?;
            self.1 = Some(child);
            Ok(())
        }

        // A reader that cannot produce a fixed-topology delta still has
        // to reload the file. Keep its interpreter for the remaining
        // samples. Scratch owns it until EOF, including on render errors.
        fn recapture(&mut self, job: &Value, target: &Path) -> Result<(), String> {
            use std::io::Write;
            if self.1.is_none() {
                self.start_reader("recapture.py", job)?;
            }
            let input = self.1.as_mut().unwrap().stdin.as_mut().ok_or("missing shutter input")?;
            writeln!(input, "{job}").map_err(|e| e.to_string())?;
            let ready = target.join("snapshot-ready");
            self.await_reader(&ready)?;
            ready
                .is_file()
                .then_some(())
                .ok_or_else(|| "shutter reader exited early".into())
        }

        fn await_reader(&mut self, ready: &Path) -> Result<(), String> {
            while !ready.try_exists().map_err(|e| e.to_string())? {
                self.3.pump(&self.0, false).map_err(|e| format!("packed PNG: {e}"))?;
                #[cfg(windows)]
                interrupt::check()?;
                if self
                    .1
                    .as_mut()
                    .unwrap()
                    .try_wait()
                    .map_err(|e| e.to_string())?
                    .is_some()
                {
                    let output = self.1.take().unwrap().wait_with_output().map_err(|e| e.to_string())?;
                    self.check("instanced.py", output)?;
                    return self.3.pump(&self.0, true).map_err(|e| format!("packed PNG: {e}"));
                }
                std::thread::sleep(std::time::Duration::from_millis(4));
            }
            let complete = ready.file_name().is_none_or(|name| name != "program-ready");
            self.3.pump(&self.0, complete).map_err(|e| format!("packed PNG: {e}"))
        }

        // Overlap import of the display settings with a long exposure. The
        // child has no access to the film until we send the success byte.
        // Limit this to small, single-layer projects to bound peak memory.
        fn preload(&mut self, job: &Value, details: &Value) {
            use std::process::Stdio;
            // A backend can also request a preload for a still. Never
            // replace a live reader: Scratch must finish or reap it.
            if self.1.is_some()
                || self.2.as_ref().is_some_and(|ticket| ticket.hit)
                || details["pass_plan"].as_object().is_some_and(|p| p.len() > 1)
                || !job["blend"]
                    .as_str()
                    .and_then(|p| fs::metadata(p).ok())
                    .is_some_and(|m| m.len() <= 32 << 20)
            {
                return;
            }
            let mut preload = job.clone();
            preload["layer_paths"] = json!({});
            preload["wait_for_film"] = json!(true);
            let mut cmd = self.command("finish.py", &preload);
            cmd.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped());
            self.1 = self.spawn(&mut cmd).ok();
        }

        fn finish(&mut self, job: &Value) -> Result<(), String> {
            use std::io::Write;
            let Some(mut child) = self.1.take() else {
                return self.blender("finish.py", job);
            };
            if let Some(mut input) = child.stdin.take() {
                // A load failure closes stdin early. Always reap the child
                // and report the actual Blender diagnostic in that case.
                let _ = input.write_all(b"1");
            }
            let result = child.wait_with_output().map_err(|e| e.to_string())?;
            self.check("finish.py", result)
        }

        fn check(&self, script: &str, result: std::process::Output) -> Result<(), String> {
            if !result.status.success() {
                let message = fs::read_to_string(self.0.join("error.txt")).unwrap_or_else(|_| {
                    let mut log = result.stdout;
                    log.extend(result.stderr);
                    if log.is_empty() {
                        use std::io::{Read, Seek, SeekFrom};
                        if let Ok(mut file) = fs::File::open(self.0.join("reader.log")) {
                            let _ = file.seek(SeekFrom::End(-2500));
                            let _ = file.take(2500).read_to_end(&mut log);
                        }
                    }
                    String::from_utf8_lossy(&log[log.len().saturating_sub(2500)..]).into_owned()
                });
                return Err(format!("Blender {script} failed ({}): {message}", result.status));
            }
            Ok(())
        }
    }

    impl Drop for Scratch {
        fn drop(&mut self) {
            #[cfg(target_os = "macos")]
            let _registration = interrupt::Retire(&self.0);
            if let Some(child) = self.1.take() {
                // wait_with_output closes stdin, cancelling a pending finish
                // and draining both logs before removing the scratch folder.
                let _ = child.wait_with_output();
            }
            drop(std::mem::take(&mut self.3));
            drop(self.2.take()); // join the export verifier before removing its scratch
                                 // On Windows a child can finish with its working directory
                                 // still held open briefly (notably after a Python exception).
            let mut attempts = 0;
            loop {
                match fs::remove_dir_all(&self.0) {
                    Ok(()) => break,
                    Err(e) if e.kind() == std::io::ErrorKind::NotFound => break,
                    Err(e) if cfg!(windows) && matches!(e.raw_os_error(), Some(32 | 145)) && attempts < 7 => {
                        std::thread::sleep(std::time::Duration::from_millis(10 << attempts));
                        attempts += 1;
                    }
                    Err(e) => {
                        eprintln!("could not remove scratch directory {}: {e}", self.0.display());
                        break;
                    }
                }
            }
        }
    }

    // A shutter sample owns exactly one temporary snapshot. Drop it
    // before asking Blender for the next one, even on early return.
    fn capture(
        output: &Path,
        job: &mut Value,
        motion: &mut Option<String>,
        reader: Option<&mut Scratch>,
        session: &mut Option<Session>,
    ) -> Result<(Scratch, Value), String> {
        let mut scratch =
            Scratch::new(output).map_err(|e| format!("cannot prepare output {}: {e}", output.display()))?;
        if reader.is_none() && session.is_none() {
            let cmd = scratch.command("instanced.py", job);
            if let Some(mut ticket) = snapshot::Ticket::new(job, Path::new(cmd.get_program())) {
                if ticket.restore(&scratch.0).is_err() {
                    // Never overlay a failed restore with new data.
                    drop(scratch);
                    scratch = Scratch::new(output).map_err(|e| e.to_string())?;
                }
                job["track_inputs"] = json!(!ticket.hit);
                scratch.2 = Some(ticket);
            }
        }
        job["out"] = json!(scratch.0);
        let read = if let Some(movie) = session {
            movie.request("capture", job)
        } else if scratch.2.as_ref().is_some_and(|t| t.hit) {
            Ok(())
        } else if let Some(worker) = reader {
            // A failed worker must not cost us motion blur. Retry once
            // in a clean process with a new, empty snapshot directory.
            if worker.recapture(job, &scratch.0).is_err() {
                drop(scratch);
                return capture(output, job, motion, None, session);
            }
            Ok(())
        } else {
            scratch.read_project(job)
        };
        if let Err(error) = read {
            if let Ok(camera) = fs::read_to_string(scratch.0.join("shutter-camera")) {
                *motion = Some(camera);
            }
            return Err(error);
        }
        let bytes = fs::read(scratch.0.join("summary.json")).map_err(|e| format!("missing project summary: {e}"))?;
        let details = serde_json::from_slice(&bytes).map_err(|e| e.to_string())?;
        // Only retry when an unsupported field is UV-local. A fresh snapshot
        // keeps partial atlas writes out of the result, including on failure.
        let mut details: Value = details;
        if let Some(fields) = details.as_object_mut().and_then(|d| d.remove("bake_fields")) {
            if job.get("bake_fields").is_none() && fields.as_array().is_some_and(|a| !a.is_empty()) {
                job["bake_fields"] = fields;
                drop(scratch);
                return capture(output, job, motion, None, session);
            }
        }
        if !scratch.preparing() {
            scratch.sealed(&mut details);
        }
        Ok((scratch, details))
    }

    fn record(details: &mut Value, report: &Value, all: &mut Vec<String>) -> Result<(), String> {
        if report["sequence"].is_object() {
            details["sequence"] = report["sequence"].clone();
        }
        let mut warnings = details
            .as_object_mut()
            .and_then(|d| d.remove("notes"))
            .and_then(|notes| serde_json::from_value::<Vec<String>>(notes).ok())
            .ok_or("invalid project diagnostics")?;
        let labels = details
            .as_object_mut()
            .unwrap()
            .remove("surface_labels")
            .unwrap_or(Value::Null);
        if let Some(contacts) = report["surface_contacts"].as_array() {
            for pair in contacts {
                let label = |i: usize| {
                    pair[i]
                        .as_u64()
                        .and_then(|k| labels[k as usize].as_str())
                        .ok_or("invalid contact diagnostic")
                };
                warnings.push(format!(
                    "{} and {}: overlapping faces within ray precision, contact shadows may differ",
                    label(0)?,
                    label(1)?
                ));
            }
        }
        all.extend(warnings);
        Ok(())
    }

    /// Per-layer timings. Pipeline creation and BVH construction overlap.
    /// Report actual GPU time separately from the host's critical path.
    #[derive(Default)]
    struct Times {
        capture: f64,
        overlap: f64,
        pipeline: f64,
        build: f64,
        trace: f64,
        submit: f64,
        setups: f64,
        archives: Vec<String>,
        max_command_ms: Option<f64>,
    }

    impl Times {
        fn add(&mut self, report: &Value) {
            self.pipeline += report["pipeline_ready_ms"].as_f64().unwrap_or_default();
            self.build += report["bvh_ready_ms"].as_f64().unwrap_or_default();
            self.setups += report["load_ms"].as_f64().unwrap_or_default();
            self.trace += report["trace_ms"][0].as_f64().unwrap_or_default();
            self.submit += report["ms"][0].as_f64().unwrap_or_default();
            if let Some(ms) = report["metal_commands"]["max_ms"].as_f64() {
                self.max_command_ms = Some(ms.max(self.max_command_ms.unwrap_or_default()));
            }
            if let Some(status) = report["archive"]["status"].as_str() {
                self.archives.push(status.to_owned());
            }
        }

        fn summary(&self, wall: std::time::Duration) -> Value {
            json!({
                "capture_ms": self.capture,
                "reader_overlap_ms": self.overlap,
                "pipeline_ms": self.pipeline,
                "acceleration_ms": self.build,
                "setup_ms": self.setups,
                "trace_gpu_ms": self.trace,
                "trace_wall_ms": self.submit,
                "layer_ms": wall.as_secs_f64() * 1000.0,
                "pipeline_archives": self.archives,
                "max_command_ms": self.max_command_ms,
            })
        }
    }

    fn trace(
        output: &Path,
        job: &mut Value,
        motion: &mut Option<String>,
        session: &mut Option<Session>,
    ) -> Result<(Scratch, Value, Vec<String>), String> {
        #[cfg(target_os = "macos")]
        use neoblender_render::huge::instanced;
        let start = std::time::Instant::now();
        let cached = session.as_mut().and_then(|s| s.take(job));
        let (mut scratch, mut details) = match cached {
            Some(pair) => pair,
            None => capture(output, job, motion, None, session)?,
        };
        if let Some(movie) = session {
            movie.prepare(&details, job);
        }
        let mut times = Times {
            capture: start.elapsed().as_secs_f64() * 1000.0,
            ..Default::default()
        };
        let samples = job["samples"].as_u64().unwrap() as u32;
        let seed = job["seed"].as_u64().unwrap() as u32;
        let mut warnings = Vec::new();
        let native_error = |e: String| format!("NeoBlender project render failed: {e}");
        let shutter = details["shutter"].as_array().cloned();
        if let Some(steps) = &shutter {
            *motion = details["camera"].as_str().map(str::to_owned);
            let capture_info = details["shutter_cache"].clone();
            let shared = capture_info["captures"] == 1;
            #[cfg(target_os = "macos")]
            let mut film = session.as_mut().map(|m| std::mem::take(&mut m.gpu)).unwrap_or_default();
            #[cfg(not(target_os = "macos"))]
            let mut film = neoblender_render::optix_project::Exposure::new(
                shared,
                job["strict"] == true,
                #[cfg(windows)]
                Some(interrupt::cancelled),
                #[cfg(not(windows))]
                None,
            );
            #[cfg(not(target_os = "macos"))]
            let mut strata = Vec::new();
            if shared && session.is_none() {
                scratch.preload(job, &details);
            }
            let common = shared.then(|| details.clone());
            let mut reader = if session.is_none() && !shared && steps.len() > 2 && details["stroke_geometry"] == true {
                Scratch::new(output).ok()
            } else {
                None
            };
            for (i, step) in steps.iter().enumerate() {
                if let Some(snapshot) = &common {
                    details = snapshot.clone();
                } else if i != 0 {
                    drop(scratch);
                    job["shutter_index"] = json!(i);
                    let next;
                    let begin = std::time::Instant::now();
                    (scratch, next) = capture(output, job, motion, reader.as_mut(), session)?;
                    times.capture += begin.elapsed().as_secs_f64() * 1000.0;
                    for field in [
                        "shutter",
                        "camera",
                        "width",
                        "height",
                        "view_layer",
                        "denoising",
                        "compositing",
                    ] {
                        if next[field] != details[field] {
                            return Err(format!("{field} changed inside shutter"));
                        }
                    }
                    details = next;
                }
                let n = step["samples"].as_u64().ok_or("invalid shutter plan")? as u32;
                let stream = seed.wrapping_add((i as u32).wrapping_mul(0x9e37_79b9));
                let report = film.sample(&scratch.0, n, stream).map_err(native_error)?;
                #[cfg(not(target_os = "macos"))]
                {
                    warnings.extend(
                        report["warnings"]
                            .as_array()
                            .into_iter()
                            .flatten()
                            .filter_map(Value::as_str)
                            .map(str::to_owned),
                    );
                    strata.push(report["optix"].clone());
                }
                times.add(&report);
                record(&mut details, &report, &mut warnings)?;
                details["shared_filter"] = report["shared_filter"].clone();
            }
            // Include reader shutdown in the layer timing, before film
            // reconstruction and before any subsequent layer can start.
            if let Some(worker) = reader {
                let start = std::time::Instant::now();
                drop(worker);
                times.capture += start.elapsed().as_secs_f64() * 1000.;
            }
            #[cfg(not(target_os = "macos"))]
            {
                let mut seconds = std::collections::BTreeMap::<&str, f64>::new();
                for step in &strata {
                    for (key, value) in step["seconds"].as_object().ok_or("missing OptiX timing")? {
                        *seconds.entry(key.as_str()).or_default() += value.as_f64().ok_or("invalid OptiX timing")?;
                    }
                }
                details["optix"] =
                    json!({"device": strata.first().map(|v| &v["device"]), "seconds":seconds, "steps":strata});
            }
            if !capture_info.is_null() {
                details["shutter_cache"] = capture_info;
            }
            #[cfg(target_os = "macos")]
            let completed = if let Some(movie) = session.as_mut().filter(|_| details["sequence_cache"]["captures"] == 1)
            {
                let completed = film.finish_frame(&scratch.0, samples);
                movie.gpu = film;
                completed
            } else {
                film.finish(&scratch.0, samples)
            };
            #[cfg(not(target_os = "macos"))]
            let completed = film.finish(&scratch.0, samples);
            if let Some(denoiser) = completed.map_err(native_error)? {
                details["denoiser"] = json!(denoiser);
            }
        }
        if shutter.is_none() {
            #[cfg(not(target_os = "macos"))]
            if session.is_none() {
                scratch.preload(job, &details);
            }
            #[cfg(not(target_os = "macos"))]
            let report = neoblender_render::optix_project::render_interruptible(
                &scratch.0,
                samples,
                seed,
                job["strict"] == true,
                #[cfg(windows)]
                Some(interrupt::cancelled),
                #[cfg(not(windows))]
                None,
            )
            .map_err(native_error)?;
            #[cfg(not(target_os = "macos"))]
            {
                warnings.extend(
                    report["warnings"]
                        .as_array()
                        .into_iter()
                        .flatten()
                        .filter_map(Value::as_str)
                        .map(str::to_owned),
                );
                details["optix"] = report["optix"].clone();
            }
            #[cfg(target_os = "macos")]
            let report = if let Some(movie) = session.as_mut().filter(|_| details["sequence_cache"]["captures"] == 1) {
                movie.gpu.frame(&scratch.0, samples, seed)
            } else if scratch.preparing() {
                let dir = scratch.0.clone();
                let begin = std::time::Instant::now();
                instanced::render_during_export(&dir, samples, seed, &mut || {
                    scratch.await_reader(&dir.join("writer-ready"))?;
                    times.overlap = begin.elapsed().as_secs_f64() * 1000.;
                    times.capture += times.overlap;
                    scratch.sealed(&mut details);
                    Ok(())
                })
            } else {
                instanced::render(&scratch.0, samples, seed, 1, "combined")
            }
            .map_err(native_error)?;
            times.add(&report);
            record(&mut details, &report, &mut warnings)?;
            details["shared_filter"] = report["shared_filter"].clone();
            if details["denoising"] == true {
                details["denoiser"] = report["denoiser"].clone();
            }
        }
        details["timings"] = times.summary(start.elapsed());
        warnings.sort();
        warnings.dedup();
        Ok((scratch, details, warnings))
    }

    fn private_layer(
        output: &Path,
        job: &mut Value,
        motion: &mut Option<String>,
        session: &mut Option<Session>,
    ) -> Result<(Scratch, Value, Vec<String>), String> {
        #[cfg(not(target_os = "macos"))]
        return trace(output, job, motion, session);
        #[cfg(target_os = "macos")]
        {
            // A reset invalidates all GPU state, even for a late guide or
            // matte write. Retry before considering the still-image fallback.
            let original = job.clone();
            let start = std::time::Instant::now();
            let mut reset = false;
            let result = neoblender_render::metal_work::project_layer(|retry| {
                if retry {
                    reset = true;
                    *job = original.clone();
                    if let Some(movie) = session {
                        movie.reset();
                    }
                    *motion = None;
                }
                trace(output, job, motion, session)
            });
            if reset {
                *motion = None;
                let (scratch, mut details, mut warnings) = result?;
                details["timings"]["gpu_reset_retries"] = json!(1);
                details["timings"]["layer_ms"] = json!(start.elapsed().as_secs_f64() * 1000.);
                let name = details["view_layer"].as_str().unwrap_or("View Layer");
                warnings.push(format!("{name}: GPU reset, rendered the complete layer again"));
                return Ok((scratch, details, warnings));
            }
            result
        }
    }

    fn trace_layer(
        output: &Path,
        job: &mut Value,
        session: &mut Option<Session>,
    ) -> Result<(Scratch, Value, Vec<String>), String> {
        let mut motion = None;
        let original = job.clone();
        let retry_frame = session.as_ref().is_some_and(Session::has_deltas);
        let mut result = private_layer(output, job, &mut motion, session);
        // Only the still reader delegates packed PNG decoding to the host.
        if session.is_none() && result.as_ref().is_err_and(|e| e.contains("packed PNG: ")) {
            #[cfg(windows)]
            interrupt::check()?;
            *job = original;
            job["native_png"] = json!(false);
            motion = None;
            result = private_layer(output, job, &mut motion, session);
        } else if let (Err(reason), true, Some(movie)) = (&result, retry_frame, session.as_mut()) {
            let mut fresh = original;
            // A change detected by the native loader may need the complete
            // snapshot. Retry the same frame with all shutter samples intact.
            #[cfg(windows)]
            interrupt::check()?;
            movie.reset();
            fresh.as_object_mut().unwrap().remove("sequence_frames");
            *job = fresh;
            motion = None;
            let why = reason.clone();
            result = private_layer(output, job, &mut motion, session);
            if let Ok((_, details, _)) = &mut result {
                details["sequence_cache"] = json!({"captures":0,"reason":why});
            }
        }
        Ok(match result {
            Ok(result) => result,
            Err(error) => {
                #[cfg(windows)]
                interrupt::check()?;
                if job["strict"] == true {
                    return Err(error);
                }
                let Some(camera) = motion else { return Err(error) };
                // Never publish a partial exposure. A discontinuity or an
                // unsupported animated node may still have a valid still.
                job["still"] = json!(true);
                job["shutter_index"] = json!(0);
                let (scratch, details, mut warnings) = private_layer(output, job, &mut None, session)?;
                warnings.push(format!("{camera} / Motion Blur: {error}, rendered without motion blur"));
                (scratch, details, warnings)
            }
        })
    }

    pub(super) fn render(output: &Path, job: Value) -> Result<(), String> {
        #[cfg(target_os = "macos")]
        let _interrupt = interrupt::watch().map_err(|e| e.to_string())?;
        if job["animation"].is_object() {
            return animation::run(output, job);
        }
        frame_output(output, job, &mut None).map(|_| ())
    }

    fn frame_output(output: &Path, mut job: Value, session: &mut Option<Session>) -> Result<Value, String> {
        let original = job.clone();
        let (mut scratch, mut details, mut warnings) = trace_layer(output, &mut job, session)?;
        // Hold all completed films until the compositor has consumed them.
        // No path is taken from the source project.
        let mut layers = Vec::new();
        job["layer_paths"] = json!({});
        if let Some(plan) = details["pass_plan"].as_object().cloned() {
            for name in plan.keys() {
                if details["view_layer"] == *name {
                    continue;
                }
                let mut other = original.clone();
                other["layer"] = json!(name);
                other.as_object_mut().unwrap().remove("sequence_frames");
                match trace_layer(output, &mut other, session) {
                    Ok((film, info, notes)) => {
                        if info["pass_plan"] != details["pass_plan"] || info["view_layer"] != *name {
                            return Err(format!("changed compositor inputs on layer {name}"));
                        }
                        details["timings"]["additional_layers"][name] = info["timings"].clone();
                        warnings.extend(notes);
                        job["layer_paths"][name] = json!(film.0);
                        layers.push(film);
                    }
                    Err(error) if job["strict"] != true => {
                        warnings.push(format!("{name}: skipping compositor, layer failed: {error}"));
                        details["compositing"] = json!(false);
                        job["compositor"] = json!(false);
                        break;
                    }
                    Err(error) => return Err(format!("layer {name}: {error}")),
                }
            }
        }
        let start = std::time::Instant::now();
        #[cfg(windows)]
        interrupt::check()?;
        let complete = job.get("compositor") == original.get("compositor")
            && details["shutter"]
                .as_array()
                .is_none_or(|_| details["shutter_cache"]["captures"] == 1)
            && scratch.2.is_some()
            && layers.iter().all(|s| s.2.is_some());
        let film = complete
            .then(|| {
                snapshot::film_key(
                    std::iter::once(&scratch)
                        .chain(&layers)
                        .map(|s| (s.2.as_ref().unwrap(), s.0.as_path())),
                )
                .ok()
            })
            .flatten();
        let reuse = film.as_ref().is_some_and(|hash| {
            layers.iter().all(|s| s.2.as_ref().is_some_and(|t| t.hit))
                && scratch.2.as_ref().is_some_and(|t| t.post_matches(hash))
                && fs::rename(scratch.0.join("previous.png"), scratch.0.join("result.png")).is_ok()
        });
        let result = if let Some(movie) = session {
            movie.request("finish", &job)
        } else if reuse {
            Ok(())
        } else {
            scratch.finish(&job)
        }
        .or_else(|error| {
            if details["retained_writer"] != true {
                return Err(error);
            }
            // Some engines expose different compositor sockets after a
            // render. Retry with the original scene before omitting any
            // passes, including in strict mode. Keep the same traced film.
            details["retained_writer"] = json!(false);
            scratch
                .blender("finish.py", &job)
                .map_err(|retry| format!("{error}. Reload: {retry}"))
        });
        if let Err(error) = result {
            if job["strict"] == true || details["compositing"] != true {
                return Err(error);
            }
            // Re-open a clean scene after a compositor error. Never reuse a
            // partially rewritten node tree or re-trace an expensive layer.
            job["compositor"] = json!(false);
            if let Some(movie) = session {
                movie.request("finish", &job)
            } else {
                scratch.blender("finish.py", &job)
            }
            .map_err(|retry| format!("{error}. Camera film: {retry}"))?;
            let layer = details["view_layer"].as_str().unwrap_or("View Layer");
            warnings.push(format!(
                "{layer}: skipping compositor, could not finish the saved graph: {error}"
            ));
            details["compositing"] = json!(false);
        }
        details["timings"]["finish_ms"] = json!(start.elapsed().as_secs_f64() * 1000.0);
        let publishing = std::time::Instant::now();
        let complete = complete && job.get("compositor") == original.get("compositor");
        let describe = |s: &mut Scratch, film: Option<&str>| match &mut s.2 {
            Some(ticket) => ticket.finish(&s.0, complete, film),
            None => json!({"hit": false, "status": if job["export-cache"]==false {"off"} else {"bypassed"}}),
        };
        let mut cache = describe(&mut scratch, film.as_deref());
        cache["post_reused"] = json!(reuse);
        cache["additional_layers"] = Value::Array(layers.iter_mut().map(|s| describe(s, None)).collect());
        details["export_cache"] = cache;
        details["timings"]["cache_write_ms"] = json!(publishing.elapsed().as_secs_f64() * 1000.);
        diagnostics::order(&mut warnings);
        if let Some(movie) = session {
            movie.warnings(&warnings);
        } else if crate::json_mode() {
            crate::report_field("warnings", json!(warnings));
        } else {
            for note in diagnostics::summary(&warnings) {
                eprintln!("render: {note}");
            }
        }
        // Publish atomically on the same filesystem without overwriting a
        // concurrent writer, an existing symlink, or the input via an alias.
        #[cfg(windows)]
        interrupt::check()?;
        fs::hard_link(scratch.0.join("result.png"), output)
            .map_err(|e| format!("cannot publish {}: {e}", output.display()))?;
        details["samples"] = job["samples"].clone();
        details["seed"] = job["seed"].clone();
        details["engine"] = json!(if cfg!(target_os = "macos") {
            "neoblender-metal"
        } else {
            "neoblender-optix"
        });
        if let Some(movie) = session {
            movie.retain(scratch);
            return Ok(details);
        }
        crate::artifact(output, "png", details);
        if !crate::json_mode() {
            println!("Wrote {}", output.display());
        }
        Ok(Value::Null)
    }
}
