use super::*;
use neoblender_ir::{AnimChannel, AnimTrack, Camera, Keyframe, SceneObject, Transform};
use neoblender_render::ImageBuffer;

fn fixture() -> Scene {
    let mut scene = Scene::new();
    scene.timeline.start_frame = 10;
    scene.timeline.end_frame = 14;
    scene
        .meshes
        .insert("cube".into(), neoblender_kernel::make_box(1., 1., 1.));
    for (id, x) in [("hero", 0.), ("tile", 2.)] {
        scene.objects.insert(
            id.into(),
            SceneObject {
                id: id.into(),
                mesh_id: "cube".into(),
                material_id: "studio_clay".into(),
                transform: Transform {
                    translation: [x, 0., 0.],
                    ..Default::default()
                },
                collection: "parts".into(),
                visible: true,
                rig_attach: None,
                tags: vec![],
                parent: None,
            },
        );
    }
    scene.cameras.push(Camera {
        id: "eye".into(),
        position: [0., -5., 0.],
        target: [0.; 3],
        ..Default::default()
    });
    scene
}

fn animate(s: &mut Scene, id: &str, channel: AnimChannel, value: [f64; 3]) {
    let rest = if id == "eye" {
        s.cameras[0].position
    } else {
        s.objects[id].transform.translation
    };
    s.animations.push(AnimTrack {
        target_id: id.into(),
        channel,
        keyframes: [rest, rest, value, rest, rest]
            .into_iter()
            .enumerate()
            .map(|(i, v)| Keyframe {
                frame: (10 + i) as f64,
                value: v,
                easing: Default::default(),
            })
            .collect(),
    })
}

fn inspect(s: &Scene, allow: &[(String, String)]) -> Findings {
    let geo = Geometry::new(s, 300);
    let mut motion = Motion::new(s);
    let mut issues = Findings::default();
    let mut subject = subject::Subjects::new(Some("hero".to_string()));
    let mut sampler = neoblender_kernel::FrameSampler::new(s);
    for i in 10..=14 {
        let pose = sampler.sample(i as f64);
        let lens = Lens::at(s, pose, 1.);
        motion.inspect(pose, lens, &geo, &mut issues);
        geo.inspect(s, pose, lens, &mut subject, allow, &mut issues).unwrap();
    }
    issues.finish(s.timeline.start_frame, Some(s.units.to_meters_scale() * 1000.));
    issues
}

fn check(s: &Scene, kind: &str, id: &str, start: u32) -> Findings {
    let f = inspect(s, &[]);
    assert!(
        f.list
            .iter()
            .any(|x| x.kind == kind && x.frame == start && x.object == id),
        "{}",
        json!(f.list)
    );
    f
}

#[test]
fn penetration_reports_both_ids_and_contact_exceptions_are_pair_specific() {
    let mut s = fixture();
    animate(&mut s, "tile", AnimChannel::Translation, [0.6, 0., 0.]);
    let f = check(&s, "penetration", "hero", 12);
    let hit = f.list.iter().find(|x| x.kind == "penetration").unwrap();
    assert_eq!(hit.other.as_deref(), Some("tile"));
    assert_eq!(hit.end_frame, 12);
    let mut o = Options::default();
    o.allow("til*:hero").unwrap();
    assert!(inspect(&s, &o.allow).list.iter().all(|x| x.kind != "penetration"));
    s.animations[0].keyframes[2].value = [1., 0., 0.];
    assert!(inspect(&s, &[]).list.iter().all(|x| x.kind != "penetration"));
}

#[test]
fn opaque_occluder_but_not_glass_or_camera_invisible_card() {
    let mut s = fixture();
    animate(&mut s, "tile", AnimChannel::Translation, [0., -2., 0.]);
    let f = check(&s, "occluded", "hero", 12);
    assert!(f
        .list
        .iter()
        .any(|x| x.kind == "occluded" && x.other.as_deref() == Some("tile")));
    s.ray_visibility.entry("tile".into()).or_default().camera = false;
    assert!(inspect(&s, &[]).list.iter().all(|x| x.kind != "occluded"));
    s.ray_visibility.clear();
    s.materials.get_mut("studio_clay").unwrap().transmission = 1.;
    assert!(inspect(&s, &[]).list.iter().all(|x| x.kind != "occluded"));
}

#[test]
fn out_of_frame_and_single_object_speed_step() {
    let mut s = fixture();
    animate(&mut s, "hero", AnimChannel::Translation, [8., 0., 0.]);
    check(&s, "out_of_frame", "hero", 12);
    s.animations[0].keyframes[2].value = [0.7, 0., 0.];
    check(&s, "speed_change", "hero", 12);
}

#[test]
fn camera_jump_and_roll_flip() {
    let mut s = fixture();
    animate(&mut s, "eye", AnimChannel::CameraPos, [7., -5., 0.]);
    check(&s, "camera_jump", "eye", 12);
    let mut s = fixture();
    s.cameras[0].up_keys = [1., 1., -1., 1., 1.]
        .into_iter()
        .enumerate()
        .map(|(i, z)| Keyframe {
            frame: (10 + i) as f64,
            value: [0., 0., z],
            easing: Default::default(),
        })
        .collect();
    check(&s, "camera_flip", "eye", 12);
}

#[test]
fn lens_misses_subject_until_focus_recovers() {
    let mut s = fixture();
    s.cameras[0].dof_fstop = Some(1.4);
    s.cameras[0].dof_focus_dist = Some(0.5);
    let f = check(&s, "focus", "hero", 10);
    assert_eq!(f.list[0].end_frame, 14);
    s.cameras[0].dof_focus_dist = Some(4.5);
    assert!(inspect(&s, &[]).list.is_empty());
}

#[test]
fn flash_is_at_the_middle_frame_and_a_cut_is_not_a_flash() {
    let mut f = Flicker::default();
    let pulses: Vec<_> = [35, 35, 224, 35, 35, 220, 220]
        .into_iter()
        .enumerate()
        .filter_map(|(i, v)| {
            let hit = f.pulses(&ImageBuffer::new(32, 32, [v, v, v, 255]));
            (!hit.is_empty()).then_some(10 + i - 1)
        })
        .collect();
    assert_eq!(pulses, [12]);
}

#[test]
fn single_and_short_sheets_keep_the_actual_timeline_endpoints() {
    let mut timeline = fixture().timeline;
    for count in [1, 4, 9, 120] {
        timeline.end_frame = 9 + count;
        let mut sheet = sheet::Sheet::new(timeline, (32, 32));
        for f in 10..=timeline.end_frame {
            sheet.take(f, &ImageBuffer::new(32, 32, [20; 4]));
        }
        assert_eq!(sheet.frames.len(), count.min(9) as usize);
        assert_eq!(sheet.frames[0], 10);
        assert_eq!(*sheet.frames.last().unwrap(), timeline.end_frame);
    }
}

#[test]
fn dolly_does_not_accelerate_a_constant_speed_object() {
    let mut s = fixture();
    animate(&mut s, "hero", AnimChannel::Translation, [0.; 3]);
    for (i, key) in s.animations[0].keyframes.iter_mut().enumerate() {
        key.value[0] = 0.05 * i as f64;
    }
    animate(&mut s, "eye", AnimChannel::CameraPos, [0., -0.25, 0.]);
    let f = inspect(&s, &[]);
    assert!(f.list.iter().any(|x| x.kind == "camera_jump"));
    assert!(f.list.iter().all(|x| x.kind != "speed_change" || x.object != "hero"));
}

#[test]
fn an_off_camera_speed_change_is_quiet() {
    let mut s = fixture();
    s.objects.get_mut("tile").unwrap().transform.translation[0] = 12.;
    animate(&mut s, "tile", AnimChannel::Translation, [30., 0., 0.]);
    assert!(inspect(&s, &[]).list.is_empty());
}

fn record(book: &mut Findings, frame: u32, a: &str, b: &str, distance: f64) {
    fn part(id: &str) -> contacts::Part<'_> {
        contacts::Part {
            id,
            group: id,
            moving: true,
            subpixel: false,
        }
    }
    book.contacts.record(
        frame,
        part(a),
        part(b),
        depth::Depth {
            distance,
            thickness: 1.,
            direction: -neoblender_ir::Vec3::X,
            method: depth::Method::SeparatingAxes,
        },
        true,
    );
}

#[test]
fn interrupted_pairs_keep_both_ranges_and_rank_cross_group_impacts_first() {
    let mut f = Findings::default();
    record(&mut f, 11, "rack1.pin3", "rack1.pin4", 0.8);
    record(&mut f, 12, "rack1.pin3", "rack2.pin3", 0.1);
    record(&mut f, 13, "rack1.pin3", "rack2.pin3", 0.2);
    record(&mut f, 13, "rack2.pin3", "rack3.pin3", 0.3);
    record(&mut f, 17, "rack1.pin3", "rack2.pin3", 0.4);
    record(&mut f, 11, "rack1.pin4", "rack2.pin3", 0.09);
    f.finish(10, Some(10.));
    let rows = json!(f.list);
    assert_eq!(f.list.len(), 3);
    assert_eq!(rows[0]["pair_count"], 2);
    assert_eq!(rows[0]["object"], "rack1.pin3");
    assert_eq!(rows[0]["other"], "rack2.pin3");
    assert_eq!(rows[0]["peak_frame"], 17);
    assert_eq!(rows[0]["depth_mm"], 4.);
    assert_eq!(rows[0]["pairs"][0]["ranges"], json!([[12, 13], [17, 17]]));
    assert_eq!(rows[1]["staggered"], true);
    assert_eq!(rows[2]["across_groups"], false);
}

#[test]
fn opening_fit_and_release_are_quiet_but_pressing_deeper_is_not() {
    let mut f = Findings::default();
    record(&mut f, 10, "cover", "rim", 0.25);
    record(&mut f, 11, "cover", "rim", 0.26);
    record(&mut f, 16, "cover", "rim", 0.23);
    record(&mut f, 10, "plunger", "stop", 0.1);
    record(&mut f, 15, "plunger", "stop", 0.25);
    f.finish(10, None);
    assert_eq!(f.assemblies.len(), 1);
    assert_eq!(f.assemblies[0].ranges, [[10, 11], [16, 16]]);
    assert_eq!(f.list.len(), 1);
    assert_eq!(f.list[0].frame, 15);
    assert!(f.list[0].detail.contains("25.0%"));
    assert!(f.list[0].detail.contains("X -25.00%"));
    assert!(!f.list[0].detail.contains("mm"));
    assert!(json!(f.list)[0]["depth_mm"].is_null());
}

#[test]
fn assembly_summary_is_last_and_the_budget_never_truncates_json() {
    let path = Path::new("demo");
    let mut f = Findings::default();
    record(&mut f, 4, "axle", "housing", 0.1);
    f.finish(4, None);
    let empty = report::describe(&f, path, path, path, true);
    assert!(empty.starts_with("没发现问题"));
    assert!(empty.lines().last().unwrap().starts_with("另有 1 处装配重合"));
    for id in ["north", "east", "south", "west", "center", "top", "bottom"] {
        f.add(8, id, Some("curtain"), report::Observation::Blocked(95));
    }
    let summary = report::describe(&f, path, path, path, false);
    assert!(summary.starts_with("7 issues to review (4 more in JSON)"));
    assert_eq!(summary.lines().count(), 5);
    assert_eq!(json!(f.list).as_array().unwrap().len(), 7);
}

#[test]
fn rotated_and_nested_boxes_use_exit_distance_and_correct_world_sign() {
    use neoblender_ir::{Mat4, Quat, Vec3};
    let mesh = neoblender_kernel::make_box(1., 1., 1.);
    let a = depth::Solid::new(&mesh, Mat4::IDENTITY);
    let rotated = Mat4::from_trs(Vec3::X, Quat::from_euler_xyz_deg([0., 0., 45.]), Vec3::new(1., 1., 1.));
    let b = depth::Solid::new(&mesh, rotated);
    let d = a.separation(&b);
    assert!(d.method == depth::Method::SeparatingAxes);
    assert!((d.distance - (0.5_f64.sqrt() - 0.5)).abs() < 1e-9);
    assert!(d.direction.dot(-Vec3::X) > 0.9999);
    let outer = depth::Solid::new(&neoblender_kernel::make_box(4., 4., 4.), Mat4::IDENTITY);
    assert_eq!(a.separation(&outer).distance, 2.5);
}

fn follow(s: &Scene, fixed: Option<&str>) -> (subject::Subjects, Findings) {
    follow_at(s, fixed, 1.)
}

fn follow_at(s: &Scene, fixed: Option<&str>, aspect: f64) -> (subject::Subjects, Findings) {
    let g = Geometry::new(s, 300);
    let mut people = subject::Subjects::new(fixed.map(str::to_owned));
    let mut f = Findings::default();
    let mut frames = neoblender_kernel::FrameSampler::new(s);
    for i in s.timeline.start_frame..=s.timeline.end_frame {
        let pose = frames.sample(i as f64);
        g.inspect(s, pose, Lens::at(s, pose, aspect), &mut people, &[], &mut f)
            .unwrap();
    }
    f.finish(s.timeline.start_frame, Some(1000.));
    (people, f)
}

#[test]
fn steady_aim_keeps_an_obscured_or_departing_subject() {
    let mut s = fixture();
    animate(&mut s, "hero", AnimChannel::Translation, [9., 0., 0.]);
    assert!(follow(&s, None)
        .1
        .list
        .iter()
        .any(|v| v.kind == "out_of_frame" && v.frame == 12));
    let mut s = fixture();
    animate(&mut s, "tile", AnimChannel::Translation, [0., -2., 0.]);
    assert!(follow(&s, None)
        .1
        .list
        .iter()
        .any(|v| v.kind == "occluded" && v.frame == 12));
}

#[test]
fn sustained_aim_handoff_follows_the_new_subject_and_manual_pin_wins() {
    let mut s = fixture();
    animate(&mut s, "eye", AnimChannel::CameraTarget, [0.; 3]);
    for (key, x) in s.animations[0].keyframes.iter_mut().zip([0., 0., 2., 2., 2.]) {
        key.value = [x, 0., 0.];
    }
    let (subjects, _) = follow(&s, None);
    assert_eq!(subjects.spans.len(), 2);
    assert_eq!(subjects.spans[0].end_frame, 11);
    assert_eq!(subjects.spans[1].frame, 12);
    assert_eq!(subjects.current(), Some("tile"));
    assert_eq!(follow(&s, Some("hero")).0.current(), Some("hero"));
}

#[test]
fn rack_focus_must_persist_beyond_one_bad_key() {
    let mut s = fixture();
    s.objects.get_mut("hero").unwrap().transform.translation = [-0.6, 0., 0.];
    s.objects.get_mut("tile").unwrap().transform.translation = [0.6, 3., 0.];
    let c = &mut s.cameras[0];
    c.target = [0., 1.5, 0.];
    c.dof_fstop = Some(0.25);
    c.dof_focus_dist = Some(4.5);
    animate(&mut s, "eye", AnimChannel::CameraFocus, [0.; 3]);
    for (key, x) in s.animations[0].keyframes.iter_mut().zip([4.5, 4.5, 7.5, 4.5, 4.5]) {
        key.value = [x, 0., 0.];
    }
    let (subjects, f) = follow(&s, None);
    assert_eq!(subjects.spans.len(), 1);
    assert!(f
        .list
        .iter()
        .any(|v| v.kind == "focus" && v.frame == 12 && v.end_frame == 12));
    for key in &mut s.animations[0].keyframes[3..] {
        key.value[0] = 7.5;
    }
    let (subjects, f) = follow(&s, None);
    assert_eq!(subjects.current(), Some("tile"));
    assert_eq!(subjects.spans[1].frame, 12);
    assert!(f.list.is_empty(), "{}", json!(f.list));
}

#[test]
fn first_interval_of_a_fast_dolly_is_not_automatically_a_jump() {
    let mut s = fixture();
    animate(&mut s, "eye", AnimChannel::CameraPos, [0.; 3]);
    for (key, y) in s.animations[0].keyframes.iter_mut().zip([-5., -10., -15., -20., -25.]) {
        key.value = [0., y, 0.];
    }
    assert!(inspect(&s, &[]).list.is_empty());
    s.animations[0].keyframes[2].value = [0., -5., 0.];
    assert!(inspect(&s, &[])
        .list
        .iter()
        .any(|v| v.kind == "camera_jump" && v.frame == 11));
}

#[test]
fn a_jump_owns_its_speed_symptoms_but_not_a_separate_motion_fault() {
    let mut f = Findings::default();
    f.add(23, "cam", None, report::Observation::Opening(1.5));
    for frame in [23, 25] {
        f.add(frame, "cam", None, report::Observation::Speed(1., 0.));
    }
    f.add(23, "cart", None, report::Observation::Speed(0., 1.));
    f.finish(20, None);
    assert_eq!(f.list.len(), 2);
    assert_eq!(f.list[1].object, "cart");
    assert_eq!(f.list[0].related[0].ranges, [[23, 23], [25, 25]]);
}

#[test]
fn suggest_moving_the_animated_part_in_converted_units() {
    let mut s = fixture();
    s.units = neoblender_ir::Units::Centimeters;
    animate(&mut s, "tile", AnimChannel::Translation, [0.75, 0., 0.]);
    let f = inspect(&s, &[]);
    let g = f.list[0].contact.as_ref().unwrap();
    assert_eq!(g.peak.depth_mm, Some(2.5));
    assert_eq!(g.peak.move_object, "tile");
    assert_eq!(g.peak.direction, [1., 0., 0.]);
    assert_eq!(g.peak.thickness_percent, 25.);
}

#[test]
fn corner_of_a_rotated_closed_solid_does_not_need_a_lucky_probe() {
    // At 45 degrees the active separating plane has normal (1,1,0)/sqrt(2).
    // Reflect the offset to exercise both facing vertices and probe gaps.
    let expected = 0.5 + (1. - 0.96 - 0.60) / 2_f64.sqrt();
    let mut extra = 0;
    for y in [-0.60, 0.60] {
        let mut s = fixture();
        s.objects.get_mut("tile").unwrap().transform.rotation_deg = [0., 0., 45.];
        animate(&mut s, "tile", AnimChannel::Translation, [0.96, y, 0.]);
        let f = check(&s, "penetration", "hero", 12);
        let group = f.list[0].contact.as_ref().unwrap();
        assert!((group.peak.depth - expected).abs() < 1e-9);
        extra += group.additional_sat_pairs;
        s.animations[0].keyframes[2].value[0] = 1.16;
        assert!(inspect(&s, &[]).list.iter().all(|i| i.kind != "penetration"));
    }
    assert!(extra > 0);
}

#[test]
fn an_open_shell_is_not_a_closed_hull() {
    let mut s = fixture();
    s.meshes.get_mut("cube").unwrap().indices.pop();
    let solid = depth::Solid::new(&s.meshes["cube"], neoblender_ir::Mat4::IDENTITY);
    assert!(!solid.convex);
}

#[test]
fn localized_observations_retain_measurements_without_changing_json() {
    use report::Observation::*;
    let path = Path::new("shot");
    for (event, expected) in [
        (Outside, "可见性"),
        (Blocked(95), "95%"),
        (Blur(3.25), "3.2%"),
        (Speed(0.03, 0.5), "0.030 变为 0.500"),
        (Opening(0.5), "0.50 个画面高度"),
        (Flip(123.), "123.0°"),
        (
            Jump {
                shift: 0.75,
                degrees: 45.,
                ratio: 1.25,
            },
            "转动 45.0°，变焦倍率 1.25",
        ),
        (Pulse(7), "有 7 个"),
    ] {
        let mut f = Findings::default();
        let detail = event.detail(false);
        f.add(10, "hero", None, event);
        let localized = report::describe(&f, path, path, path, true);
        assert!(localized.contains(expected), "{localized}");
        assert!(!localized.contains(&detail));
        assert!(report::describe(&f, path, path, path, false).contains(&detail));
        let issue = json!(&f.list[0]);
        assert_eq!(issue["detail"], detail);
        assert!(issue.get("observation").is_none());
    }
}

#[test]
fn focus_pull_follows_a_dolly_with_a_camera_relative_direction_marker() {
    let mut s = fixture();
    s.objects.get_mut("hero").unwrap().transform.translation = [-0.6, 0., 0.];
    s.objects.get_mut("tile").unwrap().transform.translation = [0.6, 3., 0.];
    s.cameras[0].dof_fstop = Some(0.25);
    // Imported cameras can encode rotation by placing the target just
    // one unit ahead of the lens, well short of either subject.
    for channel in [
        AnimChannel::CameraPos,
        AnimChannel::CameraTarget,
        AnimChannel::CameraFocus,
    ] {
        animate(&mut s, "eye", channel, [0.; 3]);
    }
    for (i, y) in [-5., -4.75, -4.5, -4.25, -4.].into_iter().enumerate() {
        s.animations[0].keyframes[i].value = [0., y, 0.];
        s.animations[1].keyframes[i].value = [0., y + 1., 0.];
        s.animations[2].keyframes[i].value = [(if i < 2 { -0.5 } else { 2.5 }) - y, 0., 0.];
    }
    let (subjects, f) = follow(&s, None);
    assert_eq!(subjects.current(), Some("tile"));
    assert_eq!(subjects.spans.len(), 2);
    assert_eq!(subjects.spans[1].frame, 12);
    assert!(f.list.is_empty(), "{}", json!(f.list));
}

#[test]
fn reframing_keeps_the_authored_aim_when_both_parts_are_sharp() {
    let mut s = fixture();
    s.objects.get_mut("hero").unwrap().transform.translation = [-0.6, 0., 0.];
    s.objects.get_mut("tile").unwrap().transform.translation = [0.6, 3., 0.];
    s.cameras[0].dof_focus_dist = Some(7.5);
    s.cameras[0].dof_fstop = Some(32.);
    for aspect in [16. / 9., 4. / 5.] {
        let (subjects, f) = follow_at(&s, None, aspect);
        assert_eq!(subjects.current(), Some("hero"));
        assert!(f.list.is_empty());
    }
}

#[test]
fn reframing_keeps_the_focus_check_at_the_same_sensor_blur() {
    let mut s = fixture();
    s.objects.get_mut("hero").unwrap().transform.translation = [-0.6, 0., 0.];
    s.objects.get_mut("tile").unwrap().transform.translation = [0.6, 3., 0.];
    s.cameras[0].target = [0., 1.5, 0.];
    s.cameras[0].dof_fstop = Some(0.4);
    s.cameras[0].dof_focus_dist = Some(4.5);
    animate(&mut s, "eye", AnimChannel::CameraFocus, [0.; 3]);
    for (key, z) in s.animations[0].keyframes.iter_mut().zip([4.5, 4.5, 7.5, 4.5, 4.5]) {
        key.value = [z, 0., 0.];
    }
    for aspect in [16. / 9., 4. / 5.] {
        let (subjects, f) = follow_at(&s, None, aspect);
        assert_eq!(subjects.current(), Some("hero"));
        assert!(
            f.list.iter().any(|v| v.kind == "focus" && v.ranges == [[12, 12]]),
            "{aspect}: {}",
            json!(f.list)
        );
    }
}
