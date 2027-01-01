use super::*;
use std::{cell::Cell, fs, process::Command};

thread_local! {
    static STOP: Cell<usize> = const { Cell::new(0) };
    #[cfg(target_os = "macos")]
    static FAIL: Cell<Option<usize>> = const { Cell::new(None) };
    #[cfg(target_os = "macos")]
    static RESETS: Cell<usize> = const { Cell::new(0) };
    #[cfg(target_os = "macos")]
    static INTERRUPT: Cell<bool> = const { Cell::new(false) };
}

pub fn stop_at_commit(done: usize) -> Result<(), String> {
    if STOP.get() == done {
        STOP.set(0);
        return Err("simulated stop".into());
    }
    Ok(())
}

#[cfg(target_os = "macos")]
pub fn inject_at_frame(i: usize) {
    if i == 3 && RESETS.get() != 0 {
        RESETS.set(RESETS.get() - 1);
        crate::metal_work::RESET_ON_SUBMIT.set(true);
    }
    if INTERRUPT.get() {
        crate::metal_pt::movie::FAULTS.with(|f| {
            let mut queue = f.borrow_mut();
            assert!(queue.is_empty(), "previous timeline frame missed the injection");
            *queue = match i {
                1 => vec![3],
                2 => vec![5, 2, 2],
                3 => vec![7, 0],
                _ => Vec::new(),
            };
        });
    }
    if FAIL.get() == Some(i) {
        FAIL.set(None);
        // Exhaust the row budget on this frame alone.
        crate::metal_pt::movie::FAULTS.with(|f| *f.borrow_mut() = vec![2; 7]);
    }
}

fn movie(device: RenderDevice, fail: bool, shutter: f32, sampling: VideoSampling) {
    let gpu = device == RenderDevice::Gpu;
    let mut session = neoblender_dsl::SceneSession::new();
    session
        .eval_script(
            r#"timeline(start=20,end=28,fps=24)
part=cube(.43)|move(-.5,0,0)|mat("gold")
plane(8)|move(0,0,-.45)
light_area("key",pos=(1,-4,4),energy=120)
cam("a",pos=(.6,-3,1),target=(0,0,0),lens=44)
anim(part,20..28,to_pos=(.6,0,.15),ease="linear")
look(grain=.14)"#,
            true,
        )
        .unwrap();
    let scene = &session.scene;
    let dir = std::env::temp_dir().join(format!("nb-movie-delivery-{}-{gpu}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    let path = dir.join("movie.mp4");
    let render = |stop, inject| {
        STOP.set(stop);
        #[cfg(not(target_os = "macos"))]
        let _ = inject;
        #[cfg(target_os = "macos")]
        if fail && inject {
            FAIL.set(Some(2));
        }
        render_timeline_with_delivery(
            scene,
            VideoRange::on_timeline(&scene.timeline, 21..=27).unwrap(),
            96,
            64,
            VideoMode::PathTrace {
                samples: 8,
                denoise: true,
            },
            VideoOptions {
                shutter,
                motion_steps: 8,
                temporal_stability: true,
            },
            device,
            crate::ViewTransform::Neutral,
            0.,
            sampling,
            &path,
            Some(Delivery {
                json: true,
                allow_cpu_fallback: fail,
            }),
        )
    };
    let decode = || {
        let out = Command::new("ffmpeg")
            .args(["-v", "error", "-i"])
            .arg(&path)
            .args(["-pix_fmt", "rgb24", "-f", "rawvideo", "pipe:1"])
            .output()
            .unwrap();
        assert!(out.status.success());
        assert_eq!(out.stdout.len(), 7 * 96 * 64 * 3);
        out.stdout
    };
    render(0, true).unwrap();
    let before = decode();
    #[cfg(target_os = "macos")]
    if gpu && !fail && shutter > 0. {
        // Consecutive changes of geometry, seed phase and history, with
        // interruptions on different portions of each shutter.
        INTERRUPT.set(true);
        let recovered = render(0, false).unwrap();
        INTERRUPT.set(false);
        assert!(recovered.fallback_frames.is_empty());
        assert_eq!(recovered.cpu_frames, 0);
        assert!(decode() == before, "consecutive interrupted exposures changed pixels");
    }
    let error = render(4, true).unwrap_err();
    assert!(error.contains("simulated stop"), "{error}");
    assert!(decode() == before, "incomplete film replaced published output");
    let stats = render(0, false).unwrap();
    assert_eq!(stats.frames_rendered, 7);
    assert_eq!(stats.resumed_frames, 4);
    let after = decode();
    if fail {
        assert_eq!(stats.fallback_frames, [23]);
        assert_eq!(stats.cpu_frames, 1);
        assert!(stats.used_gpu);
        assert_eq!(stats.denoiser, "metal-nn");
    } else {
        assert!(stats.fallback_frames.is_empty());
    }
    // Identical device schedules: lossy encoders can change earlier B-frames
    // if a future picture differs, including at a GPU/CPU handoff.
    assert!(before == after, "frame mismatch at restart");
    fs::remove_file(&path).unwrap();
    fs::remove_dir(&dir).unwrap();
}

#[test]
fn cpu_movie_restart_with_shutter_grain_and_centered_filter() {
    movie(RenderDevice::Cpu, false, 0.5, VideoSampling::Full);
    movie(
        RenderDevice::Cpu,
        false,
        0.,
        VideoSampling::CpuCentered {
            seed: None,
            glass_samples: 0,
        },
    );
}

#[cfg(target_os = "macos")]
#[test]
fn gpu_matches_cpu_movie_restart_and_isolated_fallback() {
    if crate::metal_pt::device_name().is_none() || Command::new("ffmpeg").arg("-version").output().is_err() {
        return;
    }
    movie(RenderDevice::Gpu, false, 0.5, VideoSampling::GpuSeeded(172));
    movie(RenderDevice::Gpu, false, 0., VideoSampling::Preview);
    movie(RenderDevice::Gpu, true, 0.5, VideoSampling::GpuSeeded(172));
}

#[cfg(target_os = "macos")]
#[test]
fn metal_device_loss_rewinds_history_even_when_fallback_is_allowed() {
    if crate::metal_pt::device_name().is_none() || Command::new("ffmpeg").arg("-version").output().is_err() {
        return;
    }
    let mut session = neoblender_dsl::SceneSession::new();
    session
        .eval_script(
            "timeline(start=1,end=6,fps=24)\na=cube(.25)\ncam(\"main\",pos=(0,-3,1),target=(0,0,0),lens=44)\nanim(a,1..6,to_pos=(.5,0,0),ease=\"linear\")",
            true,
        )
        .unwrap();
    let scene = &session.scene;
    let dir = std::env::temp_dir().join(format!("nb-rollback-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    let path = dir.join("clip.mp4");
    let render = || {
        render_timeline_with_delivery(
            scene,
            VideoRange::on_timeline(&scene.timeline, 1..=6).unwrap(),
            96,
            64,
            VideoMode::PathTrace {
                samples: 8,
                denoise: true,
            },
            VideoOptions {
                shutter: 0.5,
                motion_steps: 4,
                temporal_stability: true,
            },
            RenderDevice::Gpu,
            crate::ViewTransform::Neutral,
            0.,
            VideoSampling::GpuSeeded(137),
            &path,
            Some(Delivery {
                json: true,
                allow_cpu_fallback: true,
            }),
        )
    };
    let pixels = || {
        let decoded = Command::new("ffmpeg")
            .args(["-v", "error", "-i"])
            .arg(&path)
            .args(["-pix_fmt", "rgb24", "-f", "rawvideo", "pipe:1"])
            .output()
            .unwrap();
        assert!(decoded.status.success());
        assert_eq!(decoded.stdout.len(), 6 * 96 * 64 * 3);
        decoded.stdout
    };
    let clean = render().unwrap();
    assert_eq!(clean.cpu_frames, 0);
    let expected = pixels();
    fs::remove_file(&path).unwrap();
    // A host-only notification during frame four invalidates frame three.
    RESETS.set(1);
    let retried = render().unwrap();
    assert_eq!(retried.resumed_frames, 2);
    assert_eq!(retried.cpu_frames, 0);
    assert!(expected == pixels());
    fs::remove_file(&path).unwrap();

    // Lose the same frame on the retry too. No third attempt, no partial
    // movie, no CPU substitution, and a later invocation can still resume.
    RESETS.set(2);
    let error = render().unwrap_err();
    assert_eq!(RESETS.get(), 0);
    assert!(
        error.contains("macOS reset the GPU") && error.contains("run the render again"),
        "{error}"
    );
    assert!(error.contains("previous frame invalidated"), "{error}");
    assert!(!path.exists());
    let resumed = render().unwrap();
    assert_eq!(resumed.resumed_frames, 2);
    assert_eq!(resumed.cpu_frames, 0);
    assert!(expected == pixels());
    fs::remove_file(path).unwrap();
    fs::remove_dir(dir).unwrap();
}

#[cfg(target_os = "macos")]
#[test]
fn metal_movie_uses_authored_glossy_transport() {
    if crate::metal_pt::device_name().is_none() {
        return;
    }
    // A folded reflector lit by the world. Multiple glossy bounces
    // amplify the difference between the film settings and defaults.
    let mut session = neoblender_dsl::SceneSession::new();
    session.eval_script(r#"
        render_settings(clamp_indirect=10, filter_glossy=.35)
        env("solid", color=#ffffff, strength=.52)
        a=box(3.15,.02,3.1)|rot(0,0,-62.62)|move(.725,-.4,0)|mat("A",base_color=#dfdfdf,metallic=.6,roughness=.27,ior=1.48)
        b=box(3.15,.02,3.1)|rot(0,0,62.62)|move(-.725,-.4,0)|mat("B",base_color=#dfdfdf,metallic=.22,roughness=.39,ior=1.48)
        cam("view",pos=(0,-3,0),target=(0,0,0),lens=52)
    "#, true).unwrap();
    let scene = &session.scene;
    let pose = neoblender_kernel::evaluate_frame(scene, 1.);
    let opts = crate::PathTraceOptions {
        width: 96,
        height: 64,
        samples: 128,
        device: RenderDevice::Cpu,
        denoise: false,
        view: crate::ViewTransform::Standard,
        ..Default::default()
    };
    let cpu = crate::render_pathtrace(scene, &pose, &opts);
    let mut movie = AnimSequenceRenderer::new_for_video(
        scene,
        &pose,
        opts.width,
        opts.height,
        opts.samples,
        false,
        false,
        false,
        false,
        RenderDevice::Gpu,
    )
    .with_display(opts.view, 0.);
    let PendingAnimFrame::Ready(gpu) = movie.try_gpu_frame(scene, &pose, None, &[], 0, false).unwrap() else {
        panic!("synchronous film expected");
    };
    let mean = |image: &crate::ImageBuffer| {
        image.rgba.chunks_exact(4).map(|px| f64::from(px[1])).sum::<f64>() / f64::from(opts.width * opts.height)
    };
    let (a, b) = (mean(&cpu), mean(&gpu));
    assert!(a > 80. && (a - b).abs() < 0.8, "folded reflector: CPU {a}, GPU {b}");
}
