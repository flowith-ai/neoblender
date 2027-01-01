//! Run explicitly on NVIDIA hardware. This test has its own process since it
//! changes the still sampler between renders of the same resident scene.
#![cfg(all(feature = "cuda", not(target_os = "macos")))]

use neoblender_render::{render_pathtrace_gpu_only, PathTraceOptions, RenderDevice};

#[test]
#[ignore = "needs an OptiX device and the CUDA build, including the denoiser"]
fn quality_preserves_the_default_sampler_and_transmitted_light() {
    neoblender_render::prepare_persistent();
    std::env::set_var("NB_DENOISER", "optix");
    std::env::set_var("NB_ADAPTIVE", "0.01");
    std::env::set_var("NB_ADAPTIVE_MIN", "0");
    switch_quality_and_restore_the_alias_table();
    check_transmitted_light();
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
    assert!(render("1") == quality);
    assert!(render("0") == baseline);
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
