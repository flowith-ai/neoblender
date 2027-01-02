//! Render one evaluated .blend frame. Blender runs only as the dependency
//! graph reader, optional UV field baker, compositor and color-managed PNG writer.
use serde_json::{json, Value};
use std::path::{Path, PathBuf};

#[cfg(any(target_os = "macos", feature = "cuda", test))]
mod diagnostics;

pub(crate) fn is_blend(name: &str) -> bool {
    extension(Path::new(name), "blend")
}

fn extension(path: &Path, expected: &str) -> bool {
    path.extension().is_some_and(|v| v.eq_ignore_ascii_case(expected))
}

fn options(args: &[String]) -> Result<(PathBuf, Value), String> {
    let mut output = None;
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
        if flag == "--strict" {
            job["strict"] = json!(true);
            continue;
        }
        if matches!(flag, "--no-denoise" | "--no-compositor") {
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
            "--frame" => {
                let frame: i32 = value.parse().map_err(|_| invalid())?;
                if !(-1_048_574..=1_048_574).contains(&frame) {
                    return Err(invalid());
                }
                job["frame"] = json!(frame);
            }
            "--layer" => job["layer"] = json!(value),
            _ => return Err(format!("unknown option for .blend render: {flag}")),
        }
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
    if output.symlink_metadata().is_ok() {
        return Err(format!(
            "output '{}' already exists, choose a new PNG",
            output.display()
        ));
    }
    job["blend"] = json!(project_path(input).map_err(|e| e.to_string())?);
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
        "neoblender_bridge/blend_render/surfaces.py",
        "neoblender_bridge/blend_render/fragments.py",
        "neoblender_bridge/blend_render/pencil.py",
        "neoblender_bridge/blend_render/fallback_camera.py",
        "neoblender_bridge/blend_render/generated_coords.py",
        "neoblender_bridge/blend_render/light_range.py",
        "neoblender_bridge/blend_render/lamp_texture.py",
        "neoblender_bridge/blend_render/world.py",
        "neoblender_bridge/blend_render/directional_world.py",
        "neoblender_bridge/blend_render/hosek.py",
        "neoblender_bridge/blend_render/atmosphere.py",
        "neoblender_bridge/blend_render/hosek_xyz.csv",
    ];

    struct Scratch(PathBuf, Option<std::process::Child>);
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
                        let scratch = Self(dir, None);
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
            let mut cmd = Command::new(exe);
            cmd.args([
                "-b",
                "--factory-startup",
                "--disable-autoexec",
                "-t",
                "3",
                "--python-exit-code",
                "1",
                "-P",
            ])
            .arg(self.0.join(script))
            .arg("--")
            .arg(job.to_string())
            .env("NB_PACK_IMAGES", "1")
            .current_dir(&self.0);
            cmd
        }

        fn blender(&self, script: &str, job: &Value) -> Result<(), String> {
            let mut cmd = self.command(script, job);
            let result = cmd.output().map_err(|e| {
                format!(
                    "could not start Blender {:?}: {e}. Set NEOBLENDER_BLENDER to Blender 5.3",
                    cmd.get_program()
                )
            })?;
            self.check(script, result)
        }

        // Overlap import of the display settings with a long exposure. The
        // child has no access to the film until we send the success byte.
        // Limit this to small, single-layer projects to bound peak memory.
        fn preload(&mut self, job: &Value, details: &Value) {
            use std::process::Stdio;
            if details["pass_plan"].as_object().is_some_and(|p| p.len() > 1)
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
            self.1 = self
                .command("finish.py", &preload)
                .stdin(Stdio::piped())
                .stdout(Stdio::piped())
                .stderr(Stdio::piped())
                .spawn()
                .ok();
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
                    String::from_utf8_lossy(&log[log.len().saturating_sub(2500)..]).into_owned()
                });
                return Err(format!("Blender {script} failed ({}): {message}", result.status));
            }
            Ok(())
        }
    }

    impl Drop for Scratch {
        fn drop(&mut self) {
            if let Some(child) = self.1.take() {
                // wait_with_output closes stdin, cancelling a pending finish
                // and draining both logs before removing the scratch folder.
                let _ = child.wait_with_output();
            }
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
    fn capture(output: &Path, job: &mut Value, motion: &mut Option<String>) -> Result<(Scratch, Value), String> {
        let scratch = Scratch::new(output).map_err(|e| format!("cannot prepare output {}: {e}", output.display()))?;
        job["out"] = json!(scratch.0);
        if let Err(error) = scratch.blender("instanced.py", job) {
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
                return capture(output, job, motion);
            }
        }
        Ok((scratch, details))
    }

    fn record(details: &mut Value, report: &Value, all: &mut Vec<String>) -> Result<(), String> {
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

    fn trace(
        output: &Path,
        job: &mut Value,
        motion: &mut Option<String>,
    ) -> Result<(Scratch, Value, Vec<String>), String> {
        #[cfg(target_os = "macos")]
        use neoblender_render::huge::instanced;
        let (mut scratch, mut details) = capture(output, job, motion)?;
        let samples = job["samples"].as_u64().unwrap() as u32;
        let seed = job["seed"].as_u64().unwrap() as u32;
        let mut warnings = Vec::new();
        let native_error = |e: String| format!("NeoBlender project render failed: {e}");
        #[cfg(not(target_os = "macos"))]
        if details["shutter"].is_array() {
            *motion = details["camera"].as_str().map(str::to_owned);
            return Err("OptiX supports a single shutter instant".into());
        }
        #[cfg(target_os = "macos")]
        let shutter = details["shutter"].as_array().cloned();
        #[cfg(target_os = "macos")]
        if let Some(steps) = &shutter {
            *motion = details["camera"].as_str().map(str::to_owned);
            let mut film = instanced::Exposure::default();
            let capture_info = details["shutter_cache"].clone();
            let shared = capture_info["captures"] == 1;
            if shared {
                scratch.preload(job, &details);
            }
            let common = shared.then(|| details.clone());
            for (i, step) in steps.iter().enumerate() {
                if let Some(snapshot) = &common {
                    details = snapshot.clone();
                } else if i != 0 {
                    drop(scratch);
                    job["shutter_index"] = json!(i);
                    let next;
                    (scratch, next) = capture(output, job, motion)?;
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
                record(&mut details, &report, &mut warnings)?;
                details["shared_filter"] = report["shared_filter"].clone();
            }
            if !capture_info.is_null() {
                details["shutter_cache"] = capture_info;
            }
            if let Some(denoiser) = film.finish(&scratch.0, samples).map_err(native_error)? {
                details["denoiser"] = json!(denoiser);
            }
        }
        #[cfg(not(target_os = "macos"))]
        let still = true;
        #[cfg(target_os = "macos")]
        let still = shutter.is_none();
        if still {
            #[cfg(not(target_os = "macos"))]
            scratch.preload(job, &details);
            #[cfg(not(target_os = "macos"))]
            let report = neoblender_render::optix_project::render(&scratch.0, samples, seed, job["strict"] == true)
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
            let report = instanced::render(&scratch.0, samples, seed, 1, "combined").map_err(native_error)?;
            record(&mut details, &report, &mut warnings)?;
            details["shared_filter"] = report["shared_filter"].clone();
            if details["denoising"] == true {
                details["denoiser"] = report["denoiser"].clone();
            }
        }
        warnings.sort();
        warnings.dedup();
        Ok((scratch, details, warnings))
    }

    fn trace_layer(output: &Path, job: &mut Value) -> Result<(Scratch, Value, Vec<String>), String> {
        let mut motion = None;
        Ok(match trace(output, job, &mut motion) {
            Ok(result) => result,
            Err(error) => {
                if job["strict"] == true {
                    return Err(error);
                }
                let Some(camera) = motion else { return Err(error) };
                // Never publish a partial exposure. A discontinuity or an
                // unsupported animated node may still have a valid still.
                job["still"] = json!(true);
                job["shutter_index"] = json!(0);
                let (scratch, details, mut warnings) = trace(output, job, &mut None)?;
                warnings.push(format!("{camera} / Motion Blur: {error}, rendered without motion blur"));
                (scratch, details, warnings)
            }
        })
    }

    pub(super) fn render(output: &Path, mut job: Value) -> Result<(), String> {
        let original = job.clone();
        let (mut scratch, mut details, mut warnings) = trace_layer(output, &mut job)?;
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
                match trace_layer(output, &mut other) {
                    Ok((film, info, notes)) => {
                        if info["pass_plan"] != details["pass_plan"] || info["view_layer"] != *name {
                            return Err(format!("changed compositor inputs on layer {name}"));
                        }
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
        if let Err(error) = scratch.finish(&job) {
            if job["strict"] == true || details["compositing"] != true {
                return Err(error);
            }
            // Re-open a clean scene after a compositor error. Never reuse a
            // partially rewritten node tree or re-trace an expensive layer.
            job["compositor"] = json!(false);
            scratch
                .blender("finish.py", &job)
                .map_err(|retry| format!("{error}. Camera film: {retry}"))?;
            let layer = details["view_layer"].as_str().unwrap_or("View Layer");
            warnings.push(format!(
                "{layer}: skipping compositor, could not finish the saved graph: {error}"
            ));
            details["compositing"] = json!(false);
        }
        diagnostics::order(&mut warnings);
        if crate::json_mode() {
            crate::report_field("warnings", json!(warnings));
        } else {
            for note in diagnostics::summary(&warnings) {
                eprintln!("render: {note}");
            }
        }
        // Publish atomically on the same filesystem without overwriting a
        // concurrent writer, an existing symlink, or the input via an alias.
        fs::hard_link(scratch.0.join("result.png"), output)
            .map_err(|e| format!("cannot publish {}: {e}", output.display()))?;
        details["samples"] = job["samples"].clone();
        details["seed"] = job["seed"].clone();
        details["engine"] = json!(if cfg!(target_os = "macos") {
            "neoblender-metal"
        } else {
            "neoblender-optix"
        });
        crate::artifact(output, "png", details);
        if !crate::json_mode() {
            println!("Wrote {}", output.display());
        }
        Ok(())
    }
}
