# NeoBlender and Blender on the same Mac

[简体中文](README.zh-CN.md) · [Back to NeoBlender](../../../README.md) · [CSV](metrics.csv) · [JSON](results.json) · [PNG SHA-256](images.csv)

This is the source for the headline results. On December 27, 2026, we tested a release build of [NeoBlender `9474ce93`](https://github.com/flowith-ai/neoblender/commit/9474ce9313f69bfa6ebf21efb637417c77aa8068) and Blender 5.3.0 (`02f0899d78e3`) on one 64 GB Mac mini M4 Pro, macOS 27.0.1. The headline covers CPU stills and script exports.

**[Compare all three scenes online](https://ycfadzbaog3jkkzv-pg.agentspace.page/#en)**. Drag the divider, change the sample caps or switch the error reference. Click any setting below for its PNG. For offline use, download this directory including `images/` and open [compare.html](compare.html) in a browser.

## Stills and image error

Both sides use four render threads, 800 × 600 RGB8 PNG, AgX at 0 EV, zero shutter duration and the same camera pose. Both use CPU OIDN, adaptive threshold 0.01 and automatic minimum samples. Sample counts are caps. At 12, NeoBlender chose Fast and Cycles used High with Accurate prefiltering. The NeoBlender High rows set `NB_DENOISER=quality`. At 24, automatic selection chose High on Amber and Fast on the other two.

**Reading the table.** Seconds and peak process RSS in MiB are separate medians. Time starts at launch and ends at process exit after PNG output. Own and Shared give luma RMSE vs each renderer’s own reference or a shared Cycles reference. Lower is better. The last two columns show local outlier rates.

### Amber · F20

[Scene source](https://github.com/flowith-ai/neoblender/blob/9474ce9313f69bfa6ebf21efb637417c77aa8068/examples/optics/amber-motion.nb) · [NeoBlender 512](images/amber-nr.png) · [Cycles 512](images/amber-cr.png)

<p><a href="images/amber-n128.png"><img width="49%" src="images/amber-n128.png" alt="NeoBlender · Silver camera, leather grain and lens reflections"></a> <a href="images/amber-c128.png"><img width="49%" src="images/amber-c128.png" alt="Cycles · Silver camera, leather grain and lens reflections"></a></p>

| PNG | Runs | s | MiB | Own | Shared | White glint | Blue glint |
| :-- | --: | --: | --: | --: | --: | --: | --: |
| [Neo 12 Auto](images/amber-neo.png) | 4 | 1.91 | 228.0 | 3.37 | 3.42 | 4.76% | 1.67% |
| [Cycles 12](images/amber-cycles.png) | 4 | 3.60 | 1071.3 | 2.77 | 2.77 | 6.67% | 2.70% |
| [Neo 12 High](images/amber-nh.png) | 3 | 2.25 | 518.9 | 2.90 | 3.01 | 4.02% | 0.81% |
| [Neo 16 High](images/amber-n16.png) | 3 | 2.84 | 515.9 | 2.65 | 2.78 | 3.17% | 0.90% |
| [Neo 24 Auto](images/amber-more.png) | 3 | 3.97 | 513.1 | 2.43 | 2.57 | 3.28% | 0.77% |
| [Neo 128 High](images/amber-n128.png) | 2 | 17.78 | 528.4 | 1.63 | 1.87 | 2.33% | 0.51% |
| [Cycles 128](images/amber-c128.png) | 2 | 27.50 | 1071.8 | 1.55 | 1.55 | 2.96% | 0.68% |

### Zephyr · F20

[Scene source](https://github.com/flowith-ai/neoblender/blob/9474ce9313f69bfa6ebf21efb637417c77aa8068/examples/optics/zephyr-motion.nb) · [NeoBlender 512](images/zephyr-nr.png) · [Cycles 512](images/zephyr-cr.png)

<p><a href="images/zephyr-n128.png"><img width="49%" src="images/zephyr-n128.png" alt="NeoBlender · Gold grille and orange fan blades"></a> <a href="images/zephyr-c128.png"><img width="49%" src="images/zephyr-c128.png" alt="Cycles · Gold grille and orange fan blades"></a></p>

| PNG | Runs | s | MiB | Own | Shared | Rim | Grille |
| :-- | --: | --: | --: | --: | --: | --: | --: |
| [Neo 12 Auto](images/zephyr-neo.png) | 4 | 1.63 | 227.6 | 3.59 | 3.81 | 17.99% | 10.95% |
| [Cycles 12](images/zephyr-cycles.png) | 4 | 3.20 | 1062.5 | 2.92 | 2.92 | 12.58% | 7.79% |
| [Neo 12 High](images/zephyr-nh.png) | 3 | 1.97 | 515.5 | 3.11 | 3.32 | 16.10% | 7.35% |
| [Neo 16 High](images/zephyr-n16.png) | 3 | 2.49 | 515.8 | 2.90 | 3.12 | 13.69% | 7.20% |
| [Neo 24 Auto](images/zephyr-more.png) | 3 | 3.15 | 222.8 | 3.07 | 3.34 | 13.69% | 8.51% |
| [Neo 128 High](images/zephyr-n128.png) | 2 | 13.23 | 528.0 | 1.97 | 2.25 | 5.08% | 4.75% |
| [Cycles 128](images/zephyr-c128.png) | 2 | 21.25 | 1062.0 | 1.87 | 1.87 | 7.17% | 4.58% |

### Relay · F30

[Scene source](https://github.com/flowith-ai/neoblender/blob/9474ce9313f69bfa6ebf21efb637417c77aa8068/examples/optics/relay-motion.nb) · [NeoBlender 512](images/relay-nr.png) · [Cycles 512](images/relay-cr.png)

<p><a href="images/relay-n128.png"><img width="49%" src="images/relay-n128.png" alt="NeoBlender · Silver dial in focus between two soft colored dials"></a> <a href="images/relay-c128.png"><img width="49%" src="images/relay-c128.png" alt="Cycles · Silver dial in focus between two soft colored dials"></a></p>

| PNG | Runs | s | MiB | Own | Shared | Dial crest | Grooves |
| :-- | --: | --: | --: | --: | --: | --: | --: |
| [Neo 12 Auto](images/relay-neo.png) | 4 | 1.35 | 230.6 | 2.51 | 2.57 | 0.97% | 0.00% |
| [Cycles 12](images/relay-cycles.png) | 4 | 3.17 | 1068.5 | 2.09 | 2.09 | 0.32% | 0.00% |
| [Neo 12 High](images/relay-nh.png) | 3 | 1.69 | 523.7 | 2.19 | 2.25 | 0.11% | 0.00% |
| [Neo 16 High](images/relay-n16.png) | 3 | 2.13 | 523.4 | 1.93 | 2.00 | 0.16% | 0.00% |
| [Neo 24 Auto](images/relay-more.png) | 3 | 2.61 | 227.4 | 2.00 | 2.05 | 0.22% | 0.00% |
| [Neo 128 High](images/relay-n128.png) | 2 | 13.43 | 530.7 | 1.07 | 1.16 | 0.16% | 0.00% |
| [Cycles 128](images/relay-c128.png) | 2 | 24.06 | 1069.5 | 1.05 | 1.05 | 0.05% | 0.00% |

### Check the next frame

An exploratory run compared NeoBlender 16 High with Cycles 12 High on the next frame of each scene. Across both frames of all three scenes, NeoBlender scored lower against each engine’s own reference. Only Relay scored lower against the shared reference. These extra frames ran once per side and do not contribute to the headline ratios.

| Frame | s, Neo / Cycles | Own, Neo / Cycles | Shared, Neo / Cycles |
| :-- | --: | --: | --: |
| Amber F21 | 2.95 / 3.67 | 2.66 / 2.79 | 2.82 / 2.79 |
| Zephyr F21 | 2.51 / 3.27 | 2.93 / 2.99 | 3.18 / 2.99 |
| Relay F31 | 2.19 / 3.39 | 1.90 / 2.05 | 1.98 / 2.05 |

## Scripts and geometry

| Script and speedup | Neo | Blender fresh / warm |
|:--|--:|--:|
| [Five-hole plate](inputs/hs01_plate_holes.py) · 15.75× | **48.5** | 764.6 / 220.6 |
| [Snowman](inputs/sc05_snowman.py) · 12.67× | **48.0** | 608.4 / 59.1 |
| [Product setup](inputs/ml01_product_shot.py) · 12.35× | 47.7 | 589.2 / **38.6** |
| [Aligned shelves](inputs/sc02_shelf_align.py) · 12.13× | 47.8 | 579.3 / **32.1** |
| [Beveled block](inputs/hs02_rounded_block.py) · 12.40× | 46.4 | 575.7 / **28.3** |
| [Cube](inputs/cube.py) · 12.45× | 46.1 | 574.1 / **27.3** |

Times are in milliseconds. The ratio compares fresh launches. Each script resets the scene and writes `output.glb`. Each job ran six times with `--native-only` and three times in a fresh background Blender. The order alternated. Three other Blender processes each ran three rounds. The in-process timer included script loading, reset, modeling and export. We discarded each process’s warm-up round. Fresh-process times include startup with normal OS file caching.

| Geometry | Triangles, Neo / Blender | Max bounds delta, mm | Volume delta, % |
| :-- | --: | --: | --: |
| Cube | 12 / 12 | 0.0000000 | 0.00000000 |
| Five-hole plate | 736 / 765 | 0.0000000 | 0.00000003 |
| Beveled block | 44 / 44 | 0.0000000 | 0.00000283 |
| Product setup | 2460 / 2460 | 0.0000238 | 0.00003804 |
| Aligned shelves | 160 / 160 | 0.0000370 | 0.00000458 |
| Snowman | 6670 / 6670 | 0.0006557 | 0.00011357 |

The bounds metric uses the largest absolute difference among six bounding coordinates. Volume sums the absolute signed volumes of the meshes and takes Blender as the denominator. Topology, triangulation, normals and materials may differ. The [plate DSL](inputs/plate.nb) is a separate implementation, timed for GLB alone. Eight launches gave a 5.15 ms median.

## How to verify these results

Start at the repository root. The first command uses only the Python 3 standard library. The second also needs Pillow, NumPy and SciPy. Neither starts Blender.

```bash
python3 docs/benchmarks/2026-12-27/verify.py
python3 docs/benchmarks/2026-12-27/verify.py --pixels
```

- [metrics.csv](metrics.csv) has 137 process records, plus 18 warm-ups and 36 measured scripts inside the three resident Blender processes. Of the 137, 65 relate to modeling and 72 to rendering. The archived Cycles references were generated separately.
- Wall time covers process launch through exit. Peak RSS comes from macOS `wait4` in bytes, divided by 1,048,576. It excludes system-wide memory pressure. The process may use helper threads beyond the four render threads. At 12 samples we alternated the order over four runs per side. The 128 group reverses the order on the second run. Two timings per side give a rough comparison.
- [results.json](results.json) contains the medians, ranges, bounds, triangle counts, sample windows and error values. [images.csv](images.csv) maps the first repeat and reference files to the published PNGs. Only Blender’s `File` metadata field containing a local path was removed from the nine Cycles PNGs. Their color profiles and compressed pixel streams are intact. All repeats for each tested configuration had the same decoded RGB values.
- The reference seed was 51043. NeoBlender used adaptive sampling with a 512 cap. Cycles used exactly 512. Each reference was made by its own renderer. Their differences include the bridge, shading and display transforms. The 512 images still contain sampling error.
- Luma is `0.2126 R + 0.7152 G + 0.0722 B` on display values from 0 to 255. We take the root mean square of the luma difference. For the outlier rate, subtract a 1 px Gaussian blur of the difference from itself and count pixels where the absolute residual exceeds 10 in a fixed window. This isolates fine speckles and can also pick up a misaligned edge.
- [verify.py](verify.py) checks the first PNG of each configuration and file digests, recomputes script and render medians, and optionally measures the 21 comparison PNGs against the six included references. The exploratory adjacent frames are recorded in JSON and CSV only.
- [delivery.json](delivery.json) contains separate, earlier memory measurements and local Chrome viewer timings from the animation and web section. It is independent of the CPU comparison.

## Repeat a render pair

Use the [main build instructions](../../../README.md#quickstart). The measured engine source is [`9474ce93`](https://github.com/flowith-ai/neoblender/commit/9474ce9313f69bfa6ebf21efb637417c77aa8068). For a historical rerun, build that revision separately and keep these documentation scripts. Put `neoblender` and Blender 5.3 on `PATH`. Use Bash with a fresh output directory for each scene. The example uses Amber at frame 20.

**Prepare once, outside the timed section.** The bridge exports the animated scene. [cycles_control.py](cycles_control.py) then imports the objects and world into a factory scene so that the bridge does not choose Cycles sampling or the view transform. Run these commands only with trusted input files.

```bash
name=amber
frame=20
out="$(mktemp -d)"
suite="$PWD/docs/benchmarks/2026-12-27"
export RAYON_NUM_THREADS=4 OIDN_NUM_THREADS=4
export NB_DISABLE_METAL=1 NB_OIDN_DEVICE=cpu NEOBLENDER_DAEMON=0
export NEOBLENDER_BLENDER="$(command -v blender)"
blend=(blender --background --offline-mode --factory-startup --disable-autoexec --threads 4)

NEOBLENDER_BLENDER_MODE=oneshot neoblender eval "examples/optics/$name-motion.nb" \
  --device cpu --frame 20 -W 960 -H 600 --out "$out/bridge.blend" --json
"${blend[@]}" --python-exit-code 1 --python "$suite/cycles_control.py" -- prepare "$name" "$out"
```

**Time the two fresh processes.** Reverse the order for the second pass. Use a new file name for each output you want to keep.

```bash
time env NB_DENOISER=quality neoblender eval "examples/optics/$name-motion.nb" \
  --device cpu --frame "$frame" -s 128 --pathtrace "$out/neo-128.png" --json
time "${blend[@]}" "$out/shot.blend" --python-exit-code 1 \
  --python "$suite/cycles_control.py" -- render "$name" "$out" 128
```

Repeat with `name=zephyr` and `frame=20`, or `name=relay` and `frame=30`. Keep the export frame at 20 for all three. The helper uses each shot’s frame from its own table. For the 12-sample automatic group, remove `NB_DENOISER=quality` and change both sample caps to 12. Check the device and denoiser in the JSON. If OIDN is unavailable, distinguish the fallback output from this comparison.

## Repeat the plate export

These commands measure a fresh process. Each script writes `output.glb`. Run them in separate directories so both files survive.

```bash
script="$PWD/docs/benchmarks/2026-12-27/inputs/hs01_plate_holes.py"
dest="$(mktemp -d)"
mkdir "$dest/neo" "$dest/blender"
(cd "$dest/neo" && time neoblender bpy "$script" --native-only)
(cd "$dest/blender" && time blender --background --offline-mode --factory-startup \
  --disable-autoexec --threads 4 --python-exit-code 1 --python "$script")
```
