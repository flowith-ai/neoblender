//! Public CLI contract, including failures before Blender starts.
use serde_json::Value;
use std::{fs, path::Path, process::Command};

fn invoke(cwd: &Path, args: &[&str], ok: bool) -> Value {
    let output = Command::new(env!("CARGO_BIN_EXE_neoblender"))
        .args(["render", "--json"])
        .args(args)
        .current_dir(cwd)
        .env("NEOBLENDER_DAEMON", "0")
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
        (vec!["--out", "p.png"], "does not exist"),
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

#[cfg(target_os = "macos")]
#[test]
#[ignore = "requires Blender 5.3 and a ray-tracing Metal device"]
fn evaluated_geometry_and_camera_roll() {
    let dir = std::env::temp_dir().join(format!("nb-blend-camera-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    let blender = std::env::var_os("NEOBLENDER_BLENDER").unwrap_or_else(|| "blender".into());
    let fixture = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/blend_render.py");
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
    let source = fs::read(dir.join("rolled camera.blend")).unwrap();
    let invalid = invoke(
        &dir,
        &["rolled camera.blend", "--out", "bad.png", "--layer", "missing"],
        false,
    );
    assert!(invalid["error"]["message"].as_str().unwrap().contains("Markers"));
    assert!(!dir.join("bad.png").exists());
    let out = invoke(
        &dir,
        &[
            "rolled camera.blend",
            "--out",
            "rolled.png",
            "--samples",
            "4",
            "--layer",
            "Markers",
        ],
        true,
    );
    assert_eq!(fs::read(dir.join("rolled camera.blend")).unwrap(), source);
    let details = &out["artifacts"][0]["details"];
    assert_eq!(details["engine"], "neoblender-metal");
    assert_eq!(details["frame"], 7);
    assert_eq!(details["view_layer"], "Markers");
    assert!(out["warnings"].as_array().unwrap().iter().any(|note| {
        let s = note.as_str().unwrap();
        s.contains("Window guide") && s.contains("portal")
    }));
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
    let error = invoke(&dir, &["unsupported.blend", "--out", "bad.png"], false);
    for part in ["Green nodes", "Green nodes material", "Unsupported 4D", "TEX_NOISE"] {
        assert!(error["error"]["message"].as_str().unwrap().contains(part), "{error}");
    }
    assert!(!dir.join("bad.png").exists());
    assert!(fs::read_dir(&dir)
        .unwrap()
        .all(|p| !p.unwrap().file_name().to_string_lossy().starts_with(".neoblender-")));
    fs::remove_dir_all(dir).unwrap();
}
