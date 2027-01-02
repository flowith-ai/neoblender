//! The CLI must never substitute an old camera, object or texture for a changed pose.
use serde_json::Value;
use std::{fs, path::Path, process::Command};

fn preview(dir: &Path, extra: &[&str]) -> Value {
    let result = Command::new(env!("CARGO_BIN_EXE_neoblender"))
        .current_dir(dir)
        .env("NB_CACHE_DIR", dir.join("cache"))
        .env("NB_DEVICE", "cpu")
        .env("NB_DISABLE_METAL", "1")
        .env("NB_DENOISER", "atrous")
        .env("NEOBLENDER_DAEMON", "0")
        .args(["preview", "test.nb", "-W", "64", "-H", "48", "--json"])
        .args(extra)
        .output()
        .unwrap();
    assert!(
        result.status.success(),
        "{} {}",
        String::from_utf8_lossy(&result.stdout),
        String::from_utf8_lossy(&result.stderr)
    );
    let value: Value = serde_json::from_slice(&result.stdout).unwrap();
    assert_eq!(value["artifacts"].as_array().unwrap().len(), 3);
    value["preview"].clone()
}

#[test]
fn edit_one_key_recomputes_only_affected_poses() {
    if Command::new("ffmpeg").arg("-version").output().is_err() {
        return;
    }
    let dir = std::env::temp_dir().join(format!("nb-preview-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    let scene = dir.join("test.nb");
    let script = r#"
part = box(1,1,1)
cam("cam",pos=(0,-5,0),target=(0,0,0))
timeline(fps=24,frames=4)
anim_cam("cam",0..2,lens=(40,50),ease="linear")
anim_cam("cam",2..4,lens=(50,60),ease="linear")
"#;
    fs::write(&scene, script).unwrap();
    let a = preview(&dir, &[]);
    assert_eq!(a["frames"], 5);
    assert_eq!(a["counts"]["rendered"], 5);
    assert_eq!(a["sheet_frames"], serde_json::json!([0, 1, 2, 3, 4]));
    assert_eq!(preview(&dir, &[])["counts"]["cached"], 5);
    fs::write(&scene, script.replace("50,60", "50,66")).unwrap();
    let b = preview(&dir, &[]);
    assert_eq!(b["counts"]["cached"], 3, "{b}");
    assert_eq!(b["counts"]["rendered"], 2);
    let file = dir.join("test.fast.sheet.png");
    let after = fs::read(&file).unwrap();
    let fresh = preview(&dir, &["--no-cache"]);
    assert_eq!(fresh["counts"]["rendered"], 5);
    assert_eq!(fs::read(&file).unwrap(), after);
    let moving = format!("{script}anim(part,0..4,move=(0.8,0,0),ease=\"linear\")\n");
    fs::write(&scene, &moving).unwrap();
    assert_eq!(preview(&dir, &[])["counts"]["cached"], 1);
    fs::write(&scene, moving.replace("0.8", "0.4")).unwrap();
    let object = preview(&dir, &[]);
    assert_eq!(object["counts"]["cached"], 1, "{object}");
    let edited = fs::read(&file).unwrap();
    preview(&dir, &["--no-cache"]);
    assert_eq!(fs::read(&file).unwrap(), edited);
    fs::write(&scene, script.replace("1,1,1", "1,1,2")).unwrap();
    assert_eq!(preview(&dir, &[])["counts"]["cached"], 0);
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn mcp_returns_a_report_and_inline_sheet_for_the_active_scene() {
    use std::{io::Write, process::Stdio};
    if Command::new("ffmpeg").arg("-version").output().is_err() {
        return;
    }
    let dir = std::env::temp_dir().join(format!("nb-preview-mcp-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    let mut child = Command::new(env!("CARGO_BIN_EXE_neoblender"))
        .current_dir(&dir)
        .env("NB_CACHE_DIR", dir.join("cache"))
        .env("NB_DEVICE", "cpu")
        .env("NB_DISABLE_METAL", "1")
        .env("NB_DENOISER", "atrous")
        .env("NEOBLENDER_DAEMON", "0")
        .arg("mcp")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut input = child.stdin.take().unwrap();
    for (id, name, args) in [
        (
            1,
            "nb_eval",
            serde_json::json!({"code":"hero = box(1,1,1)\ntimeline(fps=30,frames=2)","reset":true}),
        ),
        (
            2,
            "nb_render",
            serde_json::json!({"mode":"preview", "accurate":true, "width":64,"height":48,
            "allow_contact":["a*:b"], "out":"watch.mp4"}),
        ),
    ] {
        let req =
            serde_json::json!({"jsonrpc":"2.0","id":id,"method":"tools/call","params":{"name":name,"arguments":args}});
        writeln!(input, "{req}").unwrap();
    }
    drop(input);
    let output = child.wait_with_output().unwrap();
    assert!(output.status.success());
    let replies: Vec<Value> = serde_json::Deserializer::from_slice(&output.stdout)
        .into_iter()
        .map(Result::unwrap)
        .collect();
    assert_eq!(replies.len(), 2);
    for r in &replies {
        assert!(r["result"]["isError"].is_null(), "{r}");
    }
    let content = &replies[1]["result"]["content"];
    assert_eq!(content[0]["type"], "text");
    let report: Value = serde_json::from_str(content[1]["text"].as_str().unwrap()).unwrap();
    assert_eq!(report["mode"], "accurate");
    assert_eq!(report["frames"], 3);
    assert_eq!(report["counts"]["held"], 2);
    assert_eq!(report["allow_contact"], serde_json::json!([["a*", "b"]]));
    assert_eq!(content[2]["mimeType"], "image/png");
    assert!(content[2]["data"].as_str().unwrap().starts_with("iVBOR"));
    assert!(dir.join("watch.mp4").exists());
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn default_text_and_sidecar_distinguish_modeling_and_physical_units() {
    if Command::new("ffmpeg").arg("-version").output().is_err() {
        return;
    }
    let dir = std::env::temp_dir().join(format!("nb-preview-units-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    let script = r#"
# units("m") in a comment must not give this model a real scale.
base = box(1,1,1)
slide = box(1,1,1) | move(1.2,0,0)
cam("cam",pos=(0,-5,0),target=(0,0,0))
timeline(fps=24,frames=4)
anim(slide,0..4,move=(-0.5,0,0),ease="linear")
"#;
    for (unit, mm) in [("", false), ("units(\"cm\")", true)] {
        fs::write(dir.join("test.nb"), format!("{unit}\n{script}")).unwrap();
        let run = Command::new(env!("CARGO_BIN_EXE_neoblender"))
            .current_dir(&dir)
            .env("NB_CACHE_DIR", dir.join("cache"))
            .env("NB_DEVICE", "cpu")
            .env("NB_DISABLE_METAL", "1")
            .env("NB_DENOISER", "atrous")
            .env("NEOBLENDER_DAEMON", "0")
            .env("LC_ALL", "C")
            .args(["preview", "test.nb", "-W", "64", "-H", "48"])
            .output()
            .unwrap();
        let text = String::from_utf8(run.stdout).unwrap();
        assert!(run.status.success(), "{} {text}", String::from_utf8_lossy(&run.stderr));
        assert!(text.starts_with("1 issue to review"), "{text}");
        assert!(text.contains(if mm { " mm" } else { "%" }), "{text}");
        let report: Value = serde_json::from_slice(&fs::read(dir.join("test.fast.checks.json")).unwrap()).unwrap();
        let pair = &report["issues"][0]["pairs"][0];
        assert_eq!(pair["depth_mm"].is_number(), mm);
        assert_eq!(pair["move_object"], "slide");
        assert_eq!(pair["peak_frame"], 4);
    }
    fs::remove_dir_all(dir).unwrap();
}
