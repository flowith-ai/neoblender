<h1 align="center">NeoBlender</h1>

<p align="center"><strong>Build, check and render 3D from one script.</strong><br>
Models, images and animations for AI agents and pipelines. One Rust CLI with MCP and HTTP.</p>

<p align="center"><a href="README.zh-CN.md">简体中文</a> · <a href="#quickstart">Render the cover</a> · <a href="#benchmarks">Compare with Blender</a> · <a href="#nvidia-rendering">NVIDIA</a> · <a href="#gallery">Gallery</a> · <a href="SKILL.md">Agent guide</a> · <a href="#limitations">Limits</a></p>

<p align="center">
  <a href="docs/images/readme/scenes/solstice.nb"><img src="docs/images/readme/solstice.png" width="100%" alt="Solstice. A gold armillary surrounds a teal marble globe in a flooded observatory. Reflections of the arches and lamps ripple across the water. Open the scene source."></a><br>
  <a href="https://github.com/flowith-ai/neoblender/blob/bcdea236cee982b4d0d4eae5840824eae44728a0/docs/benchmarks/2027-01-01-optix-64/RESULTS.md"><picture>
    <source media="(max-width: 640px)" srcset="docs/benchmarks/2027-01-01-optix-default/speed-en-mobile.svg">
    <img src="docs/benchmarks/2027-01-01-optix-default/speed-en.svg" width="100%" alt="NVIDIA RTX 5090 Laptop GPU at matched quality vs Cycles. Peak speedup of 15.38× on 4K glass. Geometric means over matches were 5.82× at 1080p (8 of 9 scenes) and 7.66× at 4K (4 of 5).">
  </picture></a><br>
  <a href="docs/benchmarks/2027-01-02-m5-max/RESULTS.md"><picture>
    <source media="(max-width: 640px)" srcset="docs/benchmarks/2027-01-02-m5-max/speed-en-mobile.svg">
    <img src="docs/benchmarks/2027-01-02-m5-max/speed-en.svg" width="100%" alt="Up to 3.33× the speed of Cycles at matched quality on Apple M5 Max. Peak on 1080p Flange. Faster matches in 4/10 scenes at 1080p and 2/3 at 4K.">
  </picture></a><br>
  <a href="#benchmarks"><picture>
    <source media="(max-width: 640px)" srcset="docs/benchmarks/2026-12-28/speed-en-mobile.svg">
    <img src="docs/benchmarks/2026-12-28/speed-en.svg" width="100%" alt="Six supported bpy jobs ran at 21.7–26.7× Blender’s speed with fresh processes. At a 128 spp cap three CPU renders ran at 1.58–1.81× Cycles speed with 50.6–51.4% lower peak RSS.">
  </picture></a>
</p>

<p align="center"><sub><a href="docs/images/readme/scenes/solstice.nb">Solstice</a> · rendered in NeoBlender at 1600 × 640, 96 spp · no external assets<br>
<a href="https://github.com/flowith-ai/neoblender/blob/bcdea236cee982b4d0d4eae5840824eae44728a0/docs/benchmarks/2027-01-01-optix-64/RESULTS.md">All NVIDIA results</a> · Geometric means cover all matches. Only the original turntable missed at both resolutions.<br>
<a href="docs/benchmarks/2027-01-02-m5-max/RESULTS.md">All Mac results</a> · Both metrics must pass on five new seeds. Geometric means include slower matches.<br>
<a href="docs/benchmarks/2026-12-28/README.md">M4 Pro tests</a> · GLB export, CPU rendering and peak memory vs Blender 5.3.0. <a href="https://gl5fzbtrkuaa4lhr-pg.agentspace.page/#en">Drag to compare three CPU renders</a>.</sub></p>

## Why NeoBlender

- **Building with an agent?** Ask for a five-hole plate. In one call, get a GLB, a dimensioned SVG, four views and a JSON report that confirms the mesh is watertight. [Inspect the actual files](#one-command-four-deliverables).
- **Exporting a set of models?** Six supported Python scripts produced six GLBs in **58 ms** with one command. Blender took **385 ms** for the same scripts in an open session. [See individual and batch timings](#script-to-glb).
- **Rendering on a CPU?** The camera below took **18.25 s and 526 MiB** on four threads. Cycles took **28.88 s and 1,082 MiB**. [Zoom into the lens reflections](https://gl5fzbtrkuaa4lhr-pg.agentspace.page/#en/amber/128/cycles/6/1).
- **Rendering on NVIDIA?** At matched quality on an RTX 5090 Laptop GPU, the [4K glass scene](https://github.com/flowith-ai/neoblender/blob/bcdea236cee982b4d0d4eae5840824eae44728a0/docs/benchmarks/2027-01-01-optix-64/RESULTS.md) took **0.38 seconds** in NeoBlender and **5.89 seconds** in Cycles.
- **Rendering on a Mac?** On Apple M5 Max, NeoBlender reached **3.33× the speed of Cycles** at matched quality on [1080p Flange](docs/benchmarks/2027-01-02-m5-max/RESULTS.md). The three pairs on a shared machine ranged from 1.70× to 3.90×. In the median pair, NeoBlender took 2.14 s and Cycles took 7.13 s after warm-up, including the PNG write.
- **Rendering in a browser?** Four workers brought Relay from 20.44 s to **5.61 s** in Chrome. Creating the pool took another 1.49 s. [Measure your device](https://mpwvuvxihur3fdwn-pg.agentspace.page/#en/relay/800/12/4).
- **Handing work to an artist?** Export an editable `.blend` through Blender. Keep using Blender for interactive modeling, simulation and complex node graphs.

Write a compact `.nb` scene or run a [supported Python script](docs/BPY_COMPAT.md). Native modeling, checks, GLB export and path tracing work without a Blender installation.

## Quickstart

Build [main](https://github.com/flowith-ai/neoblender/tree/main) with stable Rust and Python 3. On macOS, install Xcode or its Command Line Tools. These examples use Bash. MP4 output also needs FFmpeg.

```bash
git clone --depth 1 --branch main https://github.com/flowith-ai/neoblender.git
cd neoblender
# On macOS select the SDK matched to the active developer toolchain.
if [ "$(uname -s)" = Darwin ]; then export SDKROOT="$(xcrun --sdk macosx --show-sdk-path)"; fi
cargo build --locked --release -p neoblender-cli --bin neoblender
export PATH="$PWD/target/release:$PATH"
neoblender doctor
```

**Try the cover at preview size.** This runs on the CPU. In the [scene](docs/images/readme/scenes/solstice.nb), change the color of `globe` or rotate the sun to move the light across the arches.

```bash
mkdir -p out
neoblender eval docs/images/readme/scenes/solstice.nb --device cpu --seed 42 \
  --look agx-punchy --pathtrace out/solstice.png -W 800 -H 320 -s 8
```

<details>
<summary>Render the full 1600 × 640 cover or switch devices</summary>

```bash
NB_DISABLE_METAL=1 NB_OIDN_DEVICE=cpu NB_DENOISER=quality \
neoblender eval docs/images/readme/scenes/solstice.nb --device cpu --seed 42 \
  --look agx-punchy --pathtrace out/solstice-full.png -W 1600 -H 640 -s 96 --json
```

The cover uses Open Image Denoise (OIDN) on the CPU. Check `neoblender doctor` and look for `oidn-quality` in the JSON. Systems without that runtime can use a different filter. Apple silicon supports Metal. For NVIDIA, see the [CUDA and OptiX build guide](docs/NVIDIA.md).

</details>

### One command, four deliverables

This [six-line scene](docs/benchmarks/2026-12-27/inputs/plate.nb) cuts a center bore and four mounting holes. Change one radius and regenerate the model, preview and drawing together.

```text
units("m")
plate = box(1.2,0.8,0.1)
  | cut(cyl(0.15,0.3,segs=48))
  | cut(cyl(0.05,0.3,segs=32), at=[(-0.45,-0.25,0),(-0.45,0.25,0),(0.45,-0.25,0),(0.45,0.25,0)])
  | ground()
  | mat("brushed_steel",base_color=(0.64,0.67,0.72),metallic=0.95,roughness=0.3)
```

```bash
neoblender eval docs/benchmarks/2026-12-27/inputs/plate.nb \
  --lint --json --out out/plate.glb --draw out/plate.svg \
  --render out/plate.png --view quad -W 800 -H 460 > out/plate.json
```

[GLB model](docs/benchmarks/2026-12-27/plate.glb) · [Four views](docs/benchmarks/2026-12-27/plate.png) · [Dimensioned SVG](docs/benchmarks/2026-12-27/plate.svg) · [JSON report](docs/benchmarks/2026-12-27/plate.json)

The result is **watertight, with 736 triangles and a clean GLB readback**. An agent can check `summary.objects.plate.wt` and `artifacts[0].readback.clean` directly.

**Connect an agent.** Give a shell agent [SKILL.md](SKILL.md) or register `neoblender mcp` as a stdio server. The five tools together use about 1,480 schema tokens. For trusted Python scripts, `--native-only` reports unsupported operations and disables fallback to Blender.

```bash
neoblender bpy examples/05_bpy_compat.py --native-only --json --out out/part.glb
```

[More recipes](#reference-for-agents-and-scripts) · [Supported bpy operations](docs/BPY_COMPAT.md) · [CPU rendering guide](docs/CPU_RENDERING.md)

## Benchmarks

**[Compare the three renders at 1×, 3× or 6×](https://gl5fzbtrkuaa4lhr-pg.agentspace.page/#en)** · [Method and 30 PNGs](docs/benchmarks/2026-12-28/README.md) · [Raw timings](docs/benchmarks/2026-12-28/metrics.csv) · [Recalculate the scores](docs/benchmarks/2026-12-28/verify.py)

Blender 5.3.0 and NeoBlender [75f38f83](https://github.com/flowith-ai/neoblender/commit/75f38f83d8a037f7345d0d5b2fa4acdd7f698d93) ran on one Mac mini M4 Pro with 64 GiB. The CPU still timings include process launch, input and output. Ratios use median elapsed times. The [NVIDIA comparisons](#nvidia-rendering) ran in warm processes on a Windows 11 laptop with an RTX 5090 Laptop GPU. Each scene’s speedup is the median of paired time ratios.

### CPU rendering

Both engines used four CPU render threads, AgX, adaptive sampling and OIDN. At a **128 spp cap** both used High quality and Accurate prefiltering. Click a render for the original 800 × 600 PNG.

<table>
  <tr><th width="50%">NeoBlender</th><th width="50%">Blender Cycles</th></tr>
  <tr><td colspan="2" align="center"><a href="https://gl5fzbtrkuaa4lhr-pg.agentspace.page/#en/amber/128/cycles/3/0"><b>Amber · F20</b></a> &nbsp; · &nbsp; 1.58×</td></tr>
  <tr>
    <td align="center" width="50%"><a href="docs/benchmarks/2026-12-28/images/amber-128.png"><img src="docs/benchmarks/2026-12-28/images/amber-128.png" width="100%" alt="NeoBlender · Amber · F20 · 128 spp"></a><br><b>18.25 s</b> · 526 MiB</td>
    <td align="center" width="50%"><a href="docs/benchmarks/2026-12-27/images/amber-c128.png"><img src="docs/benchmarks/2026-12-27/images/amber-c128.png" width="100%" alt="Cycles · Amber · F20 · 128 spp"></a><br><b>28.88 s</b> · 1,082 MiB</td>
  </tr>
  <tr><td colspan="2" align="center"><a href="https://gl5fzbtrkuaa4lhr-pg.agentspace.page/#en/zephyr/128/cycles/3/0"><b>Zephyr · F20</b></a> &nbsp; · &nbsp; 1.66×</td></tr>
  <tr>
    <td align="center" width="50%"><a href="docs/benchmarks/2026-12-28/images/zephyr-128.png"><img src="docs/benchmarks/2026-12-28/images/zephyr-128.png" width="100%" alt="NeoBlender · Zephyr · F20 · 128 spp"></a><br><b>13.11 s</b> · 525 MiB</td>
    <td align="center" width="50%"><a href="docs/benchmarks/2026-12-27/images/zephyr-c128.png"><img src="docs/benchmarks/2026-12-27/images/zephyr-c128.png" width="100%" alt="Cycles · Zephyr · F20 · 128 spp"></a><br><b>21.81 s</b> · 1,073 MiB</td>
  </tr>
  <tr><td colspan="2" align="center"><a href="https://gl5fzbtrkuaa4lhr-pg.agentspace.page/#en/relay/128/cycles/3/0"><b>Relay · F30</b></a> &nbsp; · &nbsp; 1.81×</td></tr>
  <tr>
    <td align="center" width="50%"><a href="docs/benchmarks/2026-12-28/images/relay-128.png"><img src="docs/benchmarks/2026-12-28/images/relay-128.png" width="100%" alt="NeoBlender · Relay · F30 · 128 spp"></a><br><b>13.37 s</b> · 533 MiB</td>
    <td align="center" width="50%"><a href="docs/benchmarks/2026-12-27/images/relay-c128.png"><img src="docs/benchmarks/2026-12-27/images/relay-c128.png" width="100%" alt="Cycles · Relay · F30 · 128 spp"></a><br><b>24.19 s</b> · 1,080 MiB</td>
  </tr>
</table>

**How close are the images?** On these frames NeoBlender used **50.6–51.4% less peak memory**. Measured against the same 512-sample Cycles reference, the new images still have 3–14% higher luma error than Cycles at 128. Scene conversion, shading and filtering all contribute. Cycles loaded a preconverted `.blend`. NeoBlender read the `.nb` source.

**At 12 spp** the new CPU defaults reduced luma error by **21–22%** against the same earlier NeoBlender reference. The cost was 0.17–0.23 s and roughly 230 MiB extra per image. [Compare the gold rim before and after](https://gl5fzbtrkuaa4lhr-pg.agentspace.page/#en/zephyr/12/old/6/0). With Cycles as the common reference, NeoBlender was closer in Amber and Relay. Cycles was closer in Zephyr. To reduce memory, set `NB_OIDN_QUALITY=fast`. [Compare both filters](https://gl5fzbtrkuaa4lhr-pg.agentspace.page/#en/zephyr/12/fast/6/1).

| CPU preview · 12 spp cap | NeoBlender | Cycles | Luma error · Neo / Cycles¹ |
| :-- | --: | --: | --: |
| [Amber · F20](https://gl5fzbtrkuaa4lhr-pg.agentspace.page/#en/amber/12/cycles/3/0) | 2.17 s | 3.73 s | 2.757 / 2.772 |
| [Zephyr · F20](https://gl5fzbtrkuaa4lhr-pg.agentspace.page/#en/zephyr/12/cycles/3/0) | 1.86 s | 3.31 s | 3.058 / 2.918 |
| [Relay · F30](https://gl5fzbtrkuaa4lhr-pg.agentspace.page/#en/relay/12/cycles/3/0) | 1.54 s | 3.30 s | 2.017 / 2.090 |

¹ Lower luma RMSE means closer to the same Cycles 512 reference. Both sides used adaptive sampling. Equal caps do not guarantee equal ray counts. [See the 17 additional frames](docs/benchmarks/2026-12-28/validation.csv) and [the earlier 12–128 spp sweep](docs/benchmarks/2026-12-27/README.md).

**Matching the reflections in Cycles?** [Download the three scenes with pinned settings](https://etndktonurzhjxb7-pg.agentspace.page/#en/zephyr/128/default/3/1/0). Against Cycles 512, these settings came closer than Cycles at 128 on four fan and dial frames. The two camera views had 3.6% and 5.6% more error in that test. [After correcting leather and coat shading](https://njedjyjtmpo3ksbr-pg.agentspace.page/#en/35/128/pinned/2/photo/0/leather), all six camera views with these settings measured slightly lower error than Cycles at the same cap. The four held-out views averaged **1.632 vs 1.651**. Default transport still trails Cycles. [See the settings and all results](docs/benchmarks/2026-12-28/README.md#matching-the-look-of-cycles) · [Compare the two NeoBlender builds at 1080p](https://gl5fzbtrkuaa4lhr-pg.agentspace.page/fullhd/index.html#en/amber/after/before/3/0).

**Need a 4K still?** Limiting CPU denoiser scratch reduced Zephyr's peak RSS from **3,807 to 1,921 MiB** at 3840 × 2160, 12 spp, High with Accurate prefiltering. The PNG was byte-identical. Elapsed time rose from 34.87 to 36.12 s. [Before and after within NeoBlender](docs/benchmarks/2026-12-28/memory.csv).

### Browser previews and CPU detail

On the same M4 Pro, four ready Chrome workers rendered three scenes **3.38–3.77×** as fast as one worker. All RGBA bytes matched at 800 × 600 and 12 samples per pixel. These are medians of two opposite orders per shot. Download and pool creation are separate. [Including startup](https://mpwvuvxihur3fdwn-pg.agentspace.page/#en/relay/320/2/4/fresh), Relay still went from 23.82 to 8.38 s. A single 320 × 240 thumbnail at two samples took 2.20 s vs 1.70 s with one worker.

| Chrome | One worker | Four workers | Pool startup |
|:--|--:|--:|--:|
| Relay | 20.44 s | 5.61 s | 1.49 s |
| Amber | 31.12 s | 9.20 s | 1.40 s |
| Zephyr | 24.43 s | 6.49 s | 1.56 s |

**[Inspect the camera leather](https://njedjyjtmpo3ksbr-pg.agentspace.page/#en/35/128/default/2/photo/0/leather)** on native CPU. Across four held-out views at 128 samples, luma error on visible leather fell **30.9%** against 512-sample Cycles references. Full-frame error went from 1.87 to 1.76. Cycles at the same cap measured 1.65.

**[Track the silver rim](https://yotizjlzgz2ifnlq-pg.agentspace.page/#en/relay-46/prev/silver/4/1/0)** with the optional CPU temporal filter. Temporal error along the dial on Relay frames 46–51 fell **6.7%**. Separately, peak memory for 720p and 1080p CPU stills fell **31.7% and 21.1%**, with more time spent denoising.

**[Interactive overview](https://nnq65geuv2gawsv3-pg.agentspace.page/#en)** · [Run the browser test](https://mpwvuvxihur3fdwn-pg.agentspace.page/#en/relay/800/12/4) · [Worker API](npm/README.md#render-a-frame-in-parallel) · [Method, frames and regressions](docs/benchmarks/2026-12-28/cpu-detail/README.md)

### Script to GLB

Six supported scripts ran in one command in **58.3 ms**. Starting NeoBlender once per script took 196.5 ms total. Running the scripts inside a resident Blender took 384.5 ms. Batch mode keeps each script in its own process and matched the six separate native GLBs byte for byte. [How batch mode works](docs/BPY_COMPAT.md#export-a-group-of-scripts).

```bash
neoblender bpy --batch models docs/benchmarks/2026-12-27/inputs/*.py --json
```

Use a new directory and trusted scripts. These are medians. The first batch launch took 3.25 s, followed by 11 runs at 53–71 ms. [Startup measurements](docs/benchmarks/2026-12-28/startup.csv).

| Individual script · ms | Neo | Blender fresh | Blender resident |
| :-- | --: | --: | --: |
| [Five-hole plate](docs/benchmarks/2026-12-27/inputs/hs01_plate_holes.py) | **32.6** | 870.5 | 221.7 |
| [Snowman](docs/benchmarks/2026-12-27/inputs/sc05_snowman.py) | **32.5** | 710.4 | 54.9 |
| [Product setup](docs/benchmarks/2026-12-27/inputs/ml01_product_shot.py) | **31.3** | 678.3 | 34.7 |
| [Aligned shelves](docs/benchmarks/2026-12-27/inputs/sc02_shelf_align.py) | 30.7 | 676.8 | **26.8** |
| [Beveled block](docs/benchmarks/2026-12-27/inputs/hs02_rounded_block.py) | 29.1 | 674.3 | **23.8** |
| [Cube](docs/benchmarks/2026-12-27/inputs/cube.py) | 30.7 | 672.8 | **22.1** |

For single scripts an open Blender is still faster on the cube, the beveled block and the shelves. Native export covers a [subset of bpy](docs/BPY_COMPAT.md). Mesh topology can differ between engines. Use `--blender-only` when you need Blender’s exact behavior.

In the [earlier test](docs/benchmarks/2026-12-27/README.md), the [direct DSL version](docs/benchmarks/2026-12-27/inputs/plate.nb) took **5.15 ms** for GLB alone, median of eight launches. Its bounds and volume matched the plate within measurement tolerance. Triangulation differed (736 vs 765 triangles). Preview and drawing time are extra.

### Agents

On 24 project tasks, agents writing NeoBlender scenes passed **98.6–100%** of first attempts across four models. The same models writing `bpy` passed **90.3–94.4%**. A pass required running code, matching geometry and passing the task’s checks, including hole dimensions, camera placement or IK reach.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/readme/chart-agents-dark.svg">
  <img src="docs/images/readme/chart-agents-light.svg" width="100%"
       alt="Dot plot of first-try pass rate per Claude model, DSL 98.6 to 100 percent vs bpy 90.3 to 94.4 percent; bar chart of code tokens per answer, DSL 177 to 244 vs bpy 532 to 785.">
</picture>

The DSL took **177–244 code tokens** per answer vs 532–785 with `bpy`. Its guide made the input longer (about 4,290 vs 1,440 tokens). The team refined the guide on these tasks and reused the Python runs. This measures familiar tasks. [Model-by-model results](bench/eval/results/sub_v3/summary.md) · [Evaluation design](bench/eval/README.md)

### Animation and web delivery

**[Inspect the fan, camera and dials frame by frame](https://gcwsqb756rqq2x2t-pg.agentspace.page/#en/shutter/1/3/0)**. Across four 12 spp CPU excerpts, the error in frame-to-frame changes fell **4.8–8.5%** against an independent high-sample reference. All 20 pairs improved at full-frame scale. The silver rim regressed slightly with temporal filtering in that study. [See the later fix and tracked measurements](https://yotizjlzgz2ifnlq-pg.agentspace.page/#en/relay-46/prev/silver/4/1/0). [Frame data](docs/benchmarks/2026-12-28/animation-frames.csv)

Export an MP4, GLB and USDA in [one invocation](interop/three/README.md#multiple-outputs). On a scene with 1,036,800 triangles, peak memory fell **41.7%** at 720p. These are [two NeoBlender revisions](https://github.com/flowith-ai/neoblender/compare/13bbe027...45e6d39d), measured on the same M4 Pro.

| Export | Time before → after | Peak MiB before → after |
|:--|--:|--:|
| 12 frames · 1280 × 720 · 4 spp | 12.89 → **12.34 s** | 932 → **543** |
| 12 frames · Relay · 640 × 400 · 4 spp | 3.61 → 3.58 s | 111 → 111 |
| 120 frames · animated exposure · 192 × 120 · 2 spp | 18.46 → **2.01 s** | 2,419 → **398** |

Each row is the median of three pairs. The first two sum sampled CLI and encoder memory. The small test isolates export overhead. It uses scene snapshots, adds a preview and measures peak RSS via `wait4`. Its 9.2× result applies only to that workload.

**[Compare WebAssembly previews](https://klhbmgm4iwa3eixy-pg.agentspace.page/#en/zephyr/0/guided/3/0)** at 12 spp. Guided luma error fell **4.2–7.9%** across six 800 × 600 frames. Alternating builds at every sample, median preview time fell **12.5–18.3% in Chrome** and **9.8–14.0% in Node** across three scenes. When alternating whole frames, 3 of 12 Chrome pairs were slower. The gzipped full module grew by 68.6 KiB. [Both schedules and run logs](docs/benchmarks/2026-12-28/README.md#webassembly-previews)

**Let a reviewer move the camera.** The [web exporter](interop/web/README.md) prepares a Blender scene for a browser viewer. The first view uses baked lighting. After orbiting the camera, the viewer can trace a new image.

| [![Classroom at viewer mount](docs/benchmarks/2026-12-27/classroom-open.png)](docs/benchmarks/2026-12-27/classroom-open.png) | [![Classroom after orbiting and rendering](docs/benchmarks/2026-12-27/classroom-render.png)](docs/benchmarks/2026-12-27/classroom-render.png) |
|:--:|:--:|
| First view · **170 ms** | After orbit · **9.01 s** at 64 spp |

Classroom by Christophe Seux ([CC0](https://creativecommons.org/publicdomain/zero/1.0/)). One local Chrome run per package at [`2b8c5b9b`](https://github.com/flowith-ai/neoblender/commit/2b8c5b9b), M4 Pro, WebGPU for the final render. From viewer mount, first frames took **110–170 ms** across Classroom, Monster and OGIVE. Conversion, browser startup, transfer and unpacking are separate. [All three viewer runs and export timings](docs/benchmarks/2026-12-27/delivery.json)

### Metal still image quality

Phone, Classroom and Junk Shop completed and passed the image checks on an Apple M6. [See the image errors, sample limits and scene credits](docs/metal-stills.md). This separate test measured image quality only.

### NVIDIA rendering

**Up to 15.38× as fast as Cycles at matched quality on 4K glass.**

NeoBlender matched Cycles and finished sooner in 8 of 9 scenes at 1080p (**5.82×**) and 4 of 5 at 4K (**7.66×**). These are geometric means across matches. On the original turntable the bottle base and tabletop are coplanar. It scored **0/5** at both resolutions. Lifting the bottle by 0.5 mm gave 5/5 at each resolution in a separate control, excluded from the means. [All 14 results, control and method](https://github.com/flowith-ai/neoblender/blob/bcdea236cee982b4d0d4eae5840824eae44728a0/docs/benchmarks/2027-01-01-optix-64/RESULTS.md)

| [<img src="docs/benchmarks/2027-01-01-optix-default/glass-nb.webp" width="640" alt="Clear and frosted glass spheres">](docs/benchmarks/2027-01-01-optix-default/glass-nb.webp) | [<img src="docs/benchmarks/2027-01-01-optix-default/amber-nb.webp" width="640" alt="Lens and metal body of the Amber camera">](docs/benchmarks/2027-01-01-optix-default/amber-nb.webp) | [<img src="docs/benchmarks/2027-01-01-optix-default/relay-nb.webp" width="640" alt="Three dials on the Relay audio console">](docs/benchmarks/2027-01-01-optix-default/relay-nb.webp) |
| :---: | :---: | :---: |
| **Glass**<br>4K **15.38×** | **Amber**<br>1080p **6.28×** | **Relay**<br>4K **5.69×** |
| 0.38 s<br>Cycles 5.89 s | 93 ms<br>Cycles 586 ms | 0.96 s<br>Cycles 5.43 s |

The [tested NVIDIA build](https://github.com/flowith-ai/neoblender/pull/110) used the default still settings without `--optix-quality`. We locked sample caps per scene before comparing with Cycles at 64 samples on five fresh seeds (group G). Times are medians. Speedups use the median of the paired ratios. Both PSNR and SSIM had to match on every seed. Both engines used OptiX tracing and denoising with adaptive sampling on one Alienware 18 Area-51 (Windows 11, RTX 5090 Laptop GPU). Alternating warm timings include PNG output and exclude startup and scene loading.

In a **CLI startup** test on this laptop only, mean time from launch to exit across five scenes fell from 448 to 378 ms with a warm cache and from 1,134 to 674 ms with an empty cache. In an [earlier Linux test](docs/benchmarks/2026-12-28-nvidia/README.md) on an RTX PRO 6000 Blackwell, Cycles took 3.97–5.38× as long across six 1080p scenes at the same 64-sample cap.

### Earlier GPU tests

[Open the Spring split, all ten outcomes and image thresholds](docs/images/readme/README.md). On December 21, 2026, an older Metal build ran faster and passed the image checks on five scenes. Three missed a quality threshold and two did not finish. **Sampling and denoising settings varied by scene.**

An earlier test chose sampling and filtering settings to reach target quality on six repository examples. At the high tier the measured speed was 1.26–2.71× Cycles on an M4 Pro and 3.2–5.7× on a Linux RTX PRO 6000. These were different test batches. Use them for historical context only. [Per-scene results and hardware](docs/images/readme/README.md#apple-and-nvidia-at-three-quality-settings-v02-dev)

## Gallery

Click a study to read its script. These scenes use different framing, shutter and sample settings from the timed stills above.

### Motion study · Zephyr

[![Four orange blades turning behind a fixed brass grille](docs/images/zephyr.webp)](examples/07_zephyr.nb)

[Zephyr](examples/07_zephyr.nb) uses a rotating parent for the blades and an independent camera orbit. The shutter stays open for 0.8 frames. The MP4 plays frames 0 through 59. The GLB keeps the closing key at 60 for a seamless 2.5 second loop.

<details>
<summary>Export a looping GLB and an MP4 with motion blur</summary>

```bash
mkdir -p out
NB_DISABLE_METAL=1 NB_OIDN_DEVICE=cpu neoblender eval examples/07_zephyr.nb --device cpu \
  --out out/zephyr.glb --mp4 out/zephyr.mp4 --mp4-range 0:59 --mp4-pathtrace \
  --shutter 0.8 --motion-steps 16 -s 32 -W 640 -H 384 --look agx-punchy --json
```

The command above renders a preview. The animation shown here uses 128 samples per pixel, 64 shutter steps and a 1280 × 768 source, scaled down for the page. See [CPU motion blur](docs/CPU_RENDERING.md#motion-blur-in-cpu-movies).

</details>

### Macro focus pull · Relay

[![Frames 0, 36 and 71 with the orange, silver and teal dials in focus in succession](docs/images/relay.png)](examples/09_relay.nb)

[Relay](examples/09_relay.nb) moves the camera sideways as it zooms from 63 to 69 mm. The focus moves from the front dial to the back in two steps. The three stills above were rendered at 144 samples per pixel.

<details>
<summary>Keyframe focus and aperture</summary>

```sh
neoblender eval examples/09_relay.nb --device cpu --mp4 relay.mp4 \
  --mp4-pathtrace -W 800 -H 480 -s 48 --look agx-punchy
```

[Animate the optics](docs/CPU_RENDERING.md#changing-focal-length-and-focus-during-a-shot) with `anim_cam("macro",8..32,focus=(451,504),fstop=(3.25,2.75),ease="smooth")`. Focal length uses millimetres. Focus distance uses scene units, which are also millimetres in this example. Studio renders the zoom. The path tracer also renders focus blur.

</details>

### Three lighting setups from one render

<table>
<tr><td width="33%"><img src="docs/images/meridian-gold.png" alt="Meridian, Soft gold"></td><td width="33%"><img src="docs/images/meridian-amber.png" alt="Meridian, Amber rim"></td><td width="33%"><img src="docs/images/meridian-violet.png" alt="Meridian, Violet and cyan"></td></tr>
<tr><td align="center">Soft gold</td><td align="center">Amber rim</td><td align="center">Violet and cyan</td></tr>
</table>

The native CLI stores the key, fill, rim and environment lighting for [Meridian](examples/06_meridian_lightmix.nb) in one EXR. After editing the [light settings](examples/06_meridian_edits.jsonl), rerun just the relight command.

<details>
<summary>Capture the light groups and relight them in a batch</summary>

```bash
mkdir -p out
NB_DISABLE_METAL=1 NB_OIDN_DEVICE=cpu neoblender eval examples/06_meridian_lightmix.nb \
  --device cpu -W 480 -H 288 -s 96 --look agx-punchy \
  --lightmix out/meridian.exr --exr-compression zip --pathtrace out/original.png
NB_DISABLE_METAL=1 NB_OIDN_DEVICE=cpu neoblender relight out/meridian.exr \
  --batch examples/06_meridian_edits.jsonl --out out/looks --json
```

Each line starts from the same capture and produces one file in order, from `edit_0.png` through `edit_2.png`. Use a scalar for brightness or three RGB multipliers to tint a light. Capture again to move a light, change a material or move the camera. See [Light groups](docs/CPU_RENDERING.md#light-groups).

</details>

<details>
<summary>Amber 35 · transparent PNG, lens reflections and a contact shadow</summary>

### Transparent product still · Amber 35

[![Satin silver camera with a teal lens, orange shutter and transparent background](docs/images/amber.png)](examples/08_amber.nb)

The CPU tracer writes [straight-alpha PNGs](docs/CPU_RENDERING.md#transparent-png-stills). Change the backdrop in a compositor. The glass and chrome keep their studio reflections.

```bash
NB_DISABLE_METAL=1 NB_OIDN_DEVICE=cpu neoblender eval examples/08_amber.nb --device cpu \
  --pathtrace out/amber.png --transparent --seed 42 --glass-samples 192 -s 96 -W 720 -H 576 --json
```

For a soft [contact shadow](docs/CPU_RENDERING.md#contact-shadows-on-transparent-pngs) under Amber, append `--contact-shadow 0,0.49,0.9`. The PNG stays transparent around the subject and shadow.

</details>

<details>
<summary>More renders · interiors, a robot arm, a gearbox, a glass pavilion and a still life</summary>

<table>
  <tr>
    <td width="50%" align="center"><img src="docs/images/readme/work-product.jpg" alt="A cream jar, a frosted dropper bottle and a sage tube on stone and plaster podiums, crossed by a slice of window light."><br><sub><b>Skincare still life in window light</b><br>1600×1000, 256 spp · <b>5.5 s</b> on an M4 Pro</sub></td>
    <td width="50%" align="center"><img src="docs/images/readme/work-interior.jpg" alt="A minimal living room with a sofa, floor lamp and round table; low sun through a tall window throws light patches on the oak floor and wall."><br><sub><b>Sunlit living room</b><br>1600×1000, 64 spp · <b>1.9 s</b> on an M4 Pro</sub></td>
  </tr>
  <tr>
    <td width="50%" align="center"><img src="docs/images/readme/work-machine.jpg" alt="An open planetary gearbox in brushed aluminium on a dark plate, with a lime accent ring on the sun gear and the lid set aside."><br><sub><b>Planetary gearbox, brushed aluminium</b><br>1600×1000, 64 spp · <b>0.9 s</b> on an M4 Pro</sub></td>
    <td width="50%" align="center"><img src="docs/images/readme/work-robot.jpg" alt="A white industrial robot arm on a graphite base reaching into a fixture of glass blocks, dark studio."><br><sub><b>Industrial robot arm, Blender-matched IK</b><br>1600×1000, 64 spp · <b>2.4 s</b> on an M4 Pro</sub></td>
  </tr>
  <tr>
    <td colspan="2" align="center"><img width="50%" src="docs/images/readme/work-arch.jpg" alt="A flat-roofed glass pavilion with a wooden core, mirrored in a reflecting pool under a dusk sky."><br><sub><b>Glass pavilion at dusk</b><br>1600×1000, 64 spp · <b>2.3 s</b> on an M4 Pro</sub></td>
  </tr>
</table>

This earlier gallery used Metal on an M4 Pro. Each caption gives the median of three fresh processes including modeling, tracing, denoising and PNG output. [Scenes and commands](docs/images/readme/scenes)

</details>

## Features

<picture>
  <source media="(max-width: 600px) and (prefers-color-scheme: dark)" srcset="docs/images/readme/flow-narrow-dark.svg">
  <source media="(max-width: 600px)" srcset="docs/images/readme/flow-narrow-light.svg">
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/readme/flow-dark.svg">
  <img src="docs/images/readme/flow-light.svg" width="100%" alt="Three ways in: the NeoBlender DSL (.nb), your bpy scripts (.py, run natively) or a live three.js page (WebGL capture). One scene IR: mesh kernel, rigs, animation, lint. Out: images and video (PNG, MP4/GIF, SVG drawings), 3D files (.glb, .usda, .obj, .stl, .3mf) and native .blend through Blender (optional).">
</picture>

**Review in real time.** [Live view](live/README.md) can stream a session to anyone with the room link. Enable sharing only for scenes you want to share.

<details>
<summary>Modeling, rigging, rendering, file formats and automation</summary>

**Modeling**
- Primitives (`box`, `cyl`, `cone`, `prism`, `sphere`, `torus`, `capsule`, `plane`), `extrude`, `revolve`, `loft`, `tube`, and `load` for `.glb` / `.obj` / `.stl` assets.
- Watertight CSG booleans (`cut`, `union`, `intersect`, `merge`): double precision, dual-BVH, generalized winding number fallback near seams, every result checked for open and non-manifold edges.
- Multi-segment bevel and fillet, also on faces with CSG holes; Loop subdivision; solidify/shell; decimate; mirror; linear and radial arrays; instancing.
- Placement without coordinates (`ground`, `on`, `align`, `beside`, `fit`) and semantic edge selectors (`top_rim`, `sharp`, `vertical`, ...).
- Lint: watertightness, genus, volume, penetrations and floating gaps between parts, camera coverage and clipping, temporal issues in animation; silent when clean.

**Animation and rigging**
- Keyframes with linear, eased, cubic, Bézier, spring, bounce and step interpolation; `turntable`, `orbit_cam`, `dolly_cam`, `follow_path`, `oscillate`.
- Armatures with FK and IK. The IK solver is a re-implementation of Blender's default (legacy) IK: bones match Blender's own IK constraint to < 0.001 mm and < 0.0002° on every frame, pole targets and `chain` length included.
- Skinned meshes with 1–4 bone weights per vertex (from bpy); constraints `track_to`, `copy_location`, `copy_rotation`, `limit_location`, `limit_rotation`.
- Path-traced animation with incremental BVH refit (< 0.3 ms per frame), shutter motion blur and a temporal filter against flicker; MP4 and GIF output; 3×3 filmstrips with motion trails for quick review.

**Materials and rendering**
- Principled BSDF: multiscatter GGX metals and dielectric glass, transmission, clearcoat, emission, alpha, procedural wood / marble / noise / checker / brushed textures with analytic bump, anisotropy and noise node graphs (CPU path).
- Area, sun, point and spot lights; studio, overcast, sunset and neon environments; depth of field; homogeneous fog with spectral MIS; Blender's AgX view transform (uses Blender's LUT when installed).
- Render backends include **Metal** (hardware ray tracing, wavefront or megakernel), **NVIDIA** (OptiX on RT cores + CUDA shading, Turing and newer, Linux and Windows builds), **CPU** (4-wide BVH). Owen-scrambled Sobol sampling and adaptive sampling on all of them.
- Denoisers: a Metal UNet running OIDN's own weights, Intel OIDN, the OptiX AI denoiser, and an A-Trous fallback.
- A CPU studio rasterizer (4-view quad, any camera) for checking geometry before paying for a path trace, and dimensioned 4-view SVG drawings.

**bpy compatibility**
- `neoblender bpy script.py` runs trusted bpy scripts through a strict capture adapter into the same scene IR: primitives, BMesh, modifiers (array, bevel, solidify, decimate, closed-mesh boolean), Principled materials and simple noise node graphs, lights, animated cameras, keyframes and actions, armatures with weights and IK, glTF export.
- Unsupported calls are never emulated silently: the whole script goes to real Blender (or, with `--native-only`, you get the reason). `--check-native` checks a script without exporting; `--ir` saves the scene for `neoblender render`.

**Import and export**
- Pure Rust: `.glb` (PBR, instancing, keyframe and skeletal animation), `.usda`, `.obj`, `.stl`, `.3mf`, PNG, SVG, MP4/GIF (FFmpeg).
- Use `eval --frame 10` to [check and deliver one pose](docs/AGENT_DELIVERY.md#deliver-a-specific-pose). The native OBJ, STL and 3MF writers follow the requested frame, including skinning. `--require-expect` checks the pose before writing. GLB and USDA keep the full timeline.
- Through Blender: native `.blend` (collections, shared meshes, node materials, armatures, IK constraints, F-curve actions), Cycles and EEVEE renders, and `neoblender inspect file.blend` for a compact JSON summary of an existing project.

**three.js interop**
- `neoblender three import <url|dir|index.html>` captures a live WebGL page in headless Chrome: evaluated geometry, animation, image maps, camera background, light replay and fog, into the same IR. Render it with the path tracer or export it; `neoblender three export` writes a viewer. Features it cannot reproduce are listed in the capture, not approximated quietly. See [interop/three](interop/three/README.md).

**Command line and resident process**
- One binary: `eval`, `render`, `bpy`, `three`, `inspect`, `blender`, `daemon`, `doctor`, `mcp`, `serve`.
- `neoblender daemon start` keeps the GPU, kernels and denoiser warm; `eval`/`render` are forwarded to it when it is the same build with the same settings, otherwise they run in-process. `NEOBLENDER_DAEMON=auto` starts one on demand.

**Agent integration**
- `--json` on supported commands: one stdout document (`schema: "neoblender-cli-v1"`), artifacts with real paths, byte counts and render statistics, error codes with a repair hint, partial artifacts kept when a later step fails.
- MCP server (`neoblender mcp`, 5 fused tools, about 1,480 schema tokens), HTTP worker (`neoblender serve`: `/health`, `/eval`, `/observe`, `/render`), transactional snapshot and rollback.
- [SKILL.md](SKILL.md) (agent guide, also `neoblender skill`), [llms.txt](llms.txt), [GBNF grammar](grammar/neoblender.gbnf) for constrained decoding, and a private WebAssembly / npm build in [npm/](npm/README.md).
- [Progressive previews](npm/README.md#progressive-previews) refine an authored camera and let you change exposure without retracing. The [CPU guide](docs/CPU_RENDERING.md) covers cache behavior and reproducible comparisons.

</details>

## Limitations

- **Use Blender for hands-on work.** NeoBlender has no desktop editor. For sculpting, physics, hair, Geometry Nodes, shape keys, UV editing and complex shader graphs, keep Blender in the workflow.
- **Run only trusted Python.** The native adapter can run 346 of 363 scripts in the [compatibility corpus](docs/BPY_COMPAT.md). That corpus helped guide development. It covers a slice of the API. Booleans, bevels and smooth normals can differ. Unsupported scripts can fall back to installed Blender unless you pass `--native-only`.
- **Check the target device.** Some shading features and movie filters require the CPU. GPU support depends on the driver, scene and build. The [NVIDIA results](#nvidia-rendering) cover one RTX 5090 Laptop GPU on Windows 11. The resident daemon runs on macOS and Linux.
- **Review critical shots.** Glass can still sparkle in motion. The native IK solver covers Blender’s legacy solver with a subset of its controls. Verify complex rigs and exact material matches in Blender.

## Reference for agents and scripts

<details>
<summary>MCP, HTTP and incremental edits</summary>

```bash
# Claude Code: add the MCP server to this project (.mcp.json), then approve it when Claude Code starts
claude mcp add --scope project neoblender -- "$PWD/target/release/neoblender" mcp

# Any other MCP client: command = /path/to/neoblender, args = ["mcp"] (stdio)

# HTTP worker on 127.0.0.1
mkdir -p out
neoblender serve --port 8765 &
worker=$!
curl -s localhost:8765/health
curl -s -X POST localhost:8765/eval -d '{"code":"part = box(0.6,0.4,0.1) | cut(cyl(0.08,0.3)) | ground()\ncam(\"hero\", frame=\"all\")"}'
curl -s -X POST localhost:8765/render -d '{"mode":"pathtrace","width":640,"height":360,"samples":16}' -o out/http.png
kill "$worker"
```

The MCP server exposes five tools: `nb_eval` (build, lint, preview and export in one call), `nb_observe` (scene diff, one part's topology/contact/framing, export checks, measurements, comparison with a reference picture), `nb_render` (preview, filmstrip, path trace, Cycles/EEVEE, MP4), `nb_blend` (inspect or write `.blend`, guarded bpy) and `nb_tx` (snapshot / rollback / list / drop / reset).

For repeated edits, use the same MCP, HTTP or npm session and send only the changed DSL with `reset: false`. The first edit measures geometry. Subsequent edits reuse unchanged mesh bounds and topology while checking the current pose, camera and contacts. Snapshots share unchanged geometry and can be restored multiple times. Read the next delta to see what the restore changed. Use `nb_tx` with `{"action":"drop","name":"v1"}` to release a saved version while keeping the live scene.

</details>

<details>
<summary>Write a turntable scene and export a GLB, still and movie</summary>

```bash
mkdir -p out
cat > out/quick.nb <<'NB'
units("m")
base = box(1.4, 0.8, 0.12) | bevel(0.02) | ground() | material("walnut")
part = box(0.7, 0.5, 0.12) | cut(cyl(0.09, 0.4, segs=32), at=[(-0.2,0,0),(0.2,0,0)]) | bevel(0.008) | on(base) | material("brushed_steel")
glass = sphere(0.16) | on(part) | material("clear_glass")
env("studio_softbox", strength=1.2)
cam("hero", frame="all", angle=(38,25), fill=0.8)
timeline(fps=24, frames=48)
turntable(part, 0..48, deg=180)
NB
neoblender eval out/quick.nb --lint --json --out out/quick.glb --pathtrace out/quick.png -W 960 -H 540 -s 16
neoblender eval out/quick.nb --json --mp4 out/quick.mp4 --mp4-pathtrace -W 640 -H 360 -s 8
```

</details>

<details>
<summary>Create a bevel, material and camera with Python</summary>

```bash
mkdir -p out
cat > out/hello_bpy.py <<'PY'
import bpy

bpy.ops.wm.read_factory_settings(use_empty=True)

bpy.ops.mesh.primitive_cube_add(size=1.0, location=(0, 0, 0.5))
block = bpy.context.active_object
bevel = block.modifiers.new("Bevel", "BEVEL")
bevel.width = 0.08
bevel.segments = 4
bpy.ops.object.modifier_apply(modifier="Bevel")

steel = bpy.data.materials.new("Steel")
steel.use_nodes = True
bsdf = steel.node_tree.nodes["Principled BSDF"]
bsdf.inputs["Base Color"].default_value = (0.8, 0.8, 0.82, 1.0)
bsdf.inputs["Metallic"].default_value = 1.0
bsdf.inputs["Roughness"].default_value = 0.25
block.data.materials.append(steel)

bpy.ops.mesh.primitive_plane_add(size=6.0)

bpy.ops.object.light_add(type="AREA", location=(2.0, -2.0, 3.0))
bpy.context.active_object.data.energy = 400.0

bpy.ops.object.camera_add(location=(3.2, -3.2, 2.4), rotation=(1.1, 0.0, 0.785))
bpy.context.scene.camera = bpy.context.active_object
PY
neoblender bpy out/hello_bpy.py --native-only --json --out out/hello.glb --pathtrace out/hello.png -W 640 -H 480 -s 16
```

No Blender is started. `--native-only` makes NeoBlender say why when a script is outside its native subset. For example, a GLB export with a modifier left unapplied would differ from Blender's exporter, so NeoBlender refuses instead of guessing; that is why this script applies its bevel. Drop `--native-only` and such scripts run in real Blender automatically; `--blender-only` forces Blender for a side-by-side check. Also try `neoblender bpy examples/05_bpy_compat.py --native-only --pathtrace out/bpy.png`.

</details>

<details>
<summary>Check edits, read JSON, use the Blender bridge or capture three.js</summary>

**Verified edits.** `on(base)` follows edits to the named support within a DSL session. Use `follow=false` for one-time placement. Native `eval --require-expect` and MCP `nb_eval` with `require_expect: true` reject missing or failing checks before writing outputs. The MCP edit rolls back. GLB exports bake IK for playback, and read-back checks channels, timing and key values. Eligible DSL Boolean operations produce editable Blender modifiers after a geometry check. See [delivery tests and limits](docs/AGENT_DELIVERY.md).

**JSON contract.** `--json` works with `eval`, `render`, `bpy`, `three`, `inspect` and `blender`: stdout contains one JSON object (`schema: "neoblender-cli-v1"`, `ok`, `artifacts`, `error` on failure). Check the exit status **and** the artifact list. Each completed artifact includes its actual path, byte count and available render/export statistics; diagnostics go to stderr. `summary.objects.*.wt` reports mesh watertightness, and `--lint` adds contact/topology diagnostics. `requested_spp` is the requested budget, not a claim of the adaptive sampler's actual per-pixel count.

**Blender bridge.** For editable Blender export, use an installed working Blender 5.x or a compatible headless bpy environment. `neoblender blender ping --json` preflights the bridge before you export. If needed set `NEOBLENDER_BLENDER=/path/to/blender` (macOS app executable: `/Applications/Blender.app/Contents/MacOS/Blender`) or `NEOBLENDER_BPY_PYTHON=/path/to/python` (with bpy installed). For parallel sessions choose a distinct short `NEOBLENDER_BLENDER_SOCKET=/tmp/nb-your-task.sock`. Do not share a daemon across simultaneous editing tasks. When a resident Blender cannot be started or reached (for example, a sandbox that forbids local sockets, or Windows), the bridge runs each request in a one-shot Blender process instead (`"bridge_mode": "oneshot"` in `blender ping --json`).

```bash
neoblender blender ping --json
neoblender eval examples/02_studio_product_turntable.nb --blend out/scene.blend --json
neoblender inspect out/scene.blend --json
neoblender blender shutdown
```

**Sandboxes.** Blender and three.js use local subprocesses and sockets. An Agent sandbox may prohibit starting Blender or binding a local HTTP listener for browser capture; a crash or `EACCES/EPERM` is not evidence of a bad scene. Stop dependent steps until preflight/capture succeeds. Ask for the normal execution permission for the specific failing command, then retry; don't disable the sandbox or change security settings. The three.js helper resolves from the current checkout (or the executable's checkout), with `NEOBLENDER_THREE_HOME=/path/to/interop/three` as an explicit override. `npm ci` must have succeeded in that directory. Set `NEOBLENDER_CHROME` to the installed Chrome executable if auto-discovery fails. Quote local paths with query parameters. Capture JSON records exact/approximated/skipped features; inspect it before promising full fidelity. For authoring a native bpy scene, start with `bpy.ops.wm.read_factory_settings(use_empty=True)` in a new script; see the complete [native bpy + animated three.js recipes](SKILL.md#reliable-native-bpy-animation-and-editable-export).

```bash
(cd interop/three && npm ci)
neoblender three import 'interop/three/fixtures/index.html?case=product&variant=0' --out out/three.json --frames 3 --fps 30 --width 320 --height 240 --json
neoblender render out/three.json --pathtrace out/three.png --out out/three.glb -s 4 --json
```

The bpy entrance is a strict native subset, with real Blender fallback for unsupported scripts (unless `--native-only` is used). The three.js entrance captures evaluated triangle geometry and animation; arbitrary shaders, textures, postprocessing and other unsupported features are reported, not silently treated as exact. Existing `.hb` scripts and `hb` / `hyperblend` CLI names remain legacy aliases.

</details>

<details>
<summary>Warm renders, glass sampling, temporal filtering and motion blur</summary>

**Warm renders.** Every `neoblender eval` / `render` process starts the GPU from scratch (Metal device, kernels and denoiser; on NVIDIA the CUDA context and OptiX modules). For many renders in a row, keep one warm process of the same build:

```bash
neoblender daemon start        # warms up once; exits after 30 min idle (--idle-timeout SECS, 0 = never)
neoblender eval examples/01_precision_flange.nb --pathtrace out/a.png -W 640 -H 480 -s 16 --json   # unchanged command, served warm
neoblender daemon status --json
neoblender daemon stop         # --all also stops daemons left by other builds
```

While a daemon of the same build runs, `eval` and `render` hand it their arguments, working directory, umask, environment and stdin/stdout/stderr, and it runs the identical code: byte-identical images, the same `--json` document and exit status, relative paths resolved from the caller's directory. Anything that prevents this silently runs the command in-process instead: no daemon, a different build (the socket is named after the executable's identity, and a daemon whose binary is rebuilt exits), a socket the sandbox forbids, a daemon still busy with another command after about a cold start's worth of waiting (it runs one command at a time), `NB_*`/`HB_*`/`OIDN_*` settings that differ from the daemon's, or a sandboxed caller talking to an unsandboxed daemon. `NEOBLENDER_DAEMON=0` disables forwarding; `NEOBLENDER_DAEMON=auto` starts a daemon in the background (10 min idle timeout) whenever none is running. Killing a command (Ctrl-C, a timeout) stops it in the daemon too. The socket lives in a private `neoblender-<uid>` directory (mode 0700) under the per-user temp dir or `$XDG_RUNTIME_DIR` (`NEOBLENDER_DAEMON_DIR` overrides). The daemon works with the rights of whoever started it, so start it inside the same sandbox as the Agent using it. macOS and Linux; on Windows commands always run in-process. `python3 bench/cli_latency.py --out results/` measures cold vs warm wall time and checks that outputs are identical.

**More commands**

```bash
# Lint, export, studio 4-view quad, SVG drawing and path trace in one call
neoblender eval examples/02_studio_product_turntable.nb --lint --out out/product.glb \
  --render out/quad.png --view quad --draw out/product.svg --pathtrace out/product.png -W 800 -H 600 -s 16

# Spend 24 total samples on visible glass and 12 on the rest of the frame.
neoblender eval examples/02_studio_product_turntable.nb --device cpu \
  --pathtrace out/glass.png --glass-samples 24 -s 12 -W 640 -H 480 --json

# Reduce shimmer with the two adjacent frames at zero shutter. CPU only.
neoblender eval examples/02_studio_product_turntable.nb --device cpu \
  --mp4 out/steady.mp4 --mp4-pathtrace --temporal-filter=centered \
  --glass-samples 24 -s 12 -W 640 -H 480 --json

# Path-traced MP4 with motion blur
# On CPU, 16 samples split across four poses give four paths per pose.
neoblender eval examples/02_studio_product_turntable.nb --mp4 out/product.mp4 --mp4-pathtrace \
  --shutter 0.5 --motion-steps 4 -W 800 -H 600 -s 16

# Re-render twelve scene frames. Keep CPU sample seeds and grain aligned with the full timeline.
neoblender eval examples/02_studio_product_turntable.nb --device cpu \
  --mp4 out/cut.mp4 --mp4-pathtrace --mp4-range 17:28 -W 640 -H 360 -s 8

# Native .blend and a Blender Cycles render of the same scene (needs Blender 5.x)
neoblender eval examples/02_studio_product_turntable.nb --blend out/product.blend --cycles out/cycles.png
```

For glass products, see the [CPU sampling comparison](docs/CPU_RENDERING.md#more-samples-on-visible-glass). The extra samples follow directly visible transmissive surfaces. They also work with LightMix, regions and path-traced movies.

</details>

## Architecture

<details>
<summary>Trace a scene through the Rust crates</summary>

```mermaid
flowchart LR
    DSL["NeoBlender DSL (.nb)<br/>CLI / MCP / HTTP / WASM"] --> IR["neoblender-ir<br/>Double-Precision Scene, Mesh,<br/>Material, Rig, Anim & Constraints"]
    BPY["bpy Python<br/>Strict native adapter"] --> IR
    THREE["three.js WebGL<br/>Sampled scene capture"] --> IR
    IR --> KERNEL["neoblender-kernel<br/>Dual-BVH CSG · Multi-Loop Bevel<br/>Loop Subsurf · Shell · FK/IK Solver"]
    KERNEL --> RENDER["neoblender-render<br/>Metal · OptiX/CUDA · CPU path tracers<br/>Metal NN / OIDN / OptiX denoisers<br/>Studio Raster · SVG · FFmpeg MP4"]
    KERNEL --> EXPORT["neoblender-export<br/>glTF (.glb) · OpenUSD (.usda)<br/>OBJ · STL · 3MF"]
    IR -. "Unix Socket JSON-RPC<br/>(Optional)" .-> BRIDGE["neoblender-bridge + neoblender_bridge<br/>Native .blend Compiler<br/>Cycles / EEVEE"]
```

| Crate | Purpose |
| :--- | :--- |
| `crates/neoblender-ir` | Double-precision scene, mesh, material, lighting, camera, rig, animation and constraint IR |
| `crates/neoblender-kernel` | Watertight primitives, dual-BVH CSG, multi-loop bevel, Loop subsurf, shell, FK/IK solver, lint |
| `crates/neoblender-render` | Metal and NVIDIA (OptiX + CUDA) path tracers, CPU BVH4 tracer, denoisers, temporal filter, studio raster, SVG, MP4 |
| `crates/neoblender-export` | Pure-Rust `.glb`, `.usda`, `.obj`, `.stl`, `.3mf` exporters and importers |
| `crates/neoblender-dsl` | Declarative pipe + timeline + rig/constraint DSL, transactional edits and named snapshots |
| `crates/neoblender-bridge` | Persistent Unix-socket JSON-RPC bridge to headless Blender (`neoblender_bridge/`) |
| `crates/neoblender-cli` | Unified `neoblender` binary (CLI, MCP stdio server, HTTP worker, daemon) |
| `npm/` | Private WebAssembly package with [optional local AgX tables](npm/README.md#matching-agx-across-machines) (build and install the local tarball) |

</details>

## Documentation

- [Architecture](docs/ARCHITECTURE.md) · [NVIDIA backend](docs/NVIDIA.md) · [PBR parity with Cycles](docs/PBR_PARITY.md) · [bpy compatibility](docs/BPY_COMPAT.md) · [Older benchmarks (round 4, M4 Max)](docs/BENCHMARKS.md)
- [Agent DSL reference](SKILL.md) · [GBNF grammar](grammar/neoblender.gbnf) · [three.js interop](interop/three/README.md) · [LLM eval harness](bench/eval/README.md)
- [Contributing](CONTRIBUTING.md) · [Code of Conduct](CODE_OF_CONDUCT.md) · [Security](SECURITY.md) · [Changelog](CHANGELOG.md)
- [CPU rendering](docs/CPU_RENDERING.md) · [Web export](interop/web/README.md) · [Benchmark data and images](docs/benchmarks/2026-12-28/README.md) · [Gallery scenes](docs/images/readme/scenes) · [Historical chart scripts](docs/images/readme/src)

## License

NeoBlender is licensed under the [Apache License 2.0](LICENSE). Vendored OIDN fast-RT weights in `crates/neoblender-render/weights/` are also licensed under Apache-2.0. See [third-party notices](THIRD_PARTY_NOTICES.md) for code and designs from other projects.
