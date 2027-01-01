# Relay meter ticks and paired Windows retest

> For preset worlds, the original quality matches used slightly darker Cycles references. [See the retest with identical lighting and five additional seeds](EXR.md).

[中文](RELAY.zh-CN.md) · [Original d7b5a302 results](README.md)

**All 24 meter ticks are visible again.** This run compares [main 6ffa9a9a](https://github.com/flowith-ai/neoblender/commit/6ffa9a9a2a849344be906df348932e2f0e7ef94d), [fix 5d858a4f](https://github.com/flowith-ai/neoblender/pull/82) and Cycles 5.3.0. The geometry, exposure, sampler and quality thresholds are unchanged. Every measurement below comes from the new run.

| Resolution | Fix vs main at 64 | Fix vs Cycles at 64 | Matched and faster | Mean speedup across matches |
|:--|--:|--:|--:|--:|
| 1080p | 1.0056× | 4.17× | 6/9 | 3.41× (7) |
| 4K | 1.0090× | 5.55× | 3/5 | 2.77× (4) |

At 64 samples the glass scene was slower than main in all three rounds at both resolutions, taking 1.8% longer at 1080p and 3.6% longer at 4K. In the 4K glass scene at 64 samples, tracing and shading rose from 1,128.4 to 1,169.7 ms while denoising held at about 36 ms. Relay tracing and shading fell from 790.3 to 725.7 ms. The matched average includes slower matches and excludes misses.

Without Relay, ratios against main are 0.9961× across the eight remaining 1080p scenes and 0.9912× across the other four at 4K. The independent pairs of selected caps for scenes that matched both before and after give 0.9959× across six at 1080p and 0.9976× across three at 4K. Main missed the Relay target even at 512, so there is no matched speed ratio between main and the fix for Relay.

## Why the markings and deck went dark

Same `09_relay.nb`, frame 0, 1920 × 1080 and 32 samples. The CPU used the CLI with `--device cpu`. Both GPU renderers used OptiX. Values are 8-bit PNG RGB means. For each of 24 marks take four central rows, subtract the mean of both background margins from the brightest column and average the differences.

| Frame 0 | Image mean | Tick contrast |
|:--|--:|--:|
| NeoBlender CPU | 84.42 | 77.49 |
| OptiX 6ffa9a9a | 73.69 | 8.32 |
| OptiX 5d858a4f | 84.21 | 77.13 |
| Cycles | 84.22 | 77.39 |

1. The camera is at z = 265 mm and the ticks rise to z = 0.11 mm. Single-precision cancellation in origin + direction × distance can exceed the normal offset. Shadow and continuation rays then start below the surface and intersect it again. Reconstructing shading and specular guide points from the triangle barycentrics restored the ticks and raised the image mean to 81.16.
2. Grazing rays still hit large source triangles. Under the same angled sun, increasing the side of a 0.12 mm thick panel from 120 to 1,200 mm reduced mean green from 113.4 to 96.6 with barycentrics alone. CPU measured 123 in both cases. A minimum normal offset of three float epsilons times the largest absolute component of either stored edge restored both to 123. Exact contact events bypass this push. Very narrow gaps beside large faces remain a risk if the offset overshoots a neighbour.
3. The new `cuda_distant_camera_does_not_self_shadow_thin_panel` regression measured CPU / OptiX 111.50 / 67.93 on the old shader. The two lighting directions now give 111.50 / 110.95 and 80.95 / 81.00. Windows hardware library tests passed 574 with 0 failures and 24 ignored. Linux shares nb_device.h, nb_pt.cu and the geometry packing code, so the old defect applies there too. No Linux GPU retest was performed.

At 4K and 64 samples with denoising and adaptivity disabled, tick contrast rose from 12.48 to 79.46. With OIDN it rose from 7.88 to 79.22. The 1080p megakernel at 32 samples went from 8.38 to 77.13. These independent controls implicate the shared shader.

## Paired results at 64 samples and at matched quality

The first two pairs are main / fix and fix / Cycles in milliseconds. Each pair warms up and runs independently through PNG output. A ratio above one favors the fix. Only NeoBlender changes its cap for matching. Cycles stays at 64. Dashes mark a miss on at least one metric. The final column checks unrounded scores on fresh seeds.

| Scene | Main / fix | vs main | Fix / Cycles | vs Cycles | Matched cap | Retest ms | Matched speedup | New seeds |
|:--|--:|--:|--:|--:|--:|--:|--:|--:|
| 1080p Glass | 286.5 / 291.7 | 0.9826× | 291.9 / 1,175.2 | 4.04× | 32 | 152.2 / 1,152.9 | 7.58× | 4/5 |
| 1080p Caustics | 237.6 / 238.1 | 0.9964× | 238.2 / 937.7 | 3.96× | 32 | 128.9 / 943.8 | 7.29× | 5/5 |
| 1080p Turntable | 453.8 / 456.2 | 0.9961× | 455.8 / 1,627.0 | 3.55× | — | — | — | — |
| 1080p Arm | 179.9 / 179.1 | 1.0062× | 179.5 / 770.9 | 4.29× | 512 | 1,211.0 / 771.7 | 0.64× | 1/5 |
| 1080p Flange | 169.9 / 170.0 | 0.9995× | 169.7 / 768.0 | 4.53× | 128 | 330.5 / 764.4 | 2.31× | 5/5 |
| 1080p Pavilion | 208.7 / 209.8 | 0.9971× | 209.8 / 791.8 | 3.81× | — | — | — | — |
| 1080p Zephyr | 227.3 / 229.7 | 0.9980× | 230.5 / 910.3 | 3.97× | 96 | 304.3 / 897.3 | 2.96× | 5/5 |
| 1080p Amber | 134.7 / 135.9 | 0.9931× | 135.8 / 595.3 | 4.36× | 64 | 136.1 / 579.6 | 4.26× | 5/5 |
| 1080p Relay | 208.5 / 192.0 | 1.0855× | 191.5 / 1,011.1 | 5.27× | 64 | 192.6 / 1,010.4 | 5.25× | 4/5 |
| 4K Glass | 1,175.4 / 1,217.2 | 0.9657× | 1,181.3 / 5,833.9 | 4.93× | 32 | 617.3 / 5,804.0 | 9.42× | 5/5 |
| 4K Turntable | 1,789.8 / 1,795.3 | 0.9969× | 1,798.0 / 7,696.8 | 4.27× | — | — | — | — |
| 4K Arm | 732.9 / 733.5 | 0.9978× | 733.7 / 4,337.1 | 5.89× | 512 | 4,927.6 / 4,299.3 | 0.87× | 5/5 |
| 4K Flange | 695.8 / 692.9 | 1.0047× | 690.4 / 4,280.0 | 6.20× | 256 | 2,740.6 / 4,250.1 | 1.55× | 5/5 |
| 4K Relay | 839.6 / 775.0 | 1.0838× | 773.1 / 5,254.3 | 6.82× | 96 | 1,140.9 / 5,248.9 | 4.59× | 5/5 |

At 1080p and 64 samples, Relay improved from 26.554 dB and 0.96907 to 44.994 dB and 0.98584. One of five new seeds missed SSIM by about 0.00007. At 4K, Relay improved from 26.573 dB and 0.97049 to 46.317 dB and 0.98604 at 64 samples, just under the Cycles 46.318 dB and 0.98609. At 96 samples it reached 46.628 dB and 0.98641, passing all five fresh seeds. At 1080p the arm tied SSIM at five decimals but fell short by 0.00000030 in screening. At full precision two of the three confirmations and one of the five new seeds passed. The turntable at both resolutions and the 1080p pavilion still missed the target. At 512 the pavilion scored 0.99583844 SSIM against 0.99584641.

## Quality and remaining differences

All bias estimates here use two references. The older d7b5a302 report used one. At 64 samples, the first two columns give PSNR (dB) and SSIM against the common reference. The last three give noise / bias in 8-bit RGB values. Noise is the square root of the mean channel variance across five seeds. Estimate squared bias from the mean product of the five-seed mean image’s residuals to two independent Cycles references. Subtract the residual variance of the mean, clamp at zero and take the square root.

| Scene | Fix dB / SSIM | Cycles dB / SSIM | Main noise / bias | Fix noise / bias | Cycles noise / bias |
|:--|--:|--:|--:|--:|--:|
| 1080p Glass | 47.635 / 0.98733 | 47.167 / 0.98498 | 0.387 / 0.460 | 0.387 / 0.460 | 0.625 / 0.283 |
| 1080p Caustics | 46.572 / 0.98358 | 45.751 / 0.97971 | 0.360 / 0.361 | 0.360 / 0.361 | 0.725 / 0.242 |
| 1080p Turntable | 33.137 / 0.98148 | 42.873 / 0.97931 | 0.816 / 5.504 | 0.814 / 5.505 | 1.436 / 0.743 |
| 1080p Arm | 53.142 / 0.99772 | 53.861 / 0.99793 | 0.319 / 0.362 | 0.319 / 0.362 | 0.303 / 0.294 |
| 1080p Flange | 52.913 / 0.99789 | 53.525 / 0.99774 | 0.336 / 0.363 | 0.336 / 0.363 | 0.381 / 0.229 |
| 1080p Pavilion | 50.461 / 0.99519 | 51.544 / 0.99585 | 0.447 / 0.464 | 0.447 / 0.464 | 0.417 / 0.334 |
| 1080p Zephyr | 41.575 / 0.99238 | 41.622 / 0.99260 | 1.901 / 0.692 | 1.901 / 0.693 | 1.873 / 0.662 |
| 1080p Amber | 47.733 / 0.99711 | 47.044 / 0.99684 | 0.916 / 0.341 | 0.916 / 0.341 | 1.010 / 0.303 |
| 1080p Relay | 44.994 / 0.98584 | 44.831 / 0.98583 | 0.906 / 11.912 | 0.869 / 0.449 | 0.904 / 0.440 |
| 4K Glass | 47.984 / 0.98725 | 47.727 / 0.98520 | 0.297 / 0.436 | 0.296 / 0.436 | 0.529 / 0.235 |
| 4K Turntable | 33.203 / 0.98372 | 44.211 / 0.98059 | 0.609 / 5.478 | 0.609 / 5.477 | 1.156 / 0.536 |
| 4K Arm | 53.875 / 0.99800 | 55.045 / 0.99810 | 0.239 / 0.355 | 0.239 / 0.355 | 0.226 / 0.265 |
| 4K Flange | 53.762 / 0.99800 | 54.608 / 0.99772 | 0.257 / 0.348 | 0.257 / 0.348 | 0.311 / 0.209 |
| 4K Relay | 46.317 / 0.98604 | 46.318 / 0.98609 | 0.632 / 11.904 | 0.599 / 0.344 | 0.608 / 0.318 |

Most of Relay’s gain at 64 samples comes from lower bias. Raising the 4K cap from 64 to 96 on the fix gives noise / bias of 0.599 / 0.344 → 0.533 / 0.305. PSNR and SSIM still determine the match.

### Local checks

Values in each cell are ordered main / fix / Cycles. The 64-sample columns use the paired production renders. The 2,048-sample runs disable denoising and adaptive sampling.

| Resolution | Tick contrast at 64 | Tick contrast at 2,048 | Deck mean at 2,048 | Bottle base mean at 2,048 |
|:--|--:|--:|--:|--:|
| 1080p | 7.95 / 77.84 / 77.59 | 7.86 / 78.56 / 78.45 | 79.91 / 93.50 / 93.49 | 146.11 / 146.11 / 114.73 |
| 4K | 7.60 / 78.60 / 78.45 | 8.03 / 79.26 / 79.17 | 79.92 / 93.50 / 93.49 | 146.46 / 146.46 / 115.12 |

Sample the 24 marks from (1078, 800) to (1771, 810). The deck window spans x = 1750–1799 and y = 400–499. The bottle base uses (835, 552, 236, 144) at 1080p and (1705, 1104, 472, 288) at 4K. Double all other coordinates at 4K.

The turntable glass and plinth share a plane. The existing contact path already reconstructed a triangle point and ordered dielectric crossings. The ordinary-surface fix leaves this discrepancy intact. The earlier [10 µm sensitivity check](../2026-12-28-nvidia/contact.csv) implicates contact handling. Neither model was moved here. The precise Cycles event ordering was not established.

The fine 4K trim streak remains at 64 samples with seed 42. Average each column over y = 238–295, subtract the mean of columns six pixels to either side and take the largest absolute difference over x = 2740–2769. This gives 3.69 / 4.77 / 0.13 levels. The streak was stronger after the fix with this seed. With the same seed at the matched cap of 96 the value fell to 0.54. On the fix the five additional seeds at 64 gave 0.12–0.33, diagnostic OIDN gave 0.47 and 512-sample OptiX gave 0.05. The seed and filter dependence is consistent with residual noise in a defocused region. The precise internal cause is unresolved. All scored images retain OptiX.

The audit also covered the Zephyr dial and badge, Amber dial markings and index, Relay rule, knob markings, screw slots and vents, and the flange bolts. No other comparable loss of a full row of markings was found. The arm and pavilion retain the original thresholds without scene-specific changes.

An additional 18 unmodified scripts were checked outside the timings. At frame zero, 1080p and 64 samples the relay-motion marks recovered too. Across Meridian, the Amber and Zephyr motion scripts, both video10x scripts, dial, panels and the four caustics scenes, the mean absolute RGB change was below 0.017 levels in each image. The remaining checks used 128 samples without adaptive sampling or denoising. The same plane in millimetres and metres (bench/core/precision.nb and precision_m.nb) averaged 130.87 and 159.00 on main. The fixed PNGs are byte-identical at 159.00. The four alpha and physical contact and gap controls in bench/contact each changed by less than 0.00004 levels in mean absolute RGB.

## Conditions and reproduction

Sequential runs on December 31, 2026 on the same Alienware 18 with the RTX 5090 Laptop (24,463 MiB, driver 592.02, 175 W limit, AC power). The table covers three equal-cap rounds. Other CPU estimates system use excluding the measured process. Busy GPU samples require over 500 MiB of dedicated process memory and at least 80% board utilization. Take the median per process, then the group median. Peak memory uses Windows per-process counters.

| Group | Other CPU | GPU | °C | W | MHz | Peak dedicated / shared MiB |
|:--|--:|--:|--:|--:|--:|--:|
| 1080p main A | 2.1% | 99% | 63.0 | 173.0 | 2130 | 3,872 / 98 |
| 1080p fix A | 2.6% | 99% | 63.0 | 173.6 | 2137 | 3,872 / 98 |
| 1080p fix B | 2.1% | 99% | 63.0 | 173.4 | 2145 | 3,872 / 98 |
| 1080p Cycles B | 2.1% | 90% | 62.0 | 145.2 | 2580 | 2,532 / 98 |
| 4K main A | 2.1% | 99% | 63.5 | 172.6 | 2115 | 4,484 / 98 |
| 4K fix A | 2.1% | 99% | 64.0 | 172.1 | 2115 | 4,484 / 98 |
| 4K fix B | 2.1% | 99% | 63.0 | 173.1 | 2130 | 4,484 / 98 |
| 4K Cycles B | 2.1% | 92% | 62.0 | 128.9 | 2602 | 4,088 / 98 |

A pairs main with the fix, then B pairs a fresh process of the fix with Cycles. Reverse each order by scene and round. Warm up once per cap, then take the median of five renders through PNG, the median of three paired ratios and the geometric mean across scenes. Engine times are separate medians. Main and d7b5a302 have identical source trees. The preserved release binary ran again for main. No compilation, competing tests or power mode changes during timing.

Use the nvidia_stills.py scenes and caps and nvidia, cycles and png_report from nvidia_vs_cycles.py. For screening only, warm up once and take one measured image per cap. Choose the fastest tested cap among 12, 32, 64, 96, 128, 256 and 512 reaching the target rounded to three decimals for PSNR and five for SSIM. All reported times come from independent three-round retests. Production seeds are 42 and 0. Reference seeds are 43601 and 60943 on NeoBlender and 0 and 65267 on Cycles. Check the selected cap without retuning on 71, 1709, 8753, 26267 and 32437.

Both sides use OptiX tracing and denoising, AgX and an adaptive threshold of 0.01. Screening and confirmation use the first unfiltered 2,048-sample Cycles reference at each scene and resolution. The second reference is used for noise and bias diagnostics only. The 37 scene and cap combinations over three rounds give 111 main / fix pairs and 111 fix / Cycles pairs. Retesting at selected caps adds 27 and 33 pairs respectively.

At 4K the fix peaked at 4,484 MiB of dedicated process memory in the equal-cap runs, 4,650 MiB in confirmation and 4,652 MiB in screening. Shared allocations peaked at 98 MiB in each group. No apparent spill, allocation failure or thermal slowdown flag was observed. Power limits were frequently active. The target interval of 80 ms may miss short peaks. An NVML query failed after 1080p screening, before the first confirmation process started. Monitoring was reinitialized and confirmation began with the first pair. All counted pairs were complete and adjacent.

## Additional caps and paired timings

<details>
<summary>All 37 equal-cap comparisons</summary>

| Scene | Cap | A Main / fix ms | A speedup | B Fix / Cycles ms | B speedup |
|:--|--:|--:|--:|--:|--:|
| 1080p Glass | 12 | 70.55 / 70.22 | 0.9947× | 69.85 / 312.82 | 4.4786× |
| 1080p Glass | 64 | 286.48 / 291.69 | 0.9826× | 291.91 / 1175.15 | 4.0446× |
| 1080p Glass | 128 | 556.88 / 564.82 | 0.9842× | 564.67 / 2242.11 | 3.9847× |
| 1080p Caustics | 12 | 60.93 / 60.99 | 0.9931× | 61.74 / 266.12 | 4.3589× |
| 1080p Caustics | 64 | 237.59 / 238.12 | 0.9964× | 238.21 / 937.68 | 3.9568× |
| 1080p Caustics | 128 | 460.48 / 462.01 | 0.9967× | 460.63 / 1757.60 | 3.8069× |
| 1080p Turntable | 12 | 101.03 / 101.13 | 0.9989× | 101.87 / 423.90 | 4.1613× |
| 1080p Turntable | 64 | 453.83 / 456.19 | 0.9961× | 455.76 / 1627.01 | 3.5536× |
| 1080p Turntable | 128 | 886.36 / 888.58 | 0.9962× | 889.04 / 3147.61 | 3.5331× |
| 1080p Arm | 12 | 46.27 / 47.12 | 0.9814× | 45.99 / 241.25 | 5.2680× |
| 1080p Arm | 64 | 179.95 / 179.07 | 1.0062× | 179.48 / 770.94 | 4.2866× |
| 1080p Arm | 128 | 351.48 / 349.30 | 1.0090× | 350.64 / 1443.77 | 4.1188× |
| 1080p Flange | 12 | 45.36 / 45.31 | 1.0035× | 45.81 / 230.90 | 5.0409× |
| 1080p Flange | 64 | 169.90 / 169.98 | 0.9995× | 169.68 / 767.95 | 4.5279× |
| 1080p Flange | 128 | 329.77 / 329.18 | 0.9976× | 330.97 / 1478.14 | 4.4747× |
| 1080p Pavilion | 12 | 53.01 / 52.05 | 0.9961× | 51.77 / 249.49 | 4.6648× |
| 1080p Pavilion | 64 | 208.68 / 209.75 | 0.9971× | 209.79 / 791.82 | 3.8077× |
| 1080p Pavilion | 128 | 390.78 / 389.22 | 1.0040× | 392.83 / 1450.47 | 3.6924× |
| 1080p Zephyr | 12 | 58.68 / 58.97 | 0.9942× | 58.68 / 261.08 | 4.4479× |
| 1080p Zephyr | 64 | 227.26 / 229.67 | 0.9980× | 230.50 / 910.27 | 3.9664× |
| 1080p Zephyr | 128 | 339.97 / 344.75 | 0.9861× | 343.22 / 1531.28 | 4.4485× |
| 1080p Amber | 12 | 42.18 / 41.49 | 0.9985× | 42.34 / 198.23 | 4.7284× |
| 1080p Amber | 64 | 134.72 / 135.91 | 0.9931× | 135.77 / 595.34 | 4.3646× |
| 1080p Amber | 128 | 203.43 / 205.58 | 0.9890× | 205.82 / 916.54 | 4.4530× |
| 1080p Relay | 12 | 55.92 / 52.49 | 1.0607× | 52.18 / 282.36 | 5.3781× |
| 1080p Relay | 64 | 208.50 / 191.98 | 1.0855× | 191.47 / 1011.07 | 5.2697× |
| 1080p Relay | 128 | 396.39 / 357.04 | 1.1091× | 358.35 / 1921.66 | 5.3625× |
| 4K Glass | 16 | 338.18 / 340.58 | 0.9929× | 342.10 / 2633.04 | 7.7076× |
| 4K Glass | 64 | 1175.44 / 1217.22 | 0.9657× | 1181.26 / 5833.93 | 4.9349× |
| 4K Turntable | 16 | 509.80 / 513.33 | 0.9923× | 514.38 / 3318.88 | 6.4367× |
| 4K Turntable | 64 | 1789.78 / 1795.26 | 0.9969× | 1797.98 / 7696.79 | 4.2726× |
| 4K Arm | 16 | 219.60 / 219.81 | 0.9992× | 219.09 / 2383.21 | 10.9633× |
| 4K Arm | 64 | 732.90 / 733.49 | 0.9978× | 733.70 / 4337.08 | 5.8946× |
| 4K Flange | 16 | 214.64 / 212.08 | 1.0122× | 212.10 / 2319.76 | 10.9370× |
| 4K Flange | 64 | 695.80 / 692.95 | 1.0047× | 690.36 / 4280.00 | 6.1997× |
| 4K Relay | 16 | 250.30 / 236.92 | 1.0565× | 235.48 / 2804.11 | 11.8986× |
| 4K Relay | 64 | 839.64 / 775.03 | 1.0838× | 773.12 / 5254.31 | 6.8163× |

</details>

<details>
<summary>Nine matches common to both versions</summary>

| Scene | Main / fix cap | Main / fix ms | Speedup | Range across three pairs |
|:--|--:|--:|--:|--:|
| 1080p Glass | 32 / 32 | 150.62 / 151.96 | 0.9913× | 0.9840–0.9942× |
| 1080p Caustics | 32 / 32 | 128.15 / 128.84 | 0.9962× | 0.9786–0.9991× |
| 1080p Arm | 512 / 512 | 1202.29 / 1209.81 | 0.9990× | 0.9938–0.9995× |
| 1080p Flange | 128 / 128 | 328.54 / 328.80 | 1.0022× | 0.9992–1.0032× |
| 1080p Zephyr | 96 / 96 | 301.19 / 305.09 | 0.9894× | 0.9826–0.9928× |
| 1080p Amber | 64 / 64 | 135.12 / 135.60 | 0.9975× | 0.9865–0.9980× |
| 4K Glass | 32 / 32 | 609.73 / 615.98 | 0.9892× | 0.9886–0.9946× |
| 4K Arm | 512 / 512 | 4921.92 / 4924.66 | 0.9994× | 0.9992–1.0009× |
| 4K Flange | 256 / 256 | 2750.44 / 2737.16 | 1.0043× | 1.0041–1.0060× |

</details>
