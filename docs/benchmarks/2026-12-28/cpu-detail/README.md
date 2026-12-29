# CPU detail and parallel Web previews

[中文](README.zh-CN.md) · [Project overview](../../../../README.md) · [Earlier measurements](../README.md) · [Interactive overview](https://nnq65geuv2gawsv3-pg.agentspace.page/#en)

**[Inspect the camera leather](https://njedjyjtmpo3ksbr-pg.agentspace.page/#en/35/128/default/2/photo/0/leather)** · **[Step through the motion clips](https://yotizjlzgz2ifnlq-pg.agentspace.page/#en/relay-46/prev/silver/4/1/0)** · **[Measure your browser](https://mpwvuvxihur3fdwn-pg.agentspace.page/#en/relay/800/12/4)**

Start with [Amber](../../../../examples/optics/amber-motion.nb), frame 35. The body panel to the right of the lens has a smooth clear coat over pebbled leather. From left to right, the earlier CPU build, the revised CPU build and Cycles, all capped at 128 samples. Open an image for its original 800 × 600 pixels.

<p><a href="images/f35-128-default-before.png"><img src="images/f35-128-default-before.png" width="32%" alt="Earlier NeoBlender CPU shading on the brown camera body"></a> <a href="images/f35-128-default-after.png"><img src="images/f35-128-default-after.png" width="32%" alt="Revised NeoBlender CPU shading with a smooth coat and a textured base"></a> <a href="images/f35-128-cycles.png"><img src="images/f35-128-cycles.png" width="32%" alt="Blender Cycles CPU image of the same camera"></a></p>

## Which details got closer to Cycles?

We used frames 20 and 21 during development, then measured frames **4, 35, 52 and 60** without further changes to the leather. Values below are unweighted means of the four frame errors. Each engine is compared to the same independent **512-sample Cycles** image for that frame. The Cycles column shows the error of Cycles itself at the lower cap. Lower is better.

| Area | Sample cap | Before | After | Cycles | Change in NeoBlender |
|:--|--:|--:|--:|--:|--:|
| Visible leather | 12 | 5.179 | 4.326 | 4.416 | -16.5% |
| Leather high frequency | 12 | 3.644 | 3.241 | 3.309 | -11.1% |
| Full frame | 12 | 2.869 | 2.808 | 2.870 | -2.1% |
| Visible leather | 128 | 3.804 | 2.628 | 2.801 | -30.9% |
| Leather high frequency | 128 | 2.609 | 2.159 | 2.297 | -17.2% |
| Full frame | 128 | 1.869 | 1.765 | 1.651 | -5.5% |

**The full image at 128 samples with default transport still trails Cycles.** On the visible leather, the difference in luma is smaller than for the Cycles image at the same sample cap in this test. This narrow result includes noise, conversion, shading and display differences. It cannot establish a general preference. In a separate [matched transport test](https://njedjyjtmpo3ksbr-pg.agentspace.page/#en/35/128/pinned/2/photo/0/leather) both NeoBlender builds use `render_settings(clamp_indirect=10, filter_glossy=1)`. Full-frame error at 128 samples falls from **1.758 to 1.632**. This closed the original 5.6% and 3.6% gaps on [frame 20](https://njedjyjtmpo3ksbr-pg.agentspace.page/#en/20/128/pinned/2/photo/0/leather) and [frame 21](https://njedjyjtmpo3ksbr-pg.agentspace.page/#en/21/128/pinned/2/photo/0/leather). All four held-out views also measured slightly less error than Cycles at that cap, by just **0.49–2.27%**. Differences this small can be sensitive to noise in the reference.

- **Visibility.** Project a fixed patch on the body through the animated camera. In Blender, intersect each pixel with the original body mesh and remove two pixels along the visible boundary. The [last angle](https://njedjyjtmpo3ksbr-pg.agentspace.page/#en/60/128/default/4/mask/0/leather) leaves only 993 test pixels. Counting the lens barrel as leather would change the result.
- **Material controls.** On a 512-sample Cycles crop, connecting the smooth normal to the coat reproduces its original output exactly. Using the leather bump for the coat adds 0.58 luma levels on average in the test area. Turning off bump shadow correction separately adds 0.70. The new CPU and Web code uses triangle-aligned height offsets, a smooth coat and slope-dependent diffuse masking.
- **Other scenes.** A first attempt darkened the edge of the pavilion roof. Protecting the smooth share of shallow bumps brought 96-sample eave error from **3.001 to 1.411**. The earlier build measured **1.368**. Six [controls](controls.csv) include that regression. They compare CPU stills and serial Web `renderPathtrace` to 256-sample Cycles references at 480 × 360. Their scripts come from [examples](../../../../examples) 01–04 and [bench/scenes](../../../../bench/scenes) q01–q02, all at frame 0. A separate bump-disabled check found identical Web RGBA bytes on all six 160 × 96 images.

| Full-frame error | CPU · 12 | CPU · 96 | Web · 12 | Cycles · 12 |
|:--|--:|--:|--:|--:|
| Flange | 1.2305 → 1.2418 | 0.8459 → 0.8463 | 2.2993 → 2.2959 | 1.1057 |
| Turntable | 3.9229 → 3.9170 | 3.6554 → 3.6505 | 6.5447 → 6.5245 | 2.4514 |
| Robot arm | 1.2185 → 1.2171 | 0.8375 → 0.8374 | 2.4744 → 2.4714 | 1.0854 |
| Pavilion | 1.4689 → 1.4677 | 1.0355 → 1.0411 | 3.5249 → 3.5237 | 1.2526 |
| Glass | 1.3586 → 1.3581 | 1.0164 → 1.0162 | 3.3340 → 3.3356 | 1.2822 |
| Caustics | 1.3885 → 1.3885 | 1.0848 → 1.0848 | 7.5044 → 7.5044 | 1.5998 |

The metric is luma RMSE in display levels (0–255), with Rec.709 coefficients. High-frequency error subtracts a Gaussian blur of the error (σ 1 px, radius 3). The [72 rows](quality.csv) also include RGB error, signed bias, P95, detail energy, PNG hashes and two larger regions. [Visibility and camera data](cameras.json) · [Pixel verifier](verify.py) · [Controls verifier](verify_controls.py).

## Browser and Node

The [full package](../../../../npm/README.md#render-a-frame-in-parallel) adds `createPreviewPool()` for repeated renders and `renderPreviewParallel()` for a single job. They are opt-in. One worker runs the existing `advance()` path. Multiple workers trace different rows using the same frame coordinates, sample indices and random seed. Only one worker holds the complete film. Filtering and display transforms run once, after assembly. A page needs module workers and WebAssembly. It does not need shared memory, WebGPU or a native install.

| Runtime | Scene | One worker | Two | Four | 1 → 4 |
|:--|:--|--:|--:|--:|--:|
| Chrome | Relay | 20.44 s | — | 5.61 s | 3.64× |
| Chrome | Amber | 31.12 s | — | 9.20 s | 3.38× |
| Chrome | Zephyr | 24.43 s | — | 6.49 s | 3.77× |
| Node | Relay | 9.59 s | 5.09 s | 2.71 s | 3.54× |
| Node | Amber | 14.49 s | 7.92 s | 4.33 s | 3.35× |
| Node | Zephyr | 12.58 s | 5.88 s | 3.67 s | 3.42× |

All rows use 800 × 600, 12 uniform samples, seed 120, five bounces, analytic AgX at 0 EV and guided filtering. Frames are Relay 30, Amber 20 and Zephyr 20. **Every RGBA byte matched** across worker counts and runtimes for each shot. The performance ratios compare NeoBlender with itself. CPU stills elsewhere in this report use different filters and sampling.

- [Chrome 159](chrome.csv) uses two runs in opposite orders. The table gives median job time, including scene construction, row transfer, denoising and RGBA return. It excludes module loading, pool startup, drawing and verification. Both jobs in a pair share a newly created pool. Pair costs appear on both rows. The page reports setup separately.
- [Node 24.3.0](node.csv) covers all six permutations of worker counts per scene. Each job creates and closes a fresh worker group. The WASM module is precompiled. Timings include worker startup and teardown. Compare within the same runtime. The package binary measured 3,629,874 bytes, 1,385,277 with gzip -9.
- **Small images.** Relay at 320 × 240 and 2 samples took 0.746 s with one worker and 0.362 s with four in Chrome. Starting the group alone took 1.672 s. Reuse a pool for repeated work. With [startup included](https://mpwvuvxihur3fdwn-pg.agentspace.page/#en/relay/320/2/4/fresh), a single thumbnail actually slowed down from 1.70 to 2.20 s. Under the same conditions at 800 × 600 and 12 samples, Relay took **23.82 vs 8.38 s**. These [one-shot measurements](one-shot.csv) include WASM load, compilation, group creation and shutdown. The scene script and entry code were already available. Browser caches could be warm. Each figure is the median of four. Other rendering activity overlapped part of the first batch. The two follow-up runs alone measured 1.67 → 2.20 s for the thumbnail and 22.75 → 8.17 s for the larger image.
- **Memory.** At 1600 × 1200 and two samples on Relay, four Node workers used 491 MiB peak RSS vs 696 MiB in an internal prototype that kept a full film per worker. The shipping one-worker path used 353 MiB. Each figure is the median of three fresh processes. [Fresh-process RSS](worker-memory.csv). Each worker still owns a copy of the scene and acceleration structures. Limit worker count on smaller devices.

## CPU peak memory

The default `oidn-still` path can now filter overlapping bands. It reuses device buffers, completes both guide planes before colour and keeps a single full-frame exposure. Other networks and devices retain their own plans. See [film size rules](../../../CPU_RENDERING.md) for the exact limits.

| Resolution | Peak RSS, MiB | Denoising, ms | Entire command, s |
|:--|--:|--:|--:|
| 1280 × 720 | 780.4 → 532.9 (-31.7%) | 439.9 → 513.0 | 3.827 → 4.087 (+6.8%) |
| 1920 × 1080 | 1,053.0 → 830.6 (-21.1%) | 1,105.8 → 1,256.6 | 10.040 → 9.462 (-5.8%) |

Each cell compares the median of 12 fresh processes per build, four alternating pairs per scene at a 12-sample cap. Measurements include the same three frames used for Web. Filtering alone took longer in 23 of 24 HD pairs. To account for different scene costs and background activity, we also divided each new total time by its own paired baseline. The median change in end-to-end time was **+2.2% at 720p and +0.2% at 1080p**. The difference of the independent medians above is sensitive to other activity and scene mix. **38 of 38 paired PNGs matched byte for byte**, including the 24 timed pairs and 14 controls for odd dimensions, orientation, thresholds and other profiles. This verifies the tested inputs and OIDN installation. [All measurements and hashes](memory.csv).

## CPU motion at zero shutter

[Relay](../../../../examples/optics/relay-motion.nb) frames 46–51 exposed a shimmer regression on the silver dial in the previous test. The optional temporal filter now looks along thin edges for connected same-object neighbours. A stationary reflection must fit markedly better than the motion estimate. [Compare the tracking bands](https://yotizjlzgz2ifnlq-pg.agentspace.page/#en/relay-46/prev/silver/8/1/0).

| Mode | Silver rim, 46–51 | Other four clips, full frame | High-change pixels | Frame RMSE |
|:--|--:|--:|--:|--:|
| Past | 2.186 → 2.039 (-6.7%) | 2.746 → 2.681 (-2.4%) | 10.906 → 10.683 | 2.589 → 2.561 |
| Centered | 2.009 → 1.852 (-7.8%) | 2.635 → 2.596 (-1.5%) | 10.620 → 10.413 | 2.526 → 2.506 |
| Past, seed omitted | 2.835 → 2.529 (-10.8%) | 3.206 → 3.082 (-3.9%) | 12.305 → 11.963 | 2.539 → 2.488 |

All five CPU clips contain six 800 × 600 frames at 12 spp. **Past** uses `--temporal-filter`, **centered** uses `--temporal-filter=centered`. Both fix `--seed 120` unless marked as omitted. The filter stays off unless requested. It requires zero shutter and CPU spatial denoising. The four other clips are Relay 16–21 and 54–59, [Amber](../../../../examples/optics/amber-motion.nb) 20–25 and [Zephyr](../../../../examples/optics/zephyr-motion.nb) 20–25.

Temporal error is the RMS of the change in luma error over adjacent frames. Each frame has a separate 144-sample NeoBlender CPU reference using high-quality OIDN without the temporal filter. This subtracts the reference movement. High-change error retains only reference changes of at least 12 levels. A projection slope and low-change values in the CSV help check for lag. Reference noise and disocclusion still affect these numbers. The silver measurement projects 101 points on the model into each frame and samples a nine-pixel band around the moving ridge.

The previous fixed screen window on the silver rim fell from 2.609 to **2.457**, also below 2.58 before the previous change. Tracking the ridge instead, the past filter improved from 1.148 to 1.054 on frames 16–21 and from 1.651 to 1.551 on 54–59. All five clips showed lower full-frame temporal error in each of the three modes.

Two of 63 regional comparisons regressed slightly. [Blue lens reflections](https://yotizjlzgz2ifnlq-pg.agentspace.page/#en/amber-20/prev/blue/8/1/0) went from 5.749 to 5.751 with the past filter. [White reflections](https://yotizjlzgz2ifnlq-pg.agentspace.page/#en/amber-20/center/white/8/1/0) went from 11.355 to 11.358 in centered mode. The mean high-change projection slope for the past filter moved from 0.870 to 0.867. Lower error alone cannot rule out a small loss of motion detail.

For a [separate timing check](clip-time.csv), we rendered two extra pairs in opposite orders per scene with the fixed seed and past filter. We used Relay 46–51, Zephyr 20–25 and Amber 20–25. The median paired filter cost rose by 0.25 ms per frame. Total clip time was effectively flat (−0.11% median paired change). Each of the 12 MP4 files matched the original capture from its own version byte for byte.

Lossless RGB video was decoded and compared pixel by pixel with the lossless WebP frames. [Regional measurements](temporal.csv) · [Recording hashes](recordings.csv) · [Cameras](track.jsonl) · [Projection source](track.rs) · [Verifier](verify_motion.py).

## Reproduction

28 December 2026 UTC, Mac mini M4 Pro, 64 GiB, macOS 27.0.1, arm64 and Blender 5.3.0. Native release builds ran without the daemon on four CPU rendering threads. All rendering here was on CPU. Timed jobs ran in sequence on a working machine. Other applications were compiling and rendering during parts of the study. The Node, one-shot and native timings include all trials and can vary with background load.

- Native baseline [`0ab667da`](https://github.com/flowith-ai/neoblender/commit/0ab667da) has the same relevant rendering code as [`83c5fa95`](https://github.com/flowith-ai/neoblender/commit/83c5fa95). Shading changed in [`b6b729dd`](https://github.com/flowith-ai/neoblender/commit/b6b729dd) and [`4d5e23ef`](https://github.com/flowith-ai/neoblender/commit/4d5e23ef).
- Memory and motion tests compare [`4d5e23ef`](https://github.com/flowith-ai/neoblender/commit/4d5e23ef) with [`af4a01f8`](https://github.com/flowith-ai/neoblender/commit/af4a01f8). The intervening change on the still path is [`7ffb868f`](https://github.com/flowith-ai/neoblender/commit/7ffb868f). The change on the movie path is [`af4a01f8`](https://github.com/flowith-ai/neoblender/commit/af4a01f8).
- Parallel Web previews landed in [`d7d36119`](https://github.com/flowith-ai/neoblender/commit/d7d36119). Worker counts use one WASM build with SHA-256 `d49c5484df28eec67aef924bc2967c7d8e6ba9f12574b83ff023d0ea3165bf03`.

Rebuilding the `.blend` and rendering frame 35 as shown below matched all 480,000 pixels of the published 12-sample Cycles control.

CPU stills use 800 × 600, AgX with the same Blender cube (`cube-57-ff0deee5`), 0 EV, zero shutter and CPU OIDN. Adaptive sampling uses threshold 0.01 and automatic minimum samples. At 12 samples NeoBlender uses Balanced guides with High colour. At 128 we explicitly select `NB_DENOISER=quality`. We also removed that override on the new CPU build with default transport. The scene has a transmissive lens and selected `oidn-quality` automatically. [All six PNG pairs matched byte for byte](auto-filter.csv). Cycles uses High and Accurate, with adaptive sampling disabled for the 512-sample reference (seed 51043). The scene does not change between the comparisons. Reproducible render commands follow. The Web test requires the full [local WASM build](../../../../npm/README.md).

```bash
# From the checkout root. BEFORE and AFTER point to different release builds
# of 4d5e23ef and af4a01f8 built with cargo build --release --locked -p neoblender-cli.
export NB_DISABLE_METAL=1 NB_OIDN_DEVICE=cpu NEOBLENDER_DAEMON=0
export OIDN_NUM_THREADS=4 RAYON_NUM_THREADS=4
D=docs/benchmarks/2026-12-28/cpu-detail
python3 "$D/run_memory.py" "$BEFORE" "$AFTER" --checks > measured-rss.csv

# One camera view and a lossless temporal clip.
NB_DENOISER=quality "$AFTER" eval examples/optics/amber-motion.nb --device cpu \
  -W 800 -H 600 --frame 35 -s 128 --pathtrace camera.png --json
NB_VIDEO_RGB=1 "$AFTER" eval examples/optics/relay-motion.nb --device cpu \
  -W 800 -H 600 -s 12 --mp4-pathtrace --mp4-range 46:51 --seed 120 \
  --temporal-filter --mp4 dial.mp4 --json

# Regenerate the independent Cycles frame from a trusted shot.
export NEOBLENDER_BLENDER="$(command -v blender)"
bridge="$PWD/docs/benchmarks/2026-12-27/cycles_control.py"
camera="$PWD/$D/cy_frames.py"
out="$(mktemp -d)"
NEOBLENDER_BLENDER_MODE=oneshot "$AFTER" eval examples/optics/amber-motion.nb \
  --device cpu --frame 20 -W 960 -H 600 --out "$out/bridge.blend" --json
blender --background --offline-mode --factory-startup --disable-autoexec --threads 4 \
  --python-exit-code 1 --python "$bridge" -- prepare amber "$out"
(cd "$out" && blender --background --offline-mode --factory-startup --disable-autoexec \
  --threads 4 "$out/shot.blend" --python-exit-code 1 --python "$camera" -- 35 12 128 512)

# Repeat each Node round in a fresh process.
for scene in relay amber zephyr; do
  for offset in 0 1 2 3 4 5; do
    node bench/wasm_workers.mjs "$scene" 1 800 12 "$offset"
  done
done
node bench/wasm_workers.mjs relay 1 1600 2 0 4
```

Run [summary.py](summary.py) on the checked-in tables. To repeat the image measurements, download the images and scripts from the studies. Run `python3 verify.py --check` and `python3 verify_controls.py --check` in the material folder, then `python3 verify_motion.py --check` in the motion folder. The verifiers require NumPy, Pillow and, for stills, SciPy.
