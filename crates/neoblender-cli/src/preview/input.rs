//! Keep track of whether lengths were authored in physical units. The IR
//! normally supplies a default, which would otherwise turn an arbitrary
//! modeling unit into a rather misleading 1000 mm.
use neoblender_dsl::ast::{Expr, Stmt};
use neoblender_ir::Scene;
use std::{io::Read, path::Path};

pub(super) fn load(input: &str) -> Result<(Scene, bool), String> {
    let path = Path::new(input);
    let ext = path
        .extension()
        .and_then(|s| s.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase();
    if matches!(ext.as_str(), "glb" | "gltf" | "obj" | "stl") {
        return crate::check::load_scene(input, None).map(|s| (s, false));
    }
    let bytes = if input == "-" {
        let mut buf = Vec::new();
        std::io::stdin().read_to_end(&mut buf).map_err(|e| e.to_string())?;
        buf
    } else {
        std::fs::read(path).map_err(|e| format!("read {input}: {e}"))?
    };
    if ext == "json" {
        match serde_json::from_slice::<Scene>(&bytes) {
            Ok(scene) => return Ok((scene, true)),
            Err(e) if e.is_data() => {
                // A JSON export without a units field is still reviewable.
                let mut data: serde_json::Value = serde_json::from_slice(&bytes).map_err(|e| e.to_string())?;
                if data.is_object() && data.get("units").is_none() {
                    data["units"] = serde_json::json!("meters");
                    return serde_json::from_value(data)
                        .map(|s| (s, false))
                        .map_err(|e| format!("{input}: {e}"));
                }
                return Err(format!("{input}: {e}"));
            }
            Err(e) => return Err(format!("{input}: {e}")),
        }
    }
    let code = std::str::from_utf8(&bytes).map_err(|e| e.to_string())?;
    let mut session = neoblender_dsl::SceneSession::new();
    session.eval_script(code, true).map_err(|e| format!("DSL: {e}"))?;
    let explicit = neoblender_dsl::parse(code)?.iter().any(|stmt| {
        matches!(stmt,
            Stmt::Expr{expr:Expr::Call{name,..},..}|Stmt::Assign{expr:Expr::Call{name,..},..} if name=="units"
        )
    });
    Ok((session.scene, explicit))
}
