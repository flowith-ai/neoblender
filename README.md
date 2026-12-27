<h1 align="center">NeoBlender</h1>

<p align="center"><strong>Build, check and render 3D from one script.</strong><br>
Models, images and animations for AI agents and pipelines. One Rust CLI with MCP and HTTP.</p>

<p align="center"><a href="README.zh-CN.md">简体中文</a> · <a href="#quickstart">Render the cover</a> · <a href="#benchmarks">Compare with Blender</a> · <a href="#gallery">Gallery</a> · <a href="SKILL.md">Agent guide</a> · <a href="#limitations">Limits</a></p>

<p align="center">
  <a href="docs/images/readme/scenes/solstice.nb"><img src="docs/images/readme/solstice.png" width="100%" alt="Solstice. A gold armillary surrounds a teal marble globe in a flooded observatory. Reflections of the arches and lamps ripple across the water. Open the scene source."></a><br>
  <a href="#benchmarks"><picture>
    <source media="(max-width: 640px)" srcset="docs/benchmarks/2026-12-27/speed-en-mobile.svg">
    <img src="docs/benchmarks/2026-12-27/speed-en.svg" width="100%" alt="Six bpy scripts exported GLB at 12.1–15.8× Blender’s speed with fresh processes. On three CPU stills at a 128 spp cap, NeoBlender ran at 1.55–1.79× Cycles speed and used 50.3–50.7% less peak process memory.">
  </picture></a>
</p>

<p align="center"><sub><a href="docs/images/readme/scenes/solstice.nb">Solstice</a> · rendered in NeoBlender at 1600 × 640, 96 spp · no external assets<br>
Figures below the image come from <a href="docs/benchmarks/2026-12-27/README.md">separate tests</a> on a Mac mini M4 Pro, <a href="https://github.com/realDerekNee/neoblender/commit/9474ce9313f69bfa6ebf21efb637417c77aa8068">9474ce93</a> vs Blender 5.3.0. <a href="#cpu-rendering">Compare image quality</a>.</sub></p>

## Why NeoBlender

- **Building with an agent?** Ask for a five-hole plate. In one call, get a GLB, a dimensioned SVG, four views and a JSON report that confirms the mesh is watertight. [Inspect the actual files](#one-command-four-deliverables).
- **Running a queue of small jobs?** Six supported `bpy` scripts wrote GLBs in **46–49 ms** each, including startup. A resident Blender won four of the six jobs. [See both baselines](#script-to-glb).
- **Rendering without a GPU?** The camera below took **17.78 s and 528 MiB** on four CPU threads. Cycles took **27.50 s and 1,072 MiB**. The lens highlights differ. [Inspect the PNGs](#cpu-rendering).
- **Handing work to an artist?** Export an editable `.blend` through Blender. Keep using Blender for interactive modeling, simulation and complex node graphs.

Write a compact `.nb` scene or run a [supported Python script](docs/BPY_COMPAT.md). Native modeling, checks, GLB export and path tracing work without a Blender installation.

## Quickstart

Build [main](https://github.com/realDerekNee/neoblender/tree/main) with stable Rust and Python 3. On macOS, install Xcode or its Command Line Tools. These examples use Bash. MP4 output also needs FFmpeg.

```bash
git clone --depth 1 --branch main https://github.com/realDerekNee/neoblender.git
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

**Connect an agent.** Give a shell agent [SKILL.md](SKILL.md) or register `neoblender mcp` as a stdio server. The five tools together use about 1,370 schema tokens. For trusted Python scripts, `--native-only` reports unsupported operations and disables fallback to Blender.

```bash
neoblender bpy examples/05_bpy_compat.py --native-only --json --out out/part.glb
```

[More recipes](#reference-for-agents-and-scripts) · [Supported bpy operations](docs/BPY_COMPAT.md) · [CPU rendering guide](docs/CPU_RENDERING.md)

## Benchmarks

We ran **137 processes** on one 64 GB Mac mini M4 Pro. The tests compare [NeoBlender `9474ce93`](https://github.com/realDerekNee/neoblender/commit/9474ce9313f69bfa6ebf21efb637417c77aa8068) with Blender 5.3.0. Times include startup, reading the input and writing the result. Each ratio divides Blender’s median time by NeoBlender’s.

[Method and all 27 PNGs](docs/benchmarks/2026-12-27/README.md) · [Raw timings](docs/benchmarks/2026-12-27/metrics.csv) · [Results JSON](docs/benchmarks/2026-12-27/results.json) · [Recompute the scores](docs/benchmarks/2026-12-27/verify.py)

### CPU rendering

**Look at the lens, the fan grille and the dial in the background.** Click either image for the original 800 × 600 PNG. Both engines used four render threads, AgX, a 128 samples-per-pixel cap, adaptive sampling at 0.01 and OIDN High with accurate prefiltering. Numbers are medians of two runs in reverse order. Memory is peak process RSS.

**[Compare at 3× or 6×](docs/benchmarks/2026-12-27/compare.html)** · After cloning, open `docs/benchmarks/2026-12-27/compare.html` locally and drag the divider. GitHub shows the HTML source.

<table>
  <tr><th width="50%">NeoBlender</th><th width="50%">Cycles</th></tr>
  <tr><td colspan="2" align="center"><b>Amber · F20</b> &nbsp; · &nbsp; 1.55×</td></tr>
  <tr>
    <td align="center" width="50%"><a href="docs/benchmarks/2026-12-27/images/amber-n128.png"><img src="docs/benchmarks/2026-12-27/images/amber-n128.png" width="100%" alt="NeoBlender · Silver camera, leather grain and lens reflections"></a><br><b>17.78 s</b><br>528 MiB</td>
    <td align="center" width="50%"><a href="docs/benchmarks/2026-12-27/images/amber-c128.png"><img src="docs/benchmarks/2026-12-27/images/amber-c128.png" width="100%" alt="Cycles · Silver camera, leather grain and lens reflections"></a><br><b>27.50 s</b><br>1,072 MiB</td>
  </tr>
  <tr><td colspan="2" align="center"><b>Zephyr · F20</b> &nbsp; · &nbsp; 1.61×</td></tr>
  <tr>
    <td align="center" width="50%"><a href="docs/benchmarks/2026-12-27/images/zephyr-n128.png"><img src="docs/benchmarks/2026-12-27/images/zephyr-n128.png" width="100%" alt="NeoBlender · Gold grille and orange fan blades"></a><br><b>13.23 s</b><br>528 MiB</td>
    <td align="center" width="50%"><a href="docs/benchmarks/2026-12-27/images/zephyr-c128.png"><img src="docs/benchmarks/2026-12-27/images/zephyr-c128.png" width="100%" alt="Cycles · Gold grille and orange fan blades"></a><br><b>21.25 s</b><br>1,062 MiB</td>
  </tr>
  <tr><td colspan="2" align="center"><b>Relay · F30</b> &nbsp; · &nbsp; 1.79×</td></tr>
  <tr>
    <td align="center" width="50%"><a href="docs/benchmarks/2026-12-27/images/relay-n128.png"><img src="docs/benchmarks/2026-12-27/images/relay-n128.png" width="100%" alt="NeoBlender · Silver dial in focus between two soft colored dials"></a><br><b>13.43 s</b><br>531 MiB</td>
    <td align="center" width="50%"><a href="docs/benchmarks/2026-12-27/images/relay-c128.png"><img src="docs/benchmarks/2026-12-27/images/relay-c128.png" width="100%" alt="Cycles · Silver dial in focus between two soft colored dials"></a><br><b>24.06 s</b><br>1,070 MiB</td>
  </tr>
</table>

**What do you give up?** These settings cut elapsed time by **35–44%** and peak memory by **about half**. Cycles had lower image error in all three frames. Against each engine’s own 512-sample reference, NeoBlender’s error was 2–5% higher. Against one shared Cycles reference the gap grew to 10–21%, including differences in materials, lighting and display.

<details>
<summary>Image error, lower sample counts and choosing a denoiser</summary>

| Frame | Neo vs own | Neo vs Cycles | Cycles vs own |
|:--|--:|--:|--:|
| Amber | 1.63 | 1.87 | 1.55 |
| Zephyr | 1.97 | 2.25 | 1.87 |
| Relay | 1.07 | 1.16 | 1.05 |

The values are luma RMSE on an 8-bit display scale. Lower is better. The 512-sample references still contain noise. The [full comparison](docs/benchmarks/2026-12-27/README.md) also measures isolated bright pixels and shows the 12, 16, 24 and 128 sample results.

- **Fast previews.** With both caps at 12, NeoBlender’s automatic CPU filter chose Fast and Cycles chose High. Speed was 1.88–2.35×, with 20–23% higher error against each engine’s own reference.
- **Cleaner previews.** Try `NB_DENOISER=quality` and `-s 16`. This took 21–33% less time than Cycles at 12 on the three frames above. Against the shared Cycles reference, only Relay scored better.

Cycles loaded an already converted `.blend`. NeoBlender loaded the `.nb` source. Conversion time was excluded. The sample caps here differ from the factory Cycles cap of 4096. All three stills have zero shutter duration.

</details>

### Script to GLB

The **same six Python files** ran through `neoblender bpy --native-only` and Blender’s Python runtime. Times are in **milliseconds**. Blender’s two numbers show a fresh launch and the script alone in a resident process. The ratio compares fresh launches. Bold marks the fastest way to run each job.

| Script and speedup | Neo | Blender fresh / warm |
|:--|--:|--:|
| [Five-hole plate](docs/benchmarks/2026-12-27/inputs/hs01_plate_holes.py) · 15.75× | **48.5** | 764.6 / 220.6 |
| [Snowman](docs/benchmarks/2026-12-27/inputs/sc05_snowman.py) · 12.67× | **48.0** | 608.4 / 59.1 |
| [Product setup](docs/benchmarks/2026-12-27/inputs/ml01_product_shot.py) · 12.35× | 47.7 | 589.2 / **38.6** |
| [Aligned shelves](docs/benchmarks/2026-12-27/inputs/sc02_shelf_align.py) · 12.13× | 47.8 | 579.3 / **32.1** |
| [Beveled block](docs/benchmarks/2026-12-27/inputs/hs02_rounded_block.py) · 12.40× | 46.4 | 575.7 / **28.3** |
| [Cube](docs/benchmarks/2026-12-27/inputs/cube.py) · 12.45× | 46.1 | 574.1 / **27.3** |

A queue that launches Blender per task pays for startup every time. If Blender is already open, a simple cube is quicker there. For the five Boolean cuts, NeoBlender still took **48.5 ms vs 220.6 ms** in a warm Blender.

The [direct DSL version](docs/benchmarks/2026-12-27/inputs/plate.nb) took **5.15 ms** for GLB alone, median of eight launches. Its bounds and volume matched the plate within measurement tolerance. Triangulation differed (736 vs 765 triangles). Preview and drawing time are extra.

### Agents

On 24 project tasks, agents writing NeoBlender scenes passed **98.6–100%** of first attempts across four models. The same models writing `bpy` passed **90.3–94.4%**. A pass required running code, matching geometry and passing the task’s checks, including hole dimensions, camera placement or IK reach.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/readme/chart-agents-dark.svg">
  <img src="docs/images/readme/chart-agents-light.svg" width="100%"
       alt="Dot plot of first-try pass rate per Claude model, DSL 98.6 to 100 percent vs bpy 90.3 to 94.4 percent; bar chart of code tokens per answer, DSL 177 to 244 vs bpy 532 to 785.">
</picture>

The DSL took **177–244 code tokens** per answer vs 532–785 with `bpy`. Its guide made the input longer (about 4,290 vs 1,440 tokens). The team refined the guide on these tasks and reused the Python runs. This measures familiar tasks. [Model-by-model results](bench/eval/results/sub_v3/summary.md) · [Evaluation design](bench/eval/README.md)

### Animation and web delivery

Export an MP4, GLB and USDA in [one invocation](interop/three/README.md#multiple-outputs). On a scene with 1,036,800 triangles, peak memory fell **41.7%** at 720p. These are [two NeoBlender revisions](https://github.com/realDerekNee/neoblender/compare/13bbe027...45e6d39d), measured on the same M4 Pro.

| Export | Time before → after | Peak MiB before → after |
|:--|--:|--:|
| 12 frames · 1280 × 720 · 4 spp | 12.89 → **12.34 s** | 932 → **543** |
| 12 frames · Relay · 640 × 400 · 4 spp | 3.61 → 3.58 s | 111 → 111 |
| 120 frames · animated exposure · 192 × 120 · 2 spp | 18.46 → **2.01 s** | 2,419 → **398** |

Each row is the median of three pairs. The first two sum sampled CLI and encoder memory. The small test isolates export overhead. It uses scene snapshots, adds a preview and measures peak RSS via `wait4`. Its 9.2× result applies only to that workload.

**Let a reviewer move the camera.** The [web exporter](interop/web/README.md) prepares a Blender scene for a browser viewer. The first view uses baked lighting. After orbiting the camera, the viewer can trace a new image.

| [![Classroom at viewer mount](docs/benchmarks/2026-12-27/classroom-open.png)](docs/benchmarks/2026-12-27/classroom-open.png) | [![Classroom after orbiting and rendering](docs/benchmarks/2026-12-27/classroom-render.png)](docs/benchmarks/2026-12-27/classroom-render.png) |
|:--:|:--:|
| First view · **170 ms** | After orbit · **9.01 s** at 64 spp |

Classroom by Christophe Seux ([CC0](https://creativecommons.org/publicdomain/zero/1.0/)). One local Chrome run per package at [`2b8c5b9b`](https://github.com/realDerekNee/neoblender/commit/2b8c5b9b), M4 Pro, WebGPU for the final render. From viewer mount, first frames took **110–170 ms** across Classroom, Monster and OGIVE. Conversion, browser startup, transfer and unpacking are separate. [All three viewer runs and export timings](docs/benchmarks/2026-12-27/delivery.json)

### Metal still image quality

Phone, Classroom and Junk Shop completed and passed the image checks on an Apple M6. [See the image errors, sample limits and scene credits](docs/metal-stills.md). This separate test measured image quality only.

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
- MCP server (`neoblender mcp`, 5 fused tools, about 1,370 schema tokens), HTTP worker (`neoblender serve`: `/health`, `/eval`, `/observe`, `/render`), transactional snapshot and rollback.
- [SKILL.md](SKILL.md) (agent guide, also `neoblender skill`), [llms.txt](llms.txt), [GBNF grammar](grammar/neoblender.gbnf) for constrained decoding, and a private WebAssembly / npm build in [npm/](npm/README.md).
- [Progressive previews](npm/README.md#progressive-previews) refine an authored camera and let you change exposure without retracing. The [CPU guide](docs/CPU_RENDERING.md) covers cache behavior and reproducible comparisons.

</details>

## Limitations

- **Use Blender for hands-on work.** NeoBlender has no desktop editor. For sculpting, physics, hair, Geometry Nodes, shape keys, UV editing and complex shader graphs, keep Blender in the workflow.
- **Run only trusted Python.** The native adapter can run 346 of 363 scripts in the [compatibility corpus](docs/BPY_COMPAT.md). That corpus helped guide development. It covers a slice of the API. Booleans, bevels and smooth normals can differ. Unsupported scripts can fall back to installed Blender unless you pass `--native-only`.
- **Check the target device.** Some shading features and movie filters require the CPU. GPU support depends on the driver, scene and build. The NVIDIA measurements in the archive used Linux on an RTX PRO 6000. Windows was compile-checked. The resident daemon runs on macOS and Linux.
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
- [CPU rendering](docs/CPU_RENDERING.md) · [Web export](interop/web/README.md) · [Benchmark data and images](docs/benchmarks/2026-12-27/README.md) · [Gallery scenes](docs/images/readme/scenes) · [Historical chart scripts](docs/images/readme/src)

## License

License selection is pending maintainer decision (see release notes / repository metadata once finalized). Vendored OIDN fast-RT weights in `crates/neoblender-render/weights/` are licensed under Apache-2.0.
