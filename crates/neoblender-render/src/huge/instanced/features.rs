//! Bound the closure stack after validating the graph and applying edits.
//! Only constant sockets can prove a feature absent. Never specialize by
//! material name, visibility in a test frame, sample count or filename.
use serde_json::Value;

#[derive(Default, Debug)]
pub(super) struct Features {
    pub(super) project: bool,
    pub(super) extended: bool,
    pub(super) emitter: bool,
    pub(super) queries: bool,
    pub(super) holdout: bool,
    pub(super) portals: bool,
    pub(super) camera_mattes: bool,
    pub(super) object_transform: bool,
    pub(super) radial: bool,
    pub(super) mixed: bool,
    pub(super) generated_shift: bool,
    pub(super) bump: bool,
    pub(super) hosek: bool,
    pub(super) legacy_walk: bool,
    pub(super) mixed_profiles: bool,
    pub(super) beckmann: bool,
    pub(super) lobes: usize,
    pub(super) preserve_program: bool,
    pub(super) fiber: bool,
    pub(super) transmission: bool,
    pub(super) coat: bool,
    pub(super) metal: bool,
}

impl Features {
    pub(super) fn observe(&mut self, material: &Value) {
        self.mixed |= material.get("medium_index").is_some();
        self.camera_mattes |= self.project && material.get("camera_matte").is_some();
        let graph = &material["node_graph"];
        if graph["version"] != 2 {
            self.extended = true;
            // Older layouts lack the full socket table.
            self.fiber = true;
            self.transmission = true;
            self.coat = true;
            self.metal = true;
            return;
        }
        let ops = graph["ops"].as_array().unwrap();
        self.generated_shift |= ops
            .iter()
            .any(|op| op[0] == "channel_data" && op[1].as_u64().is_some_and(|mode| matches!(mode % 8, 5 | 6)));
        self.object_transform |= self.project && ops.iter().any(|op| op[0] == "object_transform");
        self.radial |= ops.iter().any(|op| op[0] == "radial_tiling");
        self.hosek |= ops.iter().any(|op| op[0] == "hosek_sky");
        self.bump |= ops.iter().any(|op| op[0] == "bump");
        self.queries |= ops.iter().any(|op| op[0] == "occlusion" || op[0] == "raycast");
        let literal = |i: &Value| -> Option<f32> {
            let op = &ops[i.as_u64()? as usize];
            (op[0] == "constant")
                .then(|| op[3][0][0].as_f64().map(|x| x as f32))
                .flatten()
        };
        let mut bound = 0;
        let leaves = graph["leaves"].as_array().unwrap();
        for leaf in leaves {
            let sockets = &leaf[2];
            let enabled = |i: usize| literal(&sockets[i]) != Some(0.);
            let kind = leaf[0].as_u64().unwrap();
            self.fiber |= matches!(kind, 14 | 15);
            if matches!(kind, 0 | 2..=4) {
                self.transmission |= matches!(kind, 3 | 4) || enabled(6);
                self.coat |= enabled(8);
                self.metal |= kind == 2 || enabled(5);
            }
            if self.project && matches!(kind, 0 | 1) && enabled(27) {
                // Even a single scattering profile needs its own frame
                // if the next leaf can replace normal, roughness or IOR.
                self.mixed_profiles |= leaves.len() > 1;
            }
            self.holdout |= self.project && kind == 10;
            self.portals |= self.project && kind == 16;
            self.beckmann |= kind == 2 && leaf[1] == 2;
            // This is a proposal hint. A linked color may be black at some
            // samples, but that must never cull a light or change its power.
            if matches!(kind, 0 | 7) && enabled(0) && enabled(24) {
                let rgb = &ops[sockets[if kind == 7 { 1 } else { 23 }].as_u64().unwrap() as usize];
                self.emitter |=
                    rgb[0] != "constant" || (0..3).any(|axis| rgb[3][0][axis].as_f64().is_some_and(|v| v > 0.));
            }
            match kind {
                1 | 5 | 14 => {
                    self.legacy_walk |= self.project && kind == 1 && enabled(27);
                    bound += 1;
                }
                6 | 7 | 10..=13 => (),
                0 | 2..=4 => {
                    let profile = &ops[sockets[27].as_u64().unwrap() as usize];
                    let mode = if profile[0] == "combine" {
                        literal(&profile[2][0])
                    } else {
                        literal(&sockets[27])
                    };
                    self.legacy_walk |=
                        kind == 0 && mode.is_none_or(|x| x == 1. || (self.project && (x == 2. || x == 3.)));
                    // Thin wall, sheen and iridescence require the full model.
                    if enabled(13) || enabled(21) || mode.is_none_or(|x| x == 4.) {
                        self.extended = true;
                    }
                    bound += usize::from(enabled(8)); // coat
                    bound += usize::from(kind == 2 || enabled(5)); // metallic
                    if kind != 2 {
                        bound += usize::from(kind == 3 || kind == 4 || enabled(6));
                        if kind == 0 {
                            bound += 2;
                        } // specular and diffuse
                    }
                }
                // A dedicated sheen, toon or Chiang closure.
                _ => self.extended = true,
            }
        }
        self.lobes = self.lobes.max(bound);
    }

    pub(super) fn slots(&self) -> usize {
        if self.extended {
            8
        } else {
            self.lobes.clamp(1, 8)
        }
    }

    pub(super) fn prune(&self) -> bool {
        self.project && !self.preserve_program
    }

    pub(super) fn defines(&self) -> String {
        let mut excludes = String::new();
        if self.prune() {
            for (used, name) in [
                (self.fiber, "FIBER"),
                (self.transmission, "TRANSMISSION"),
                (self.coat, "COAT"),
                (self.metal, "METAL"),
            ] {
                if !used {
                    excludes.push_str(&format!("#define NB_NO_{name} 1\n"));
                }
            }
        }
        format!(
            "{excludes}{}{}{}{}#define NB_BUMP_FOOTPRINT {}\n#define NB_COMPACT {}\n#define NB_LOBES {}\n",
            if self.mixed_profiles {
                "#define NB_MIXED_PROFILES 1\n"
            } else {
                ""
            },
            if self.beckmann { "#define NB_BECKMANN 1\n" } else { "" },
            if self.hosek { "#define NB_HOSEK 1\n" } else { "" },
            if self.legacy_walk {
                "#define NB_LEGACY_WALK 1\n"
            } else {
                ""
            },
            u8::from(self.bump),
            u8::from(!self.extended),
            self.slots()
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn program() -> Value {
        let mut sockets = vec![0; 28];
        sockets[27] = 3;
        json!({"node_graph":{"version":2,"ops":[["constant",0,[],[[0,0,0,0]]],
            ["coord",0,[],[]],["constant",0,[],[[5,5,5,5]]],["combine",0,[2,0,0],[]]],
            "leaves":[[0,1,sockets],[14,1,vec![0;28]],[14,0,vec![0;28]]]}})
    }

    #[test]
    fn beckmann_is_specialized_per_graph_and_survives_mixed_lobes() {
        let mut m = program();
        let mut f = Features::default();
        f.observe(&m);
        assert!(!f.defines().contains("NB_BECKMANN"));
        m["node_graph"]["leaves"][0] = json!([2, 2, vec![0; 28]]);
        f.observe(&m);
        f.observe(&program());
        assert!(f.defines().contains("#define NB_BECKMANN 1"));
    }

    #[test]
    fn only_project_constants_can_rule_out_closures() {
        let mut f = Features::default();
        let mut m = program();
        m["node_graph"]["leaves"].as_array_mut().unwrap().truncate(1);
        m["node_graph"]["leaves"][0][2][27] = json!(0);
        f.observe(&m);
        assert!(!f.defines().contains("NB_NO_"));
        f.project = true;
        assert_eq!(f.defines().matches("NB_NO_").count(), 4);
        f.preserve_program = true;
        assert!(!f.prune() && !f.defines().contains("NB_NO_"));
        f.preserve_program = false;
        for slot in [5, 6, 8] {
            m["node_graph"]["leaves"][0][2][slot] = json!(1);
        }
        f.observe(&m);
        assert_eq!(f.defines().matches("NB_NO_").count(), 1);
        assert!(f.defines().contains("NB_NO_FIBER"));
        f.observe(&program());
        assert!(!f.defines().contains("NB_NO_"));
        for kind in [2, 3, 4] {
            let mut f = Features::default();
            m["node_graph"]["leaves"][0] = json!([kind, 0, vec![0; 28]]);
            f.observe(&m);
            assert_eq!(f.transmission, kind != 2);
            assert_eq!(f.metal, kind == 2);
        }
    }

    #[test]
    fn camera_bump_is_independent_of_volume_boundaries() {
        let mut m = program();
        let mut f = Features::default();
        f.observe(&m);
        assert!(!f.bump);
        m["node_graph"]["ops"]
            .as_array_mut()
            .unwrap()
            .push(json!(["bump", 0, [0, 1, 2, 1, 2, 2], []]));
        f.observe(&m);
        assert!(f.bump && !f.mixed);
    }

    #[test]
    fn a_single_walk_profile_next_to_other_lobes_preserves_its_entry_frame() {
        let mut m = program();
        m["node_graph"]["ops"][2][3][0][0] = json!(1);
        for project in [false, true] {
            let mut f = Features {
                project,
                ..Default::default()
            };
            f.observe(&m);
            assert_eq!(f.mixed_profiles, project);
        }
        m["node_graph"]["leaves"].as_array_mut().unwrap().truncate(1);
        let mut f = Features {
            project: true,
            ..Default::default()
        };
        f.observe(&m);
        assert!(!f.mixed_profiles);
    }

    #[test]
    fn diffusion_profile_is_taken_from_the_active_shader() {
        for (v, enabled) in [(0, false), (1, true), (2, false), (3, false), (4, false), (5, false)] {
            let mut m = program();
            m["node_graph"]["ops"][2][3][0][0] = json!(v);
            let mut f = Features::default();
            f.observe(&m);
            assert_eq!(f.defines().contains("NB_LEGACY_WALK"), enabled);
            let mut project = Features {
                project: true,
                ..Default::default()
            };
            project.observe(&m);
            assert_eq!(project.legacy_walk, (1..=3).contains(&v));
        }
        let mut m = program();
        m["node_graph"]["ops"][3][2][0] = json!(1);
        let mut f = Features::default();
        f.observe(&m);
        assert!(f.legacy_walk);
    }

    #[test]
    fn classify_emitting_groups_without_treating_black_as_light() {
        let mut m = program();
        let sockets = &mut m["node_graph"]["leaves"][0][2];
        sockets[0] = json!(2);
        sockets[24] = json!(2);
        let mut f = Features::default();
        f.observe(&m);
        assert!(!f.emitter);
        m["node_graph"]["leaves"][0][2][23] = json!(1);
        f.observe(&m);
        assert!(f.emitter);
        let mut f = Features::default();
        m["node_graph"]["leaves"][0][0] = json!(7);
        m["node_graph"]["leaves"][0][2][1] = json!(2);
        f.observe(&m);
        assert!(f.emitter);
    }

    #[test]
    fn reserve_all_dynamic_lobes_even_for_dark_materials() {
        let mut f = Features::default();
        let mut m = program();
        f.observe(&m);
        assert_eq!(f.slots(), 4);
        for socket in [5, 6, 8, 18] {
            m["node_graph"]["leaves"][0][2][socket] = json!(1);
        }
        f.observe(&m);
        assert_eq!(f.slots(), 7);
    }

    #[test]
    fn unproved_socket_or_advanced_closure_uses_full_shader() {
        let mut cases = vec![];
        for socket in [13, 21, 27] {
            let mut m = program();
            m["node_graph"]["leaves"][0][2][socket] = json!(1);
            cases.push(m);
        }
        for kind in [8, 9, 15] {
            let mut m = program();
            m["node_graph"]["leaves"][1][0] = json!(kind);
            cases.push(m);
        }
        let mut thin = program();
        thin["node_graph"]["ops"][2][3][0][0] = json!(4);
        cases.push(thin);
        for m in cases {
            let mut f = Features::default();
            f.observe(&m);
            assert_eq!(f.slots(), 8);
            assert!(!f.defines().contains("NB_COMPACT 1"));
        }
    }
}
