//! Public CLI contract, including failures before Blender starts.
use serde_json::Value;
use std::{fs, path::Path, process::Command};

fn invoke(cwd: &Path, args: &[&str], ok: bool) -> Value {
    let output = Command::new(env!("CARGO_BIN_EXE_neoblender"))
        .args(["render", "--json"])
        .args(args)
        .current_dir(cwd)
        .env("NEOBLENDER_DAEMON", "0")
        .env("NEOBLENDER_EXPORT_CACHE_DIR", cwd.join("cache"))
        .env("NEOBLENDER_EXPORT_CACHE_MB", "64")
        .output()
        .unwrap();
    let result: Value = serde_json::from_slice(&output.stdout).unwrap_or_else(|e| panic!("{e} {output:?}"));
    assert_eq!(output.status.success(), ok, "{result}");
    assert_eq!(result["command"], "render");
    assert_eq!(result["ok"], ok);
    if !ok {
        assert_eq!(result["error"]["code"], "BLEND_RENDER", "{result}");
        assert_eq!(result["artifacts"], serde_json::json!([]));
    }
    result
}

#[test]
fn blend_validation_does_not_parse_binary_as_json() {
    let cwd = Path::new(env!("CARGO_MANIFEST_DIR"));
    let path = "no such project.BLEND";
    for (extra, expected) in [
        (vec![], "--out"),
        (vec!["--out", "test.exr"], ".png"),
        (vec!["--out", "p.png", "--height", "0"], "--height"),
        (vec!["--out", "p.png", "--samples", "8193"], "--samples"),
        (vec!["--out", "p.png", "--frame", "3.2"], "--frame"),
        (vec!["--out", "p.png", "--cycles", "x.png"], "--cycles"),
        (vec!["--out", "p.png", "--out", "p.png"], "duplicate"),
        (vec!["--strict", "--strict"], "duplicate"),
        (vec!["--no-denoise", "--no-denoise"], "duplicate"),
        (vec!["--no-export-cache", "--no-export-cache"], "duplicate"),
        (
            vec!["--out", "p.png", "--no-compositor", "--no-compositor"],
            "duplicate",
        ),
        (
            vec!["--out", "p.png", "--no-denoise", "--no-compositor"],
            "does not exist",
        ),
        (vec!["--out", "p.png"], "does not exist"),
        (vec!["--mp4", "video.avi"], ".mp4"),
        (vec!["--mp4", "v.mp4", "--frame", "3"], "--frame"),
        (vec!["--png-sequence", "frames", "--out", "p.png"], "--out"),
        (vec!["--mp4", "v.mp4", "--mp4-range", "5:2"], "--mp4-range"),
        (vec!["--png-sequence", "pngs", "--fps", "NaN"], "--fps"),
        (vec!["--out", "p.png", "--resume"], "--resume"),
        (
            vec![
                "--mp4",
                "v.mp4",
                "--mp4-range",
                "-3:0",
                "--png-sequence",
                "frames",
                "--resume",
            ],
            "does not exist",
        ),
    ] {
        let mut args = vec![path];
        args.extend(extra);
        let result = invoke(cwd, &args, false);
        assert!(
            result["error"]["message"].as_str().unwrap().contains(expected),
            "{result}"
        );
    }
}

#[cfg(target_os = "macos")]
#[test]
fn interrupted_render_removes_only_its_own_scratch_and_reader() {
    use std::os::unix::fs::PermissionsExt;
    use std::time::{Duration, Instant};
    let dir = std::env::temp_dir().join(format!("nb-interrupt-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    let sentinel = dir.join(".neoblender-unrelated");
    fs::create_dir(&sentinel).unwrap();
    fs::write(sentinel.join("keep"), "safe").unwrap();
    fs::write(dir.join("input.blend"), b"test").unwrap();
    let reader = dir.join("reader");
    fs::write(&reader, "#!/bin/sh\necho $$ > ../pid\nexec /bin/sleep 12\n").unwrap();
    fs::set_permissions(&reader, fs::Permissions::from_mode(0o700)).unwrap();
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_neoblender"))
        .args(["render", "input.blend", "--out", "out.png"])
        .current_dir(&dir)
        .env("NEOBLENDER_DAEMON", "0")
        .env("NEOBLENDER_BLENDER", &reader)
        .spawn()
        .unwrap();
    let start = Instant::now();
    let pid = loop {
        if let Some(pid) = fs::read_to_string(dir.join("pid"))
            .ok()
            .and_then(|s| s.trim().parse::<i32>().ok())
        {
            break pid;
        }
        assert!(start.elapsed() < Duration::from_secs(5));
        std::thread::sleep(Duration::from_millis(10));
    };
    // SAFETY: signal only the spawned CLI. The reader must be reaped by it.
    assert_eq!(unsafe { libc::kill(cmd.id() as i32, libc::SIGINT) }, 0);
    assert_eq!(cmd.wait().unwrap().code(), Some(130));
    // SAFETY: signal zero probes existence without delivering a signal.
    assert_ne!(unsafe { libc::kill(pid, 0) }, 0);
    assert!(!dir.join("out.png").exists());
    assert_eq!(fs::read_to_string(sentinel.join("keep")).unwrap(), "safe");
    assert_eq!(fs::read_dir(&dir).unwrap().count(), 4);
    fs::remove_dir_all(dir).unwrap();
}

#[cfg(target_os = "macos")]
#[test]
#[ignore = "requires Blender 5.3 and a ray-tracing Metal device"]
fn shadow_catcher_receives_light_and_holdouts_cut_the_film() {
    let dir = fixture("mattes");
    let result = invoke(&dir, &["matte.blend", "--samples", "8", "--out", "film.png"], true);
    assert!(result["warnings"]
        .as_array()
        .unwrap()
        .iter()
        .any(|w| w.as_str().unwrap().contains("Receiver / Shadow Catcher")));
    let mut reader = png::Decoder::new(fs::File::open(dir.join("film.png")).unwrap())
        .read_info()
        .unwrap();
    let mut bytes = vec![0; reader.output_buffer_size()];
    let info = reader.next_frame(&mut bytes).unwrap();
    assert_eq!((info.width, info.height), (128, 128));
    let alpha = |x: usize| bytes[4 * (128 * 64 + x) + 3];
    assert_eq!(alpha(8), 0); // unoccluded catcher
    assert_eq!(alpha(32), 255); // blocker
    assert!(alpha(64) > 220); // its shadow
    assert_eq!(alpha(96), 0); // object holdout
    assert_eq!(alpha(86), 0); // collection holdout
    assert_eq!(alpha(105), 255); // adjacent opaque surface
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn never_replace_an_existing_output() {
    let dir = std::env::temp_dir().join(format!("nb-blend-preserve-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    fs::write(dir.join("p.blend"), b"not a project").unwrap();
    fs::write(dir.join("image.png"), b"existing").unwrap();
    let result = invoke(&dir, &["p.blend", "--out", "image.png"], false);
    assert!(result["error"]["message"].as_str().unwrap().contains("already exists"));
    assert_eq!(fs::read(dir.join("image.png")).unwrap(), b"existing");
    fs::remove_dir_all(dir).unwrap();
}

#[cfg(any(target_os = "macos", feature = "cuda"))]
#[test]
#[ignore = "requires Blender 5.3 and a supported Metal or OptiX device"]
fn evaluated_geometry_and_camera_roll() {
    let dir = fixture("camera");
    check_geometry(&dir);
    fs::remove_dir_all(dir).unwrap();
}

#[cfg(any(target_os = "macos", feature = "cuda"))]
fn fixture(case: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("nb-blend-{case}-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    let blender = std::env::var_os("NEOBLENDER_BLENDER").unwrap_or_else(|| "blender".into());
    let name = if case == "animation" {
        "animation.py"
    } else if case == "optix-glass" {
        "optix_glass.py"
    } else if case == "linked" {
        "linked_input.py"
    } else if case == "shutter" {
        "shutter.py"
    } else if case == "fields" || case == "windows" {
        "fields.py"
    } else if case == "mattes" {
        "mattes.py"
    } else {
        "blend_render.py"
    };
    let fixture = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures").join(name);
    assert!(Command::new(blender)
        .args([
            "-b",
            "--factory-startup",
            "-Y",
            "-t",
            "3",
            "--python-exit-code",
            "1",
            "-P"
        ])
        .arg(fixture)
        .arg("--")
        .arg(&dir)
        .status()
        .unwrap()
        .success());
    dir
}

#[cfg(any(target_os = "macos", feature = "cuda"))]
fn check_geometry(dir: &Path) {
    let source = fs::read(dir.join("rolled camera.blend")).unwrap();
    let invalid = invoke(
        dir,
        &["rolled camera.blend", "--out", "bad.png", "--layer", "missing"],
        false,
    );
    assert!(invalid["error"]["message"].as_str().unwrap().contains("Markers"));
    assert!(!dir.join("bad.png").exists());
    let out = invoke(
        dir,
        &[
            "rolled camera.blend",
            "--out",
            "rolled.png",
            "--samples",
            "4",
            "--layer",
            "Markers",
            "--no-denoise",
            "--no-compositor",
        ],
        true,
    );
    assert_eq!(fs::read(dir.join("rolled camera.blend")).unwrap(), source);
    let details = &out["artifacts"][0]["details"];
    assert_eq!(
        details["engine"],
        if cfg!(target_os = "macos") {
            "neoblender-metal"
        } else {
            "neoblender-optix"
        }
    );
    assert_eq!(details["frame"], 7);
    assert_eq!(details["denoising"], false);
    assert_eq!(details["compositing"], false);
    assert_eq!(details["view_layer"], "Markers");
    assert!(out["warnings"].as_array().unwrap().iter().any(|note| {
        let s = note.as_str().unwrap();
        s.contains("Window guide") && s.contains("portal")
    }));
    let crop = invoke(
        dir,
        &["crop.blend", "--out", "crop.png", "--samples", "4", "--no-denoise"],
        true,
    );
    let info = &crop["artifacts"][0]["details"];
    assert_eq!(info["render_window"], serde_json::json!([128, 72, 96, 96]));
    let mut cropped = png::Decoder::new(fs::File::open(dir.join("crop.png")).unwrap())
        .read_info()
        .unwrap();
    let mut pixels = vec![0; cropped.output_buffer_size()];
    let size = cropped.next_frame(&mut pixels).unwrap();
    assert_eq!((size.width, size.height), (96, 96));
    assert!(pixels.chunks_exact(4).filter(|p| p[0] > 245).count() > 300);
    assert!(!pixels.chunks_exact(4).any(|p| p[1] > 245));

    let mut reader = png::Decoder::new(fs::File::open(dir.join("rolled.png")).unwrap())
        .read_info()
        .unwrap();
    let mut bytes = vec![0; reader.output_buffer_size()];
    let info = reader.next_frame(&mut bytes).unwrap();
    assert_eq!(
        (info.width, info.height, info.color_type),
        (256, 192, png::ColorType::Rgba)
    );
    // 1.5 units at z=-8 with a 36 mm lens and sensor give a 48 px offset.
    // The 30-degree camera roll projects it to (41.57, 24) in PNG space.
    for (channel, sign) in [(0, 1.), (1, -1.)] {
        let (mut x, mut y, mut n) = (0., 0., 0.);
        for (i, px) in bytes.chunks_exact(4).enumerate() {
            if px[channel] > 128 {
                x += (i % 256) as f64 + 0.5;
                y += (i / 256) as f64 + 0.5;
                n += 1.;
            }
        }
        assert!(n > 350. && n < 650., "{n} pixels");
        assert!((x / n - 128. - sign * 41.57).abs() < 1. && (y / n - 96. - sign * 24.).abs() < 1.);
    }
    let repeat = invoke(
        dir,
        &[
            "repeat.blend",
            "--samples",
            "2",
            "--no-denoise",
            "--strict",
            "--out",
            "repeat.png",
        ],
        true,
    );
    assert!(!repeat["warnings"].to_string().contains("approximating"));
    let mut reader = png::Decoder::new(fs::File::open(dir.join("repeat.png")).unwrap())
        .read_info()
        .unwrap();
    let mut bytes = vec![0; reader.output_buffer_size()];
    reader.next_frame(&mut bytes).unwrap();
    // 3 additions of 0.25 in linear green encode to 225 in Standard.
    let green = bytes
        .chunks_exact(4)
        .filter(|p| p[0] == 0 && (223..=227).contains(&p[1]) && p[2] == 0)
        .count();
    assert!(green > 300, "repeat result covered {green} pixels");
    assert_eq!(bytes[4 * (120 * 256 + 169) + 3], 0, "holdout");
    assert_eq!(bytes[3], 255, "opaque background");

    let error = invoke(dir, &["unsupported.blend", "--strict", "--out", "bad.png"], false);
    for part in ["Green nodes", "Green nodes material", "Hybrid field", "TEX_NOISE"] {
        assert!(error["error"]["message"].as_str().unwrap().contains(part), "{error}");
    }
    assert!(!dir.join("bad.png").exists());
    let baked = invoke(
        dir,
        &["unsupported.blend", "--out", "baked.png", "--samples", "2"],
        true,
    );
    assert!(
        baked["warnings"].as_array().unwrap().iter().any(|v| {
            let s = v.as_str().unwrap();
            s.contains("Green nodes") && s.contains("Hybrid field") && s.contains("UV field baked")
        }),
        "{baked}"
    );
    let empty = invoke(
        dir,
        &["empty.blend", "--out", "sky.png", "--samples", "2", "--no-denoise"],
        true,
    );
    assert_eq!(empty["artifacts"][0]["details"]["stats"]["placements"], 0);
    assert!(empty["warnings"].to_string().contains("background only"));
    let mut reader = png::Decoder::new(fs::File::open(dir.join("sky.png")).unwrap())
        .read_info()
        .unwrap();
    let mut pixels = vec![0; reader.output_buffer_size()];
    reader.next_frame(&mut pixels).unwrap();
    assert!(pixels.chunks_exact(4).all(|p| p[2] > 225 && p[0] < 5 && p[1] < 5));
    assert!(fs::read_dir(dir)
        .unwrap()
        .all(|p| !p.unwrap().file_name().to_string_lossy().starts_with(".neoblender-")));
}

#[cfg(any(target_os = "macos", feature = "cuda"))]
#[test]
#[ignore = "requires Blender 5.3, OpenImageDenoise and a supported Metal or OptiX device"]
fn native_combined_passes_through_the_saved_compositor() {
    let dir = fixture("composite");
    let result = invoke(&dir, &["graded.blend", "--samples", "4", "--out", "negative.png"], true);
    let details = &result["artifacts"][0]["details"];
    assert_eq!(
        details["engine"],
        if cfg!(target_os = "macos") {
            "neoblender-metal"
        } else {
            "neoblender-optix"
        }
    );
    assert_eq!(details["denoising"], true);
    assert_eq!(details["shared_filter"], false);
    assert!(details["denoiser"].as_str().unwrap().starts_with("oidn_"));
    assert_eq!(details["compositing"], true);
    assert_eq!(details["retained_writer"], true);
    #[cfg(target_os = "macos")]
    {
        let t = &details["timings"];
        let concurrent = t["reader_overlap_ms"].as_f64().unwrap();
        assert!(concurrent > 0. && concurrent <= t["capture_ms"].as_f64().unwrap());
    }
    assert!(details["timings"]["capture_ms"].as_f64().unwrap() > 0.);
    assert!(details["timings"]["finish_ms"].as_f64().unwrap() > 0.);
    assert!(details["timings"]["trace_gpu_ms"].is_number());
    if details["engine"] == "neoblender-optix" {
        for (key, phase) in [
            ("pipeline_ms", "compile"),
            ("acceleration_ms", "acceleration"),
            ("trace_wall_ms", "trace"),
            ("trace_gpu_ms", "gpu"),
            ("setup_ms", "setup"),
        ] {
            let reported = details["timings"][key].as_f64().unwrap();
            let native = details["optix"]["seconds"][phase].as_f64().unwrap();
            assert!(
                reported > 0. && (reported - native * 1000.).abs() < 1e-5,
                "{key} {reported} vs {native}s"
            );
        }
    }
    let mut reader = png::Decoder::new(fs::File::open(dir.join("negative.png")).unwrap())
        .read_info()
        .unwrap();
    let mut bytes = vec![0; reader.output_buffer_size()];
    let info = reader.next_frame(&mut bytes).unwrap();
    assert_eq!(info.color_type, png::ColorType::Rgba);
    for (x, y, absent) in [(170, 120, 0), (86, 72, 1)] {
        let px = &bytes[4 * (256 * y + x)..][..4];
        assert!(px[absent] < 60 && px[1 - absent] > 220 && px[2] > 220, "{px:?}");
    }
    fs::remove_dir_all(dir).unwrap();
}

#[cfg(any(target_os = "macos", feature = "cuda"))]
#[test]
#[ignore = "requires Blender 5.3 and a supported Metal or OptiX device"]
fn material_mask_gates_a_second_native_layer() {
    let dir = fixture("masks");
    let result = invoke(
        &dir,
        &["layers.blend", "--samples", "4", "--no-denoise", "--out", "mask.png"],
        true,
    );
    let info = &result["artifacts"][0]["details"];
    assert_eq!(info["compositing"], true, "{result}");
    assert_eq!(info["pass_plan"]["Markers"]["mattes"][0]["kind"], "CryptoMaterial");
    assert_eq!(info["pass_plan"]["Paint"]["passes"][0], "Image");
    let mut reader = png::Decoder::new(fs::File::open(dir.join("mask.png")).unwrap())
        .read_info()
        .unwrap();
    let mut bytes = vec![0; reader.output_buffer_size()];
    reader.next_frame(&mut bytes).unwrap();
    let pixel = |x: usize, y: usize| &bytes[4 * (256 * y + x)..][..3];
    assert_eq!(pixel(170, 120), &[0, 255, 0]);
    assert_eq!(pixel(86, 72), &[255, 0, 255]);
    fs::remove_dir_all(dir).unwrap();
}

#[cfg(any(target_os = "macos", feature = "cuda"))]
#[test]
#[ignore = "requires Blender 5.3 and a supported Metal or OptiX device"]
fn extra_pass_is_named_and_the_compositor_is_skipped() {
    let dir = fixture("pass");
    let passes = invoke(
        &dir,
        &[
            "channels.blend",
            "--samples",
            "4",
            "--strict",
            "--no-denoise",
            "--out",
            "channels.png",
        ],
        true,
    );
    let meta = &passes["artifacts"][0]["details"];
    assert_eq!(
        meta["pass_plan"]["Markers"]["passes"],
        serde_json::json!(["Depth", "Mist", "Normal"])
    );
    let mut reader = png::Decoder::new(fs::File::open(dir.join("channels.png")).unwrap())
        .read_info()
        .unwrap();
    let mut bytes = vec![0; reader.output_buffer_size()];
    reader.next_frame(&mut bytes).unwrap();
    assert_eq!(&bytes[..3], &[255, 255, 0]);
    let marked = bytes
        .chunks_exact(4)
        .filter(|p| p[0] == 255 && (170..=210).contains(&p[1]) && p[2] > 20)
        .count();
    assert!(marked > 600, "camera passes covered {marked} pixels");

    let alpha = invoke(
        &dir,
        &[
            "extra-pass.blend",
            "--samples",
            "2",
            "--no-denoise",
            "--out",
            "alpha.png",
        ],
        true,
    );
    assert_eq!(alpha["artifacts"][0]["details"]["compositing"], true);
    let result = invoke(
        &dir,
        &[
            "vector-pass.blend",
            "--samples",
            "2",
            "--no-denoise",
            "--out",
            "combined.png",
        ],
        true,
    );
    let details = &result["artifacts"][0]["details"];
    assert_eq!(details["compositing"], false);
    assert_eq!(details["denoising"], false);
    assert!(result["warnings"]
        .as_array()
        .unwrap()
        .iter()
        .any(|n| n.as_str().unwrap().contains("Render Layers.Vector")));
    fs::remove_dir_all(dir).unwrap();
}

#[cfg(any(target_os = "macos", feature = "cuda"))]
#[test]
#[ignore = "requires Blender 5.3 and a supported Metal or OptiX device"]
fn rolled_ortho_tracks_shutter_motion_and_separate_world_rays() {
    let dir = fixture("shutter");
    let output = invoke(&dir, &["shutter.blend", "--out", "view.png", "--samples", "8"], true);
    let details = &output["artifacts"][0]["details"];
    assert_eq!(details["frame"], 7);
    assert_eq!(details["shutter"].as_array().unwrap().len(), 8);
    assert_eq!(details["shutter_cache"]["captures"], 1, "{details}");
    assert_eq!(details["shutter_cache"]["deltas"], 7);
    #[cfg(not(target_os = "macos"))]
    {
        let steps = details["optix"]["steps"].as_array().unwrap();
        assert_eq!(steps.len(), 8);
        let sum: f64 = steps.iter().map(|s| s["seconds"]["gpu"].as_f64().unwrap()).sum();
        assert!(sum > 0.);
        assert!((sum * 1000. - details["timings"]["trace_gpu_ms"].as_f64().unwrap()).abs() < 1.0e-4);
    }
    assert!(output["warnings"]
        .as_array()
        .unwrap()
        .iter()
        .any(|w| w.as_str().unwrap().contains("EEVEE")));
    let mut reader = png::Decoder::new(fs::File::open(dir.join("view.png")).unwrap())
        .read_info()
        .unwrap();
    let mut bytes = vec![0; reader.output_buffer_size()];
    let info = reader.next_frame(&mut bytes).unwrap();
    assert_eq!((info.width, info.height), (192, 144));
    let pixel = |x: usize, y: usize| &bytes[4 * (192 * y + x)..4 * (192 * y + x + 1)];
    // 0.125 linear red at 2x film exposure encodes to sRGB 137.
    // The green indirect world is visible only on the diffuse receiver.
    assert_eq!(details["film_exposure"], 2.0);
    let background = pixel(11, 12);
    assert!((135..=139).contains(&background[0]) && background[1] == 0 && background[2] == 0);
    let green: usize = (66..78)
        .flat_map(|y| (18..30).map(move |x| (x, y)))
        .map(|(x, y)| usize::from(pixel(x, y)[1]))
        .sum();
    assert!(green > 144 * 100, "receiver {green}");
    for y in [36, 72, 108] {
        let line: Vec<_> = (44..132).filter(|&x| pixel(x, y)[2] > 25).collect();
        let width = line.last().unwrap() - line[0] + 1;
        let center = (line.last().unwrap() + line[0] + 1) as f32 * 0.5;
        assert!((center - 84.).abs() < 2., "row {y}: {center}");
        if y == 72 {
            assert!((10..=14).contains(&width), "matched motion: {width}");
        } else {
            assert!(width > 27, "relative motion at row {y}: {width}");
        }
    }

    // An insufficient shutter budget still produces a named, usable still.
    let still = invoke(&dir, &["shutter.blend", "--out", "still.png", "--samples", "1"], true);
    let meta = &still["artifacts"][0]["details"];
    assert_eq!(meta["frame"], 7);
    assert!(meta.get("shutter").is_none());
    assert!(still["warnings"].as_array().unwrap().iter().any(|w| {
        let note = w.as_str().unwrap();
        note.contains("Camera / Motion Blur") && note.contains("rendering without motion blur")
    }));
    assert!(dir.join("still.png").is_file());
    fs::remove_dir_all(dir).unwrap();
}

#[cfg(all(feature = "cuda", not(target_os = "macos")))]
#[test]
#[ignore = "requires Blender 5.3 and an OptiX device"]
fn matched_indices_and_stratified_glass_reflections() {
    let dir = fixture("optix-glass");
    let result = invoke(
        &dir,
        &[
            "glass.blend",
            "--out",
            "sheet.png",
            "--seed",
            "19",
            "--samples",
            "256",
            "--no-denoise",
        ],
        true,
    );
    let details = &result["artifacts"][0]["details"];
    assert_eq!(details["engine"], "neoblender-optix");
    let seconds = &details["optix"]["seconds"];
    assert!(seconds["trace"].as_f64().unwrap() > 0.);
    let mut reader = png::Decoder::new(fs::File::open(dir.join("sheet.png")).unwrap())
        .read_info()
        .unwrap();
    let mut data = vec![0; reader.output_buffer_size()];
    let info = reader.next_frame(&mut data).unwrap();
    assert_eq!(
        (info.width, info.height, info.color_type),
        (80, 40, png::ColorType::Rgba)
    );
    // Match the index on the left. On the right a 50/50 transparent
    // mix reflects F0/2 = 2% of the blue sky, about 39 in sRGB.
    // Check every pixel well inside both panes, not the aggregate alone.
    for y in 6..34 {
        for x in 6..34 {
            let i = (80 * y + x) * 4;
            assert!(data[i] >= 253 && data[i + 2] <= 1, "left {x} {y} {:?}", &data[i..i + 4]);
            let j = i + 40 * 4;
            assert!(
                data[j] >= 248 && (31..=46).contains(&data[j + 2]),
                "right {x} {y} {:?}",
                &data[j..j + 4]
            );
        }
    }
    drop(reader);
    fs::remove_dir_all(dir).unwrap();
}

#[cfg(any(target_os = "macos", feature = "cuda"))]
#[test]
#[ignore = "requires Blender 5.3 and a supported Metal or OptiX device"]
fn linked_image_and_library_changes_invalidate_completed_exports() {
    let dir = fixture("linked");
    let render = |out: &str, expected: &str| {
        let mut args = vec!["scene.blend", "--height", "64", "--samples", "2", "--out", out];
        if expected == "off" {
            args.push("--no-export-cache");
        }
        let result = invoke(&dir, &args, true);
        let cache = &result["artifacts"][0]["details"]["export_cache"];
        assert_eq!(cache["status"], expected, "{result}");
        assert_eq!(cache["post_reused"], expected == "hit");
        fs::read(dir.join(out)).unwrap()
    };
    let red = render("first.png", "stored");
    assert_eq!(red, render("again.png", "hit"));
    let vary = |samples: &str, seed: &str, disabled: bool| {
        let out = format!("vary-{samples}-{seed}-{disabled}.png");
        let mut args = vec![
            "scene.blend",
            "--height",
            "64",
            "--samples",
            samples,
            "--seed",
            seed,
            "--out",
            &out,
        ];
        if disabled {
            args.push("--no-export-cache");
        }
        let result = invoke(&dir, &args, true);
        let details = &result["artifacts"][0]["details"];
        assert_eq!(details["export_cache"]["status"], if disabled { "off" } else { "hit" });
        assert_eq!(details["seed"], seed.parse::<u32>().unwrap());
        assert_eq!(details["samples"], samples.parse::<u32>().unwrap());
        if samples != "2" {
            assert_eq!(details["export_cache"]["post_reused"], false);
        }
        fs::read(dir.join(&out)).unwrap()
    };
    for (samples, seed) in [("2", "42"), ("8", "17431"), ("8", "42")] {
        assert_eq!(vary(samples, seed, false), vary(samples, seed, true));
    }
    assert_eq!(
        fs::read_dir(dir.join("cache/exports-v1"))
            .unwrap()
            .filter(|e| e.as_ref().unwrap().path().is_dir())
            .count(),
        1
    );
    let assets = dir.join("assets");
    fs::rename(assets.join("color.png"), assets.join("away.png")).unwrap();
    let missing = render("missing.png", "stored");
    assert_eq!(missing, render("still-missing.png", "hit"));
    fs::rename(assets.join("away.png"), assets.join("color.png")).unwrap();
    assert_eq!(red, render("reappeared.png", "stored"));
    fs::copy(assets.join("changed.png"), assets.join("color.png")).unwrap();
    let green = render("image.png", "stored");
    assert_ne!(red, green);
    fs::copy(assets.join("larger.blend"), assets.join("mesh.blend")).unwrap();
    let larger = render("geometry.png", "stored");
    assert_ne!(green, larger);
    assert_eq!(larger, render("uncached.png", "off"));
    fs::remove_dir_all(dir).unwrap();
}

#[cfg(target_os = "macos")]
#[test]
#[ignore = "requires Blender 5.3 and a ray-tracing Metal device"]
fn overlapping_slabs_preserve_both_optical_depths_and_procedural_displacement() {
    let dir = fixture("fields");
    let result = invoke(&dir, &["fields.blend", "--samples", "8", "--out", "film.png"], true);
    let details = &result["artifacts"][0]["details"];
    assert!(
        details["stats"]["displaced_vertices"].as_u64().unwrap_or(0) > 4,
        "{result}"
    );
    let mut reader = png::Decoder::new(fs::File::open(dir.join("film.png")).unwrap())
        .read_info()
        .unwrap();
    let mut bytes = vec![0; reader.output_buffer_size()];
    let info = reader.next_frame(&mut bytes).unwrap();
    assert_eq!((info.width, info.height), (128, 48));
    let gray = |x: usize| i32::from(bytes[4 * (24 * 128 + x)]);
    // sRGB(exp(-depth)), away from the filtered edges.
    for (x, value) in [(6, 255), (32, 163), (64, 103), (96, 163), (121, 255)] {
        assert!((gray(x) - value).abs() < 6, "x={x}, actual {}: {result}", gray(x));
    }
    fs::remove_dir_all(dir).unwrap();
}

#[cfg(target_os = "macos")]
#[test]
#[ignore = "requires Blender 5.3 and a ray-tracing Metal device"]
fn isolated_camera_portal_preserves_direction_and_tinted_throughput() {
    let dir = fixture("windows");
    let result = invoke(&dir, &["windows.blend", "--samples", "8", "--out", "film.png"], true);
    let mut reader = png::Decoder::new(fs::File::open(dir.join("film.png")).unwrap())
        .read_info()
        .unwrap();
    let mut bytes = vec![0; reader.output_buffer_size()];
    let info = reader.next_frame(&mut bytes).unwrap();
    assert_eq!((info.width, info.height), (128, 48));
    for (x, value) in [(40, 255), (64, 103), (88, 137)] {
        let red = i32::from(bytes[4 * (24 * 128 + x)]);
        assert!((red - value).abs() < 6, "x={x}, actual {red}: {result}");
    }
    fs::remove_dir_all(dir).unwrap();
}

#[cfg(any(target_os = "macos", feature = "cuda"))]
#[test]
#[ignore = "requires Blender 5.3, FFmpeg and supported hardware"]
fn animation_matches_stills_and_verifies_resume() {
    let dir = fixture("animation");
    let args = ["animation.blend", "--samples", "4", "--png-sequence", "frames"];
    let video = invoke(&dir, &[&args[..], &["--mp4", "clip.mp4"]].concat(), true);
    let details = &video["artifacts"][0]["details"];
    assert_eq!(details["count"], 3);
    assert!((details["fps"].as_f64().unwrap() - 30. / 1.001).abs() < 1e-4);
    assert_eq!(video["artifacts"][1]["kind"], "mp4");
    #[cfg(target_os = "macos")]
    {
        let stats = &details["frames"][1];
        assert_eq!(stats["capture"]["captures"], 1);
        assert_eq!(stats["sequence"]["programs_reused"], true);
        assert!(stats["sequence"]["blas_reused"].as_u64().unwrap() > 0);
    }
    let read = |name: &str| {
        let mut decoder = png::Decoder::new(fs::File::open(dir.join(name)).unwrap())
            .read_info()
            .unwrap();
        let mut bytes = vec![0; decoder.output_buffer_size()];
        let info = decoder.next_frame(&mut bytes).unwrap();
        assert_eq!((info.width, info.height), (120, 72));
        bytes
    };
    let mut images = vec![];
    for n in [2, 4, 6] {
        let path = format!("still-{n}.png");
        invoke(
            &dir,
            &[
                "animation.blend",
                "--samples",
                "4",
                "--out",
                &path,
                "--frame",
                &n.to_string(),
            ],
            true,
        );
        let frame = read(&format!("frames/frame-{n:06}.png"));
        assert_eq!(frame, read(&path));
        images.push(frame);
    }
    assert_ne!(images[0], images[1]);
    assert_eq!(images[0], images[2]);
    #[cfg(target_os = "macos")]
    {
        let hair = invoke(
            &dir,
            &["strands.blend", "--samples", "4", "--png-sequence", "hair"],
            true,
        );
        let retained = &hair["artifacts"][0]["details"]["frames"][1]["sequence"];
        assert!(retained["blas_reused"].as_u64().unwrap() >= 4);
        invoke(
            &dir,
            &["strands.blend", "--samples", "4", "--frame", "4", "--out", "hair.png"],
            true,
        );
        assert_eq!(read("hair/frame-000004.png"), read("hair.png"));
    }
    let resume = [&args[..], &["--resume"]].concat();
    fs::remove_file(dir.join("frames/frame-000004.png")).unwrap();
    let done = invoke(&dir, &resume, true);
    assert_eq!(done["artifacts"][0]["details"]["skipped"], 2);
    assert_eq!(read("frames/frame-000004.png"), images[1]);
    invoke(&dir, &[&resume[..], &["--seed", "4"]].concat(), false);
    fs::write(dir.join("frames/frame-000006.png"), b"bad").unwrap();
    let failed = invoke(&dir, &resume, false);
    assert!(failed["error"]["message"].as_str().unwrap().contains("frame 6"));
    fs::remove_dir_all(dir).unwrap();
}
