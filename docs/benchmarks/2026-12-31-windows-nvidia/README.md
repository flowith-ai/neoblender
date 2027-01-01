# NeoBlender and Cycles 5.3.0 on a Windows laptop

> For preset worlds, the original quality matches used slightly darker Cycles references. [See the retest with identical lighting and five additional seeds](EXR.md).

[中文](README.zh-CN.md) · [Build on Windows](../../NVIDIA.md#windows) · [Blackwell protocol](../2026-12-28-nvidia/README.md)

> **Historical baseline d7b5a302.** All numbers on this page predate the fix for false self-shadowing on the Relay deck and meter. See the [root cause, new paired measurements and remaining differences](RELAY.md).

At a cap of 64 samples, the warm time through PNG output favored NeoBlender by **4.11× across nine 1080p scenes** and **5.56× across five 4K scenes**. The original six 1080p scenes averaged 4.00×. Equal caps allow different adaptive workloads and different image quality.

Requiring both the PSNR and SSIM of Cycles at 64 samples left **five wins, one slower match and three misses at 1080p**. At 4K there were **two wins, one slower match and two misses**. The last column checks how often the selected cap still passed both metrics with five new pairs of seeds.

## Paired times through PNG

Ratios are Cycles time divided by NeoBlender time. Each cap has a separate warm-up. Take the median of the next five times per process, the median of three paired ratios per scene, then the equally weighted geometric mean across scenes. Each engine's time is a separate median. The retest columns come from three new pairs after selecting the NeoBlender cap. Cycles stays at 64 samples. The averages over matches alone, including the slower arm, were 3.22× and 2.36×. The missing scenes have no matched speed result.

| Scene | NB 64 spp (ms) | Cycles 64 spp (ms) | Ratio at 64 | NB cap | NB / Cycles retest (ms) | Retest ratio | New seeds passing |
|:--|--:|--:|--:|--:|--:|--:|--:|
| 1080p Glass | 289.0 | 1157.8 | 4.04× | 32 | 151.5 / 1160.6 | 7.63× | 4/5 |
| 1080p Caustics | 239.0 | 942.1 | 3.94× | 32 | 127.9 / 936.2 | 7.32× | 5/5 |
| 1080p Turntable | 455.6 | 1635.5 | 3.60× | Miss | — | — | — |
| 1080p Arm | 179.8 | 763.6 | 4.27× | 512 † | 1201.2 / 767.7 | 0.64× | 1/5 |
| 1080p Flange | 170.1 | 764.7 | 4.50× | 128 | 327.8 / 766.3 | 2.34× | 5/5 |
| 1080p Pavilion | 208.3 | 781.3 | 3.74× | Miss | — | — | — |
| 1080p Zephyr | 228.4 | 894.5 | 3.94× | 96 | 300.4 / 907.2 | 3.02× | 5/5 |
| 1080p Amber | 135.3 | 580.6 | 4.29× | 64 | 134.7 / 591.5 | 4.39× | 5/5 |
| 1080p Relay | 209.5 | 1004.1 | 4.80× | Miss | — | — | — |
| 4K Glass | 1170.2 | 5910.6 | 5.05× | 32 | 609.4 / 5855.0 | 9.61× | 5/5 |
| 4K Turntable | 1786.6 | 7798.4 | 4.33× | Miss | — | — | — |
| 4K Arm | 728.9 | 4402.0 | 6.05× | 512 | 4920.5 / 4279.0 | 0.87× | 5/5 |
| 4K Flange | 696.7 | 4391.6 | 6.30× | 256 | 2748.6 / 4307.4 | 1.57× | 5/5 |
| 4K Relay | 838.5 | 5320.3 | 6.37× | Miss | — | — | — |

† The 1080p arm tied at five SSIM decimals. It missed the unrounded target by 0.000000023 in the sweep and passed two of three retests at full precision. At 512 samples the pavilion still scored 0.99583852 versus 0.99584577. Turntable and Relay missed at both resolutions.

## Image quality at 64 samples

Each pair is NeoBlender / Cycles. PSNR and SSIM use the first timed pair of 8-bit AgX frames and the same unfiltered Cycles reference. For each pixel and channel, compute the sample variance across five new seeds. Noise is the square root of the image-wide average variance. For bias, subtract that average variance divided by five from the squared error of the five-image mean against the reference, clamp at zero and take the square root. These values are in RGB code levels from 0 to 255. The fixed reference has finite sampling error.

| Scene | PSNR dB | SSIM | Noise | Bias vs Cycles ref | NB bias vs own ref |
|:--|--:|--:|--:|--:|--:|
| 1080p Glass | 47.635 / 47.167 | 0.98733 / 0.98498 | 0.387 / 0.625 | 0.985 / 0.916 | 0.941 |
| 1080p Caustics | 46.571 / 45.751 | 0.98358 / 0.97971 | 0.360 / 0.725 | 1.140 / 1.108 | 1.129 |
| 1080p Turntable | 33.136 / 42.873 | 0.98147 / 0.97931 | 0.816 / 1.436 | 5.578 / 1.171 | 1.126 |
| 1080p Arm | 53.143 / 53.861 | 0.99772 / 0.99793 | 0.319 / 0.303 | 0.464 / 0.414 | 0.464 |
| 1080p Flange | 52.908 / 53.526 | 0.99788 / 0.99774 | 0.336 / 0.381 | 0.468 / 0.374 | 0.481 |
| 1080p Pavilion | 50.463 / 51.544 | 0.99519 / 0.99585 | 0.447 / 0.417 | 0.619 / 0.529 | 0.545 |
| 1080p Zephyr | 41.575 / 41.623 | 0.99238 / 0.9926 | 1.901 / 1.873 | 0.992 / 0.975 | 0.988 |
| 1080p Amber | 47.733 / 47.043 | 0.99711 / 0.99684 | 0.916 / 1.010 | 0.518 / 0.495 | 0.502 |
| 1080p Relay | 26.554 / 44.83 | 0.96907 / 0.98582 | 0.906 / 0.904 | 11.959 / 1.143 | 1.374 |
| 4K Glass | 47.984 / 47.727 | 0.98725 / 0.9852 | 0.297 / 0.529 | 0.973 / 0.901 | 0.927 |
| 4K Turntable | 33.205 / 44.211 | 0.98372 / 0.98059 | 0.609 / 1.156 | 5.550 / 1.048 | 1.015 |
| 4K Arm | 53.875 / 55.045 | 0.998 / 0.9981 | 0.239 / 0.226 | 0.456 / 0.390 | 0.453 |
| 4K Flange | 53.763 / 54.609 | 0.998 / 0.99772 | 0.257 / 0.311 | 0.454 / 0.359 | 0.467 |
| 4K Relay | 26.573 / 46.318 | 0.97049 / 0.98609 | 0.632 / 0.608 | 11.948 / 1.071 | 1.332 |

The largest persistent differences were at the bottom of the glass bottle on the turntable and across Relay's dark deck. The two engines' unfiltered 2,048-sample 1080p references still differed by 33.214 dB PSNR for the turntable and 26.540 dB for Relay. Whole-image scores cannot guarantee local agreement.

## Full still suite

Times in milliseconds. Read each 1080p cell in order of 12, 64 and 128 samples, and each 4K cell at 16 and 64. The independent [still sweep](../../../bench/nvidia_stills.py) ends at display pixels. Only the paired columns include PNG and determine ratios.

| Scene | NB render only | Paired NB | Paired Cycles | Ratios |
|:--|--:|--:|--:|--:|
| 1080p Glass | 65.1 / 279.1 / 546.0 | 70.0 / 289.0 / 558.8 | 321.1 / 1157.8 / 2224.8 | 4.58× / 4.04× / 4.02× |
| 1080p Caustics | 56.2 / 232.4 / 452.1 | 61.3 / 239.0 / 459.8 | 273.4 / 942.1 / 1740.5 | 4.45× / 3.94× / 3.79× |
| 1080p Turntable | 93.2 / 446.0 / 874.5 | 100.9 / 455.6 / 892.7 | 432.1 / 1635.5 / 3148.2 | 4.28× / 3.60× / 3.53× |
| 1080p Arm | 41.9 / 175.5 / 345.2 | 46.5 / 179.8 / 349.3 | 244.5 / 763.6 / 1440.0 | 5.26× / 4.27× / 4.15× |
| 1080p Flange | 41.1 / 165.0 / 322.5 | 49.4 / 170.1 / 330.3 | 239.2 / 764.7 / 1450.2 | 4.81× / 4.50× / 4.39× |
| 1080p Pavilion | 46.4 / 201.1 / 382.2 | 52.4 / 208.3 / 388.9 | 248.0 / 781.3 / 1438.9 | 4.73× / 3.74× / 3.70× |
| 1080p Zephyr | 53.3 / 222.2 / 331.5 | 58.5 / 228.4 / 339.6 | 263.5 / 894.5 / 1513.0 | 4.49× / 3.94× / 4.47× |
| 1080p Amber | 36.2 / 129.1 / 198.0 | 41.1 / 135.3 / 204.0 | 203.9 / 580.6 / 903.2 | 4.96× / 4.29× / 4.43× |
| 1080p Relay | 49.2 / 202.6 / 388.5 | 55.5 / 209.5 / 396.9 | 290.1 / 1004.1 / 1887.6 | 5.21× / 4.80× / 4.75× |
| 4K Glass | 331.2 / 1164.1 | 339.7 / 1170.2 | 2782.4 / 5910.6 | 8.22× / 5.05× |
| 4K Turntable | 498.9 / 1770.5 | 510.5 / 1786.6 | 3358.8 / 7798.4 | 6.57× / 4.33× |
| 4K Arm | 211.9 / 724.7 | 218.4 / 728.9 | 2422.4 / 4402.0 | 11.09× / 6.05× |
| 4K Flange | 204.8 / 685.8 | 214.0 / 696.7 | 2351.1 / 4391.6 | 11.08× / 6.30× |
| 4K Relay | 241.6 / 830.7 | 251.7 / 838.5 | 2654.1 / 5320.3 | 10.59× / 6.37× |

## Startup, resident requests and animation

1080p, 12 samples. Cold trials give each process an empty OPTIX_CACHE_PATH and preserve all other caches. Cold and new-process times include startup, a PNG and exit. Resident trials time a local MCP request through its response and a persistent Blender render through its PNG. The CLI daemon relies on Unix sockets, descriptor passing and peer identity checks. The Windows MCP stdio path reused GPU state and produced byte-identical output to the native benchmark in all three scenes.

Animation times cover the entire process, including all 61 PNG files. Temporal filtering toggles on the NeoBlender side only. All 976 frames across 16 sequences stayed in the OptiX session. This is an equal-cap animation comparison without a quality gate. Cold, new-process and animation trials omit the Cycles benchmark's auxiliary second write for estimating encode time.

| Mode and scene | Pairs | NB ms | Cycles ms | Ratio | Range |
|:--|--:|--:|--:|--:|--:|
| Cold, filter on · Glass | 4 | 1377.9 | 2415.2 | 1.74× | 1.68–2.01 |
| Cold, filter on · Turntable | 4 | 1496.0 | 2392.2 | 1.60× | 1.43–1.71 |
| Cold, filter on · Arm | 4 | 1472.4 | 2314.0 | 1.55× | 1.43–1.66 |
| Cold, filter off · Glass | 4 | 581.3 | 2211.4 | 3.84× | 3.63–4.46 |
| Cold, filter off · Turntable | 4 | 659.2 | 2300.8 | 3.47× | 3.23–3.55 |
| Cold, filter off · Arm | 4 | 561.6 | 2313.1 | 4.17× | 3.73–4.46 |
| New process, populated cache · Glass | 4 | 439.3 | 1638.2 | 3.74× | 3.68–3.80 |
| New process, populated cache · Turntable | 4 | 477.6 | 1764.9 | 3.76× | 2.04–4.41 |
| New process, populated cache · Arm | 4 | 415.2 | 1674.8 | 4.03× | 3.73–4.62 |
| MCP request · Glass | 3 | 71.5 | 316.0 | 4.41× | 4.40–4.47 |
| MCP request · Turntable | 3 | 101.9 | 426.4 | 4.18× | 4.14–4.22 |
| MCP request · Arm | 3 | 47.7 | 244.6 | 5.17× | 4.99–5.19 |
| Animation, temporal off · Turntable | 4 | 6796.9 | 27560.9 | 4.09× | 3.99–4.13 |
| Animation, temporal off · Arm | 4 | 3325.4 | 16892.5 | 5.08× | 4.84–5.32 |
| Animation, temporal on · Turntable | 4 | 6847.3 | 27732.1 | 4.05× | 4.01–4.09 |
| Animation, temporal on · Arm | 4 | 3365.0 | 16984.0 | 5.05× | 4.90–5.21 |

## Memory and load

Three consecutive 4K passes at 16 and 64 samples reached 4,484 MiB of dedicated process memory and 5,555 MiB of board use for NeoBlender. At 64 samples the third pass took 0.61% longer than the first across scenes. Glass took 2.62% longer and the other four changed by less than 0.5% each. Extending the sweep to 512 samples raised the peaks to 4,652 and 5,723 MiB. Cycles peaked at 4,088 MiB of dedicated process memory. Shared allocations peaked at 98 MiB for both engines at both resolutions. No OOM, obvious spill or thermal slowdown flags appeared during these runs. Power caps were frequently active.

| Batch | CPU % | Other CPU % | GPU % | Busy °C | Busy W | Busy MHz | Peak MiB |
|:--|--:|--:|--:|--:|--:|--:|--:|
| 1080p Equal cap NB | 6.8 | 2.2 | 97.0 | 63.0 | 173.3 | 2115.0 | 3872 |
| 1080p Equal cap Cycles | 6.5 | 2.1 | 89.0 | 63.0 | 146.4 | 2580.0 | 2532 |
| 1080p Retest NB | 6.4 | 2.1 | 88.0 | 60.5 | 119.1 | 2148.5 | 3620 |
| 1080p Retest Cycles | 7.0 | 2.8 | 86.0 | 60.5 | 144.4 | 2628.5 | 2532 |
| 4K Equal cap NB | 5.9 | 3.0 | 99.0 | 62.0 | 173.1 | 2130.0 | 4484 |
| 4K Equal cap Cycles | 8.8 | 3.1 | 67.0 | 60.0 | 135.4 | 2602.0 | 4088 |
| 4K Retest NB | 9.3 | 6.3 | 99.0 | 63.0 | 170.3 | 2092.0 | 4646 |
| 4K Retest Cycles | 12.0 | 7.1 | 87.0 | 62.0 | 135.5 | 2595.0 | 4088 |

Load entries use medians of per-process medians. Other CPU estimates system utilization excluding the measured process. Busy samples require more than 500 MiB of dedicated process memory and at least 80% GPU utilization. Windows GPU Process Memory counters were matched by PID and adapter LUID. NVML supplied board readings. The 80 ms target interval may miss short peaks.

## Reproduction notes

- December 30–31, 2026. Windows 11 x64, Core Ultra 9 275HX, 64 GiB, GeForce RTX 5090 Laptop GPU, 24,463 MiB, driver 592.02, active limit 175 W. AC power, balanced mode, hybrid display. Normal interactive workload, with no concurrent builds or other benchmarks.
- [d7b5a302](https://github.com/flowith-ai/neoblender/commit/d7b5a3027e702f8b11ce35fd2bb08685e9d95b3e), release with CUDA, Toolkit 13.1.1, OptiX 9 headers, Rust 1.101, MSVC 19.44. No installation smoke times are included. Both engines used one GPU, OptiX tracing and denoising, AgX, adaptive threshold 0.01 and automatic minimum samples. Blender used the exported scene, persistent data, zero dithering and zero PNG compression.
- Follow the [original commands](../2026-12-28-nvidia/README.md#reproduce) for the build and use the current binary alone for the still sweep. Call nvidia, cycles and png_report from [nvidia_vs_cycles.py](../../../bench/nvidia_vs_cycles.py). Extend the six scenes with Zephyr, Amber and Relay. At 4K use glass, turntable, arm, flange and Relay. Run the engines consecutively for each scene, reversing their order by scene and trial. Compare warm_with_png_ms directly, excluding launch, initial parsing and export. Each renderer retains its own synchronization and encoding costs.
- Sweep NeoBlender at 12, 32, 64, 96, 128, 256 and 512 samples against Cycles at 64. Use the fastest measured cap reaching both PSNR rounded to three decimals and SSIM to five, with no interpolation. Use a 2,048-sample Cycles reference at each resolution with adaptive sampling and denoising off. Use seeds 42 for NeoBlender, 0 for Cycles and 43601 for NeoBlender's own unfiltered reference. Separately compare unrounded scores at fixed selected caps on paired seeds 71, 1709, 8753, 26267 and 32437.
