use neoblender_dsl::SceneSession;
use neoblender_ir::{AnimChannel, Mat4, Scene, Vec3};
use neoblender_kernel::FrameSampler;

fn scene(src: &str) -> Scene {
    let mut s = SceneSession::new();
    s.eval_script(src, true).unwrap();
    s.scene
}

// Independent separating-axis test using the actual transformed vertices.
// Edge-edge axes are needed because neighbouring tile frames are skewed.
fn gap(a: Mat4, b: Mat4, center: Vec3, half: Vec3) -> f64 {
    let axes = |pose: Mat4| [Vec3::X, Vec3::Y, Vec3::Z].map(|v| pose.transform_vector(v));
    let (u, v) = (axes(a), axes(b));
    let delta = b.transform_point(center) - a.transform_point(center);
    let projection = |axes: [Vec3; 3], n: Vec3| {
        axes[0].dot(n).abs() * half.x + axes[1].dot(n).abs() * half.y + axes[2].dot(n).abs() * half.z
    };
    let mut best = f64::NEG_INFINITY;
    for n in u
        .into_iter()
        .chain(v)
        .chain(u.into_iter().flat_map(|x| v.map(|y| x.cross(y))))
    {
        if n.length_sq() < 1e-16 {
            continue;
        }
        let n = n.normalized();
        best = best.max(delta.dot(n).abs() - projection(u, n) - projection(v, n));
    }
    best
}

#[test]
fn real_contact_on_both_sides_of_a_turn_and_at_rest() {
    for route in [
        "arc=(.32,100)",
        "arc=(.32,-100)",
        "spiral=(.72,.26,-36)",
        "points=[(0,0),(.18,.02),(.39,-.02),(.56,0)]",
    ] {
        let s = scene(&format!("dominoes(13,0..60,{route},size=(.012,.032,.095),yaw=26)"));
        let mut sampler = FrameSampler::new(&s);
        let body = s.meshes[&s.objects["tile_0"].mesh_id].aabb();
        let ids: Vec<_> = (0..13).map(|i| format!("tile_{i}")).collect();
        let starts: Vec<_> = ids
            .iter()
            .map(|id| {
                s.animations
                    .iter()
                    .find(|track| track.target_id == *id && track.channel == AnimChannel::RotationDeg)
                    .unwrap()
                    .keyframes[0]
                    .frame
            })
            .collect();
        let measure = |pose: &neoblender_ir::EvaluatedFrame, k: usize| {
            gap(
                pose.object_world[&ids[k - 1]],
                pose.object_world[&ids[k]],
                body.center(),
                body.size() * 0.5,
            )
        };
        for (i, &t) in starts.iter().enumerate().skip(1) {
            assert!(measure(sampler.sample(t - 0.001), i) > 0.);
            let touch = measure(sampler.sample(t), i);
            assert!(measure(sampler.sample(60.), i).abs() < 1e-10);
            assert!(touch.abs() < 1e-10, "{route}: pair {i} starts with gap {touch}");
        }
        for tick in 0..=960 {
            let frame = tick as f64 / 16.;
            let pose = sampler.sample(frame);
            for (i, start) in starts.iter().enumerate().skip(1) {
                let dist = measure(pose, i);
                assert!(dist >= -1e-10, "{route}: pair {i} overlaps at {frame} by {}", -dist);
                if frame >= *start {
                    assert!(dist < 0.0002, "{route}: pair {i} lost contact at {frame} by {dist}");
                }
            }
        }
    }
}

#[test]
fn spiral_rows_share_mesh_and_reject_intersecting_sweeps_before_instancing() {
    let mut s = SceneSession::new();
    let script = "dominoes(34,0..140,spiral=(1.62,.39,65),rows=24,delay=.25,size=(.012,.033,.095))";
    assert!(s.eval_script(&script.replace(".39,65", ".09,65"), true).is_err());
    assert!(s.scene.objects.is_empty());
    s.eval_script(script, true).unwrap();
    assert_eq!(s.scene.objects.len(), 816);
    assert_eq!(s.scene.meshes.len(), 1);
    assert_eq!(s.scene.timeline.end_frame, 146);
    for bad in [
        "points=[(0,0),(1,1,1)]",
        "spiral=(.1,.2,0)",
        "arc=(.2,120),pitch=.04",
        "arc=(.3,45),rows=3.5",
        "rows=0",
        "pitch=.005",
    ] {
        let mut s = SceneSession::new();
        assert!(
            s.eval_script(&format!("dominoes(6,0..45,{bad})"), true).is_err(),
            "{bad}"
        );
        assert!(s.scene.objects.is_empty());
    }
}

#[test]
fn rows_from_separate_calls_check_the_sweep_including_the_landing() {
    let mut s = SceneSession::new();
    s.eval_script("dominoes(6,0..60,prefix=\"a\",pitch=.05)", true).unwrap();
    // The last tile starts at X=.25 and reaches X=.35 when flat.
    let cross = "dominoes(7,10..80,prefix=\"b\",points=[(.332,-.15),(.332,.15)],size=(.014,.026,.08))";
    let err = s.eval_script(cross, false).unwrap_err();
    assert!(err.contains("a_5") && err.contains("b_"), "{err}");
    assert_eq!(s.scene.objects.len(), 6);
    s.eval_script(&cross.replace(".332", ".375"), false).unwrap();
    assert_eq!(s.scene.objects.len(), 13);
}

#[test]
fn circle_has_landing_space_and_spiral_timing_depends_on_the_local_turn() {
    for sign in ["", "-"] {
        let s = scene(&format!("dominoes(36,0..120,arc=(.32,{sign}360))"));
        let mut sampler = FrameSampler::new(&s);
        let body = s.meshes[&s.objects["tile_0"].mesh_id].aabb();
        for frame in 0..=120 {
            let p = sampler.sample(frame as f64);
            assert!(
                gap(
                    p.object_world["tile_35"],
                    p.object_world["tile_0"],
                    body.center(),
                    body.size() * 0.5
                ) > 0.
            );
        }
    }
    let s = scene("dominoes(20,0..120,spiral=(1,.27,50),rows=3,delay=.7)");
    let keys = |id: &str| &s.animations.iter().find(|t| t.target_id == id).unwrap().keyframes;
    let t = |id: &str| keys(id)[0].frame;
    assert!((t("tile_20") - 0.7).abs() < 1e-10);
    assert!(t("tile_1") - t("tile_0") > t("tile_19") - t("tile_18"));
    let pose = FrameSampler::new(&s).sample(120.).object_world.clone();
    let tilt = |i: &str| pose[i].transform_vector(Vec3::Z).z;
    assert!((tilt("tile_0") - tilt("tile_14")).abs() > 0.001);
    assert!(tilt("tile_19").abs() < 1e-10);
    let mut session = SceneSession::new();
    assert!(session.eval_script("dominoes(36,0..90,arc=(.32,359))", true).is_err());
    assert!(session.eval_script("dominoes(512,0..200,rows=8)", true).is_err());
}

#[test]
fn changing_the_contact_edge_between_keys_does_not_clip_a_tight_bend() {
    let s =
        scene("dominoes(5,0..25,points=[(0,0),(.077,-.035651),(.154,0),(.231,.035651),(.308,0)],size=(.019,.053,.1))");
    let mut sampler = FrameSampler::new(&s);
    let body = s.meshes[&s.objects["tile_0"].mesh_id].aabb();
    // The contact on the third tile switches sides near frame 13.66,
    // inside one linear segment. Checking only the two keys misses it.
    for tick in 13 * 1024..=14 * 1024 {
        let p = sampler.sample(tick as f64 / 1024.);
        let d = gap(
            p.object_world["tile_2"],
            p.object_world["tile_3"],
            body.center(),
            body.size() * 0.5,
        );
        assert!((-1e-10..1e-4).contains(&d), "{tick} / 1024: {d}");
    }
}

#[test]
fn tight_s_bend_cannot_skip_across_the_row() {
    // The second tile would hit the fifth even with correct contacts
    // between neighbours. Reject the layout before creating any tracks.
    let mut s = SceneSession::new();
    let err = s
        .eval_script(
            "dominoes(5,0..25,points=[(0,0),(.025,.01135),(.05,0),(.075,-.01135),(.1,0)],size=(.005,.018,.1))",
            true,
        )
        .unwrap_err();
    assert!(err.contains("cannot keep tiles"), "{err}");
    assert!(s.scene.objects.is_empty() && s.scene.animations.is_empty());
}
