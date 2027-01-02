# Windows OptiX project rendering · January 1, 2027

**Seven of eight whole-image errors decreased.** The largest changes are the BMW27 headlight, mixed glass and Koro's fur. Monster's clustered white highlights are gone. Fishy Cat's eye remains too dark and its worst block got worse. Classroom's maximum rose slightly. Tracing across eight renders changed by -18.8%. End-to-end time changed by -12.4%. Across the A/B timing pairs, 370 pixels differed, at most 13 levels in any channel. Classroom had 357 (maximum 13), Fishy Cat 1 (maximum 1) and Barbershop 12 (maximum 1). The other five matched exactly. Two runs of A also differed by 424, 1 and 15 pixels respectively, with the same maxima. These differences are within observed repeat variation.

## Image error against Cycles OptiX

[Eight Blender Benchmark projects](https://download.blender.org/release/BlenderBenchmark2.0/scenes/), Windows, RTX 5090 Laptop GPU, Blender 5.3.0. Compare the original project renderer at `c3a6ca86` and the revision at `f34a33a3` to the **same** eight Cycles OptiX PNGs. All use height 1080 at the saved aspect ratio, 256 fixed samples, seed 1, no animated seed, no denoising, no adaptive sampling, 8-bit RGB with the project's color management and no dithering. Koro uses frame 7. The other files use frame 1. The saved compositor is on for BMW27 and Koro. Pavillon uses Combined on both sides to keep the original reference comparable. Its original run lacked the required Depth and Environment inputs. A separate default run on the revision at height 540 and 8 samples used Image, Depth and Environment with compositing enabled.

Compute mean absolute difference over all RGB channels and pixels, in 0–255 levels. Ignore alpha, with no rescaling, cropping, filtering or per-image normalization. For each image slide a 16 × 16 window by **one pixel**, rank by the sum of the 768 absolute differences, then reject windows that overlap any higher-ranked selection. Break ties in row-major order. Coordinates are zero-based top-left pixels. The worst location can move. These are single-seed differences against a finite-sample render, including both noise and bias.

| Scene | Old mean | Now mean | Old worst | Same crop now | New worst |
|:--|--:|--:|--:|--:|--:|
| BMW27 | 3.2739 | 2.3598 | 159.82 | 11.14 | 54.96 |
| Classroom | 7.2343 | 7.1019 | 63.09 | 63.13 | 63.15 |
| Monster | 6.2214 | 5.7267 | 23.89 | 1.59 | 19.10 |
| Fishy Cat | 3.2190 | 3.2209 | 36.43 | 45.39 | 45.58 |
| Pavillon Barcelona | 3.3066 | 3.1503 | 40.68 | 39.78 | 39.78 |
| Koro | 7.3857 | 2.6870 | 72.81 | 14.53 | 41.08 |
| Junkshop | 3.4643 | 3.3607 | 63.03 | 63.02 | 63.02 |
| Barbershop Interior | 9.4495 | 9.4105 | 62.62 | 62.38 | 62.38 |

| Scene | Three worst before | Three worst now |
|:--|--:|--:|
| BMW27 | (1024,608) 159.82 · (932,560) 151.59 · (1008,602) 150.23 | (1064,626) 54.96 · (928,585) 35.95 · (977,606) 35.60 |
| Classroom | (56,995) 63.09 · (40,997) 58.37 · (72,993) 58.37 | (52,996) 63.15 · (68,996) 59.68 · (1657,863) 55.79 |
| Monster | (286,833) 23.89 · (302,834) 23.61 · (596,576) 23.41 | (331,914) 19.10 · (357,913) 19.03 · (307,926) 18.85 |
| Fishy Cat | (1007,593) 36.43 · (1005,577) 34.38 · (1008,561) 32.06 | (1005,581) 45.58 · (1009,597) 44.62 · (1007,563) 44.35 |
| Pavillon Barcelona | (1310,427) 40.68 · (1294,434) 27.13 · (1188,567) 23.13 | (1310,427) 39.78 · (1294,435) 26.70 · (1187,567) 22.25 |
| Koro | (184,127) 72.81 · (197,111) 68.43 · (168,137) 67.58 | (310,184) 41.08 · (190,234) 36.15 · (303,29) 35.49 |
| Junkshop | (185,986) 63.03 · (169,987) 61.39 · (1142,582) 58.51 | (185,986) 63.02 · (169,987) 61.39 · (1142,582) 58.71 |
| Barbershop Interior | (512,625) 62.62 · (101,396) 60.07 · (94,412) 57.93 | (512,625) 62.38 · (101,397) 58.66 · (94,413) 57.51 |

## What changed

- **Monster** uses Metal's camera differential, geometric tangent plane, inverse instance transform, UV Jacobian and PCG cell jitter. The independent Coat Normal defaults to the original surface normal. Applying a base bump to both layers caused the broken highlights. The specular level now affects the dielectric reflection of imported Principled materials.
- **BMW27** uses an equal-index glass layer. Its discrete straight transmission was lost by trying to evaluate a continuous refraction density. The fix includes sharp mirror, refraction and glass events, with discrete hits exempt from competing area-light densities. Transparent sheets and delta events remap the conditional part of the same stratified draw. The headlight in [896,1160) × [531,646) fell from 39.91 to 10.74 MAE. Windshield luminance proxy (mean RGB) standard deviation in [1100,1155) × [328,380) fell from 13.13 to 4.03, against 3.84 in Cycles. The side glass in [1452,1510) × [397,453) fell from 14.48 to 5.84, against 5.62.
- **Koro** uses the legacy Hair BSDF reflection and transmission lobes about the fiber tangent. Mean RGB on the forehead fell from 161.37 to 127.78 (Cycles 123.24). The chest fell from 178.03 to 148.04 (Cycles 143.81). Some excess brightness and differences in strand silhouettes remain.
- **Limitations** include the Fishy Cat corneal highlight, remaining headlight detail, approximate point and area lighting, round curves, procedural textures and volume transport. The [coverage notes](../../blend-optix.md) explain when to inspect warnings or use `--strict`.

## End-to-end timing

The initial breakdown at `7504dd61` spent 368.38 of 519.06 seconds tracing. **A** uses that build with the image fixes. **B** uses `f34a33a3`, with shader execution reordering for secondary rays and dependency masks to skip unrelated nodes when shading shadow rays or sampled lights. A material hash is only a scheduling hint. Neither change alters the number of paths, shader connection indices or sample stream.

The following table uses a fresh paired run only. Each row runs both builds on the same laptop. Order alternates AB, BA, starting with BMW27. Each build starts with its own empty temporary OptiX and CUDA cache and retains it for subsequent scenes. BMW27 is the first mesh pipeline launch and Fishy Cat is the first curve pipeline launch. Both pay compilation costs. Each CLI process evaluates the project from scratch. No simultaneous builds or other test renders. One observation per build per scene. Small changes can be run-to-run variation.

| Scene | Trace (s) | Trace Δ | Wall (s) | Wall Δ |
|:--|--:|--:|--:|--:|
| BMW27 | 12.95 → 13.05 | +0.8% | 24.06 → 25.97 | +8.0% |
| Classroom | 39.47 → 29.82 | -24.4% | 44.36 → 34.64 | -21.9% |
| Monster | 25.01 → 17.11 | -31.6% | 36.16 → 28.85 | -20.2% |
| Fishy Cat | 21.76 → 20.99 | -3.6% | 44.35 → 45.60 | +2.8% |
| Pavillon Barcelona | 47.95 → 35.42 | -26.1% | 52.66 → 40.09 | -23.9% |
| Koro | 50.84 → 51.27 | +0.9% | 56.76 → 59.76 | +5.3% |
| Junkshop | 32.03 → 25.73 | -19.7% | 68.88 → 60.99 | -11.5% |
| Barbershop Interior | 138.28 → 105.79 | -23.5% | 204.93 → 170.33 | -16.9% |
| Total | 368.30 → 299.19 | -18.8% | 532.15 → 466.23 | -12.4% |

All intervals in seconds. The clock starts before the CLI process and stops after PNG publication and process exit. A synchronous launcher records entry into Blender Python just before the capture script. Export includes project loading, evaluation, serialization and capture-process shutdown. The bridge covers the other native work, including snapshot validation, device setup, uploads, readback and film writing. Compile includes OptiX module and pipeline creation. AS covers local geometry and the instance acceleration structure. Trace covers the synchronized launch loop. Finish is the remaining wall time, including CLI overhead, unhidden color management, compositor, PNG and cleanup. An overlapping preload is counted once. NVML sampled whole-device memory about every 20 ms. Peaks include other applications and can miss shorter allocations.

| Scene | Start | Export | Bridge | Compile | AS | Trace | Finish | Total | Peak MiB |
|:--|--:|--:|--:|--:|--:|--:|--:|--:|--:|
| BMW27 A | 0.296 | 0.957 | 0.378 | 5.751 | 0.018 | 12.951 | 3.706 | 24.058 | 2407 |
| BMW27 B | 0.280 | 0.968 | 0.425 | 7.135 | 0.032 | 13.054 | 4.079 | 25.973 | 2543 |
| Classroom A | 0.286 | 2.059 | 0.543 | 0.016 | 0.059 | 39.475 | 1.918 | 44.355 | 2605 |
| Classroom B | 0.282 | 2.063 | 0.550 | 0.017 | 0.059 | 29.824 | 1.845 | 34.640 | 2741 |
| Monster A | 0.281 | 8.526 | 0.869 | 0.017 | 0.023 | 25.012 | 1.436 | 36.164 | 2903 |
| Monster B | 0.281 | 9.129 | 0.783 | 0.018 | 0.022 | 17.109 | 1.507 | 28.850 | 3039 |
| Fishy Cat A | 0.284 | 5.982 | 0.593 | 8.485 | 0.242 | 21.760 | 7.000 | 44.347 | 4557 |
| Fishy Cat B | 0.285 | 5.623 | 0.660 | 9.629 | 0.203 | 20.986 | 8.210 | 45.597 | 4557 |
| Pavillon Barcelona A | 0.280 | 2.322 | 0.349 | 0.015 | 0.025 | 47.954 | 1.711 | 52.656 | 2377 |
| Pavillon Barcelona B | 0.281 | 2.336 | 0.333 | 0.017 | 0.026 | 35.425 | 1.669 | 40.086 | 2513 |
| Koro A | 0.283 | 3.980 | 0.290 | 0.015 | 0.060 | 50.836 | 1.293 | 56.756 | 2777 |
| Koro B | 1.666 | 5.156 | 0.320 | 0.018 | 0.061 | 51.268 | 1.276 | 59.765 | 2917 |
| Junkshop A | 0.280 | 29.816 | 4.416 | 0.022 | 0.096 | 32.031 | 2.221 | 68.883 | 7521 |
| Junkshop B | 0.298 | 28.730 | 4.027 | 0.037 | 0.093 | 25.728 | 2.074 | 60.988 | 7521 |
| Barbershop Interior A | 0.284 | 59.078 | 3.463 | 0.017 | 0.343 | 138.279 | 3.469 | 204.934 | 5341 |
| Barbershop Interior B | 0.284 | 57.280 | 3.083 | 0.028 | 0.343 | 105.791 | 3.522 | 170.330 | 5481 |

Reproduce with the [build and run instructions](../../blend-optix.md) and `--samples 256 --seed 1 --height 1080 --json`. Add `--no-compositor` for Pavillon. Read `artifacts[0].details.optix.seconds` in the JSON report. This benchmark is separate from the native scene equal-quality tests.
