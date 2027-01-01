# OptiX still sampling and Blender snapshot previews

Follow the [NVIDIA build guide](NVIDIA.md) for CUDA and the OptiX headers. The commands below use PowerShell from the repository root.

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

Use the [lossless environment protocol](benchmarks/2026-12-31-windows-nvidia/EXR.md) with seeds 211, 3187, 11213, 29873 and 51047. Compare each image to the corresponding undenoised 2,048-sample Cycles reference. Require both RGB PSNR and SSIM to meet the same-seed Cycles 64 scores. Check the three- and five-decimal scores and the underlying values. Alternate render order and measure through PNG output using the median of the three warm runs. Report the median of paired ratios. Disable temporal reuse.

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
