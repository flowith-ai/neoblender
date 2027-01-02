# 1.79× the speed of Cycles at matched quality · Apple M5 Max

The peak comes from 1080p Relay. In the middle pair by speed ratio, NeoBlender took 0.730 s and Cycles took 1.306 s.

NeoBlender [5c11c149](https://github.com/flowith-ai/neoblender/commit/5c11c1495b4f2db40191bd2fd5d97f68d747ea33) and Blender 5.3.0 used Metal on the same Apple M5 Max with 40 GPU cores and 64 GiB of unified memory. The timer starts at render submission in a warm process and includes the PNG write.

## 1080p

NeoBlender was faster in 9 of 10 scenes. The geometric mean was 1.42× across the 9 scenes with matched quality and stable timings.

| Scene | Cap | Blind | Default | Valid / tried | Neo ms | Cycles ms | Speed | Result |
|---|---:|---:|---:|---:|---:|---:|---:|---|
| Glass | 76 | 5/5 | 7/7 | 7/7 | 1,177.8 | 1,634.6 | 1.38× | Faster |
| Caustics | 72 | 5/5 | 7/7 | 7/7 | 992.8 | 1,274.0 | 1.28× | Faster |
| Turntable | 64* | 0/5 | 0/7 | 7/7 | 1,731.6 | 2,508.6 | — | No cap |
| Robot arm | 64 | 5/5 | 7/7 | 7/7 | 711.3 | 1,190.5 | 1.66× | Faster |
| Flange | 64 | 5/5 | 7/7 | 7/7 | 650.5 | 1,116.7 | 1.72× | Faster |
| Pavilion | 72 | 5/5 | 7/7 | 7/7 | 842.1 | 1,118.2 | 1.34× | Faster |
| Zephyr | 112 | 5/5 | 7/7 | 7/7 | 913.0 | 1,133.9 | 1.24× | Faster |
| Amber | 60 | 5/5 | 7/7 | 7/7 | 543.4 | 829.2 | 1.53× | Faster |
| Relay | 60 | 5/5 | 7/7 | 7/7 | 735.3 | 1,330.2 | 1.79× | Faster |
| Perfume (gap) | 88 | 5/5 | 7/7 | 7/8 | 1,483.0 | 1,561.0 | 1.06× | Faster |

## 4K

NeoBlender was faster in 2 of 3 scenes. The geometric mean was 1.34× across the 2 scenes with matched quality and stable timings.

| Scene | Cap | Blind | Default | Valid / tried | Neo ms | Cycles ms | Speed | Result |
|---|---:|---:|---:|---:|---:|---:|---:|---|
| Glass | 112 | 5/5 | 7/7 | 7/7 | 6,660.3 | 6,868.9 | 1.03× | Faster |
| Robot arm | 64 | 5/5 | 7/7 | 7/7 | 2,847.9 | 5,033.3 | 1.75× | Faster |
| Relay | 64 | 5/5 | 7/7 | 7/7 | — | — | — | Unstable |

## Quality margins and timing variation

Each quality column shows the minimum NeoBlender minus Cycles margin over the five blind seeds. The minima can come from different seeds. Timing columns show the slowest divided by the fastest time for each renderer across all accepted pairs. If either exceeds 1.15, we omit times and speed.

| Scene | ΔPSNR dB | ΔSSIM | Neo max/min | Cycles max/min | Paired speed range |
|---|---:|---:|---:|---:|---|
| 1080p Glass | +0.018833 | +0.00017789 | 1.0369 | 1.0300 | 1.347–1.391× |
| 1080p Caustics | +0.011342 | +0.00006812 | 1.0213 | 1.0352 | 1.277–1.318× |
| 1080p Turntable | -8.976400 | -0.00211583 | 1.0835 | 1.0242 | — |
| 1080p Robot arm | +0.097975 | +0.00001913 | 1.0719 | 1.0414 | 1.621–1.718× |
| 1080p Flange | +0.043397 | +0.00023248 | 1.0203 | 1.0212 | 1.709–1.732× |
| 1080p Pavilion | +0.093585 | +0.00015650 | 1.0371 | 1.0367 | 1.321–1.359× |
| 1080p Zephyr | +0.519209 | +0.00006339 | 1.0410 | 1.0142 | 1.204–1.247× |
| 1080p Amber | +0.600961 | +0.00005589 | 1.0266 | 1.0319 | 1.510–1.532× |
| 1080p Relay | +0.062361 | +0.00010362 | 1.0332 | 1.0321 | 1.747–1.828× |
| 1080p Perfume (gap) | +1.141288 | +0.00005418 | 1.0356 | 1.0173 | 1.037–1.063× |
| 4K Glass | +0.016702 | +0.00019966 | 1.0121 | 1.0288 | 1.024–1.042× |
| 4K Robot arm | +0.128381 | +0.00005677 | 1.0461 | 1.0352 | 1.700–1.790× |
| 4K Relay | +0.083608 | +0.00016070 | 1.1919 | 1.1323 | — |

## All seven speed ratios

Each cell is the Cycles time divided by the NeoBlender time, in measurement order. The second Perfume attempt ended with a 161.446 ms probe. Both renders were discarded and an eighth pair was run.

| Scene | 1 | 2 | 3 | 4 | 5 | 6 | 7 |
|---|---:|---:|---:|---:|---:|---:|---|
| 1080p Glass | 1.3910 | 1.3468 | 1.3799 | 1.3696 | 1.3798 | 1.3638 | 1.3878 |
| 1080p Caustics | 1.2832 | 1.2825 | 1.2769 | 1.3177 | 1.2820 | 1.2874 | 1.2805 |
| 1080p Robot arm | 1.7120 | 1.6210 | 1.6571 | 1.6223 | 1.7013 | 1.6649 | 1.7180 |
| 1080p Flange | 1.7284 | 1.7118 | 1.7180 | 1.7166 | 1.7259 | 1.7091 | 1.7319 |
| 1080p Pavilion | 1.3378 | 1.3212 | 1.3422 | 1.3593 | 1.3438 | 1.3299 | 1.3232 |
| 1080p Zephyr | 1.2473 | 1.2460 | 1.2355 | 1.2447 | 1.2360 | 1.2414 | 1.2039 |
| 1080p Amber | 1.5316 | 1.5260 | 1.5235 | 1.5095 | 1.5302 | 1.5256 | 1.5237 |
| 1080p Relay | 1.7646 | 1.7473 | 1.7853 | 1.8197 | 1.7896 | 1.8279 | 1.8102 |
| 1080p Perfume (gap) | 1.0533 | 1.0550 | 1.0398 | 1.0628 | 1.0551 | 1.0366 | 1.0553 |
| 4K Glass | 1.0344 | 1.0248 | 1.0416 | 1.0261 | 1.0265 | 1.0317 | 1.0238 |
| 4K Robot arm | 1.6998 | 1.7532 | 1.7452 | 1.7579 | 1.7350 | 1.7898 | 1.7405 |

## Reproduction

1. Use the [original nine NVIDIA inputs](../2026-12-31-windows-nvidia/EXR.md) at 1920 × 1080. Use Glass, Robot arm and Relay at 3840 × 2160. The additional [perfume bottle](../../../docs/images/readme/scenes/perfume.nb) uses the same copy on both sides with only the body z position changed from 0.03 to 0.03002 m. The original turntable retains the coincident surfaces at the base.
2. Verify scene, exported .blend and reference PNG hashes. The [exporter](https://github.com/flowith-ai/neoblender/commit/1f59553b2b1c9113af234b3fb7d4955cce056667) packs floating point OpenEXR worlds. References use 2,048 Cycles Metal samples, seed 0, no adaptive sampling and no denoising. All use AgX and zero dither. Measure full-frame 8-bit RGB PSNR and channel-averaged SSIM with a uniform 7×7 window and sample covariance.
3. Cycles uses Metal, 64 samples, GPU OIDN, adaptive threshold 0.01 and an automatic minimum. NeoBlender uses Metal still defaults. Test the same caps in ascending order for all scenes, 48, 56, 60, 64, 68, 72, 76, 80, 88, 96, 104, 112, 120, 128, 160, 192, 256, 384, 512. Start with defaults 42 and 0 respectively and then shared development seeds 914311, 6720597, 1982141, 211, 3187, 11213, 29873, 51047, 64123, 80369, 111217, 156007, 209759. Take the first cap that beats Cycles by at least 0.005 dB and 0.00001 on every check. Stop if default PSNR trails by more than 3 dB at 128 and gained less than 0.5 dB from 64. A 64* entry is an unselected diagnostic excluded from the aggregates.
4. Keep the caps selected by the rule above. Draw five fresh seeds after selection, 778704169, 779674155, 770481085, 783551767, 779849238. Both unrounded metrics must reach the corresponding Cycles result for every seed. Every accepted default pair must also pass with PSNR rounded to three decimal places and SSIM to five.
5. Alternate the starting renderer for each scene. Start separate processes per pair and warm each up once. Use [gpu_bench](../../../crates/neoblender-render/examples/gpu_bench.rs) `still --with-png` and [Cycles](../../../bench/cycles_gpu_bench.py) `warm_with_png_ms` through the PNG write. Retrace every image. Take the median of three timed renders at 1080p and one timed render at 4K. Exclude the wait for a GPU slot.
6. Run a fixed Metal Performance Shaders probe before and after each pair. Each command runs two 1536 × 1536 FP32 matrix products. Warm up 32 commands, then time 128 in groups of eight by wall clock. Drop both legs if either probe exceeds 110% of the fastest probe in the batch. Recheck earlier pairs if the fastest changes. Keep all eligible pairs until seven per scene or 40 minutes overall. Never trim by render time.

We retained 91 of 92 attempts. The fastest probe was 128.729 ms and the cutoff was 141.602 ms. The time columns are individual medians. Speed is the median of paired Cycles / NeoBlender ratios and can differ from the ratio of those medians. A win requires a quality match, stable timings and a ratio above 1. Close calls can change under other loads.
