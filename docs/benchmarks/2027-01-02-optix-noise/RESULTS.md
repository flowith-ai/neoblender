# Windows OptiX project tracing and noise at 256 samples

**Tracing took 141.58 → 129.41 s (-8.6%) and end-to-end time was 259.43 → 252.73 s (-2.6%) across eight projects. Cycles took 104.75 s with the same PNG settings.** This leaves a 2.41× time ratio. Tracing alone exceeded total Cycles time on 6/8 scenes. Both error checks passed on 8/8 fresh exports and 8/8 frozen inputs.

The comparison is against #124. It covers the OptiX preview renderer for Blender projects. All results below use the same renderer behavior for every scene. This is a fixed-sample test, with no claim of equal shading between engines.

## Matched compression

| Scene | Trace A → B (s) | Change | Wall A → B (s) | Change | Cycles wall (s) | Trace B / C | Wall B / C |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| BMW27 | 6.92 → 6.79 | -1.9% | 9.73 → 9.51 | -2.3% | 4.83 | 1.41× | 1.97× |
| Classroom | 18.07 → 18.08 | +0.1% | 21.79 → 21.84 | +0.2% | 8.99 | 2.01× | 2.43× |
| Monster | 9.95 → 9.73 | -2.1% | 20.45 → 21.06 | +3.0% | 7.77 | 1.25× | 2.71× |
| Fishy Cat | 9.77 → 7.49 | -23.3% | 17.03 → 14.92 | -12.4% | 12.69 | 0.59× | 1.18× |
| Pavillon | 12.88 → 13.47 | +4.6% | 16.36 → 17.07 | +4.4% | 7.39 | 1.82× | 2.31× |
| Koro | 14.89 → 9.13 | -38.7% | 19.93 → 14.12 | -29.2% | 11.23 | 0.81× | 1.26× |
| Junkshop | 16.68 → 15.64 | -6.3% | 52.60 → 53.34 | +1.4% | 15.05 | 1.04× | 3.54× |
| Barbershop | 52.43 → 49.08 | -6.4% | 101.54 → 100.87 | -0.7% | 36.81 | 1.33× | 2.74× |
| **Total** | 141.58 → 129.41 | -8.6% | 259.43 → 252.73 | -2.6% | 104.75 | 1.24× | 2.41× |

A is #124, B is the new build and C is Cycles OptiX. All times are seconds. Include process startup, conversion and PNG output in wall time. Treat small differences in a single pair as inconclusive. Pavillon regressed despite identical pixels. The tiled launch and delayed reordering benefit strands more than glass. The order within each scene was Koro ABCD, Pavillon DCBA, Monster BCDA, Classroom ADCB, Barbershop DCBA, Junkshop ABCD, Fishy Cat ADCB and BMW27 BCDA.

## Saved compression

D uses the compression stored in each file. A and B already use their normal setting in the matched test. Compare decoded RGBA for the two Cycles runs as a reproducibility check. Compression is lossless. A fresh Blender evaluation can still produce small pixel differences.

| Scene | Common / saved level | B (s) | Cycles common → saved (s) | B / saved | Changed Cycles pixels |
| --- | ---: | ---: | ---: | ---: | ---: |
| BMW27 | 25 / 90 | 9.51 | 4.83 → 8.96 | 1.06× | 90 |
| Classroom | 25 / 90 | 21.84 | 8.99 → 9.35 | 2.34× | 96 |
| Monster | 25 / 100 | 21.06 | 7.77 → 7.61 | 2.77× | 41 |
| Fishy Cat | 25 / 100 | 14.92 | 12.69 → 18.05 | 0.83× | 95 |
| Pavillon | 25 / 90 | 17.07 | 7.39 → 9.14 | 1.87× | 41 |
| Koro | 25 / 90 | 14.12 | 11.23 → 11.39 | 1.24× | 16 |
| Junkshop | 0 / 0 | 53.34 | 15.05 → 15.28 | 3.49× | 28 |
| Barbershop | 15 / 15 | 100.87 | 36.81 → 36.62 | 2.75× | 416 |
| **Total** | — | 252.73 | 104.75 → 116.40 | 2.17× | 823 |

## Quality against the same Cycles frame

| Scene | Changed pixels | RGB MAE A → B | Worst 16 × 16 A → B | Worst in B (x,y) | Pass |
| --- | ---: | ---: | ---: | ---: | ---: |
| BMW27 | 0 | 2.28347222 → 2.28347222 | 52.962240 → 52.962240 | (1064, 627) | yes |
| Classroom | 8846 | 5.72688272 → 5.66632186 | 43.843750 → 43.204427 | (1651, 211) | yes |
| Monster | 0 | 5.72441987 → 5.72441987 | 19.101562 → 19.101562 | (331, 914) | yes |
| Fishy Cat | 60427 | 2.43292474 → 2.43164466 | 18.305990 → 16.311198 | (1439, 905) | yes |
| Pavillon | 0 | 3.05701501 → 3.05701501 | 39.446615 → 39.446615 | (1310, 425) | yes |
| Koro | 0 | 2.34455663 → 2.34455663 | 36.141927 → 36.141927 | (190, 234) | yes |
| Junkshop | 0 | 3.24008216 → 3.24008216 | 58.730469 → 58.730469 | (1142, 582) | yes |
| Barbershop | 37 | 6.87780843 → 6.87780735 | 60.627604 → 60.627604 | (512, 624) | yes |

Replaying exactly the same evaluated buffers removes Blender re-evaluation as a variable. Only Classroom and Fishy Cat changed in this check. The 37 changed Barbershop pixels from two fresh runs disappeared on replay.

| Scene | Changed pixels | RGB MAE A → B | Worst 16 × 16 A → B | Worst in B (x,y) | Pass |
| --- | ---: | ---: | ---: | ---: | ---: |
| BMW27 | 0 | 2.28347222 → 2.28347222 | 52.962240 → 52.962240 | (1064, 627) | yes |
| Classroom | 8075 | 5.72690602 → 5.66634082 | 43.843750 → 43.204427 | (1651, 211) | yes |
| Monster | 0 | 5.72441987 → 5.72441987 | 19.101562 → 19.101562 | (331, 914) | yes |
| Fishy Cat | 60427 | 2.43292461 → 2.43164466 | 18.305990 → 16.311198 | (1439, 905) | yes |
| Pavillon | 0 | 3.05701501 → 3.05701501 | 39.446615 → 39.446615 | (1310, 425) | yes |
| Koro | 0 | 2.34455663 → 2.34455663 | 36.141927 → 36.141927 | (190, 234) | yes |
| Junkshop | 0 | 3.24008216 → 3.24008216 | 58.730469 → 58.730469 | (1142, 582) | yes |
| Barbershop | 0 | 6.87780723 → 6.87780723 | 60.627604 → 60.627604 | (512, 624) | yes |

In Fishy Cat the 16 × 16 patch starting at (1776, 628) had a mean of 164.72 in A and 180.14 in B against 181.52 in C. Its MAE fell from 17.17 to 6.16. A separate clamped mirror/refraction fixture checks both leaf orders. The other eye at (970, 517), 132 × 151, remains 3.04 levels dark.

In Classroom the old worst window at (261, 286) had a signed error of +43.84. Keeping the camera lamp distribution and matching clamp through ideal interfaces brought this to −1.75. The worst window moved. Neither fix addresses the roughly −2.24 level error on the masked Barbershop ceiling.

## Koro and direct lighting

Koro's 14.89 → 9.13 s trace has one sun and zero emissive triangles. Of 254,374 nearest queries in a sampled eight-spp run, 142,097 missed and 103,134 of 112,277 hits involved curves. Timing intervals attributed 45.1% to nearest traversal, 29.2% to reordering and 23.3% to visibility. Suspended lanes can be hidden by work on other lanes. Disabling all reordering saved only 1.0% in paired 24-sample runs.

In a separate forward/reverse 16-sample test on the same input, changing the lane mapping from scanlines to 8 × 4 tiles reduced mean trace time from 0.950 to 0.826 s. Preserving the tile until an indirect hit reduced it to 0.674 s. The final build also grows the launch height after timing a full sample to reduce tail waits. It preserves the path budget, sample order and film coordinates.

**Rejected single-shadow experiment.** For finite lamps and mesh emitters, evaluate one proposal per family at the hit. Estimate their relative unoccluded contributions using throughput, BSDF, energy, proposal density, MIS and the sample limit. Shoot one shadow with probability proportional to this estimate, then compensate the clamped visible result by the selection probability. Keep lights without shadows separate. Test all eligible vertices and then indirect vertices only. Both versions raised mean error. A high score before testing visibility can still correspond to a blocked source. The shipped version keeps the two visibility tests.

| Scene | MAE change, all / indirect | A peak | All peak | Indirect peak |
| --- | ---: | ---: | ---: | ---: |
| Classroom | +4.6047% / +1.2463% | 43.8438 | 43.8346 | 43.8346 |
| Monster | +0.3215% / +0.0819% | 19.1016 | 19.1966 | 19.1589 |
| Junkshop | +0.0061% / +0.0013% | 58.7305 | 58.7370 | 58.7305 |
| Barbershop | +0.1317% / +0.0320% | 60.6276 | 60.6589 | 60.6615 |

## Pipeline creation

| Scene | #119 pipeline | #124 pipeline | B pipeline | #119 wall | #124 wall | B wall |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| BMW27 | 7.080 | 3.707 | 4.327 | 9.004 | 5.495 | 6.062 |
| Classroom | 0.032 | 4.105 | 3.830 | 3.628 | 7.252 | 7.015 |
| Monster | 0.022 | 6.042 | 6.650 | 10.036 | 15.811 | 17.753 |
| Fishy Cat | 9.473 | 3.840 | 0.021 | 16.673 | 10.543 | 6.591 |
| Pavillon | 0.019 | 3.867 | 0.017 | 3.111 | 6.944 | 3.127 |
| Koro | 0.019 | 0.018 | 0.020 | 4.757 | 5.023 | 4.775 |
| Junkshop | 0.025 | 6.698 | 0.025 | 38.633 | 44.074 | 38.588 |
| Barbershop | 0.019 | 4.360 | 0.016 | 50.559 | 52.958 | 48.526 |
| Total | 16.688 | 32.637 | 14.907 | 136.401 | 148.101 | 132.438 |

First-use pipeline totals were 16.69 s (#119), 32.64 s (#124) and 14.91 s (B). The number of pipeline creations above 300 ms fell from 7 to 3. Triangle and curve scenes can share a pipeline. Only the light loop, auxiliary film and random walk remain compile-time choices. In this order #119 reused the BMW27 pipeline on Classroom. B still compiles the paired-light loop at this point. Classroom took 3.63 / 7.25 / 7.02 s, respectively. A single open with an empty cache and a later open in this sequence measure different things.

## Within-engine noise at 256 samples

| Scene | B noise | C noise | B / C | B wall (s) | C wall (s) | Predicted B spp |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| BMW27 | 3.4610 | 2.6705 | 1.2960 | 9.50 | 4.79 | 432 |
| Classroom | 4.3736 | 5.3301 | 0.8205 | 21.78 | 8.77 | 176 |
| Monster | 5.5270 | 6.2412 | 0.8856 | 21.14 | 7.49 | 208 |
| Fishy Cat | 2.5379 | 2.3569 | 1.0768 | 14.81 | 12.48 | 304 |
| Pavillon | 3.2409 | 2.5102 | 1.2911 | 17.10 | 7.37 | 432 |
| Koro | 1.8801 | 1.0145 | 1.8531 | 14.09 | 11.49 | 880 |
| Junkshop | 2.6867 | 3.9794 | 0.6751 | 51.98 | 15.01 | 120 |
| Barbershop | 4.2581 | 7.3901 | 0.5762 | 101.56 | 36.35 | 88 |
| Pavillon (glass) | 6.0102 | 4.0111 | 1.4984 | 17.10 | 7.37 | 576 |

Use the last column only to propose levels for an independent test. The PR description records the verified levels and the two high-sample references separately. Noise excludes systematic differences in the mean image.

## Method

The subject is direct, one-frame .blend rendering on an RTX 5090 Laptop GPU under Windows. The host, scene conversion, camera, color transform and output driver come from the same stack as #124. The shared exporter is unchanged.

- Compare the saved cameras at 1080 pixels high. The saved aspect ratio is preserved. Use frame 7 and the foreground layer for Koro, frame 1 for the other seven files. Composite BMW27 and Koro, disable the compositor explicitly on Pavillon. Use the same view layers and pass settings in Blender 5.3.0 and on the CLI. Use 256 fixed samples, seed 1, no image denoising and no adaptive sampling. Each row starts a new process and runs to PNG completion and process exit. No daemon, repeated-frame or image cache.
- A is #124 at `c5573351`, B is this change, C is Cycles OptiX with the same lossless PNG compression setting as the CLI, `min(file setting, 25)`. D is Cycles with the saved PNG setting. B's default is unchanged. Alternate order across scenes. Measure wall time with the same monotonic timer. The trace column is the host interval around OptiX launches, including synchronization. Total time ratios divide the summed seconds. Single runs cannot resolve small differences reliably.
- Use independent, initially empty CUDA, OptiX and Blender directories for the #119, A, B and C warm-ups. Render 128 pixels high at one sample in the listed order. Retain those caches for subsequent timings. The pipeline column comes directly from `timings.pipeline_ms`. This measures an ordered series of first opens. A standalone cold open need not hit the pipeline compiled by a previous file.
- The #124 gate uses mean absolute error over all RGB channels of the saved 8-bit PNG and the maximum of that mean over every valid 16 × 16 window at unit stride. Compare each build with the **same** 256-sample Cycles frame, without a tolerance. Also check the same input buffers through the native API, to separate rerunning Blender from rerunning the integrator. This guard deliberately includes straight RGB under transparency.
- Estimate noise at a fixed sample count within each engine as `RMS(image(seed1) - image(seed2)) / sqrt(2)`. Use displayed RGB multiplied by alpha over black, to avoid magnifying invisible straight-color variation along hair silhouettes. Report the unassociated values separately. Measure the Pavillon glass rectangle [867,1217) × [359,619) separately. Use seeds 1 and 3671401 to predict a trial sample count, rounding `256 * (sigmaB / sigmaC)^2` up to a multiple of eight.

Classroom has an animated Cycles seed. Mute just that F-curve in the unsaved reference process, then check the evaluated seed before and after the render. Otherwise changing the seed can silently reproduce the same frame.
