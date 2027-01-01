//! Run explicitly on NVIDIA hardware. This test has its own process since it
//! changes the still sampler between renders of the same resident scene.
#![cfg(all(feature = "cuda", not(target_os = "macos")))]

use neoblender_render::{render_pathtrace_gpu_only, PathTraceOptions, RenderDevice};

#[test]
#[ignore = "needs an OptiX device and the CUDA build, including the denoiser"]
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
    neoblender_render::prepare_persistent();
    std::env::set_var("NB_DENOISER", "optix");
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
