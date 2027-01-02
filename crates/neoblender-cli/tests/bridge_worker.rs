//! Exercise the actual CLI and Python worker without needing Blender or a GPU on CI.
#[test]
fn bridge_worker_lifecycle() {
    let python = if cfg!(windows) { "python" } else { "python3" };
    let result = std::process::Command::new(python)
        .current_dir("../..")
        .args([
            "-B",
            "crates/neoblender-cli/tests/bridge_worker.py",
            env!("CARGO_BIN_EXE_neoblender"),
        ])
        .status()
        .expect("start Python bridge tests");
    assert!(result.success());
}
