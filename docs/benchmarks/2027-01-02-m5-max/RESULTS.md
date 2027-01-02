# Up to 3.33× the speed of Cycles at matched quality on Apple M5 Max

The peak was 1080p Flange at 2143.6 ms in NeoBlender and 7128.3 ms in Cycles. NeoBlender won 4 of the original nine scenes, 4/10 including the perfume bottle with clearance and 2/3 at 4K.

NeoBlender [5c11c149](https://github.com/flowith-ai/neoblender/commit/5c11c1495b4f2db40191bd2fd5d97f68d747ea33) and Blender 5.3.0 used Metal on the same Apple M5 Max with 40 GPU cores and 64 GiB of unified memory. The timer starts at render submission in a warm process and includes the PNG write.

## 1080p

8/10 scenes matched quality. The geometric mean across all matches was 1.06×.

| Scene | Cap | Blind | Timed | Neo ms | Cycles ms | Speed | Result |
|---|---:|---:|---:|---:|---:|---:|---|
| Glass | 76 | 5/5 | 3/3 | 5362.8 | 11755.0 | 2.33× | Faster |
| Caustics | 72 | 5/5 | 3/3 | 7418.2 | 4648.3 | 0.70× | Slower |
| Turntable | 64* | 0/5 | 0/3 | 5327.3 | 8047.8 | — | No cap |
| Robot arm | 64 | 5/5 | 3/3 | 4987.6 | 2074.4 | 0.34× | Slower |
| Flange | 64 | 5/5 | 3/3 | 1185.9 | 4620.6 | 3.33× | Faster |
| Pavilion | 72 | 5/5 | 3/3 | 4358.5 | 2000.2 | 0.47× | Slower |
| Zephyr | 112 | 5/5 | 3/3 | 2707.5 | 4167.3 | 1.58× | Faster |
| Amber | 60 | 5/5 | 3/3 | 3213.7 | 2625.1 | 1.71× | Faster |
| Relay | 60 | 5/5 | 3/3 | 3338.9 | 2138.5 | 0.68× | Slower |
| Perfume (gap) | 88 | 3/5 | 3/3 | 7538.2 | 4880.1 | — | Miss |

## 4K

3/3 scenes matched quality. The geometric mean across all matches was 0.91×.

| Scene | Cap | Blind | Timed | Neo ms | Cycles ms | Speed | Result |
|---|---:|---:|---:|---:|---:|---:|---|
| Glass | 112 | 5/5 | 3/3 | 36789.7 | 13418.3 | 0.36× | Slower |
| Robot arm | 64 | 5/5 | 3/3 | 17662.2 | 17142.4 | 1.15× | Faster |
| Relay | 64 | 5/5 | 3/3 | 11903.3 | 21410.5 | 1.80× | Faster |

## Smallest quality margins by scene

Each column takes the smallest NeoBlender minus Cycles difference over the five blind seeds. The minima can come from different seeds. A negative value fails that metric.

| Scene | Min ΔPSNR (dB) | Min ΔSSIM |
|---|---:|---:|
| 1080p Glass | +0.021533 | +0.00016247 |
| 1080p Caustics | +0.023381 | +0.00008214 |
| 1080p Turntable | -8.940371 | -0.00223994 |
| 1080p Robot arm | +0.036587 | +0.00001907 |
| 1080p Flange | +0.130287 | +0.00023447 |
| 1080p Pavilion | +0.093688 | +0.00015551 |
| 1080p Zephyr | +0.548188 | +0.00004660 |
| 1080p Amber | +0.556978 | +0.00005101 |
| 1080p Relay | +0.085937 | +0.00012057 |
| 1080p Perfume (gap) | -0.383071 | +0.00004044 |
| 4K Glass | +0.020878 | +0.00020315 |
| 4K Robot arm | +0.129149 | +0.00005493 |
| 4K Relay | +0.086570 | +0.00016141 |

## Reproduction

1. Use the [original nine NVIDIA inputs](../2026-12-31-windows-nvidia/EXR.md) at 1920 × 1080. Use Glass, Robot arm and Relay at 3840 × 2160. The additional [perfume bottle](../../../docs/images/readme/scenes/perfume.nb) uses the same copy on both sides with only the body z position changed from 0.03 to 0.03002 m. The original turntable retains the coincident surfaces at the base.
2. Verify scene, exported .blend and reference PNG hashes. The [exporter](https://github.com/flowith-ai/neoblender/commit/1f59553b2b1c9113af234b3fb7d4955cce056667) packs floating point OpenEXR worlds. References use 2,048 Cycles Metal samples, seed 0, no adaptive sampling and no denoising. All use AgX and zero dither. Measure full-frame 8-bit RGB PSNR and channel-averaged SSIM with a uniform 7×7 window and sample covariance.
3. Cycles uses Metal, 64 samples, GPU OIDN, adaptive threshold 0.01 and an automatic minimum. NeoBlender uses Metal still defaults. Test the same caps in ascending order for all scenes, 48, 56, 60, 64, 68, 72, 76, 80, 88, 96, 104, 112, 120, 128, 160, 192, 256, 384, 512. Start with defaults 42 and 0 respectively and then shared development seeds 914311, 6720597, 1982141, 211, 3187, 11213, 29873, 51047, 64123, 80369, 111217, 156007, 209759. Take the first cap that beats Cycles by at least 0.005 dB and 0.00001 on every check. Stop if default PSNR trails by more than 3 dB at 128 and gained less than 0.5 dB from 64. A 64* entry is an unselected diagnostic excluded from the aggregates.
4. After freezing the caps, draw the five blind seeds 241014910, 216240185, 220347237, 223507327, 228845475. Each must equal or beat the corresponding Cycles output on both unrounded metrics. Repeat the default-seed comparison in three alternating pairs. All three must pass at three decimal places for PSNR and five for SSIM.
5. Each pair uses separate processes. Warm up each process once and time the second render through PNG output with [gpu_bench](../../../crates/neoblender-render/examples/gpu_bench.rs) still --with-png and [Cycles](../../../bench/cycles_gpu_bench.py) warm_with_png_ms. Both retain persistent data and retrace each image. The headline times come from the pair with the median speed ratio. The table uses separate median times across the three trials. Speed is the median of the three paired Cycles / NeoBlender ratios, which can differ from the ratio of the time columns. A win requires a match and a speed above 1. Small differences can shift with load on the shared machine.

Cycles could not write a temporary OpenEXR file on the third 4K arm pair. Both legs of that incomplete pair were discarded and rerun in the same order.

Only cap selection can use the frozen development set. Check two PNG hashes per scene on this build and rescreen from scratch on a mismatch. The following reused development results after both checks passed. Glass, Caustics, Turntable, Arm, Flange, Pavilion, Zephyr, Amber, Relay, Glass4K, Arm4K, Relay4K. All blind and timed renders are fresh.

Slower matches include 1080p Caustics, 1080p Robot arm, 1080p Pavilion, 1080p Relay, 4K Glass. They remain in the geometric means.

## Pairwise checks

Each column gives the paired time ratio. Rows that missed quality are diagnostic only.

| Scene | Pair 1 | Pair 2 | Pair 3 |
|---|---:|---:|---:|
| 1080p Glass | 2.3856 | 2.3340 | 0.3227 |
| 1080p Caustics | 0.6989 | 0.4510 | 0.9355 |
| 1080p Turntable | 1.5107 | 2.7307 | 0.8561 |
| 1080p Robot arm | 0.3441 | 0.8418 | 0.2044 |
| 1080p Flange | 3.3255 | 3.8964 | 1.6983 |
| 1080p Pavilion | 0.4694 | 0.4589 | 1.3533 |
| 1080p Zephyr | 2.4921 | 1.5837 | 1.5392 |
| 1080p Amber | 0.2405 | 2.6294 | 1.7124 |
| 1080p Relay | 2.0714 | 0.6765 | 0.2531 |
| 1080p Perfume (gap) | 0.7448 | 0.6474 | 0.4640 |
| 4K Glass | 0.3647 | 0.9125 | 0.2708 |
| 4K Robot arm | 1.1539 | 1.2846 | 0.4109 |
| 4K Relay | 0.8879 | 1.7987 | 1.7989 |

Faster in all three matched pairs for 1080p Flange, 1080p Zephyr. The winner changed between trials for 1080p Glass, 1080p Pavilion, 1080p Amber, 1080p Relay, 4K Robot arm, 4K Relay. These are three pairs per scene on a shared machine. The peak describes this batch.
