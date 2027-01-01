# OptiX still sampling and Blender snapshot previews

Follow the [NVIDIA build guide](NVIDIA.md) for CUDA and the OptiX headers. The commands below use PowerShell from the repository root.

## Render a still

Use a CUDA build of the CLI. Start at 64 samples on a noisy product shot or an architectural still.

```powershell
neoblender eval examples/03_robot_arm_ik.nb --pathtrace arm.png --optix-quality -s 64 -W 1920 -H 1080
```

`--optix-quality` selects GPU tracing for this still, including when you set a seed. It leaves the sample cap under the control of `-s` or `--quality`. A missing CUDA build or unavailable GPU is an error. Use the same sampling mode for a subsequent `--region` patch. For CPU renders, transparent film, LightMix and animations, omit the flag.

The flag is off by default. The existing `NB_OPTIX_QUALITY=1` environment variable remains available to the benchmark programs. Unset it to return to the default sampler. The two-pass filter runs only with OptiX denoising.

## Compare a still

```powershell
cargo build --release --locked -p neoblender-render --features cuda --example gpu_bench --example production
$env:BENCH_REQUIRE_GPU = "1"
$env:BENCH_DEVICE = "gpu"
$env:NB_DENOISER = "optix"
$env:NB_ADAPTIVE = "0.01"
$env:NB_ADAPTIVE_MIN = "0"
$env:DENOISE = "1"
$env:BENCH_FRAME = "0"
$env:BENCH_PNG_TIMING = "1"
$env:SEED = "211"
$env:NB_OPTIX_QUALITY = "1"
target/release/examples/gpu_bench.exe still examples/03_robot_arm_ik.nb 1920 1080 64 4 target/quality
$env:NB_OPTIX_QUALITY = "0"
target/release/examples/gpu_bench.exe still examples/03_robot_arm_ik.nb 1920 1080 64 4 target/baseline
cargo test --release -p neoblender-render --features cuda --test optix_quality -- --ignored
```

The opt-in mode changes the CUDA still sampler. The default sampler and the resident animation session keep the existing alias table. The quality mode orders environment draws by row and column, uses a separate scrambled Sobol projection for the lens, and weights rectangular lights by a quantized receiver normal. Both directions of MIS use that same normal. Surfaces with transmission keep the two-sided light proposal so clamping does not suppress backlit caustics. For explicit scene transport settings, the mode also applies the diffuse, glossy and transmission limits, sample clamps and glossy filter.

With OptiX denoising, the renderer reuses the same noisy image and guides in two orientations and averages in linear light. The extra output takes 12 bytes per pixel, about 95 MiB at 3840 × 2160. The ordered environment proposal uses about 10 bytes per texel for wide maps, versus 8 in the alias sampler. Expect more work at equal sample counts. Compare the time to reach a quality target.

In homogeneous fog the equiangular distance proposal uses the part of the ray inside a spotlight cone. Sampling and density evaluation share that interval. A mixture with exponential sampling retains full support for area lights, finite light radii and mesh emitters. If all finite emitters are point spots their cones cover all direct scattering.

Both CUDA still modes and resident animations correct the shadow edge on smooth convex faces. At grazing angles a face can point away from the light while its interpolated normal still faces it. The renderer estimates the curved shadow origin from the vertex tangent planes in that narrow region. This approximation is limited to direct lights without a competing BSDF hit. Transmissive surfaces and contact pairs keep their usual shadow origins.

Use the [lossless environment protocol](benchmarks/2026-12-31-windows-nvidia/EXR.md) with seeds 211, 3187, 11213, 29873 and 51047. Compare each image to the corresponding undenoised 2,048-sample Cycles reference. Require both RGB PSNR and SSIM to meet the same-seed Cycles 64 scores. Check the three- and five-decimal scores and the underlying values. Alternate render order and measure through PNG output using the median of the three warm runs. Report the median of paired ratios. Disable temporal reuse.

## Independent checks on an RTX 5090 Laptop GPU

The first holdout used 8829741, 8090572, 5445891, 16676905 and 4908652. At 64 samples all five seeds passed in Robot arm, Flange, Pavilion, Zephyr and Relay at 1080p and in Robot arm, Flange and Relay at 4K. Pavilion had less than 0.05 dB of headroom. Disabling the second denoiser pass lost all five Pavilion matches. On transmissive scenes, skipping the second pass still left 1080p glass more than 2% slower than main and raised the 4K glass sample floor from 16 to 24. Use the default for low-sample previews.

The first holdout also included three additional 1080p scenes. All three initially missed. After improving spot scattering and smooth shadows, a second set of seeds (6142091, 14636891, 14481158, 3381238 and 1572607) checked the changes and repeated Pavilion.

| Scene at 64 samples | Initial mode | Revised mode | Independent repeat of revised mode |
|---|---:|---:|---:|
| Pavilion | 5/5 | 5/5 | 5/5 |
| [Beam](../bench/volume/beam.nb) | 0/5 | 5/5 | 5/5 |
| [Interior](images/readme/scenes/interior.nb) | 0/5 | 0/5 | 0/5 |
| [Solstice](images/readme/scenes/solstice.nb) | 0/5 | 0/5 | 0/5 |

Interior has persistent differences around the window and sunlit floor. Solstice includes native camera haze and ground fog that are absent from its Cycles export. Both misses remain in the results. Keep the original scene effects when scoring.

For a matched timing comparison, sweep **both** builds from 8 samples in steps of 8. Choose the first cap that passes for all five seeds in each build, then time fresh pairs at those caps. Use a new process per side, one warm-up plus three complete renders per process, and the time through PNG write. The [PR results](https://github.com/flowith-ai/neoblender/pull/95) include the regressions.

Before quoting a speedup, verify each selected cap on different seeds. The [follow-up benchmark](benchmarks/2027-01-01-windows-nvidia/OPTIX.md) shows where Flange and Relay missed their initial targets, records the retries and times a new set of seeds after freezing the caps.

## Preview an existing production benchmark snapshot

The OptiX example reads the repository's existing flat benchmark snapshot. It does not introduce another project importer. The instanced project capture used by the Metal CLI in [#89](https://github.com/flowith-ai/neoblender/pull/89) has a different format. The CUDA example accepts a completed snapshot directory, not a .blend file or a Metal instance cache.

For the official [Classroom archive](https://download.blender.org/demo/test/classroom.zip), check [scenes.sha256](../bench/production/scenes.sha256) and extract under `target/scenes`. Use Python with NumPy and Pillow and Blender 5.3. Put the Blender executable on PATH or set `NEOBLENDER_BLENDER`. Use a new round name and a new output PNG. Skip the first command if the snapshot is already available.

```powershell
python bench/production/run.py capture classroom --height 1080 --round optix1
$env:NB_OPTIX_QUALITY = "1"
$env:NB_DENOISER = "optix"
$env:NB_ADAPTIVE = "0.01"
target/release/examples/production.exe target/production/classroom/optix1 target/room.png 256 42
```

The benchmark capture uses the evaluated Blender render graph with embedded scripts disabled. It bakes material inputs and the world. The example requires OptiX tracing and denoising. Review `audit.json` and `scene.json` in the snapshot directory for approximations.

The preview expands instances into world-space triangles for a single OptiX GAS. Memory therefore scales with the expanded geometry. The snapshot loader allows up to six million triangles and rejects curve assets on this path. The Metal instanced renderer still has its own acceleration structures and shading extensions. The CUDA preview skips packed height fields, approximates neutral glossy layers by normal-incidence reflectance, uses the captured directional world in place of finite sky cards, and omits per-light profiles and compositing. Expect visible differences in windows, grazing reflections and surface relief.
