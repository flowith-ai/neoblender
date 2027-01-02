//! Render one evaluated .blend frame. Blender runs only as the dependency
//! graph reader, optional compositor and color-managed PNG writer.
use serde_json::{json, Value};
use std::path::{Path, PathBuf};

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
    job["blend"] = json!(input.canonicalize().map_err(|e| e.to_string())?);
    render(&output, job)
}

#[cfg(not(target_os = "macos"))]
fn render(_: &Path, _: Value) -> Result<(), String> {
    Err("rendering .blend projects currently requires macOS with Metal ray tracing and Blender 5.3".into())
}

#[cfg(target_os = "macos")]
use metal::render;

#[cfg(target_os = "macos")]
mod metal {
    use super::*;
    use std::{env, fs, os::unix::fs::DirBuilderExt, process::Command};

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
        "neoblender_bridge/blend_render/finish.py",
        "neoblender_bridge/blend_render/compositor.py",
        "neoblender_bridge/blend_render/displacement_values.py",
        "neoblender_bridge/blend_render/surfaces.py",
        "neoblender_bridge/blend_render/generated_coords.py",
        "neoblender_bridge/blend_render/light_range.py",
        "neoblender_bridge/blend_render/world.py",
        "neoblender_bridge/blend_render/directional_world.py",
        "neoblender_bridge/blend_render/hosek.py",
        "neoblender_bridge/blend_render/hosek_xyz.csv",
    ];

    struct Scratch(PathBuf);
    impl Scratch {
        fn new(output: &Path) -> std::io::Result<Self> {
            let parent = output
                .parent()
                .filter(|p| !p.as_os_str().is_empty())
                .unwrap_or(Path::new("."));
            fs::create_dir_all(parent)?;
            let parent = parent.canonicalize()?;
            // Exclusive creation even if a previous invocation was interrupted.
            for n in 0..128 {
                let dir = parent.join(format!(".neoblender-{}-{n}", std::process::id()));
                match fs::DirBuilder::new().mode(0o700).create(&dir) {
                    Ok(()) => {
                        let scratch = Self(dir);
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

        fn blender(&self, script: &str, job: &Value) -> Result<(), String> {
            let exe = env::var_os("NEOBLENDER_BLENDER")
                .or_else(|| env::var_os("HYPERBLEND_BLENDER"))
                .unwrap_or_else(|| {
                    let app = Path::new("/Applications/Blender.app/Contents/MacOS/Blender");
                    if app.is_file() {
                        app.into()
                    } else {
                        "blender".into()
                    }
                });
            let result = Command::new(&exe)
                .args([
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
                .current_dir(&self.0)
                .output()
                .map_err(|e| format!("could not start Blender {exe:?}: {e}. Set NEOBLENDER_BLENDER to Blender 5.3"))?;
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
            if let Err(e) = fs::remove_dir_all(&self.0) {
                eprintln!("could not remove scratch directory {}: {e}", self.0.display());
            }
        }
    }

    pub(super) fn render(output: &Path, mut job: Value) -> Result<(), String> {
        let scratch = Scratch::new(output).map_err(|e| format!("cannot prepare output {}: {e}", output.display()))?;
        job["out"] = json!(scratch.0);
        scratch.blender("instanced.py", &job)?;
        let bytes = fs::read(scratch.0.join("summary.json")).map_err(|e| format!("missing project summary: {e}"))?;
        let mut details: Value = serde_json::from_slice(&bytes).map_err(|e| e.to_string())?;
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
        let samples = job["samples"].as_u64().unwrap() as u32;
        let seed = job["seed"].as_u64().unwrap() as u32;
        let report = neoblender_render::huge::instanced::render(&scratch.0, samples, seed, 1, "combined")
            .map_err(|e| format!("NeoBlender Metal render failed: {e}"))?;
        details["shared_filter"] = report["shared_filter"].clone();
        if details["denoising"] == true {
            details["denoiser"] = report["denoiser"].clone();
        }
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
        if crate::json_mode() {
            crate::report_field("warnings", json!(warnings));
        } else {
            for note in warnings {
                eprintln!("render: {note}");
            }
        }
        scratch.blender("finish.py", &job)?;
        // Publish atomically on the same filesystem without overwriting a
        // concurrent writer, an existing symlink, or the input via an alias.
        fs::hard_link(scratch.0.join("result.png"), output)
            .map_err(|e| format!("cannot publish {}: {e}", output.display()))?;
        details["samples"] = json!(samples);
        details["seed"] = json!(seed);
        details["engine"] = json!("neoblender-metal");
        crate::artifact(output, "png", details);
        if !crate::json_mode() {
            println!("Wrote {}", output.display());
        }
        Ok(())
    }
}
