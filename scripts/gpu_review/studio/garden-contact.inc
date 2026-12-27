// CI only. Append to neoblender-render/src/contact_pair.rs, never to a release tree.
#[cfg(test)]
#[test]
#[ignore = "explicit CPU-only Orange Court profiling fixture"]
fn stan3_garden_contact_probe() {
    use std::{env, fs, path::PathBuf, time::Instant};
    assert_eq!(env::var("NEOBLENDER_DAEMON").as_deref(), Ok("0"));
    assert_eq!(env::var("NB_DISABLE_METAL").as_deref(), Ok("1"));
    assert_eq!(env::var("NB_DEVICE").as_deref(), Ok("cpu"));
    assert_eq!(rayon::current_num_threads(), 2);
    for key in ["WAVEFRONT", "RENDER_CORE", "STILL_NESTED_FACES"] {
        assert!(neoblender_ir::envvar::var_os(key).is_none(), "unset NB_/HB_{key}");
    }
    let fixture = PathBuf::from(env::var_os("NB_GARDEN_FIXTURE").expect("NB_GARDEN_FIXTURE"));
    assert!(fixture.is_absolute());
    let mut session = neoblender_dsl::SceneSession::new();
    let (summary, _) = session.eval_script(&fs::read_to_string(fixture).unwrap(), true).unwrap();
    assert_eq!((summary.object_count, summary.unique_meshes, summary.total_tris), (12691, 330, 545156));
    let scene = &session.scene;
    let _scope = crate::studio_render_scope(scene);
    assert!(!crate::renderer_core_enabled());
    let frame = neoblender_kernel::evaluate_frame(scene, 0.);
    let (eye, _, _, camera) = crate::bvh::resolve_camera(scene, &frame, 800. / 600., None);
    let eye = eye.to_f32_array();
    assert_eq!(camera.id, "garden");
    assert!((camera.lens_mm - 32.4).abs() < 1e-5);
    assert!(eye.into_iter().zip([-0.64, -5.451, 1.817]).all(|(a, b)| (a - b).abs() < 1e-5));
    let world = &scene.environment;
    assert!(world.fog_box.is_none() && world.fog_density == 0.);
    assert!(world.camera_background_map.is_none() && world.raster_fog.is_none());
    assert!(world.raster_lighting.is_none() && world.hdri_path.is_none());

    // Match prepare's no-CPU-BVH path. No render entry, AS, textures, or device.
    let (tris, mats, ids) = crate::bvh::flatten_scene_tris(scene, &frame);
    assert_eq!(ids.len(), summary.object_count);
    assert!(!tris.is_empty() && tris.len() <= summary.total_tris);
    let max_coord = tris.iter().flat_map(vertices).flatten().chain(eye).map(|x| {
        assert!(x.is_finite());
        x.abs()
    }).fold(0f32, f32::max);
    assert!(max_coord < 16.);
    // Strict sufficient conditions for class 0 on this native input, not a class
    // implementation for arbitrary imports. Noise/bump procedures need no maps.
    let classes: Vec<u8> = mats.iter().map(|m| {
        u8::from(m.alpha != 1. || m.transmission != 0. || m.ray_hidden != 0
            || m.maps.is_some() || m.thickness.is_some() || m.graph.is_some())
    }).collect();
    assert!(classes.iter().all(|&class| class == 0), "unexpected non-opaque or special material");
    assert!(isolated_dielectrics(&tris, |m| classes[m as usize] & 2 != 0));

    let mut timings = Vec::new();
    let mut reference = Vec::new();
    for i in 0..3 {
        // No dielectrics: before mark_overlays every flag is zero. Allocate
        // independently for each pass and compare every output bit afterwards.
        let mut flags = vec![(0f32, [0f32; 3]); tris.len()];
        let start = Instant::now();
        let any = mark_overlays(&tris, &mut flags, |m| classes[m as usize] == 0);
        timings.push(start.elapsed().as_secs_f64() * 1e3);
        let mask: Vec<u8> = flags.iter().map(|&(flag, extra)| {
            assert!((flag == 0. || flag == -1.) && extra == [0.; 3]);
            u8::from(flag == -1.)
        }).collect();
        assert_eq!(any, mask.contains(&1));
        if i == 0 {
            reference = mask;
        } else {
            assert!(reference == mask, "overlay mask changed on pass {i}");
        }
    }
    let overlays = reference.iter().filter(|&&x| x != 0).count();
    println!("STAN3_GARDEN_CONTACT {}", serde_json::json!({
        "objects": ids.len(), "unique_meshes": summary.unique_meshes,
        "source_tris": summary.total_tris, "packed_tris": tris.len(),
        "omitted_tris": summary.total_tris - tris.len(), "class0_materials": mats.len(),
        "camera": camera.id, "lens_mm": camera.lens_mm, "eye": eye,
        "max_abs_vertex_or_eye": max_coord, "native_plain_fused_inputs": true,
        "source_query_from_coordinates": max_coord >= 16.,
        "source_query_with_overlay_scan": overlays > 0 || max_coord >= 16.,
        "overlay_tris": overlays, "overlay_mask_crc32": crc32fast::hash(&reference),
        "rayon_threads": rayon::current_num_threads(), "mark_overlays_ms": timings
    }));
}
