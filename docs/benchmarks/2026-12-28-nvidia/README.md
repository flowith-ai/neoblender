# One Blackwell GPU, three builds and six Cycles comparisons

> The matched-quality results here used slightly darker Cycles reference images. Timings at the same sample cap are unaffected. [See the Windows retest with corrected lighting](../2026-12-31-windows-nvidia/EXR.md).

**[Inspect the full-resolution renders and animations](https://nrf66y55xqjadgzv-pg.agentspace.page/#en/arm/compare)** · [中文](README.zh-CN.md) · [Build the NVIDIA backend](../../NVIDIA.md)

December 28, 2026. The update shortened all 37 warm still-render medians. The largest savings came from glass, dense geometry and peak memory. Comparing engines answers a different question. At a common 64 spp cap, two of six NeoBlender frames reached both Cycles scores. Allowing a different cap raised that to four of six.

## What changed in NeoBlender

| Workload | Before | After | Scope |
|:--|--:|--:|:--|
| 1080p, nine scenes at 12, 64 and 128 spp | 1.000× | **1.126×** | 27/27 faster, geometric mean of time ratios |
| 3840 × 2160, five scenes at 16 and 64 spp | 1.000× | **1.107×** | 10/10 faster, same calculation |
| 4K glass at 64 spp | 671.71 ms | **516.55 ms** | 23.1% less time |
| 4K Relay at 64 spp | 432.80 ms | **392.02 ms** | 9.4% less time |
| 4K sampled peak, OptiX filter at 16 spp | 7,454–7,458 MiB | **4,820–4,824 MiB** | 2,634 MiB saved in each of three scenes |
| 900 instances, first render in a new process | 810.22 ms | **437.35 ms** | Same lighting on both builds, 4 spp |
| Same scene, repeated render | 216.87 ms | **68.54 ms** | 3.16× on this geometry-heavy workload |

**Machine.** One NVIDIA RTX PRO 6000 Blackwell Server Edition, 97,887 MiB reported, ECC on, 600 W power limit. Linux x86-64, Ubuntu 24.04, 24 virtual Xeon 6776P CPUs, driver 615.71.10, CUDA 13.4.92, OptiX 9.0.0, Rust 1.101.0, Blender 5.3.0. No Windows, multi-GPU or GeForce timing. Local storage, CPU speed and driver cache state all matter.

| Label | Renderer commit | Purpose |
|:--|:--|:--|
| `base` | [`31e736ab`](https://github.com/flowith-ai/neoblender/commit/31e736ab) | Previous main, original sampling |
| `correct` | [`35a067ca`](https://github.com/flowith-ai/neoblender/commit/35a067ca) | Lighting correction without the CUDA speedups |
| `final` | [`8e0c8f6c`](https://github.com/flowith-ai/neoblender/commit/8e0c8f6c) | Measured optimized renderer |

All timed builds used `NB_CUDA_SASS=120` and retained compute_75 PTX. The subsequent test and build changes leave this kernel code intact. With [automatic targets](https://github.com/flowith-ai/neoblender/commit/b00fdfa8), `cuobjdump` found SM 75, 86, 89 and 120 plus PTX. All 27 1080p PNGs matched the targeted build **on this same Blackwell**. See [compiler and replay output](portability.txt).

**Sampling and speed are isolated.** The lighting fix aligns HDR environment draws and reflected finite point and sun sources with the CPU. It changes 26/37 PNGs relative to old main. All 37 optimized PNGs exactly match the lighting-only control, including repeat runs. In the source-light test the OptiX/CPU PSNR rose from 28.05 to 56.69 dB. The two reflection tests have zero mean absolute error over 407 disk and 837 sun highlights. At 64 spp, PSNR against Cycles declined in five scenes by 0.003–0.087 dB and was unchanged to three decimals on the turntable. Better CPU agreement does not imply better agreement with Cycles.

**Warm stills.** The first six inputs are the [cross-engine cases](../../../bench/nvidia_vs_cycles.py). The other three are [Zephyr](../../../examples/07_zephyr.nb), [Amber](../../../examples/08_amber.nb) and [Relay](../../../examples/09_relay.nb). The 4K subset includes glass transmission, turntable, arm, flange and Relay. Each scene runs all its caps in one process per build and trial. Rotate the three builds by trial and scene index. Warm up once per cap and take the median of five calls, then the median across three trials. The timer covers work from an evaluated frame through display pixels, excluding file output. Compute the geometric mean of old/new per cell, with equal weight per scene and cap. A range of changes is descriptive, with no confidence interval. [Summary](stills.csv) · [243 records at 1080p](stills-1080.csv) · [90 records at 4K](stills-2160.csv)

## Cycles 5.3.0 on the same card

Each renderer uses OptiX tracing, GPU denoising, AgX, a 0.01 adaptive threshold and an automatic minimum. NeoBlender uses seed 42. Its first adaptive check is at sample 80, so caps of 12 and 64 run in full. Equal caps need not imply equal ray counts. Cycles opens the exported `.blend`, uses persistent data and zero dither, and writes a PNG with compression set to zero. NeoBlender uses the original script and its own PNG encoder. Both processes stay warm for one untimed and five timed frames at each cap. Use the median wall time **through the PNG write**, including synchronization, denoising, display conversion and encoding. Startup, parsing and scene export are outside the timer. This is a workflow comparison. Encoder and scene-sync costs differ. The legacy `cycles_estimate_ms` field subtracts a second write and is excluded from every ratio here.

| 1080p · OptiX filter | NB 64 ms | Cycles 64 ms | Cycles / NB | PSNR dB, NB vs Cycles | SSIM, NB vs Cycles | Fastest passing NB cap | Ratio at that cap |
|:--|--:|--:|--:|--:|--:|--:|--:|
| Glass | 131.70 | 645.69 | 4.90× | 47.604 / 47.270 | .98733 / .98514 | 64 | 4.90× |
| Caustics | 113.75 | 548.98 | 4.83× | 46.610 / 45.448 | .98360 / .97815 | 12 | 17.65× |
| Turntable | 223.94 | 889.95 | 3.97× | 33.089 / 41.674 | .98140 / .97586 | Miss | — |
| Robot arm | 88.20 | 467.04 | 5.30× | 53.294 / 54.247 | .99771 / .99798 | Miss | — |
| Flange | 82.37 | 443.29 | 5.38× | 52.835 / 53.740 | .99783 / .99787 | 256 | 1.44× |
| Pavilion | 100.21 | 464.55 | 4.64× | 50.573 / 51.458 | .99525 / .99572 | 256 | 1.48× |

The last column fixes the **Cycles 64 spp** target and divides its time by the fastest measured NeoBlender time meeting both scores. Each score uses the same 2,048 spp Cycles reference, without adaptive sampling or filtering. Tests cover 12, 32, 64, 96, 128, 256 and 512 spp with no interpolation. The 17.65× case compares 12 against 64 on one scene. Cycles might reach similar scores at lower cost with other settings. These are global metrics on 8-bit display RGB, rounded to three and five decimals respectively. They do not establish visual equivalence or absolute physical accuracy.

- [Robot arm](https://nrf66y55xqjadgzv-pg.agentspace.page/#en/arm/compare) reaches 54.767 dB at 512 spp but SSIM is .99787, short of .99798.
- [Turntable](https://nrf66y55xqjadgzv-pg.agentspace.page/#en/turntable/refs/4/505/600/50) reaches 33.229 dB at 512 spp. The unfiltered 2,048 spp images still differ at 33.216 dB. In a [separate sensitivity check](https://nrf66y55xqjadgzv-pg.agentspace.page/#en/turntable/gap/4/505/600/50), moving just the Cycles vessel up 10 µm changed agreement with the NeoBlender reference to 46.542 dB. All official results keep the original contact. [Diagnostic](contact.csv)
- NeoBlender's own unfiltered references use the lighting-only build with independent seed 43601. The Cycles reference pass was repeated to record the dither setting. Only 120–184 pixels per frame changed, by at most 1/255 per channel. All scores use the second pass. [References](references.csv) · [Repeat check](ref-repeat.csv)
- The [36 image comparisons](quality.csv) include GPU OIDN at 12, 64 and 128 spp. NeoBlender chooses fast through 64 and high above. Cycles requests its GPU filter and may use different settings. The matched table uses OptiX only. [NB PNG times](png-timings.csv) · [Equal caps](optix-pairs.csv) · [All 42 points](optix-caps.csv) · [Passing points and misses](matched.csv)

## Startup, VRAM and animation

- **Cold process.** Four alternating pairs per scene and filter, 1080p at 12 spp. Launch `gpu_bench` with one run and a fresh empty `OPTIX_CACHE_PATH` for each process. Time launch through PNG and exit, without clearing other driver or filesystem caches. With OptiX denoising, the three medians fell from 1.98–2.03 s to 1.78–1.88 s. With filters off they fell from 1.99–2.04 s to 0.63–0.69 s. The raw path skips unused ideal guides. [48 runs](startup.csv)
- **Dense geometry.** Five alternating pairs on a 30 × 30 grid, 1,324,812 triangles, 12 host threads, 1080p. Compare `correct` and `final` with identical lighting. Time the first render and then five hits inside the process. The median hit check dropped from 59.85 to 10.43 ms and miss preparation from 315.74 to 67.34 ms. All ten output hashes agree. [Geometry data](geometry.csv)
- **VRAM.** Fresh processes on glass, turntable and Relay, 16 spp with and without denoising. Sample `nvidia-smi --query-compute-apps=pid,used_memory --format=csv,noheader,nounits -lms 10` for the benchmark PID. Brief peaks can be missed. Trace timings come from separate runs without polling. Smaller batches (`NB_WF_PATHS=4194304`, at least one whole frame) with OptiX denoising cut the sampled peak to 1,658–1,662 MiB at 1080p and 3,616–3,620 MiB at 4K. Three alternating pairs took about 13–15% and 5–7% longer respectively. Changed accumulation order moved channels by at most 1/255. [Memory](memory.csv) · [Batch trade-off](batch.csv)
- **Animation.** Two 61-frame sequences, 1080p at 12 spp. Each row in [animation.csv](animation.csv) reports the median frame time of one run, excluding setup and PNG output. With temporal filtering requested, four-pair medians fell from 25.16 to 21.35 ms for the arm and 52.10 to 48.71 ms for the turntable. The old arm switched to independent GPU frames after a moving emitter and lost temporal history. It represents the prior workflow. All 16 optimized runs, including temporal off, kept 61/61 frames on resident OptiX. The [separate videos](videos.csv) use 16 and 32 spp, half-frame shutter, four motion steps and 30 fps.
- **Validation.** [Hardware checks](validation.txt) include 574 passing renderer tests, zero failures and 24 ignored. A separate CPU OIDN test checks full-frame and region exposure. Compute Sanitizer checked 16 wavefront cases plus workspace reuse, moving lights and texture cache invalidation. The tests cover odd dimensions, partial batches, raw and filtered output, alpha, fog and transmission.

## Reproduce

From the repository root, start with a clean environment on one visible GPU. Use the [build instructions](../../NVIDIA.md). The quick sweep needs Python 3.10+ with no extra modules. Keep the Blender path fixed across builds for the AgX LUT.

```bash
export CUDA_PATH=/usr/local/cuda OPTIX_ROOT="$HOME/optix-dev"
export NEOBLENDER_BLENDER=/path/to/blender-5.3.0-linux-x64/blender
export SEED=42
cargo build --release --locked -p neoblender-cli --features cuda --bin neoblender
cargo build --release --locked -p neoblender-render --features cuda --example gpu_bench
cargo test --release --locked -p neoblender-render --features cuda --lib -- --test-threads=1 --show-output
python3 bench/nvidia_stills.py > quick.csv
```

Set `BASE` and `LIGHTING` to the paths of the same example built at the first two commits above. The three-version sweep uses separate output directories and rejects an unexpected change against the lighting control. The packaged sweep was checked by replaying the 333 hardware records. The adaptive layout stress test requires Compute Sanitizer.

```bash
GB=target/release/examples/gpu_bench
python3 bench/nvidia_stills.py --base "$BASE" --lighting "$LIGHTING" \
  --candidate "$GB" --suite all --trials 3 > stills-raw.csv
python3 bench/nvidia_cache.py "$LIGHTING" "$GB" --pairs 5 > geometry.jsonl
python3 bench/nvidia_wavefront.py "$LIGHTING" "$GB" --sanitize
BENCH_REQUIRE_GPU=1 NB_DENOISER=optix TEMPORAL=1 \
  "$GB" anim examples/03_robot_arm_ik.nb 1920 1080 12 out/arm 10
```

For Cycles install NumPy, Pillow and scikit-image in a virtual environment. Use a new output directory. The `png` stage reads the stored results and writes the three OptiX CSVs. Add `--nb-adapt-denoisers optix,oidn` in place of `optix` to record both NeoBlender filters. To use the exact reference build, run `nbref` separately with the lighting-only example. The historical `report` stage has different interpolation and timing rules.

```bash
python3 bench/test_nvidia_vs_cycles.py
python3 bench/nvidia_vs_cycles.py --out out/nvidia --w 1920 --h 1080 --runs 6 \
  --stages export,ref,nbref,cycles,nb_adapt,png --ref-spp 2048 --nb-ref-seed 43601 \
  --cyc-spp 12,64,128 --nb-adapt 0.01 --nb-adapt-denoisers optix \
  --nb-adapt-spp 12,32,64,96,128,256,512 --png-target 64
```

To audit the published CSVs without hardware or third-party modules, run `python3 docs/benchmarks/2026-12-28-nvidia/verify.py`. In the offline bundle run `python3 data/verify.py assets --pixels` with the three Python packages. This checks all 54 decoded RGB hashes and recalculates 52 PSNR/SSIM pairs, including both reference sets, the 64 spp images and contact experiment. [Image manifest](images.csv) · [Verifier](verify.py)
