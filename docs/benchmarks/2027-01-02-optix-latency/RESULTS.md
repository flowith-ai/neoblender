# Windows OptiX project renders at 256 samples

**304.11 → 266.04 s total (12.5% saved). Cycles took 115.19 s, so the new total is still 2.31× Cycles.** 7/8 passed both error checks. 1/8 finished within the Cycles time in the first eight-scene run (Fishy Cat). The error limit was exceeded on Classroom.

Fishy Cat finished within Cycles time 3/3 times and BMW27 0/3 times at each writer's normal settings. With both PNG writers capped at 25 the new total was 1.35× Cycles for Fishy Cat and 1.99× for BMW27. The write-time advantage does not establish renderer parity.

## End-to-end seconds

| Scene | #119 s | #124 s | Cycles s | Old / Cycles | New / Cycles | New − Cycles s | Saved vs #119 |
|---|---:|---:|---:|---:|---:|---:|---:|
| BMW27 | 14.74 | 9.47 | 8.76 | 1.682× | 1.081× | +0.71 | +35.7% |
| Classroom | 25.71 | 21.63 | 9.17 | 2.804× | 2.359× | +12.46 | +15.9% |
| Monster | 22.91 | 21.10 | 7.43 | 3.084× | 2.841× | +13.68 | +7.9% |
| Fishy Cat | 28.41 | 17.23 | 18.06 | 1.573× | 0.954× | -0.83 | +39.3% |
| Pavillon | 28.27 | 16.48 | 9.02 | 3.134× | 1.826× | +7.45 | +41.7% |
| Koro | 19.73 | 19.77 | 11.32 | 1.743× | 1.746× | +8.45 | -0.2% |
| Junkshop | 56.40 | 56.15 | 15.09 | 3.738× | 3.722× | +41.06 | +0.5% |
| Barbershop | 107.94 | 104.21 | 36.33 | 2.971× | 2.868× | +67.88 | +3.5% |
| **Total** | 304.11 | 266.04 | 115.19 | 2.640× | 2.310× | +150.85 | +12.5% |

Ratios divide elapsed process time by Cycles time. Values below one are faster. Totals divide sums of seconds. Each scene appears once here. Treat sub-2% differences as inconclusive.

## Closest two projects

A is #119, B is #124, C is Cycles with saved compression and D is Cycles with the same PNG cap of 25 as B. The three-run medians include the first eight-scene run. The matched PNG ratios use B and D in rounds 2 and 3 only, with relative order reversed. Ratios divide medians. Repeats differed from the first decoded RGBA image by up to 0 pixels on NeoBlender and 90 on Cycles. Quality decisions use the original paired set throughout.

| Scene | #119 | #124 | Cycles | Ratio | At parity | Matched PNG B / D | Matched ratio |
|---|---:|---:|---:|---:|---:|---:|---:|
| BMW27 | 14.742 | 9.473 | 8.763 | 1.081× | 0/3 | 9.507 / 4.784 | 1.987× |
| Fishy Cat | 28.661 | 16.937 | 17.624 | 0.961× | 3/3 | 16.892 / 12.486 | 1.353× |

| Scene | Round | Order | A | B | C | D |
|---|---:|---:|---:|---:|---:|---:|
| BMW27 | 1 | CBA | 14.742 | 9.473 | 8.763 | — |
| BMW27 | 2 | ACDB | 14.743 | 9.455 | 8.746 | 4.770 |
| BMW27 | 3 | BDAC | 14.659 | 9.559 | 9.556 | 4.798 |
| Fishy Cat | 1 | BAC | 28.406 | 17.232 | 18.063 | — |
| Fishy Cat | 2 | ACDB | 29.362 | 16.846 | 17.624 | 12.336 |
| Fishy Cat | 3 | CBDA | 28.661 | 16.937 | 17.504 | 12.636 |

## Image error against Cycles

| Scene | Mean RGB MAE | #119 max | New at old max | #124 max | Worst origins | Both pass |
|---|---:|---:|---:|---:|---:|---:|
| BMW27 | 2.290024 → 2.283473 | 54.41667 | 52.96224 | 52.96224 | (1064, 627) → (1064, 627) | yes |
| Classroom | 5.726898 → 5.726914 | 43.84375 | 43.84375 | 43.84375 | (261, 286) → (261, 286) | no |
| Monster | 5.724420 → 5.724420 | 19.10156 | 19.10156 | 19.10156 | (331, 914) → (331, 914) | yes |
| Fishy Cat | 3.182239 → 2.432925 | 30.07812 | 6.60807 | 18.30599 | (1132, 647) → (1773, 621) | yes |
| Pavillon | 3.117700 → 3.057015 | 39.69010 | 39.40885 | 39.44661 | (1310, 427) → (1310, 425) | yes |
| Koro | 2.346589 → 2.344551 | 36.14193 | 36.14193 | 36.14193 | (190, 234) → (190, 234) | yes |
| Junkshop | 3.240082 → 3.240082 | 58.73047 | 58.73047 | 58.73047 | (1142, 582) → (1142, 582) | yes |
| Barbershop | 8.080735 → 6.877816 | 61.97526 | 60.59505 | 60.62760 | (512, 625) → (512, 624) | yes |

### Classroom control

The independent end-to-end runs increased Classroom mean error by 0.000016075. This remains a failure even though the worst error is unchanged. Separately, the two renderer libraries produced byte-identical linear films on a single frozen set of evaluated inputs. We compiled the same small caller against each revision of `neoblender_render::optix_project::render`, checked the two executable hashes were different, ran 256 samples with seed 1, and verified the inputs did not change. This control is outside the timed set. The source of the variation across independent processes is unresolved.

## Image checks

- Fishy Cat's direct diffuse pass was close to Cycles. Indirect specular contributions after a diffuse event ignored disabled caustics. Apply the camera switches before lobe selection and keep the fused path consistent. Signed bias moved from +15.45 → +0.36 on the 128×128 muzzle and +15.50 → +0.20 on the chin.
- Barbershop's common-normal Diffuse/GGX pair lost its diffuse roughness. Apply an energy-preserving Oren–Nayar correction to direct and sampled directions with the same cosine proposal. With both caustics disabled, regularize indirect glass with the saved Filter Glossy value and minimum path PDF. Mean bias moved from +3.45 → +0.52 across the image and +6.87 → -2.24 on the ceiling. Correcting diffuse alone made the worst bottle window worse. The final comparison searches again for the worst window.
- In Pavillon, keep the transparent-vs-surface split. Weight perfect mirrors within a mixture by reflected energy and compensate throughput. This reduces the impact of clamping on rare bright branches. The analytic test reverses two tinted mirror leaves in front of a red card under a blue world. The yellow reflection at (1023, 490) has MAE 25.65 → 9.67.

| Region | Origin and extent | Signed mean RGB bias | RGB MAE |
|---|---:|---:|---:|
| Fishy Cat / nose | (1185, 641) 16×16 | +22.807 → +0.328 | 22.807 → 5.279 |
| Fishy Cat / muzzle | (1121, 577) 128×128 | +15.453 → +0.365 | 16.395 → 5.403 |
| Fishy Cat / muzzle wide | (1089, 545) 192×192 | +12.038 → -0.452 | 13.535 → 5.218 |
| Fishy Cat / chin | (1110, 672) 150×80 | +15.502 → +0.198 | 16.089 → 5.491 |
| Fishy Cat / eye | (970, 517) 132×151 | -1.583 → -3.049 | 6.261 → 5.827 |
| Barbershop / room | (0, 0) 2578×1080 | +3.446 → +0.522 | 8.081 → 6.878 |
| Barbershop / ceiling material | (0, 0) 2578×258 | +6.869 → -2.241 | 9.781 → 7.286 |
| Barbershop / top strip | (0, 0) 2578×210 | +5.183 → +0.025 | 9.026 → 7.118 |
| Barbershop / glass bottles | (512, 625) 16×16 | -51.621 → -48.863 | 61.975 → 60.595 |
| Barbershop / cabinet | (0, 330) 420×230 | +1.867 → +0.383 | 8.837 → 8.669 |
| Barbershop / air | (1090, 216) 412×314 | +4.242 → +1.580 | 7.517 → 5.670 |
| Pavillon / yellow | (1023, 490) 16×16 | -24.813 → -6.361 | 25.654 → 9.671 |
| Pavillon / glass | (959, 426) 128×128 | -1.585 → +0.780 | 8.102 → 7.310 |
| Classroom / edge | (0, 937) 224×120 | -1.359 → -1.359 | 7.838 → 7.838 |
| Junkshop / floor | (0, 975) 300×25 | +5.561 → +5.561 | 8.912 → 8.912 |
| Koro / fur | (222, 95) 264×239 | +1.316 → +1.285 | 2.955 → 2.934 |

These are display-referred RGB code values. Passing both checks does not guarantee improvement in every crop. This remains a preview. Standalone diffuse and other unfused cases retain the old approximation. Partial caustic combinations, mixed Principled materials and general volume transport can still differ from Cycles.

## Where the time went

Aggregate trace fell from 171.55 to 141.57 s (17.5% saved). Finish fell from 20.73 to 7.83 s. Pairs below are A → B, in seconds. Setup includes compilation, upload and acceleration structures. Startup, readback and orchestration also count toward the end-to-end result.

| Scene | Capture | Setup | Trace | Finish | New trace − Cycles total |
|---|---:|---:|---:|---:|---:|
| BMW27 | 1.27 → 1.16 | 0.32 → 0.33 | 9.20 → 6.91 | 3.72 → 0.89 | -1.86 |
| Classroom | 2.25 → 2.26 | 0.58 → 0.54 | 20.78 → 18.03 | 1.85 → 0.56 | +8.86 |
| Monster | 9.02 → 9.51 | 0.86 → 0.97 | 11.82 → 9.91 | 0.96 → 0.49 | +2.48 |
| Fishy Cat | 5.64 → 6.04 | 0.53 → 0.59 | 14.26 → 9.74 | 7.71 → 0.60 | -8.32 |
| Pavillon | 2.57 → 2.55 | 0.31 → 0.31 | 23.48 → 12.87 | 1.72 → 0.55 | +3.84 |
| Koro | 4.01 → 4.03 | 0.38 → 0.35 | 14.85 → 14.95 | 0.35 → 0.29 | +3.63 |
| Junkshop | 30.48 → 31.74 | 5.41 → 5.43 | 18.40 → 16.73 | 1.30 → 1.30 | +1.64 |
| Barbershop | 41.99 → 44.61 | 3.42 → 3.30 | 58.76 → 52.44 | 3.12 → 3.16 | +16.11 |

### PNG cost

Replay each 256-sample film in one Blender writer process. Report median save times from two trials per level. Then change only the Windows writer cap in separate CLI runs, AB for Fishy Cat and BA for BMW27. Both experiments yielded identical decoded RGBA. The larger PNGs trade disk space for write time. Lower saved compression settings remain in effect.

| Scene | Compression | Save s | Writer-only finish s | PNG size change |
|---|---:|---:|---:|---:|
| BMW27 | 90 → 25 | 2.782 → 0.181 | 4.145 → 1.014 | +12.69% |
| Fishy Cat | 100 → 25 | 6.371 → 0.198 | 8.325 → 0.549 | +16.69% |

### Rays and scheduler

| #119 | Rays | Shadow | Lamp draws | Mesh draws | Reorders | µs / reorder | SER share | On → off s |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| BMW27 | 3.760 | 1.318 | 0.000 | 1.752 | 2.442 | 164.1 | 45.2% | 0.442 → 0.527 |
| Fishy Cat | 3.640 | 0.838 | 0.904 | 0.904 | 2.802 | 137.1 | 43.7% | 0.666 → 1.054 |
| Pavillon | 6.669 | 3.695 | 2.028 | 2.028 | 2.974 | 330.6 | 45.8% | 1.102 → 1.877 |
| Classroom | 6.506 | 3.562 | 2.817 | 2.817 | 2.944 | 232.1 | 34.3% | 0.977 → 1.667 |
| Barbershop | 7.313 | 3.461 | 2.900 | 2.900 | 3.851 | 341.2 | 33.5% | 2.727 → 5.539 |

| #119 per sample | Camera incl. null | Diffuse | Glossy | Transmit | Shadow queries | Lamp connections | Mesh connections |
|---|---:|---:|---:|---:|---:|---:|---:|
| BMW27 | 1.071 | 0.500 | 0.841 | 0.031 | 1.318 | 0.000 | 1.283 |
| Fishy Cat | 2.002 | 0.615 | 0.161 | 0.024 | 0.838 | 0.477 | 0.353 |
| Pavillon | 1.094 | 0.836 | 0.473 | 0.570 | 3.695 | 1.467 | 1.467 |
| Classroom | 1.001 | 1.725 | 0.207 | 0.011 | 3.562 | 1.483 | 2.074 |
| Barbershop | 1.471 | 1.899 | 0.457 | 0.025 | 3.461 | 1.545 | 1.520 |

Separate 8-spp profiles rotate one path in 32 using the same extracted inputs. Counts include continuations through null surfaces and repeated shadow intersections. Connections are already counted in shadow queries. Draws do not necessarily cast rays. The instrumented and uninstrumented linear films agree byte for byte. Both tables describe #119. The new BMW27 probe also matched the control film, with 3.769 rays and 2.044 reorders per sample. The new Classroom diagnostic kernel returned CUDA 700 both with detailed and reduced counters. We stopped that experiment, so there are no B counters for the other four projects. We did not measure internal Cycles ray counts.

The global device timer around optixReorder includes scheduling and suspension. Warps overlap, so the interval does not represent recoverable wall time. Removing just this call at 12 spp on A produced identical films but increased tracing time on every profiled scene. Lower register caps also failed to yield a consistent gain.

- A drew one lamp and one mesh emitter at every eligible scattering event with both families. Six candle materials in Pavillon disabled emitter sampling. Removing their 47,616 triangles from the direct sampler leaves visible emission intact and avoids splitting the direct clamp with a disabled proposal.
- With distant lamps and emitters, choose one family at equal probability, compensate forward and reciprocal densities and reserve the original downstream random dimensions. Keep separate proposals for local lights mixed with emitters. Always choosing one family increased mean error by 8.38% on Pavillon, 7.77% on Classroom, 5.00% on Barbershop, 6.63% on Monster and 5.99% on Junkshop. We rejected this version.
- Bind five discrete facts covering light proposals, auxiliary film outputs, subsurface walks, camera-visible volume emission and the presence of analytic lights. When there are no analytic lights, misses can bypass shader reordering. OptiX can remove unused code. Scene names and seeds never participate. Classroom and Barbershop retain two direct proposals and repeated shadow intersections. Capture alone exceeds the full Cycles time for Barbershop.

### Pipeline cost

The trade-off is first use of a shader variant. These are preflight processes at height 128 and 1 spp in order, with initially empty caches per program. Total pipeline compilation took 14.11 → 30.44 s. Compiles above 0.3 s rose from 2 to 7. The maximum warm B compile in the timed batch was 0.029 s. Preflight timings do not measure cold 256-spp performance.

| Scene | Warm-up A s | Warm-up B s | Warm-up C s | Compile A → B s |
|---|---:|---:|---:|---:|
| BMW27 | 8.81 | 6.25 | 2.18 | 6.903 → 3.976 |
| Classroom | 3.18 | 7.47 | 1.68 | 0.017 → 4.339 |
| Monster | 9.71 | 14.20 | 2.61 | 0.021 → 4.475 |
| Fishy Cat | 14.00 | 9.59 | 3.31 | 7.059 → 3.105 |
| Pavillon | 3.16 | 6.40 | 1.99 | 0.017 → 3.269 |
| Koro | 4.67 | 4.63 | 3.14 | 0.029 → 0.020 |
| Junkshop | 33.88 | 42.52 | 7.86 | 0.020 → 6.598 |
| Barbershop | 52.92 | 55.84 | 14.00 | 0.042 → 4.657 |

## Remaining gaps

Classroom, Monster, Pavillon, Koro, Junkshop, Barbershop still spend longer tracing than Cycles takes for the entire process. Capture is unchanged. Experiments folding constant emitters, simplifying closures or using a smaller register file did not give a meaningful additional gain. A dynamic per-ray miss test slowed Classroom from about 1.13 to 1.22 s at 16 spp, so only the compile-time lamp predicate remains. Material-masked ceiling pixels are slightly too dark. Fishy Cat's eye region has lower MAE (6.26 → 5.83) but more negative mean bias (-1.58 → -3.05).

Earlier, heavily instrumented diagnostic kernels returned CUDA 700 or 719. Those launches were excluded. The end-to-end timings are from ordinary release binaries. Only separately instrumented launches that matched their uninstrumented linear films are included in the counter tables.

## Scope and reproduction

Windows RTX 5090 Laptop GPU, Blender 5.3.0, eight official projects at height 1080 with the saved aspect ratio. A is [#119](https://github.com/flowith-ai/neoblender/pull/119), built from `08a993dc` (only benchmark documentation changed by `8a548bc6`). B is [#124](https://github.com/flowith-ai/neoblender/pull/124) at `48f17fda`. C is Cycles on the OptiX GPU alone. Seed 1, 256 fixed samples, adaptive sampling and denoising off, saved camera and same view layer on each side. Koro uses frame 7, the other projects frame 1. Compositing on for BMW27 and Koro. Both sides omit the Pavillon compositor. This is a fixed-sample .blend preview comparison. It cannot establish equal-quality speedups for the README.

Build each NeoBlender executable with `cargo build --release --locked -p neoblender-cli --bin neoblender --features cuda`. Use `neoblender render --json INPUT --out OUTPUT --height 1080 --samples 256 --seed 1` with the daemon off. Add `--no-compositor` for Pavillon. Launch Blender with factory startup, auto-exec disabled and three host threads. Set the same frame, view layer, resolution, sampling, camera, saved color management and compositor policy. Write an 8-bit RGBA PNG with dithering off.

Use empty per-engine CUDA, OptiX and Blender directories, then prime each file once at height 128 and one sample. Each measured invocation is a fresh process. Time from launch through PNG save and process exit with no concurrent build, no frame reuse and no skipped renders. Warm order was Koro ABC, Barbershop CBA, Pavillon CAB, Fishy Cat BAC, Classroom ACB, Junkshop BCA, Monster ABC, BMW27 CBA. Only this 24-render set contributes to totals. Extra runs and instrumented profiles are separate.

Score each PNG against the same C image in decoded 8-bit RGB, excluding alpha. Report mean absolute error over channels and pixels and the maximum over every complete 16×16 window, stride one. Compare integer sums before rounding. Both metrics must stay at or below A. Signed bias is mean RGB minus C. Local coordinates are top-left, in pixels. The ceiling mask uses a separate material-index render from the same camera and includes 195,988 pixels in the top 258 rows. No masks affect the two acceptance metrics.
