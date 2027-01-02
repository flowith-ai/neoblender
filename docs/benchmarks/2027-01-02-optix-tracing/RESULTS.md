# Evaluated Blender projects on the RTX 5090 Laptop GPU

**All eight renders still take longer than Cycles.** Tracing took 298.70 → 171.65 s (42.5% less). Combined wall time was 444.24 → 304.67 s (31.4% less) against 116.20 s for Cycles OptiX. The new build took 2.62× the combined Cycles time. It improved wall time on 8/8 projects and met both error limits on 8/8. Capture alone exceeded the complete Cycles run for Barbershop (45.22 s vs 36.03 s), Junkshop (29.28 s vs 14.76 s), Monster (8.23 s vs 7.43 s). The Blender exporter was unchanged.

## End to end

| Scene | #111 s | New s | Cycles s | #111 / Cycles | New / Cycles | Wall reduction |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Koro | 56.98 | 19.77 | 11.20 | 5.09× | 1.76× | 65.3% |
| Barbershop | 165.88 | 110.85 | 36.03 | 4.60× | 3.08× | 33.2% |
| Pavillon Barcelona | 40.54 | 28.34 | 9.43 | 4.30× | 3.00× | 30.1% |
| Fishy Cat | 36.49 | 28.90 | 18.30 | 1.99× | 1.58× | 20.8% |
| Classroom | 34.87 | 25.06 | 9.17 | 3.80× | 2.73× | 28.1% |
| Junkshop | 63.03 | 54.93 | 14.76 | 4.27× | 3.72× | 12.9% |
| Monster | 28.17 | 21.90 | 7.43 | 3.79× | 2.95× | 22.3% |
| BMW27 | 18.28 | 14.93 | 9.87 | 1.85× | 1.51× | 18.3% |
| Total | 444.24 | 304.67 | 116.20 | 3.82× | 2.62× | 31.4% |

Ratios above 1 mean more time than Cycles. Totals use sums of seconds. These are single observations per build per project, including process launch, opening the source, rendering, writing the PNG and exiting. The table covers the .blend preview only. The timings measure one run of each original file. The launch order rotates across projects.

## Quality against the same Cycles PNG

| Scene | #111 MAE | New MAE | #111 worst and origin | New at old origin | New worst and origin |
| --- | ---: | ---: | ---: | ---: | ---: |
| Koro | 2.68700 | 2.34660 | 41.0755 (310, 184) | 34.6536 | 36.1419 (190, 234) |
| Barbershop | 9.41048 | 8.08072 | 62.3841 (512, 625) | 61.9753 | 61.9753 (512, 625) |
| Pavillon Barcelona | 3.15030 | 3.11770 | 39.7812 (1310, 427) | 39.6901 | 39.6901 (1310, 427) |
| Fishy Cat | 3.22085 | 3.18224 | 45.5794 (1005, 581) | 8.0703 | 30.0781 (1132, 647) |
| Classroom | 7.10187 | 5.72689 | 63.1523 (52, 996) | 8.3867 | 43.8438 (261, 286) |
| Junkshop | 3.36075 | 3.24008 | 63.0208 (185, 986) | 20.6602 | 58.7305 (1142, 582) |
| Monster | 5.72668 | 5.72442 | 19.1029 (331, 914) | 19.1016 | 19.1016 (331, 914) |
| BMW27 | 2.35984 | 2.29002 | 54.9648 (1064, 626) | 54.1784 | 54.4167 (1064, 627) |

Each error is the mean absolute difference across all RGB channels of the 8-bit display PNG, in code values. For each image, slide a 16×16 window in single-pixel steps. Origins are zero-based from the upper left. The last two columns measure the updated image at the old maximum and at its own maximum. The Monster peak changed by very little. The reference is itself a noisy 256-sample render.

| Crop | Origin | Size | #111 MAE | New MAE | #111 mean | New mean | Cycles mean |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Barbershop cabinet | 0, 330 | 420×230 | 14.84 | 8.84 | 36.29 | 40.15 | 38.28 |
| Junkshop floor | 0, 975 | 300×25 | 20.19 | 8.91 | 107.36 | 94.59 | 89.03 |
| Barbershop glow | 1090, 216 | 412×314 | 10.66 | 7.52 | 117.39 | 123.29 | 119.05 |
| Fishy Cat eye | 970, 517 | 132×151 | 16.12 | 6.26 | 109.96 | 121.58 | 123.16 |
| Classroom edge | 0, 937 | 224×120 | 19.03 | 7.84 | 110.01 | 93.08 | 94.44 |
| Koro eye and fur | 222, 95 | 264×239 | 3.24 | 2.96 | 37.36 | 37.80 | 36.49 |

The three rightmost columns give the mean of RGB code values. Changes apply by material, camera and light properties.

- **Cabinet.** Sampling one of two lobes sometimes gave a rare reflection the full surface weight. Evaluate a compatible diffuse and GGX pair with a common normal together, including their mixture PDF. Pixels with all three channels at least 165 in the specified cabinet region numbered 625 / 96 / 143 for #111, this build and Cycles respectively. The count includes real highlights.
- **Floor.** The dark patch survived disabling shadows in Cycles. Removing the normal map erased it. At grazing angles OptiX discarded mapped normals below the smooth horizon. Keep the directly connected Principled tangent normal while retaining the geometric reflection guard. The patch is still lighter than Cycles.
- **Haze.** Integrate uniform, camera-gated emission over the segment inside a closed mesh, stopping at occluders and carrying transmittance through transparent surfaces. This handles the zero-density glow in Barbershop. Scattering, extinction and overlapping media are still unsupported.
- **Eye.** Match the sun's solid angle for explicit draws and BSDF hits using the same spherical cap. The old worst block in Fishy Cat fell from 45.58 to 8.07. The new maximum of 30.08 is below the earlier 36.43.
- **Desk.** With light trees off and a direct clamp, select analytic lamps uniformly on primary hits. When both mesh and analytic proposals are drawn, split the direct clamp between them. This removes the doubled clamp budget at the edge. The new maximum is elsewhere.

The camera uses the saved Gaussian filter width where requested. Other filters besides box fall back to box with a warning. Glass and fiber shading still differ from Cycles.

## Where the time went

| Scene | #111 trace | New trace | Capture | Setup | Finish | Readback | Other |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Koro | 51.17 | 14.85 | 4.12 | 0.37 | 0.32 | 0.010 | 0.10 |
| Barbershop | 105.82 | 58.76 | 45.22 | 3.26 | 3.03 | 0.034 | 0.55 |
| Pavillon Barcelona | 35.48 | 23.48 | 2.49 | 0.29 | 1.88 | 0.017 | 0.18 |
| Fishy Cat | 20.67 | 14.27 | 6.01 | 0.53 | 7.87 | 0.028 | 0.19 |
| Classroom | 29.87 | 20.78 | 2.32 | 0.53 | 1.25 | 0.015 | 0.17 |
| Junkshop | 25.73 | 18.39 | 29.28 | 5.04 | 1.29 | 0.018 | 0.91 |
| Monster | 17.10 | 11.90 | 8.23 | 0.75 | 0.83 | 0.009 | 0.18 |
| BMW27 | 12.86 | 9.22 | 1.11 | 0.28 | 4.12 | 0.025 | 0.17 |

All times in seconds. Only the first numeric column belongs to #111. Capture includes Blender startup, evaluation and export. Setup includes reading the snapshot, compiling the pipeline, uploading and building acceleration structures. Trace is host elapsed time around synchronized launches. Finish includes compositing and PNG encoding. Other includes process and file handoff, native film output and teardown.

| Scene | Width | Frame | Layer | Order | Pipeline s | AS s | Upload s |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Koro | 608 | 7 | foreground | ABC | 0.020 | 0.031 | 0.014 |
| Barbershop | 2578 | 1 | RenderLayer | CBA | 0.031 | 0.341 | 0.215 |
| Pavillon Barcelona | 1920 | 1 | RenderLayer | CAB | 0.018 | 0.025 | 0.010 |
| Fishy Cat | 2353 | 1 | RenderLayer | BAC | 0.024 | 0.111 | 0.034 |
| Classroom | 1920 | 1 | interior | ACB | 0.017 | 0.059 | 0.033 |
| Junkshop | 2160 | 1 | Completo | BCA | 0.035 | 0.101 | 0.454 |
| Monster | 1080 | 1 | View Layer | ABC | 0.022 | 0.023 | 0.049 |
| BMW27 | 1920 | 1 | RenderLayer | CBA | 0.018 | 0.018 | 0.012 |

Pipeline, acceleration structure (AS) and upload are subsets of setup. A is standalone #111, B is the new build and C is Cycles OptiX. Extra passes and memory use vary with the project.

## Before changing the tracer

| Scene | Rays/sample | ns/ray | Shadow % | Reorder % | Trace calls % | Of total ending on hair % | Surface % | Shadow shader % | Ops/hit | Up/down ms |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Koro | 4.10 | 74.29 | 62.1 | 55.7 | 42.2 | 38.3 | 0.6 | 0.8 | 36.5 | 90 / 10 |
| Barbershop | 7.26 | 20.46 | 47.2 | 44.2 | 14.7 | 0.0 | 23.5 | 0.3 | 69.2 | 426 / 38 |
| Pavillon Barcelona | 6.67 | 10.02 | 55.4 | 54.9 | 16.9 | 0.0 | 6.2 | 1.4 | 22.0 | 30 / 33 |
| Fishy Cat | 3.60 | 8.82 | 22.3 | 46.6 | 28.3 | 9.9 | 8.4 | 0.0 | 19.4 | 28 / 30 |
| Classroom | 6.52 | 8.63 | 54.9 | 39.9 | 18.7 | 0.0 | 18.4 | 0.0 | 35.6 | 32 / 25 |
| Junkshop | 3.61 | 11.93 | 30.4 | 48.3 | 12.2 | 0.6 | 8.1 | 0.1 | 18.1 | 694 / 22 |
| Monster | 8.36 | 6.85 | 16.1 | 61.0 | 16.6 | 0.0 | 7.5 | 0.0 | 37.7 | 56 / 11 |
| BMW27 | 3.76 | 6.45 | 35.0 | 53.7 | 14.8 | 0.0 | 8.2 | 0.1 | 11.8 | 12 / 25 |

An instrumented #111 trace used height 1080 and eight samples. One in sixteen launch lanes accumulated device global-timer intervals. Ray counts include primary, secondary, shadow and internal walk queries. The ns/ray estimate divides the uninstrumented 256-sample trace time by the pixel count, sample count and estimated rays/sample. It describes effective throughput including shading. Shadow percentage is a fraction of queries. Reorder, traversal and shader percentages use sampled thread time, including suspension. Hair is the subset of traversal ending on a strand. Missed strands cannot be timed separately. These fractions overlap and cannot be added to obtain wall time. Upload and readback here come from the probe.

- A lane now traces one path per launch. The launch budget stays at 524,288 paths. Reorder primary and later hits before shading. On fixed 16-sample snapshots this change alone reduced trace time from 3.15 to 2.06 s in Koro, 6.69 to 4.10 s in Barbershop and 2.31 to 1.47 s in Pavillon. Float film hashes matched within each pair. The final version groups similar program lengths using a cached operation count.
- In Koro 72% of queries ended on strands. Fold constant shadow transmission only when it is bounded and independent of the intersection. Accumulate compatible strand crossings in one OptiX traversal with single any-hit invocation per primitive. Fall back to ordered tracing at varying transparent interfaces. Curve boundary samples can differ. The two image metrics above include that change.
- Compact shader records and constant folding on their own showed no consistent gain. Input transfers were small relative to tracing. Per-hit shader work, repeated visibility queries and Blender capture remain material costs.

## Reproduction

Windows, NVIDIA GeForce RTX 5090 Laptop GPU, Blender 5.3.0, CUDA release binary. Standalone #111 was built at `f34a33a3` (only tests and the report changed by `6875a74b`). The tested code tree is `08a993dc`, based on `b58a686f` after #111 and #114. The release executable was built from the identical Git tree `bfb2a8db75d86b835f77093f40874ac6752c2cf6`. There are no changes to the Blender reader or exporter.

Run each build in a new process with the daemon disabled, use the same original [Blender Benchmark projects](https://download.blender.org/release/BlenderBenchmark2.0/scenes/), and keep separate temporary CUDA, OptiX and Blender caches. Warm each configuration on BMW27 and Koro at height 128 and one sample. Run the timed processes serially in the order above. Warmups, compiler work and instrumented runs are excluded.

```powershell
cargo build --locked --release -p neoblender-cli --features cuda --bin neoblender
neoblender render project.blend --height 1080 --samples 256 --seed 1 --json --out frame.png
```

For Pavillon add `--no-compositor` on both NeoBlender builds and turn off compositing in Cycles. Only BMW27 and Koro composite. Match the evaluated camera, frame, layer and aspect ratio. Use 256 fixed samples, seed 1, no adaptive sampling or denoising and only the OptiX GPU in Cycles. See the [project notes](../../blend-optix.md) for supported features.

## Windows integration and motion

On the unmodified 29-PR trial `aa35d9c4`, BMW27 and Pavillon matched standalone #111 pixel for pixel. Five timing fields were zero, a cropped compositor film failed its size check and a console break left scratch behind. This branch includes the fixes from #118. A separate BMW27 check on #118 compared a 672×408 render border with the corresponding full-frame crop at 256 samples. All 274,176 RGBA pixels were identical with compositing off. With the saved compositor enabled the mean absolute RGB difference was 1.668 for #118 and 1.665 for Cycles. The field names now match the layer schema and distinguish CUDA events from synchronized host time. Console cancellation waits for the retained Blender writer before removing scratch.

On the 192×144 orthographic fixture at eight samples, the three measured stripe widths changed from 12 / 12 / 12 to 41 / 12 / 40 px. Only the two rows moving relative to the camera should broaden. One sample produced a named fallback to a still. OptiX uses the existing reader's shutter snapshots, accumulates color, coverage and guides before denoising, and uses the first depth sample. It rebuilds acceleration structures for each step. Fast movement can still show discrete strata. The eight benchmark projects above are a separate still-image comparison.

On Windows the CUDA renderer suite passed 626 tests, with 24 ignored. All eight Blender integration tests passed, including saved borders, passes, warnings and the shutter fixture. Formatting and the CUDA Clippy checks passed. The wider 29-PR integration trial had 12 pre-existing Windows CLI, HTTP and DSL failures also reproduced in standalone #111.
