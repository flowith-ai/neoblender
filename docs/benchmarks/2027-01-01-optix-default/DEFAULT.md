# Default NVIDIA rendering on the RTX 5090 Laptop GPU

[中文](DEFAULT.zh-CN.md) · [Previous switch measurements](../2027-01-01-windows-nvidia/OPTIX.md) · [Reference method](../2026-12-31-windows-nvidia/EXR.md)

**With default denoised NVIDIA stills, NeoBlender matched Cycles 64 and finished sooner in 8/9 original cases at 1080p and 4/5 at 4K.** Geometric mean speedups over all matches were **5.58×** and **7.18×**. The fastest match was **4K Glass at 14.47×**. Across the 12 previously matched cases the largest median time increase versus the previous default was 0.95%.

The 12 previously matched cases passed **60/60** new seed checks. The original turntable missed all ten checks even at 512 samples. With a 0.5 mm gap below the bottle the separate control passed **10/10 at 64 samples**. It is excluded from the original counts and speedups.

## Default vs Cycles on fresh seeds

| Case | spp | Pass | Native ms | Cycles ms | Matched speed | Min Δ dB | Min Δ SSIM |
|:--|--:|--:|--:|--:|--:|--:|--:|
| 1080p Glass | 24 | 5/5 | 122.37 | 1,149.33 | 9.42× | +0.0326 | +0.00198950 |
| 1080p Caustics | 16 | 5/5 | 82.85 | 931.40 | 11.25× | +0.1931 | +0.00370846 |
| 1080p Turntable | 512 | 0/5 | 3,619.23 | 1,620.28 | Miss | -9.6652 | +0.00596975 |
| 1080p Robot arm | 56 | 5/5 | 179.54 | 768.01 | 4.28× | +0.1842 | +0.00001747 |
| 1080p Flange | 64 | 5/5 | 191.59 | 759.13 | 3.96× | +0.1430 | +0.00017334 |
| 1080p Pavilion | 72 | 5/5 | 259.82 | 778.44 | 3.04× | +0.1477 | +0.00005253 |
| 1080p Zephyr | 64 | 5/5 | 170.14 | 900.88 | 5.26× | +0.3011 | +0.00032323 |
| 1080p Amber | 48 | 5/5 | 92.97 | 583.63 | 6.26× | +0.2133 | +0.00011591 |
| 1080p Relay | 64 | 5/5 | 195.28 | 1,011.42 | 5.20× | +0.0980 | +0.00005875 |
| 4K Glass | 16 | 5/5 | 408.96 | 5,897.79 | 14.47× | +0.1682 | +0.00193252 |
| 4K Turntable | 512 | 0/5 | 14,586.46 | 7,847.39 | Miss | -10.9637 | +0.00525281 |
| 4K Robot arm | 64 | 5/5 | 833.94 | 4,409.79 | 5.30× | +0.2406 | +0.00003086 |
| 4K Flange | 56 | 5/5 | 697.56 | 4,331.43 | 6.23× | +0.1229 | +0.00028641 |
| 4K Relay | 80 | 5/5 | 961.98 | 5,367.79 | 5.58× | +0.1675 | +0.00008290 |

Minimum differences use the lowest native minus Cycles margin for each metric, possibly on different seeds. A negative value fails the test. Times on a miss are diagnostic only. No speedup is awarded for a miss.

### Separate turntable control

| Case | spp | Pass | Native ms | Cycles ms | Matched speed | Min Δ dB | Min Δ SSIM |
|:--|--:|--:|--:|--:|--:|--:|--:|
| 1080p Turntable + 0.5 mm | 64 | 5/5 | 468.33 | 1,636.54 | 3.50× | +2.1432 | +0.00719753 |
| 4K Turntable + 0.5 mm | 64 | 5/5 | 1,866.89 | 7,891.13 | 4.23× | +1.8419 | +0.00544575 |

The [test copy](../../../bench/scenes/turntable_gap.nb) adds just one move after placing the vessel. Blender mesh bounds showed the original base and plinth top both at 220 mm. The control measured 220.5 mm and 220 mm respectively. The same floating-point world EXR was packed in both files. Each version used its own matching export and reference. The extra comparison below holds both engines at 64 on set A and reports medians over the same five seeds.

| Geometry | Pass | Native dB | Native SSIM | Cycles dB | Cycles SSIM |
|:--|--:|--:|--:|--:|--:|
| 1080p Turntable | 0/5 | 33.162 | 0.98180 | 42.832 | 0.97905 |
| 1080p Turntable + 0.5 mm | 5/5 | 45.529 | 0.98754 | 43.283 | 0.98006 |
| 4K Turntable | 0/5 | 33.218 | 0.98399 | 44.244 | 0.98075 |
| 4K Turntable + 0.5 mm | 5/5 | 46.930 | 0.98838 | 45.010 | 0.98269 |

The two coincident surfaces can return different first hits. Moving the vessel removed the PSNR deficit at both sizes without adding samples. This demonstrates a geometry sensitivity in this fixture and leaves the original failures visible.

## Protocol and checks

Windows, RTX 5090 Laptop GPU, Blender 5.3.0. [Renderer and fixture](https://github.com/flowith-ai/neoblender/tree/89fbb4b9777da7f488f2163280bfdd79c8a4087c). Use the default CUDA still path throughout. Do not set `NB_OPTIX_QUALITY`, pass `--optix-quality` or override adaptive sampling. Explicit GPU selection accompanies a seed because auto device otherwise chooses the CPU for reproducibility. Both engines use OptiX tracing and denoising, 0.01 adaptive threshold, frame 0, AgX, no dithering. Each scene and size uses its own fixed, undenoised, non-adaptive 2,048-sample Cycles reference.

The 12 sample caps start with the prior E table. Before drawing F, add one eight-sample step if the worst E margin falls inside one displayed unit (0.001 dB or 0.00001 SSIM). Only Pavilion qualified. Its minimum E SSIM margin grew from 0.00000093 at 64 to 0.00004862 at 72. These are verified benchmark caps, not automatic scene presets or claims of a minimum. The original turntable stays at 512. The lifted control stays at 64.

Locked on 2027-01-01 11:17:40 -0800 before rendering F. Seeds 13021917, 8687542, 2170884, 9563870, 8569071. Compare RGB PNG PSNR (3 decimals) and SSIM (5 decimals) to same-seed Cycles 64, including both unrounded comparisons. Every metric must match or exceed the baseline on all five seeds. Keep every miss and every slower match. No retuning on F.

Alternate engine order by case and seed. Each side starts a new process, warms once and runs three fresh renders through PNG output. Use the warm median for each seed and engine. Times are medians across seeds. Speedups are medians of within-pair Cycles / native ratios. Geometric means include all qualifying original rows, even if slower. No frame reuse, import time or compilation time is counted.

Lock SHA-256 `dca5e4da9e6abbb711055fd3a09233450b9f4399550f9077620ea4c74a3b0d70`

Rechecked all 160 timed PNG scores with the repository’s scikit-image implementation. All rounded values and pass decisions agreed. A separate production CLI run on the first F seed reproduced 16/16 images pixel for pixel and all 16 quality decisions.

## Cost against the previous default

All 12 matched cases stayed inside the 2% budget. The largest paired median increase was **0.95%**. Compare the unflagged CUDA builds of [#101](https://github.com/flowith-ai/neoblender/pull/101) at `a2ba9e1a` and this change. Both used the caps below, selected before the run to meet the same Cycles 64 quality target. Set A (8829741, 8090572, 5445891, 16676905, 4908652) ran twice with the order reversed. Each side warmed once and wrote three more PNGs. The ms columns give medians of the ten run medians. Change is the median of the ten within-pair time changes, so dividing the displayed medians can give a different result.

| Case | Old spp | New spp | Filters | Old ms | New ms | Paired change |
|:--|--:|--:|--:|--:|--:|--:|
| 1080p Glass | 24 | 24 | 1 | 121.23 | 122.00 | +0.31% |
| 1080p Caustics | 16 | 16 | 1 | 75.01 | 75.17 | +0.95% |
| 1080p Robot arm | 80 | 56 | 2 | 216.76 | 177.35 | -18.18% |
| 1080p Flange | 80 | 64 | 2 | 209.62 | 192.30 | -8.32% |
| 1080p Pavilion | 96 | 72 | 2 | 315.77 | 254.01 | -18.54% |
| 1080p Zephyr | 96 | 64 | 2 | 309.43 | 168.99 | -45.08% |
| 1080p Amber | 56 | 48 | 2 | 122.43 | 93.97 | -23.30% |
| 1080p Relay | 64 | 64 | 1 | 192.77 | 193.76 | +0.50% |
| 4K Glass | 24 | 16 | 2 | 488.12 | 406.28 | -16.37% |
| 4K Robot arm | 96 | 64 | 2 | 1095.93 | 835.11 | -23.85% |
| 4K Flange | 72 | 56 | 2 | 776.82 | 696.81 | -10.19% |
| 4K Relay | 80 | 80 | 1 | 961.88 | 963.50 | +0.08% |

All old and new images passed on A, including both repetitions. Both also passed 60/60 quality checks on set E (1107029, 308581, 4922958, 10881230, 1100199). E reused the same-seed Cycles scores only for a quality check. No old time entered this comparison. A fixed 64-sample render can still take longer, particularly with two filter passes. The 2% check applies to the 12 matched rows at the stated caps.

### Where the time went

Separate 1080p profiling run on A, in ms. Rotate the order of three paths in the #101 build, with a one-pass instrumentation variant that keeps all the quality proposals. Trace and filter columns give the full quality path minus the original default, using medians of the internal GPU timers. Timers exclude host work and PNG encoding, so the deltas need not sum to the wall-time difference.

| Case | spp | Old default | Quality, one pass | Quality, two passes | Trace Δ | Filter Δ |
|:--|--:|--:|--:|--:|--:|--:|
| 1080p Glass | 24 | 120.48 | 127.88 | 139.21 | +10.83 | +8.58 |
| 1080p Caustics | 16 | 74.53 | 75.99 | 85.68 | +2.67 | +8.94 |
| 1080p Relay | 64 | 191.56 | 195.99 | 205.69 | +5.30 | +8.91 |

Glass still spent extra time tracing even with a single filter. Below 32 samples and 64 Mi full-film paths (width × height × sample cap), keep the alias table and one denoiser pass while retaining lens and receiver-aware light sampling. At larger budgets, textured worlds retain ordered sampling and two orientations. On a constant world allow the first convergence check at 16 with the default minimum. Keep the 0.01 threshold, 3×3 protection and explicit overrides. Pay for the second orientation only if converged pixels saved at least one eighth of the paths. No file names, scene IDs or seed tests enter the renderer.

### What changes at a fixed cap

At 64 samples with seed 8829741, all 14 original images and both additional Beam images changed. Count pixels with at least one changed RGB channel. RMS and maximum absolute channel difference use 8-bit RGB levels. These are changes from #101, independent of the quality test against Cycles. In a separate single-pair screen at this cap, Zephyr and Amber finished sooner and the other 14 rows took longer. This screen overlapped compilation. Only the matched-cap comparison above ran in isolation with reversed pairs.

| Case | Changed pixels | RMS | Max |
|:--|--:|--:|--:|
| 1080p Flange | 335,257 | 0.322 | 20 |
| 1080p Turntable | 889,720 | 0.701 | 46 |
| 1080p Robot arm | 368,216 | 0.331 | 18 |
| 1080p Pavilion | 592,528 | 0.426 | 13 |
| 1080p Zephyr | 606,610 | 1.346 | 122 |
| 1080p Amber | 455,477 | 0.535 | 38 |
| 1080p Relay | 731,863 | 1.169 | 63 |
| 1080p Beam | 270,107 | 0.256 | 19 |
| 1080p Glass | 531,704 | 0.365 | 9 |
| 1080p Caustics | 272,616 | 0.254 | 11 |
| 4K Flange | 1,008,632 | 0.261 | 20 |
| 4K Turntable | 2,991,896 | 0.557 | 48 |
| 4K Robot arm | 1,075,869 | 0.262 | 20 |
| 4K Relay | 2,501,115 | 0.812 | 62 |
| 4K Beam | 840,115 | 0.216 | 30 |
| 4K Glass | 1,532,710 | 0.294 | 10 |

Set `NB_OPTIX_QUALITY=0` to restore the former default. All 60 E PNGs at the old caps matched byte for byte. The explicit CLI flag overrides zero. Denoised stills on the CLI, Studio HTTP worker and MCP agreed pixel for pixel in eight checks. All eight cross-mode patch attempts were rejected before writing. Valid patches reused the full-film plan, filter count and HDR intensity. No pixel outside the rectangle changed. Against a full render, the largest mean absolute difference within the tested default patches was 0.131 levels (peak 16). Raw renders keep CPU-compatible sampling by default. Eight resident and eight single-frame fallback movie PNGs were byte-identical to #101.
