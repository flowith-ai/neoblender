use super::*;

#[test]
fn project_specialization_keeps_mixed_local_lights_and_required_passes() {
    let local = [[0.; 4]; 6];
    let mut sun = local;
    sun[0][3] = 2.;
    let single = |lamps: &[[Row; 6]], mesh| project_features(lamps, mesh, true, true, true);
    assert_eq!(single(&[], true), ONE_DRAW | NO_LAMPS);
    assert_eq!(single(&[], false), ONE_DRAW | NO_LAMPS);
    assert_eq!(single(&[local], false), ONE_DRAW);
    assert_eq!(single(&[sun, sun], true), ONE_DRAW);
    assert_eq!(single(&[sun, local], true), 0);
    assert_eq!(
        project_features(&[local], true, false, false, false),
        SIMPLE_FILM | NO_WALK | NO_GLOW
    );
}

#[test]
fn dynamic_or_enabled_scattering_profiles_keep_the_random_walk() {
    let mut rows = vec![[0.; 4]; 25];
    rows[11] = [1., 1., 0., 0.];
    rows[12][2] = 1.;
    assert!(!mark_dependencies(&mut rows));
    rows[16][0] = 1.;
    assert!(mark_dependencies(&mut rows));
    rows[16][0] = 0.;
    rows[12][0] = 3.;
    assert!(mark_dependencies(&mut rows));
}

fn triangle() -> (Asset, Material) {
    (
        Asset {
            mat: 0,
            base: 3,
            stride: 0,
            count: 2,
            channel: 7,
        },
        Material {
            offset: 0,
            flags: 0,
            attrs: 6,
            channels: 2,
            strand_channels: None,
            power: 0.,
            glow: None,
        },
    )
}

#[test]
fn mesh_rejects_out_of_bounds_corner_attributes_and_channels() {
    let (asset, mut material) = triangle();
    assert!(mesh(&asset, &material, [9, 0, 19, 0]).is_ok());
    assert!(mesh(&asset, &material, [8, 0, 19, 0]).is_err());
    assert!(mesh(&asset, &material, [9, 0, 18, 0]).is_err());
    material.attrs = 3;
    assert!(mesh(&asset, &material, [9, 0, 19, 0]).is_err());
}

#[test]
fn hair_counts_control_points_and_roots_separately() {
    let (mut asset, mut material) = triangle();
    asset.stride = 4;
    material.attrs = 0;
    material.channels = 1;
    assert!(mesh(&asset, &material, [0, 11, 0, 9]).is_ok());
    assert!(mesh(&asset, &material, [0, 11, 0, 8]).is_err());
    assert!(mesh(&asset, &material, [0, 10, 0, 9]).is_err());
    material.channels = 2;
    assert!(mesh(&asset, &material, [0, 11, 4, 9]).is_err());
    material.strand_channels = Some([0, 7]);
    assert!(mesh(&asset, &material, [0, 11, 4, 9]).is_ok());
    assert!(mesh(&asset, &material, [0, 11, 3, 9]).is_err());
    asset.stride = 1;
    assert!(mesh(&asset, &material, [0, 11, 0, 9]).is_err());
}

#[test]
fn instance_index_and_world_area_are_per_placement() {
    for invalid in [1.5, -1., 2., f32::NAN, f32::INFINITY] {
        assert!(index(invalid, 2).is_err());
    }
    assert_eq!(index(1., 2).unwrap(), 1);
    let mut tri = [[0.; 8]; 3];
    tri[1][0] = 1.;
    tri[2][1] = 1.;
    let mut a = [0.; 16];
    a[0] = -2.;
    a[4] = 3.;
    a[8] = 1.;
    a[9] = 42.;
    assert_eq!(area(&a, &tri), 3.);
    a[0] = 1.;
    assert_eq!(area(&a, &tri), 1.5);
}

// Exercise the packed layout without a GPU launch. In particular, skip
// payloads and propagate liveness through a shared weight two steps back.

#[test]
fn shadow_and_light_dependencies_are_distinct_and_transitive() {
    let mut rows = vec![[0.; 4]; 12];
    rows[11] = [6., 2., 0., 0.];
    let mut op = |code: f32, a: f32, b: f32| {
        let start = rows.len();
        let payload = usize::from(code == 0.);
        rows.push([code, 0., payload as f32, 0.]);
        rows.extend([[a, b, 0., 0.], [0.; 4], [0.; 4]]);
        if payload != 0 {
            rows.push([1.; 4]);
        }
        start
    };
    let zero = op(0., 0., 0.);
    let shared = op(0., 0., 0.);
    let tint = op(0., 0., 0.);
    let radiance = op(0., 0., 0.);
    let weight = op(3., 1., 0.);
    let unused = op(0., 0., 0.);
    let first = rows.len();
    rows.extend([[0.; 4]; 16]);
    rows[first][0] = 6.;
    rows[first + 1] = [4., 2., 0., 0.];
    rows[first + 8][0] = 7.;
    rows[first + 9] = [4., 3., 0., 0.];
    mark_dependencies(&mut rows);
    assert_eq!(
        [zero, shared, tint, radiance, weight, unused].map(|i| rows[i][3]),
        [0., 0., 2., 1., 0., 3.]
    );
    assert_eq!(rows[zero + 4], [1.; 4]);
}

#[test]
fn mirror_sampling_distinguishes_refraction_from_glass() {
    for kind in [1, 3, 4] {
        let input = json!({
            "name": "Interface", "node_instance": vec![[0.;4];11],
            "node_graph": {
                "version": 2, "ops": [["constant", 0, [], [[1., 1., 1., 1.]]]],
                "leaves": [[2, 0, vec![0;28]], [kind, 0, vec![0;28]]]
            }
        });
        let mat = material(
            Path::new("."),
            &input,
            &mut Atlas::default(),
            &mut Vec::new(),
            &mut BTreeSet::new(),
            false,
        )
        .unwrap();
        assert_eq!(mat.flags & 64 != 0, kind == 4);
        assert_eq!(mat.flags >> 8, 1);
    }
}

#[test]
fn disabled_light_sampling_preserves_the_emission_program() {
    let mut m = json!({
        "name": "Glow", "node_instance": vec![[0.;4];11],
        "node_graph": {
            "version": 2, "ops": [["constant", 0, [], [[1., 1., 1., 1.]]]],
            "leaves": [[7, 0, vec![0;28]]]
        }
    });
    let read = |input: &Value| {
        let mut nodes = Vec::new();
        let mat = material(
            Path::new("."),
            input,
            &mut Atlas::default(),
            &mut nodes,
            &mut BTreeSet::new(),
            false,
        )
        .unwrap();
        (mat.power, nodes)
    };
    let (power, code) = read(&m);
    assert!(power > 0.);
    m["emission_sampling"] = json!("NONE");
    let (disabled, unchanged) = read(&m);
    assert_eq!(disabled, 0.);
    assert_eq!(unchanged, code);
    m["emission_sampling"] = json!("AUTO");
    assert_eq!(read(&m).0, power);
}

#[test]
fn unsupported_socket_reports_the_material_or_fails_in_strict_mode() {
    let m = json!({
        "name":"Procedural finish",
        "matte_mask": 0x8055u32,
        "node_instance":vec![[0.;4];11],
        "node_graph":{
            "version":2,
            "ops":[["constant",0,[],[[1.,1.,1.,1.]]],["magic",0,[0,0,0],[]]],
            "leaves":[[1,0,vec![0;28]]]
        }
    });
    let apply = |strict| {
        let mut notes = BTreeSet::new();
        material(
            Path::new("."),
            &m,
            &mut Atlas::default(),
            &mut Vec::new(),
            &mut notes,
            strict,
        )
        .map(|mat| {
            assert_eq!(mat.flags >> 16, 0x8055);
            assert_eq!((mat.flags >> 8) & 255, 2);
            notes
        })
    };
    let notes = apply(false).unwrap();
    assert!(notes
        .iter()
        .any(|n| n.contains("Procedural finish") && n.contains("magic")));
    assert!(apply(true).unwrap_err().contains("magic"));
}

#[test]
fn validate_sensor_window_before_allocating_the_local_film() {
    assert_eq!(film_window(256, 192, None).unwrap(), [0, 0, 256, 192]);
    for window in [[128, 72, 96, 96], [255, 191, 1, 1], [0, 0, 256, 192]] {
        assert_eq!(film_window(256, 192, Some(window)).unwrap(), window);
    }
    for window in [
        [0, 0, 0, 2],
        [0, 0, 4, 0],
        [0, 191, 4, 2],
        [255, 0, 2, 2],
        [u32::MAX, 0, 1, 1],
        [0, 1, 1, u32::MAX],
    ] {
        assert!(film_window(256, 192, Some(window)).is_err());
    }
}

#[test]
fn shadow_folding_requires_proven_bounded_transmission() {
    let mut rows = vec![[0.; 4]; 12];
    rows[11] = [4., 1., 0., 0.];
    for value in [[1.; 4], [0.6, 0.2, 1., 1.]] {
        rows.extend([[0.; 4]; 4]);
        let base = rows.len() - 4;
        rows[base][2] = 1.;
        rows.push(value);
    }
    let path = rows.len();
    rows.extend([[0.; 4]; 8]);
    rows[path] = [36., 1., 0., 0.];
    rows[path + 4] = [3., 1., 0., 0.];
    rows[path + 5] = [0., 2., 0., 0.];
    let leaf = rows.len();
    rows.extend([[0.; 4]; 8]);
    rows[leaf][0] = 6.;
    rows[leaf + 1] = [3., 1., 0., 0.];
    assert_eq!(uniform_shadow(&rows), Some([0.6, 0.2, 1., 0.]));
    rows[path][1] = 0.;
    assert_eq!(uniform_shadow(&rows), Some([0.; 4]));
    rows[path][1] = 9.;
    assert_eq!(uniform_shadow(&rows), None);
    rows[path][1] = 1.;
    rows[21][0] = 1.2;
    assert_eq!(uniform_shadow(&rows), None);
    rows[17][0] = 15.;
    assert_eq!(uniform_shadow(&rows), None);
}

#[test]
fn normal_map_tag_is_local_to_the_principled_normal_socket() {
    let mut rows = vec![[0.; 4]; 12 + 4 + 4 + 8 * 3];
    rows[11] = [2., 3., 0., 0.];
    rows[16][0] = 14.;
    rows[21][2] = 1.;
    rows[29][1] = 1.;
    rows[36][0] = 1.;
    rows[37][2] = 1.;
    mark_dependencies(&mut rows);
    assert_eq!([rows[20][2], rows[28][2], rows[36][2]], [1., 0., 0.]);
}

#[test]
fn camera_emission_requires_a_spatially_constant_zero_density_volume() {
    let mut args = vec![0; 28];
    args[0] = 1;
    args[23] = 2;
    args[24] = 4;
    let mut g = json!({"ops":[["constant",0,[],[[0,0,0,0]]],["constant",0,[],[[1,1,1,1]]],
        ["constant",0,[],[[0.25,0.5,1,1]]],["path",0,[],[]],["math",2,[3,5,0],[]],
        ["constant",0,[],[[2,2,2,2]]]],"leaves":[[13,0,args]]});
    assert_eq!(camera_glow(&g), Some([0.5, 1., 2., 0.]));
    g["ops"][4][2] = json!([5, 3, 0]);
    assert_eq!(camera_glow(&g), Some([0.5, 1., 2., 0.]));
    g["ops"][3][1] = json!(1);
    assert_eq!(camera_glow(&g), None);
    g["ops"][3][1] = json!(0);
    g["leaves"][0][2][3] = json!(1);
    assert_eq!(camera_glow(&g), None);
}
