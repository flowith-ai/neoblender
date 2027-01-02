# Metal still image quality

[简体中文](metal-stills.zh-CN.md) · [Project overview](../README.md)

## Rendering a still on a Mac

```sh
neoblender eval examples/03_robot_arm_ik.nb -W 1920 -H 1080 -s 64 --pathtrace arm.png --json
neoblender eval examples/03_robot_arm_ik.nb -W 1920 -H 1080 -s 64 --pathtrace arm.png --region 590,320,534,277
```

The CLI, Studio's native `/render` handler and MCP `nb_render` use this path for `pathtrace` stills. Leave the device on auto and the seed unset. If you set a seed, also request `--device gpu` (or `device: "gpu"`). A fixed seed with auto selects the CPU. The CLI JSON reports `device` as `metal` and `denoiser` as `oidn-symmetric-metal` when both passes ran.

The default requires a compatible Metal GPU, Metal OIDN with input scale support, denoising on, at least 12 samples and a full frame of 262,144 to 8,847,360 pixels. The sampler uses ordered environment draws, receiver-aware panel choice and separate lens dimensions. Ordinary surfaces use the directional shading convention. Alpha traversal retains the scene's original convention. Two rotated views at different input scales are averaged in linear HDR. A final local filter checks colour variance, normals and albedo to protect edges.

The extra 5×5 smoothing step is limited to locally flat shading normals. On a bump or ridge the original plane test decides whether to smooth. Even when both guides are flat, the filter keeps narrow shadow and gloss bands with strong, aligned brightness gradients. For transmission without alpha coverage the default ideal guide uses eight samples per pixel in the direct kernel. This count is independent of the beauty sample cap.

UHD and DCI 4K are included. Above 2,097,152 pixels each OIDN filter gets a 384 MB working memory target. Scene data, the film and other buffers require additional memory. The renderer checks the Metal working set and memory pressure before choosing this path. It keeps one metered filter plan and streams reversed inputs in chunks. Scene size and other applications still affect available memory.

For eligible stills, `--no-denoise` keeps the same directional coating model without loading OIDN. It does not enable the denoising sampler or change alpha handling. A material or lighting edit made with another transport model can leave a visible seam. Re-render the full frame before editing regions after changing profiles.

To reserve memory for another app, set `NB_METAL_STILL_BUDGET_MIB` before starting the process. The value is an upper bound in MiB on the working set used for **profile selection**. It can only lower Metal's recommendation. For instance, `4096` selects the previous path at 4K. This setting does not impose a process memory limit. An invalid value leaves the device recommendation in place.

Use the same device, samples, camera, look and exposure for region edits. The renderer traces just the requested window and a margin. For a recorded frame it reuses the frame meter and runs OIDN at the original dimensions to match convolution tiles. Pixels outside the rectangle are copied unchanged. Render a new full frame after switching filters.

Native CPU and Metal renders use the same directional shading for clearcoat in still images and path-traced movies. This applies to scenes with a clearcoat layer and no partial alpha coverage. Secondary reflections, region edits, LightMix, motion blur samples and frames rendered under memory pressure follow the same rule. The optional renderer core, reference transport and WebAssembly keep their existing conventions.

Re-render the entire shot before combining frames with older footage. Even a coating visible only in reflections can change brightness. For a same-frame check, match the pose, camera, exposure and sample count, set the shutter width to zero and disable denoising on both renders. With default settings, video and stills can use different denoisers and sampling sequences. MP4 encoding can also change pixel values.

The previous sampling and denoising path remains available with `NB_METAL_QUALITY=0`. Set it before launching a CLI, Studio or MCP process. Unsupported sizes, insufficient memory headroom, missing OIDN support, explicit denoiser settings, the optional render core and reference transport keep their existing paths.

## Animation and transparent surfaces

For a normal denoised, path-traced Metal movie with temporal stability enabled, 32 to 1,048,576 samples and 262,144 to 8,388,608 pixels, the renderer can reuse the Metal OIDN device and film sampler. At 32–63 samples the renderer uses one balanced colour pass followed by temporal blending. JSON reports `oidn-balanced-metal`. At 64 samples and above it prefilters the current albedo and normal guides and denoises the frame in two orientations. JSON reports `oidn-symmetric-metal`. The second pass costs time, but displaying the current result directly keeps old highlights off moving surfaces.

The default Metal movie filter reuses sample locations across frames, with fresh rays and guides at every frame. An explicit seed still wins. Above 2,097,152 pixels the admission check reserves three times the per-pixel budget to cover film, history and encoding. The UHD network uses a 384 MiB working memory target. This target does not cover the entire process.

Set `NB_METAL_VIDEO_OIDN=0` to keep the previous video path. Explicit denoisers, special animation modes and the CPU retain their own paths. If the new path is off or unavailable, the default keeps the previous animation network up to its 4,665,600-pixel limit. Larger images keep Metal tracing and pass the HDR and guides to the existing output filter, which can denoise on CPU. For an A/B comparison, render the full shot with the same frame range and exposure each time.

The first large trace strip in a resident movie starts in smaller, aligned pieces. Subsequent strips use the regular budget. After a GPU reset, recovery discards the interrupted output and the preceding frame. A resident movie must recover with the same Metal filter. If it cannot, rendering stops before publishing the movie.

Fixed-rate full-frame movies without shutter substeps can trace up to 16 samples over a shorter strip. Large transmissive stills can group up to 32 when the large queue fits an aligned workgroup. Both keep the original accumulation order, queue capacity and per-command path limits.

Stills with alpha traversal, including the default glass presets, now use the larger queue when memory permits. Set `NB_METAL_ALPHA_QUEUE=0` to disable it. Unset the variable or set it to `1` to restore automatic selection. A large tiled render can hold up to 1,048,576 paths in place of 262,144. Strips reuse storage. The renderer checks memory and system pressure again after scene upload. Sample order, the initial transmission grant and the command time limit are unchanged.

## Earlier quality measurements

Only complete renders that passed the predefined quality checks appear below. [See #72 for all outcomes and limitations](https://github.com/flowith-ai/neoblender/pull/72). We tested `4bc4a94f` on Apple M6. Each pair used the same seed, camera and sample cap, with adaptive sampling and denoising enabled. Both images were scored against an independent high-sample Cycles reference.

| Scene | Resolution | Sample cap | Seeds | Noise ratio | NRMSE ratio | Max energy error | Max channel error |
|---|---:|---:|---:|---:|---:|---:|---:|
| Phone | 1280×720 | 256 spp | 1 | 0.9928 | 0.9927 | 0.003% | 0.232% |
| Classroom | 1920×1080 | 96 spp | 3 | 0.9524 | 0.9527 | 0.180% | 0.200% |
| Junk Shop | 2160×1080 | 96 spp | 1 | 0.9103 | 0.9105 | 0.291% | 0.364% |

For each seed, we divided NeoBlender's noise and normalized root mean square error (NRMSE) by the corresponding Cycles 5.3 results, then averaged the ratios. Values below 1 mean lower error. Absolute energy and per-channel errors must stay within 2% and 3% respectively on every frame. On the left rim of Phone, peak luminance changed by at least 10 levels on an 8-bit scale in 22 of 220 adjacent row pairs, below the limit of 25.

Phone used seed 365, Junk Shop used 17431 and Classroom used 17431, 69061 and 91387. The Cycles controls include both Metal and CPU renders. These results measure image quality only.

- *The Junk Shop* by Alex Treviño, original concept by Anaïs Maamar, CC BY, [source](https://download.blender.org/archive/gallery/blender-splash-screens/blender-2-81/)
- *Classroom* by Christophe Seux, [CC0](https://creativecommons.org/publicdomain/zero/1.0/), [source](https://web.archive.org/web/20250529132156/https://www.blender.org/download/demo-files/)

The Phone image uses the native shared wavefront camera. Classroom and Junk Shop use the optional instanced renderer. The checks cover these paths at the stated sample caps. These images were not used for timing.

The source image below is the unmodified return for Phone, seed 365. Its rim has fewer gaps than on the preceding candidate, with some reduction in peak luminance.

![Phone at its native 1280×720 resolution](images/readme/phone-365.png)
