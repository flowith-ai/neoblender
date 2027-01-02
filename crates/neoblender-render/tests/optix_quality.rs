//! Run explicitly on NVIDIA hardware. This test has its own process since it
//! changes the still sampler between renders of the same resident scene.
#![cfg(all(feature = "cuda", not(target_os = "macos")))]

use neoblender_render::{render_pathtrace_gpu_only, PathTraceOptions, RenderDevice};

#[test]
#[ignore = "needs an OptiX device and the CUDA build, including the denoiser"]
fn optix_still_defaults_opt_out_and_region_filter() {
    neoblender_render::prepare_persistent();
    std::env::set_var("NB_DENOISER", "optix");
    std::env::set_var("NB_ADAPTIVE", "0.01");
    std::env::set_var("NB_ADAPTIVE_MIN", "0");
    switch_quality_and_restore_the_alias_table();
    check_uniform_filter();
    check_transmitted_light();
    check_mapped_world_budget();
    std::env::set_var("NB_OPTIX_QUALITY", "0");
    check_spot_scattering();
    check_smooth_terminator();
}

fn check_mapped_world_budget() {
    let mut session = neoblender_dsl::SceneSession::new();
    session
        .eval_script(include_str!("../../../examples/03_robot_arm_ik.nb"), true)
        .unwrap();
    let frame = neoblender_kernel::evaluate_frame(&session.scene, 0.0);
    let opts = PathTraceOptions {
        width: 384,
        height: 216,
        samples: 64,
        denoise: true,
        device: RenderDevice::Gpu,
        ..Default::default()
    };
    let render = || render_pathtrace_gpu_only(&session.scene, &frame, &opts).unwrap();
    std::env::remove_var("NB_OPTIX_QUALITY");
    std::env::remove_var("NB_ADAPTIVE");
    let (budget, stats) = render();
    assert_eq!(stats.optix_passes, 2);
    std::env::set_var("NB_ADAPTIVE_MIN", "64");
    let full = render().0;
    assert!(budget.rgba != full.rgba);
    std::env::set_var("NB_ADAPTIVE_MIN", "0");
    std::env::set_var("NB_ADAPTIVE", "off");
    assert!(render().0.rgba == full.rgba);
    std::env::set_var("NB_ADAPTIVE", "0.01");
    assert!(render().0.rgba == full.rgba);
}

fn check_smooth_terminator() {
    // Remove fog, fill and denoising. The shadow edge through the middle
    // of the ball should survive a change of tessellation on both paths.
    let render = |segments: u32| {
        let source = format!(
            r#"
                env("dark_studio", strength=0)
                ball = sphere(1,segs={segments},rings={}) | mat("ceramic",color=#a8abbd,roughness=0.7)
                light_spot("shaft",pos=(-3,0.7,4),target=(0,0,0),spot=42,energy=3200)
                cam("test",pos=(0,-5,0),target=(0,0,0),lens=48)
            "#,
            segments / 2
        );
        let mut session = neoblender_dsl::SceneSession::new();
        session.eval_script(&source, true).unwrap();
        let scene = &session.scene;
        let frame = neoblender_kernel::evaluate_frame(scene, 0.0);
        let opts = PathTraceOptions {
            width: 384,
            height: 384,
            samples: 16,
            seed: 42,
            denoise: false,
            device: RenderDevice::Gpu,
            ..Default::default()
        };
        let (still, _) = render_pathtrace_gpu_only(scene, &frame, &opts).unwrap();
        let mut movie = neoblender_render::AnimSequenceRenderer::new(scene, &frame, 384, 384, 16, false, false);
        let first = movie.render_frame(scene, &frame, None, &[], 0);
        assert_eq!(movie.stats.optix_frames, 1);
        [still.rgba, first.rgba]
    };
    let fine = render(192);
    let coarse = render(48);
    for (path, (reference, actual)) in ["still", "movie"].into_iter().zip(fine.iter().zip(&coarse)) {
        // Ignore the silhouette. Count only abrupt losses of illumination
        // on pixels that are clearly lit in the fine mesh.
        let mut lit = 0;
        let mut missing = 0;
        let mut dark = 0;
        let mut leaked = 0;
        for y in -75i32..75 {
            for x in -75i32..75 {
                if x * x + y * y >= 75 * 75 {
                    continue;
                }
                let g = 4 * ((y + 192) * 384 + x + 192) as usize + 1;
                if reference[g] >= 28 {
                    lit += 1;
                    missing += usize::from(actual[g] <= 5);
                } else if reference[g] <= 5 {
                    dark += 1;
                    leaked += usize::from(actual[g] >= 28);
                }
            }
        }
        assert!(lit > 1000 && missing < 10, "{path} lost {missing} of {lit} lit pixels");
        assert!(dark > 1000 && leaked < 10, "{path} lit {leaked} of {dark} dark pixels");
    }
}

fn check_spot_scattering() {
    // The upper half of the frame sees only homogeneous fog. A point
    // spot has compact support there. Adding an area light also exercises
    // the mixture with a full-range exponential distance proposal.
    let source = r#"
        env("dark_studio", strength=0, fog=0.09, fog_color=#ffffff)
        floor = plane(20,20) | mat("ceramic")
        light_spot("cone",pos=(0,0,4),target=(0,0,0),spot=22,energy=1600)
        cam("view",pos=(0,-5,1),target=(0,0,1),lens=55)
    "#;
    for fill in [
        "",
        "light_area(\"fill\",pos=(2,-1,4),target=(0,0,0),size=(2,2),energy=100)",
    ] {
        let mut session = neoblender_dsl::SceneSession::new();
        session.eval_script(&format!("{source}\n{fill}"), true).unwrap();
        let frame = neoblender_kernel::evaluate_frame(&session.scene, 0.0);
        let render = |samples, optix_quality| {
            let opts = PathTraceOptions {
                width: 192,
                height: 108,
                samples,
                optix_quality,
                denoise: false,
                device: RenderDevice::Gpu,
                ..Default::default()
            };
            let (image, _) = render_pathtrace_gpu_only(&session.scene, &frame, &opts).unwrap();
            image.rgba[..192 * 54 * 4]
                .chunks_exact(4)
                .map(|p| f64::from(p[1]))
                .collect::<Vec<_>>()
        };
        let reference = render(512, false);
        let mean = |a: &[f64]| a.iter().sum::<f64>() / a.len() as f64;
        let error = |a: &[f64]| a.iter().zip(&reference).map(|(x, y)| (x - y).powi(2)).sum::<f64>();
        let quality = render(32, true);
        assert!(mean(&reference) > 1.0);
        assert!((mean(&quality) - mean(&reference)).abs() < 1.0);
        if fill.is_empty() {
            assert!(error(&quality) < error(&render(32, false)));
        }
    }
}

fn switch_quality_and_restore_the_alias_table() {
    let mut session = neoblender_dsl::SceneSession::new();
    session
        .eval_script(include_str!("../../../examples/03_robot_arm_ik.nb"), true)
        .unwrap();
    let scene = &session.scene;
    let frame = neoblender_kernel::evaluate_frame(scene, 0.0);
    // An odd pixel count also exercises the self-paired center of the rotation.
    let opts = PathTraceOptions {
        width: 321,
        height: 181,
        samples: 16,
        seed: 211,
        denoise: true,
        device: RenderDevice::Gpu,
        ..Default::default()
    };
    let render = |enabled: &str| {
        std::env::set_var("NB_OPTIX_QUALITY", enabled);
        let (image, stats) = render_pathtrace_gpu_only(scene, &frame, &opts).unwrap();
        assert_eq!((stats.device, stats.denoiser), ("optix", "optix"));
        assert_eq!(image.rgba.len(), 321 * 181 * 4);
        assert!(image.rgba.chunks_exact(4).any(|p| p[0] > 32));
        image.rgba
    };
    let baseline = render("0");
    let quality = render("1");
    assert!(quality != baseline);
    std::env::remove_var("NB_OPTIX_QUALITY");
    let (default, stats) = render_pathtrace_gpu_only(scene, &frame, &opts).unwrap();
    assert!(default.rgba == quality);
    assert_eq!(stats.optix_passes, 1);
    assert!(stats.denoise_scale.is_some_and(|x| x > 0.));
    let mut raw = opts.clone();
    raw.denoise = false;
    assert!(!raw.use_optix_quality());
    std::env::set_var("NB_DENOISER", "none");
    assert!(!opts.use_optix_quality());
    std::env::set_var("NB_DENOISER", "optix");
    raw.optix_quality = true;
    assert!(raw.use_optix_quality());
    // Crossing the preview limit changes the resident map layout.
    let mut full = opts.clone();
    full.samples = 64;
    let (ordered, stats) = render_pathtrace_gpu_only(scene, &frame, &full).unwrap();
    assert_eq!(stats.optix_passes, 2);
    assert!(render("1") == quality);
    assert!(render("0") == baseline);
    full.optix_quality = true;
    let (forced, _) = render_pathtrace_gpu_only(scene, &frame, &full).unwrap();
    assert!(ordered.rgba == forced.rgba);
    let mut explicit = opts.clone();
    explicit.optix_quality = true;
    let (image, _) = render_pathtrace_gpu_only(scene, &frame, &explicit).unwrap();
    assert!(image.rgba == quality);
    let (restored, _) = render_pathtrace_gpu_only(scene, &frame, &opts).unwrap();
    assert!(restored.rgba == baseline);
}

fn check_uniform_filter() {
    let mut session = neoblender_dsl::SceneSession::new();
    session
        .eval_script(
            r#"
        env("solid", color=#bac9d4, strength=0.6)
        a = sphere(.25) | mat("ceramic")
        cam("v", pos=(0,-5,0),target=(0,0,0),lens=35)
    "#,
            true,
        )
        .unwrap();
    let scene = &session.scene;
    let frame = neoblender_kernel::evaluate_frame(scene, 0.);
    std::env::remove_var("NB_OPTIX_QUALITY");
    let mut opts = PathTraceOptions {
        width: 384,
        height: 256,
        samples: 64,
        denoise: true,
        device: RenderDevice::Gpu,
        ..Default::default()
    };
    let render = |o: &PathTraceOptions| render_pathtrace_gpu_only(scene, &frame, o).unwrap().1;
    let st = render(&opts);
    assert_eq!(st.optix_passes, 2);
    // A recorded decision must win over the convergence of the crop.
    opts.denoise_scale = st.denoise_scale;
    opts.window = Some(neoblender_render::PixelRect {
        x: 0,
        y: 0,
        w: 96,
        h: 96,
    });
    opts.optix_passes = Some(1);
    let crop = render(&opts);
    assert_eq!(crop.optix_passes, 1);
    assert_eq!(crop.denoise_scale, st.denoise_scale);
    opts.window = None;
    std::env::set_var("NB_ADAPTIVE_MIN", "64");
    assert_eq!(render(&opts).optix_passes, 1);
    std::env::set_var("NB_ADAPTIVE_MIN", "0");
}

fn check_transmitted_light() {
    let mut session = neoblender_dsl::SceneSession::new();
    session
        .eval_script(include_str!("../../../bench/scenes/q02_caustics.nb"), true)
        .unwrap();
    let frame = neoblender_kernel::evaluate_frame(&session.scene, 0.0);
    let opts = PathTraceOptions {
        width: 640,
        height: 360,
        samples: 32,
        seed: 211,
        denoise: true,
        device: RenderDevice::Gpu,
        ..Default::default()
    };
    let render = |enabled: &str| {
        std::env::set_var("NB_OPTIX_QUALITY", enabled);
        let (image, stats) = render_pathtrace_gpu_only(&session.scene, &frame, &opts).unwrap();
        assert_eq!((stats.device, stats.denoiser), ("optix", "optix"));
        image.rgba
    };
    let a = render("0");
    let b = render("1");
    // A one-sided light proposal on glass darkens the caustic. Allow two
    // 8-bit levels RMS for the normal variation between sampling patterns.
    let squared: f64 = a
        .chunks_exact(4)
        .zip(b.chunks_exact(4))
        .map(|(x, y)| (0..3).map(|i| (f64::from(x[i]) - f64::from(y[i])).powi(2)).sum::<f64>())
        .sum();
    let rms = (squared / (640. * 360. * 3.)).sqrt();
    assert!(rms < 2., "caustic shifted by {rms} RGB levels RMS");
}
