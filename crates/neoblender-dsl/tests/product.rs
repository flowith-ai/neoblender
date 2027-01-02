use neoblender_dsl::SceneSession;
use neoblender_ir::{RayVisibility, Vec3};
use neoblender_kernel::housing;

#[test]
fn enclosure_has_exact_extents_outward_normals_and_a_closed_skin() {
    for wall in [0., 0.005] {
        let m = housing([0.18, 0.11, 0.03], 0.02, 0.003, wall, 12).unwrap();
        let stats = m.topology_stats();
        assert!(
            stats.watertight && stats.non_manifold_edges == 0 && stats.degenerate_tris == 0,
            "{stats:?}"
        );
        assert!(m.signed_volume() > 0.);
        assert!((m.aabb().size() - Vec3::new(0.18, 0.11, 0.03)).length() < 1e-12);
        assert!(m.source_normals);
        for tri in &m.indices {
            let [a, b, c] = tri.map(|i| Vec3::from_array(m.positions[i as usize]));
            let face = (b - a).cross(c - a).normalized();
            for &i in tri {
                let n = Vec3::from_array(m.normals[i as usize]);
                assert!((n.length() - 1.).abs() < 1e-12 && n.dot(face) > 0.95);
            }
        }
    }
}

#[test]
fn hole_and_recessed_letters_remove_more_than_just_the_bore() {
    let mut s = SceneSession::new();
    s.eval_script(r#"body = housing(.18,.11,.03,.02,edge=.003,wall=.005) | cut(cyl(.008,.06,segs=32),at=[(.034,0,0)]) | cut(stencil("A1",.013,.002),at=[(-.03,0,.015)])"#,true).unwrap();
    let m = &s.scene.meshes[&s.scene.objects["body"].mesh_id];
    let stats = m.topology_stats();
    assert!(
        stats.watertight && stats.non_manifold_edges == 0 && stats.degenerate_tris == 0,
        "{stats:?}"
    );
    let original = housing([0.18, 0.11, 0.03], 0.02, 0.003, 0.005, 12)
        .unwrap()
        .signed_volume();
    let bore = neoblender_kernel::make_cylinder(0.008, 0.005, 32).signed_volume();
    let letters = neoblender_kernel::stencil("A1", 0.013, 0.001).unwrap().signed_volume();
    // CSG snaps the entire surface, including the curved shell, onto a grid.
    assert!((original - bore - letters - m.signed_volume()).abs() < letters * 0.005);
}

#[test]
fn cards_follow_the_set_without_changing_framing_or_leaking_into_later_shots() {
    let mut s = SceneSession::new();
    for aspect in ["16:9", "4:5"] {
        let src = format!(
            r#"body = housing(.18,.11,.03,.02) | material("anodized_aluminum")
shot("white_studio",aspect="{aspect}")
expect("in_frame",body,aspect={})"#,
            if aspect == "16:9" { "16/9" } else { "4/5" }
        );
        s.eval_script(&src, true).unwrap();
        assert!(s.verify_expectations(None).unwrap().all_passed());
        let cam = s.scene.active_camera();
        for name in ["shot_flag", "shot_bounce", "shot_cutter"] {
            assert_eq!(s.scene.visibility(name).bits(), RayVisibility::GLOSSY);
            let o = &s.scene.objects[name];
            assert!(s.scene.meshes[&o.mesh_id].topology_stats().watertight);
        }
        assert!(!s.scene.visibility("shot_backdrop").glossy);
        s.eval_script("", false).unwrap();
        assert_eq!(s.scene.active_camera().position, cam.position);
        s.eval_script("shot(\"hero_light\")", false).unwrap();
        assert!(s.scene.ray_visibility.is_empty());
        assert_eq!(s.scene.objects.len(), 2);
    }
}

#[test]
fn reject_bad_sizes_and_unavailable_characters() {
    for src in [
        "housing(1,1,1,.5)",
        "housing(1,1,1,.4,edge=.4)",
        "housing(1,1,1,.4,wall=.01)",
        "housing(1,1,1,.4,segs=1000000)",
        "stencil(\"?\",1,.1)",
    ] {
        assert!(SceneSession::new().eval_script(&format!("body={src}"), true).is_err());
    }
}

#[test]
fn cuts_do_not_pull_the_fillet_highlight_across_the_flat_panel() {
    let mut s = SceneSession::new();
    s.eval_script(
        r#"_blank = housing(.18,.11,.03,.022,edge=.003,wall=.005,segs=18)
_panel = _blank | cut(cyl(.009,.06,segs=64),at=[(.037,.002,0)])
body = _panel | cut(stencil("A-07",.012,.002),at=[(-.033,.002,.015)])"#,
        true,
    )
    .unwrap();
    let m = &s.scene.meshes[&s.scene.objects["body"].mesh_id];
    assert!(m.topology_stats().watertight);
    let lid = m.aabb().max.z;
    let mut inspected = 0;
    for (tri, normals) in m.indices.iter().zip(m.corner_normals()) {
        let p = tri.map(|i| m.positions[i as usize]);
        if p.iter().all(|v| (v[2] - lid).abs() < 1e-7) && p.iter().any(|v| v[0].abs() < 0.072 && v[1].abs() < 0.04) {
            inspected += 1;
            for n in normals {
                assert!(n[2] > 0.999999, "tilted normal {n:?} on panel {p:?}");
            }
        }
    }
    assert!(inspected > 20);
}

#[test]
fn glass_cover_keeps_the_air_gap_and_separate_alpha_and_transmission() {
    let mut s = SceneSession::new();
    s.eval_script(
        r#"plate = housing(.086,.066,.002,.013,edge=.0005) | ground() | material("polished_aluminum")
lens = housing(.09,.07,.022,.015) | ground() | move(0,0,.0022) | material("frosted_glass")
shot("white_studio",angle=(40,25))"#,
        true,
    )
    .unwrap();
    let pose = neoblender_kernel::evaluate_frame(&s.scene, 0.);
    let gap = pose.object_aabb["lens"].min.z - pose.object_aabb["plate"].max.z;
    assert!((gap - 0.0002).abs() < 1e-10);
    let glass = &s.scene.materials[&s.scene.objects["lens"].material_id];
    assert_eq!(
        (glass.roughness, glass.ior, glass.alpha, glass.transmission),
        (0.28, 1.5, 0.45, 0.85)
    );
}
