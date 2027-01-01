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
    let geo = Geometry::new(s);
    let mut motion = Motion::new(s);
    let mut issues = Findings::default();
    let mut subject = Some("hero".to_string());
    let mut sampler = neoblender_kernel::FrameSampler::new(s);
    for i in 10..=14 {
        let pose = sampler.sample(i as f64);
        let lens = Lens::at(s, pose, 1.);
        motion.inspect(pose, lens, &mut issues);
        geo.inspect(s, pose, lens, &mut subject, allow, &mut issues).unwrap();
    }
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
