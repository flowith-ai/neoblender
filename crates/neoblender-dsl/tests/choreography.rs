use neoblender_dsl::SceneSession;
use neoblender_ir::{AnimChannel, AnimTrack, Quat, Scene, Vec3};
use neoblender_kernel::{camera_at, evaluate_frame};

fn build(src: &str) -> Scene {
    let mut s = SceneSession::new();
    s.eval_script(src, true).unwrap();
    s.scene
}

fn track<'a>(s: &'a Scene, id: &str, ch: AnimChannel) -> &'a AnimTrack {
    s.animations
        .iter()
        .find(|t| t.target_id == id && t.channel == ch)
        .unwrap()
}

#[test]
fn blocks_touch_before_the_next_one_moves_and_never_cross_its_back_plane() {
    let s = build("dominoes(32,0..80,origin=(0.2,0.3,0),yaw=37)");
    let (sin, cos) = 37f64.to_radians().sin_cos();
    let x = Vec3::new(cos, sin, 0.);
    let hit = (0.30f64).asin().to_degrees();
    for i in 1..32 {
        let next = track(&s, &format!("tile_{i}"), AnimChannel::RotationDeg);
        let parent = track(&s, &format!("tile_{}", i - 1), AnimChannel::RotationDeg);
        let start = next.keyframes[0].frame;
        assert_eq!(next.sample(start).unwrap()[1], 0.);
        assert!((parent.sample(start).unwrap()[1] - hit).abs() < 1e-9);
        assert!(next.sample(start + 0.01).unwrap()[1] > 0.);
    }
    for i in 0..=800 {
        let pose = evaluate_frame(&s, i as f64 / 10.);
        for j in 1..32 {
            let a = pose.object_world[&format!("tile_{}", j - 1)];
            let b = pose.object_world[&format!("tile_{j}")];
            let normal = b.transform_vector(Vec3::X);
            let back = b.transform_point(-Vec3::X * 0.018);
            let tip = a.transform_point(Vec3::Z * 0.1);
            // Either the next back face separates the two blocks, or
            // the previous front face does once the next block lies down.
            let next_axis = (back - tip)
                .dot(normal)
                .min((back - a.transform_point(Vec3::ZERO)).dot(normal));
            let previous_axis = (back - a.transform_point(Vec3::ZERO))
                .dot(a.transform_vector(Vec3::X))
                .min((back + b.transform_vector(Vec3::Z * 0.10) - tip).dot(a.transform_vector(Vec3::X)));
            assert!(
                next_axis.max(previous_axis) >= -1e-12,
                "step {i}, block {j}: {next_axis} {previous_axis}"
            );
            let foot = a.transform_point(Vec3::ZERO);
            assert!(foot.z.abs() < 1e-12);
            assert!(((b.transform_point(Vec3::ZERO) - foot).dot(x) - 0.048).abs() < 1e-12);
        }
    }
    assert_eq!(
        track(&s, "tile_31", AnimChannel::RotationDeg).sample(80.).unwrap()[1],
        90.
    );
}

#[test]
fn rolling_follows_the_center_and_accumulates_the_distance_on_each_axis() {
    let s = build(
        r#"_p = [(0,0,.1),(1,0,.1),(1,1,.1),(1,2,.25)]
ball = sphere(.1)
roll_path(ball,0..42,radius=.1,points=_p)
rail = tube(rail_points(_p,side=.06,drop=.096),.013)"#,
    );
    let rot = track(&s, "ball", AnimChannel::RotationDeg);
    let pos = track(&s, "ball", AnimChannel::Translation);
    let mut last = Vec3::new(0., 0., 0.1);
    let mut old = Quat::IDENTITY;
    let mut travel = 0.;
    for k in &rot.keyframes {
        let q = Quat::from_euler_xyz_deg(k.value);
        let center = Vec3::from_array(pos.sample(k.frame).unwrap()) + q.rotate_vec3(Vec3::Z * 0.1);
        let step = center - last;
        if step.length() > 1e-10 {
            let expected = Quat::from_axis_angle(Vec3::Z.cross(step), step.length() / 0.1);
            assert!((q.mul(old.conjugate()).mul(expected.conjugate()).w.abs() - 1.).abs() < 1e-12);
        }
        travel += step.length();
        old = q;
        last = center;
    }
    assert!(travel > 3. && travel < 3.3);
    assert!((last - Vec3::new(1., 2., 0.25)).length() < 1e-9);
}

#[test]
fn moving_targets_use_camera_depth_and_dolly_zoom_preserves_scale() {
    let s = build(
        r#"a = sphere(.1) | ground()
b = sphere(.1) | ground() | move(2,2,0)
anim(a,0..20,move=(1,0,0),ease="linear")
anim(b,0..20,move=(0,1,0),ease="linear")
cam("c",pos=(0,-4,.1),target=a,lens=50)
follow_cam("c",0..20,target=a,lag=2)
dolly_zoom("c",0..20,factor=.5)
rack_focus("c",0..20,from=a,to=b)
anim_cam("c",0..20,fstop=(2,5))"#,
    );
    for i in 0..=80 {
        let f = i as f64 / 4.;
        let frame = evaluate_frame(&s, f);
        let cam = camera_at(&s, &frame, None).unwrap();
        assert!((cam.lens_mm / -cam.position[1] - 12.5).abs() < 1e-9);
        assert!((cam.position[0] - cam.target[0]).abs() < 1e-9);
        if i > 0 {
            assert!(cam.position[0] > 0. && cam.position[0] < f / 20.);
        }
        if i % 40 == 0 {
            let depth = cam.dof_focus_dist.unwrap() + cam.position[1];
            assert!((depth - [0., 1.25, 3.][i / 40]).abs() < 1e-8);
        }
    }
}

#[test]
fn banking_changes_sign_and_does_not_drop_lens_keys() {
    let s = build(
        r#"cam("c",pos=(-2,0,1),target=(0,0,0))
anim_cam("c",0..40,lens=(28,55))
rail_cam("c",0..40,points=[(-2,0,1),(-1,0,1),(0,1,1),(1,1,1)],bank=25)"#,
    );
    let ups = &s.cameras[0].up_keys;
    assert!(ups.iter().any(|k| k.value[1] > 0.05));
    assert!(ups.iter().any(|k| k.value[1] < -0.05));
    assert_eq!(track(&s, "c", AnimChannel::CameraLens).sample(40.).unwrap()[0], 55.);
}

#[test]
fn group_order_is_numeric_and_repeatable_and_equal_distances_start_together() {
    let build_order = |mode: &str| {
        let scene = build(&format!(
            r#"inst(cube(.1),at=grid(12,1),prefix="k")
stagger("k_*",0..3,move=(0,0,1),spread=11,order="{mode}")"#
        ));
        assert_eq!(scene.timeline.end_frame, 14);
        (0..12)
            .map(|i| track(&scene, &format!("k_1_{i}"), AnimChannel::Translation).keyframes[0].frame)
            .collect::<Vec<_>>()
    };
    let seq = build_order("sequence");
    assert_eq!(seq[10], 10.);
    let rand = build_order("random");
    assert_eq!(rand, build_order("random"));
    assert_ne!(rand, seq);
    let dist = build_order("distance");
    assert_eq!(dist[0], dist[11]);
    assert_eq!(dist[5], 0.);
    assert_eq!(dist[6], 0.);
}

#[test]
fn invalid_operations_do_not_install_partial_tracks() {
    let mut s = SceneSession::new();
    s.eval_script("b=sphere(.1)\ncam(\"c\",pos=(0,-1,0),target=(0,0,0))", true)
        .unwrap();
    for src in [
        r#"rail_cam("c",0..2,points=[(1,0,0),(1,0,0)])"#,
        r#"rack_focus("c",0..2,from=b,to=(0,-2,0))"#,
        "stagger([b,b],1..3,move=(1,0,0))",
        "grid(65535,65535)",
        "roll_path(b,0..30,points=[(0,0),(1,1)],radius=0)",
        "dominoes(10,0..30,pitch=.11)",
        r#"follow_cam("c",0..3,traget=b)"#,
    ] {
        assert!(s.eval_script(src, false).is_err(), "{src}");
        assert_eq!(s.scene.objects.len(), 1);
        assert!(s.scene.animations.is_empty() && s.scene.cameras[0].up_keys.is_empty());
    }
}

#[test]
fn explicit_rack_aperture_composes_with_an_existing_optics_track() {
    let s = build(
        r#"cam("c",pos=(0,-2,0),target=(0,0,0))
anim_cam("c",0..40,fstop=(2,6),ease="linear")
rack_focus("c",10..20,from=(0,0,0),to=(0,2,0),fstop=3.5)
rack_focus("c",20..40,from=(0,2,0),to=(0,0,0))"#,
    );
    for (f, aperture) in [(0., 2.), (10., 3.5), (15., 3.5), (20., 3.5), (40., 6.)] {
        let cam = camera_at(&s, &evaluate_frame(&s, f), None).unwrap();
        assert_eq!(cam.dof_fstop, Some(aperture));
    }
}
