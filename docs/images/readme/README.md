# GPU benchmark archive

[简体中文](README.zh-CN.md) · [Current overview](../../../README.md) · [CPU and scripting results](../../benchmarks/2026-12-27/README.md)

These historical comparisons use different renderer versions, devices and sampling rules. Compare results within a row. The 3.7× headline in the archived artwork refers to Spring alone.

## Benchmarks

December 21, 2026 · Mac mini M4 Pro · Metal on both sides. These are warm frames from build `9ef956ac`. In this archive, “equal quality” means that a render met the image thresholds in the table. Compare the [separate CPU tests](../../benchmarks/2026-12-27/README.md) for matched sampling settings.

| Suite | Result |
|:--|:--|
| Ten scenes | <!-- results:why-inline -->faster at equal quality on 5 of 10 scenes ([benchmarks](#benchmarks))<!-- /results:why-inline --> |

Spring had the largest speed ratio. NeoBlender used 12 samples and Cycles used 32 with adaptive sampling and render denoising off. Both halves of the split image were denoised after timing.

### All ten scenes from the December 21 test

Five scenes passed the image checks and ran faster. Three missed a quality threshold and two did not finish. The ratios below describe warm frames on the archived build. **Cycles settings varied by scene.** The table does not predict speed with both renderers' default settings. See the [recorded settings](#how-this-build-was-measured).

<!-- results:hero -->
<p align="center">
  <img src="./hero-en.jpg" width="100%" alt="NeoBlender ran at 3.7× Cycles speed on the fastest scene in this test. Spring (Blender Studio), frame 5, 2164×1080. NeoBlender on the left took 3.5 s, Cycles on the right took 12.8 s.">
</p>

<p align="center">Spring used 32 Cycles samples per pixel with adaptive sampling and denoising off. We denoised both sides after timing. <a href="./compare-en.jpg">View before denoising</a></p>
<!-- /results:hero -->

<!-- results:scoreboard -->
<picture>
  <source media="(prefers-color-scheme: dark)" srcset="./scoreboard-en-dark.svg">
  <img src="./scoreboard-en-light.svg" width="100%" alt="Faster than Blender Cycles at equal image quality on 5 of 10 scenes. Spring 3.68×, Phone 2.12×, Classroom 1.24×, Monster 1.24×, Junk Shop 1.04×, Perfume: 200% detail check failed, Barcelona Pavilion: noise and bias over the limit, Lone Monk: slower, noise and bias over the limit, Racing car: incomplete (unsupported compositor inputs), Scanlands: incomplete (unsupported geometry queries).">
</picture>
<!-- /results:scoreboard -->

<!-- results:compare -->
<!-- /results:compare -->

<!-- results:records -->
<!-- /results:records -->

<!-- results:firstframe -->
<!-- /results:firstframe -->

<!-- results:film -->
<!-- /results:film -->

<!-- results:suite-table -->
| Scene | Cycles | NeoBlender | Speed-up at equal quality, or why not |
|---|---:|---:|---|
| Spring (Blender Studio production scene) | 12.8 s | 3.5 s | **3.68×** |
| Phone (Product lighting and highlights) | 1,507 ms | 712 ms | **2.12×** |
| Classroom (Indirect indoor light) | 3.0 s | 2.4 s | **1.24×** |
| Monster (Fur and scene lighting) | 1,917 ms | 1,550 ms | **1.24×** |
| Junk Shop (Blender Studio production scene) | 2.4 s | 2.3 s | **1.04×** |
| Perfume (Glass, shadows and reflections) | — | — | 200% detail check failed |
| Barcelona Pavilion (Architecture, daylight and glass, untuned) | — | — | noise and bias over the limit |
| Lone Monk (Interior and exterior exposure, untuned) | — | — | slower, noise and bias over the limit |
| Racing car (Automotive paint and reflections, untuned) | — | — | incomplete (unsupported compositor inputs) |
| Scanlands (Landscape and terrain, untuned) | — | — | incomplete (unsupported geometry queries) |

**Machine**: Mac mini M4 Pro (20-core GPU, 64 GB). **Engines**: NeoBlender Metal vs Cycles Metal, Blender 5.3.0. **Equal-quality bar**: same high-sample Cycles reference, noise no higher than Cycles and bias ≤2% (≤3% per channel). **Build**: FREEZE-2 `9ef956ac45db03830974ec944cadf104a9fc4a34` (`explore/renderer-integrated`), every scene on the same machine in the same batch.
<!-- /results:suite-table -->

<!-- results:scene-credits -->
**Scene credits and licences**

- Spring: © Blender Foundation | cloud.blender.org/spring, [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/), [source](https://studio.blender.org/projects/spring/pages/about/)
- Classroom: by Christophe Seux, [CC0](https://creativecommons.org/publicdomain/zero/1.0/), [source](https://web.archive.org/web/20250529132156/https://www.blender.org/download/demo-files/)
- Monster: Monster Under the Bed by Metin Seven, based on 2D concept art by Blake Stevenson, CC BY, [source](https://web.archive.org/web/20250529132156/https://www.blender.org/download/demo-files/)
- Junk Shop: The Junk Shop by Alex Treviño, original concept by Anaïs Maamar, CC BY, [source](https://download.blender.org/archive/gallery/blender-splash-screens/blender-2-81/)
- Barcelona Pavilion: Barcelona Pavillion, archviz demo from eMirage, CC BY, [source](https://web.archive.org/web/20250529132156/https://www.blender.org/download/demo-files/)
- Lone Monk: Lone Monk by Carlo Bergonzini / Monorender, CC BY, Lone Monk .blend, README text block: “CC-BY | Creator: Carlo Bergonzini / Monorender”
- Racing car: Racing Car by Pokedstudio, CC BY-SA, [source](https://web.archive.org/web/20250529132156/https://www.blender.org/download/demo-files/)
- Scanlands: Scanlands by Piotr Krynski, CC BY-SA, [source](https://web.archive.org/web/20250529132156/https://www.blender.org/download/demo-files/)

We cropped, denoised, combined and labelled two renders of the same Spring frame for the banner. We measured image quality before this processing.
<!-- /results:scene-credits -->

### How this build was measured

- **Four project scenes.** [Spring](https://github.com/realDerekNee/neoblender/blob/4626229d5bd0a48913369483e6342d6ee4f376af/reports/renderer-integrated/r14/final2/final/huge/spring/cycles/result.json), [Junk Shop](https://github.com/realDerekNee/neoblender/blob/4626229d5bd0a48913369483e6342d6ee4f376af/reports/renderer-integrated/r14/final2/final/huge/junk/cycles/result.json), [Classroom](https://github.com/realDerekNee/neoblender/blob/4626229d5bd0a48913369483e6342d6ee4f376af/reports/renderer-integrated/r14/final2/final/huge/classroom/cycles/result.json) and [Monster](https://github.com/realDerekNee/neoblender/blob/4626229d5bd0a48913369483e6342d6ee4f376af/reports/renderer-integrated/r14/final2/final/huge/monster/cycles/result.json) used 32 samples per pixel in Cycles with adaptive sampling and render denoising disabled. For these four, the table uses the median of the last two of three runs. [NeoBlender used 12 samples in all four scenes](https://github.com/realDerekNee/neoblender/blob/4626229d5bd0a48913369483e6342d6ee4f376af/reports/renderer-integrated/r14/final2/final/hot.csv). Spring and Junk Shop included project compositing. Classroom and Monster included OIDN denoising.
- **Phone.** [Cycles](https://github.com/realDerekNee/neoblender/blob/4626229d5bd0a48913369483e6342d6ee4f376af/reports/renderer-integrated/r14/final2/final/stills/phone_dark/cycles/record.json) used adaptive sampling at 0.05, a cap of 256 and Open Image Denoise. [NeoBlender](https://github.com/realDerekNee/neoblender/blob/4626229d5bd0a48913369483e6342d6ee4f376af/reports/renderer-integrated/r14/final2/final/phone_dark-trials.csv) used a threshold of 0.017, a cap of 144 and denoising. Compare times only within each row.
- **Build and hardware.** The [full report](https://github.com/realDerekNee/neoblender/blob/4626229d5bd0a48913369483e6342d6ee4f376af/reports/renderer-integrated/r14/final2/README-DATA.md) covers FREEZE-2 `9ef956ac` on one Mac mini M4 Pro. A single queue serialized GPU work.
- **Image thresholds.** Both sides are scored against the same high-sample Cycles reference: NeoBlender's noise may be no higher than Cycles', whole-image bias at most 2 % and at most 3 % per channel.
- **Physics.** FREEZE-2 itself re-ran the physics suite: CPU and Metal, product and strict tiers, 45/45 each, small lights 6/6 each. The fuller audit ran on the previous freeze, FREEZE `556902f7`: 1,000 random scenes against Cycles 5.3 CPU, 979/987 (99.19 %) pass with indirect clamping on (R5 settings) and 929/987 (94.12 %) with clamping off (R6); white furnace 9/9; the fixed-budget spatial check is 7/9 (two refraction images still over the limit).

<!-- results:records-table -->
<!-- /results:records-table -->

<!-- results:records-note -->
<!-- /results:records-note -->

### Apple and NVIDIA at three quality settings (v0.2-dev)

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="./chart-speed-dark.svg">
  <img src="./chart-speed-light.svg" width="100%"
       alt="Bar chart of NeoBlender's speed-up over Cycles at equal quality for six scenes and three quality tiers, on an Apple M4 Pro and on an NVIDIA RTX PRO 6000.">
</picture>

On the RTX PRO 6000 NeoBlender is 3.2–5.7× faster than Cycles at high quality (4.1–6.2× medium, 4.6–7.1× preview). On the Mac it is 5.3–7.4× faster at preview quality and 2.3–4.5× at medium, but only **1.3–2.7×** at high quality. The reason is the denoiser: at 128-sample quality NeoBlender on the Mac needs the high-quality OIDN network, which runs on the CPU (about 0.6 s per 720p frame), while the GPU network it ships for Metal has only OIDN's "fast" weights. On NVIDIA the OptiX denoiser runs on the GPU. Running OIDN's high-quality weights on Metal is the next step.

<details>
<summary>Data table</summary>

| Scene | Mac preview | Mac medium | Mac high | NVIDIA preview | NVIDIA medium | NVIDIA high |
|---|---:|---:|---:|---:|---:|---:|
| Glass (`q01`) | 5.37× | 3.38× | 2.03× | 5.6× | 4.2× | 3.5× |
| Caustics (`q02`) | 5.33× | 3.40× | 1.48× | 5.1× | 4.5× | 5.7× |
| Product turntable | 6.05× | 4.49× | 2.71× | 4.6× | 5.0× | 4.3× |
| Robot arm | 7.38× | 4.20× | 2.23× | 7.1× | 6.2× | 3.5× |
| Precision flange | 7.09× | 3.82× | 2.08× | 5.5× | 4.1× | 3.2× |
| Pavilion | 5.76× | 2.30× | 1.26× | 5.4× | 4.5× | 3.2× |

Mac: Mac mini M4 Pro (14-core CPU, 20-core GPU), NeoBlender Metal vs Cycles Metal (Blender 5.3.0, MetalRT). Glass and caustics: round 16, re-run on the NeoBlender side after the NVIDIA round-5 merge. Turntable, robot arm, flange and pavilion: re-run on 12-16 after their cameras were widened to keep every object in the 16:9 frame and the flange's bolts were seated in their holes (v0.2-dev e7f56da). NVIDIA: RTX PRO 6000 Blackwell (96 GB), NeoBlender OptiX + CUDA vs Cycles OptiX, NVIDIA round 3 (commit 3527c95), with those four scenes' earlier cameras and bolts (not re-run). Example high-tier times on the Mac: turntable 2.04 s vs 5.54 s, robot arm 0.87 s vs 1.93 s, pavilion 1.43 s vs 1.80 s.
</details>

### Method for the six scenes

- **Quality target.** Each renderer renders every scene to 16,384 samples per pixel, and each image is scored by its PSNR against the same renderer's own converged image. The three tiers are the PSNR NeoBlender's default settings reach at 4, 16 and 128 samples. For each tier, each renderer gets its fastest setting that reaches it: fixed or adaptive sampling, any of its denoisers (Cycles: OIDN or OptiX; NeoBlender: Metal NN, OIDN or OptiX), with time interpolated on a log scale between measured points.
- **Same machine, both warm.** 1280×720 on both sides. NeoBlender renders in-process; Cycles renders with persistent data inside one Blender process, so neither pays start-up. Mac runs started only when no other process used more than 150% CPU and the load average was below 6; the 12-16 re-run also sampled every 10 s while it ran and redid any run during which another process went above that.
- **Convergence on this set.** Converged images agree to 57.9 dB (flange), 56.4 (robot arm), 54.8 (pavilion), 53.1 (glass) and 52.2 dB (caustics). The turntable differs by design (36.6 dB): where the vase sits exactly on the plinth Cycles goes dark, and NeoBlender follows a 10 µm-gap reference instead ([PBR_PARITY.md](../../PBR_PARITY.md)).
- **The scenes are NeoBlender's own.** All six come from this repository (`bench/scenes/`, `examples/`) and use only what NeoBlender renders natively; complex shader node graphs, hair, particles and other features it hands to Blender are not in the comparison, and there are no third-party or Blender demo scenes yet.
- **Two measurement problems that hurt Cycles were fixed first** (Mac round): Blender 5.x ignores `sample_offset` unless `use_sample_subset` is on, so chunked "16,384-sample" Cycles references were really about 1,024 samples; and Cycles' dithered output, scored against an undithered reference, capped its PSNR at about 53.6 dB. Both fixes raised Cycles' high-tier scores and lowered NeoBlender's speed-ups. The charts show the corrected numbers.

Rerun it: `python3 bench/mac_vs_cycles.py --out DIR` on a Mac, `python3 bench/nvidia_vs_cycles.py --out DIR` on an NVIDIA machine (build steps at the top of each script).

### Converged images

<table>
  <tr>
    <td><img src="./split-q02_caustics.jpg" alt="Caustics scene: left part rendered by Cycles, right part by NeoBlender; the caustic crosses the seam without a visible change."></td>
    <td><img src="./split-03_robot_arm_ik.jpg" alt="Robot arm scene: left half Cycles, right half NeoBlender."></td>
  </tr>
</table>

Left of the line Cycles, right of it NeoBlender, both converged. The rules NeoBlender follows to match Cycles (GGX multiscatter, glass, layering, light sampling, contact) are written down, with tests, in [docs/PBR_PARITY.md](../../PBR_PARITY.md). The CPU, Metal and NVIDIA backends render the same image: GPU-vs-CPU parity tests require more than 50 dB.

### Animation

<p align="center"><img src="./anim-nvidia.jpg" width="80%" alt="Frames 0, 30 and 60 of the turntable animation: NeoBlender at 8 samples, 24.3 ms per frame, next to Cycles at 32 samples, 290 ms per frame."></p>

Animations reuse the scene on the GPU and only refit what moved. On the RTX PRO 6000 the turntable renders at 8 samples in **24.3 ms per frame**; Cycles needs 182 ms per frame for the same quality: **7.5×** (7.2× at 64-sample quality). On the robot arm, Cycles' lowest setting (16 samples) already overshoots NeoBlender's 8-sample quality, so the gain there is at most 9.4×; at 64-sample quality it is 3.9×. On the Mac the 61-frame 640×480 turntable renders in 1.6 s at 12 samples. (The NVIDIA frames show the turntable's earlier, closer camera.) (Cycles' column shows a darker vase base: that is the exact-contact difference described above.)

### Latency

| | Before | After |
|---|---:|---:|
| First render on a fresh NVIDIA machine (no OptiX cache), turntable / glass / robot arm | 10.5 / 5.6 / 4.6 s | **2.1 / 2.0 / 2.0 s** |
| Mac, one CLI render, cold process vs `neoblender daemon`: flange 640×480, 16 spp | 82.0 ms | **50.6 ms** |
| Same, turntable | 125.7 ms | **73.3 ms** |
| Same, `render` of a saved scene IR | 50.6 ms | **15.4 ms** |

Agents often start in a fresh sandbox, so the cold path matters as much as the warm one. With the daemon running, `eval` and `render` are forwarded to it and produce byte-identical files and JSON.

### Earlier resident Blender test

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="./chart-bpy-dark.svg">
  <img src="./chart-bpy-light.svg" width="100%"
       alt="Bar chart of wall time per bpy script: NeoBlender native 66 to 82 ms, Blender resident 70 to 379 ms.">
</picture>

Round 15 used a MacBook and Blender 5.2.3 in a resident process. For Blender 5.3.0 on the Mac mini, see the [fresh and warm script comparison](../../benchmarks/2026-12-27/README.md).
