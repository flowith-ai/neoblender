# OptiX stills at independently checked sample caps

**With `--optix-quality` on every scene, the final caps passed 60/60 comparisons on fresh seeds.** At 1080p, 8 of 8 cases matched Cycles 64 and finished sooner. The geometric mean across 8 matches was **5.06×**. At 4K, 4 of 4 cases matched Cycles 64 and finished sooner. The geometric mean across 4 matches was **7.10×**.

**Default CUDA stills and resident movies now have a smooth shadow edge on Beam.** Across the four Beam tests the largest median increase was 0.113%. The [default comparison](#default-shadow-edge) below measures the fix separately.

[中文](OPTIX.zh-CN.md) · [EXR protocol](../2026-12-31-windows-nvidia/EXR.md) · [CUDA still guide](../../optix-stills.md) · [Measured renderer](https://github.com/flowith-ai/neoblender/commit/7e496d8a5cc8107268547a3cf0c3745c88f25eec)

## Final independent timing

We tested the 12 scene and resolution pairs with passing caps in #95, plus two separate turntable diagnostics. Set A selected the caps. Set B exposed misses on 1080p Flange (56 to 64) and 4K Relay (64 to 72). A miss on C raised Relay to 80. A miss on D raised 4K Robot arm from 56 to 64. The revised Robot arm cap passed 20/20 checks on A through D.

We then froze every cap and timed a complete new batch on set E (1107029, 308581, 4922958, 10881230, 1100199). No cap was changed in response to E.

| Case | Cap | E passes | Min Δ dB | Min Δ SSIM | Native ms | Cycles ms | Matched speedup |
|:--|--:|--:|--:|--:|--:|--:|--:|
| 1080p Glass | 24 | 5/5 | +0.283898 | +0.002035438 | 139.6 | 1146.2 | 8.170× |
| 1080p Caustics | 16 | 5/5 | +0.350960 | +0.003796952 | 87.0 | 935.7 | 10.748× |
| 1080p Robot arm | 56 | 5/5 | +0.203430 | +0.000022683 | 178.0 | 768.7 | 4.318× |
| 1080p Flange | 64 | 5/5 | +0.198664 | +0.000197238 | 191.7 | 763.3 | 3.965× |
| 1080p Pavilion | 64 | 5/5 | +0.020791 | +0.000000926 | 228.6 | 781.1 | 3.420× |
| 1080p Zephyr | 64 | 5/5 | +0.287964 | +0.000322453 | 245.8 | 895.0 | 3.659× |
| 1080p Amber | 48 | 5/5 | +0.138854 | +0.000173674 | 123.8 | 581.8 | 4.659× |
| 1080p Relay | 64 | 5/5 | +0.168961 | +0.000100819 | 207.1 | 1007.0 | 4.875× |
| 4K Glass | 16 | 5/5 | +0.171103 | +0.001932431 | 406.4 | 5893.0 | 14.570× |
| 4K Robot arm | 64 | 5/5 | +0.213245 | +0.000032481 | 833.9 | 4434.4 | 5.314× |
| 4K Flange | 56 | 5/5 | +0.110944 | +0.000269255 | 696.8 | 4359.4 | 6.242× |
| 4K Relay | 80 | 5/5 | +0.237404 | +0.000161049 | 1022.5 | 5368.2 | 5.248× |

The two turntable tests lack a passing starting cap. They failed at 512 samples on set B and are separate from these 12. Margins are the smallest unrounded native minus Cycles 64 scores per metric across seeds. Each speedup uses only pairs from its own timing batch.

<details>
<summary>Set E mean PSNR (dB) and SSIM across the five seeds</summary>

| Case | Cap | Native PSNR / SSIM | Cycles 64 PSNR / SSIM |
|:--|--:|--:|--:|
| 1080p Glass | 24 | 47.541 / 0.98724 | 47.210 / 0.98508 |
| 1080p Caustics | 16 | 46.150 / 0.98345 | 45.720 / 0.97952 |
| 1080p Robot arm | 56 | 54.186 / 0.99797 | 53.940 / 0.99794 |
| 1080p Flange | 64 | 53.888 / 0.99801 | 53.615 / 0.99778 |
| 1080p Pavilion | 64 | 51.650 / 0.99591 | 51.582 / 0.99589 |
| 1080p Zephyr | 64 | 41.963 / 0.99306 | 41.628 / 0.99266 |
| 1080p Amber | 48 | 47.379 / 0.99704 | 47.072 / 0.99681 |
| 1080p Relay | 64 | 45.048 / 0.98594 | 44.859 / 0.98579 |
| 4K Glass | 16 | 47.952 / 0.98716 | 47.738 / 0.98517 |
| 4K Robot arm | 64 | 55.304 / 0.99814 | 55.047 / 0.99811 |
| 4K Flange | 56 | 54.754 / 0.99804 | 54.621 / 0.99774 |
| 4K Relay | 80 | 46.563 / 0.98629 | 46.315 / 0.98610 |

</details>

**Pavilion at 1080p was closest to the line.** On seed 10881230 its SSIM margin was just 0.000000926. Four additional pairs in alternating order all passed, with a minimum margin of 0.000000709. These checks did not replace any primary scores or times. Results apply to the seeds tested.

**Miss on set D**

| Set | Case | Cap | Seed | Native PSNR / SSIM | Cycles 64 PSNR / SSIM |
|:--|--:|--:|--:|--:|--:|
| D | 4K Robot arm | 56 | 10803602 | 55.068112 / 0.998111212 | 55.099415 / 0.998111941 |

The tables below preserve the earlier timings on D and B and the quality checks on C so that screening and validation can be distinguished.

## Independent timing after the Relay miss

At 72 spp, 4K Relay missed set C on seed 12460811. SSIM was 0.986120143 against 0.986134591 in Cycles. Treat the earlier 4K speedup as specific to set B. In a separate experiment we advanced only 4K Relay to 80 and checked it again on sets A, B and C. All 15 passed. The 72-spp miss remains in the original table.

The separate 80-spp rerun of 4K Relay on set B took 1017.5 ms / 5443.3 ms (5.347×) for native / Cycles 64.

We froze all 12 caps and timed a new paired comparison against Cycles 64 on set D (1925098, 11480758, 10803602, 14111709, 9941411). Every native run uses `--optix-quality`. Set D played no part in choosing the caps below. No time from set B enters this table. Turntable was a separate 512-spp diagnostic on set B only.

| Case | Cap | D passes | Min Δ dB | Min Δ SSIM | Native ms | Cycles ms | Matched speedup |
|:--|--:|--:|--:|--:|--:|--:|--:|
| 1080p Glass | 24 | 5/5 | +0.234624 | +0.001954635 | 138.6 | 1149.9 | 8.273× |
| 1080p Caustics | 16 | 5/5 | +0.309174 | +0.003681037 | 86.8 | 932.7 | 10.695× |
| 1080p Robot arm | 56 | 5/5 | +0.201548 | +0.000023221 | 178.5 | 761.7 | 4.283× |
| 1080p Flange | 64 | 5/5 | +0.284930 | +0.000220886 | 191.5 | 763.8 | 3.989× |
| 1080p Pavilion | 64 | 5/5 | +0.070315 | +0.000016165 | 228.3 | 785.6 | 3.429× |
| 1080p Zephyr | 64 | 5/5 | +0.258226 | +0.000333949 | 244.6 | 892.8 | 3.613× |
| 1080p Amber | 48 | 5/5 | +0.068845 | +0.000111751 | 122.8 | 578.0 | 4.686× |
| 1080p Relay | 64 | 5/5 | +0.156231 | +0.000057301 | 207.2 | 999.4 | 4.836× |
| 4K Glass | 16 | 5/5 | +0.171356 | +0.001968972 | 407.0 | 5889.7 | 14.471× |
| 4K Robot arm | 56 | 4/5 | -0.031304 | -0.000000729 | 738.1 | 4458.6 | — |
| 4K Flange | 56 | 5/5 | +0.100213 | +0.000277889 | 698.3 | 4343.9 | 6.229× |
| 4K Relay | 80 | 5/5 | +0.208475 | +0.000137253 | 1021.9 | 5443.0 | 5.308× |

The following tables preserve the set B results and set C quality checks at those earlier caps.

## One mode across all scenes on set B

**The quality option passed 60/60 set B comparisons against Cycles 64 after retries.** At 1080p, 8 of 9 cases matched quality and finished sooner. The geometric mean speedup across the 8 matches was **5.08×**. At 4K, 4 of 5 cases matched quality and finished sooner. The geometric mean speedup across the 4 matches was **7.44×**. The starting caps passed 58/60 seed comparisons on set B. Higher caps were needed for 1080p Flange 56 → 64, 4K Relay 64 → 72. Retesting those new caps on set A gave 10/10 passes. The set B caps passed 59/60 comparisons on set C. The miss was on 4K Relay (12460811). The 80-spp follow-up is reported separately.

All native entries use `--optix-quality`, including glass and caustics. The table starts from the 12 scene and resolution pairs with passing caps in [#95](https://github.com/flowith-ai/neoblender/pull/95). They cover eight distinct scenes. The two turntable rows show the remaining misses from the EXR test suite. The speed comparison is between this mode and Cycles 64. It cannot predict which native mode is faster for a new scene.

| Case | Start spp | First pass | Final spp | Set B | Set C | Native ms | Cycles ms | Speedup |
|:--|--:|--:|--:|--:|--:|--:|--:|--:|
| 1080p Glass | 24 | 5/5 | 24 | 5/5 | 5/5 | 140.4 | 1153.3 | 8.214× |
| 1080p Caustics | 16 | 5/5 | 16 | 5/5 | 5/5 | 87.3 | 925.5 | 10.684× |
| 1080p Turntable | 512 | 0/5 | — | — | — | — | — | — |
| 1080p Robot arm | 56 | 5/5 | 56 | 5/5 | 5/5 | 177.6 | 769.8 | 4.346× |
| 1080p Flange | 56 | 4/5 | 64 | 5/5 | 5/5 | 192.9 | 768.2 | 3.982× |
| 1080p Pavilion | 64 | 5/5 | 64 | 5/5 | 5/5 | 226.6 | 786.2 | 3.452× |
| 1080p Zephyr | 64 | 5/5 | 64 | 5/5 | 5/5 | 246.1 | 899.6 | 3.667× |
| 1080p Amber | 48 | 5/5 | 48 | 5/5 | 5/5 | 124.1 | 585.9 | 4.715× |
| 1080p Relay | 64 | 5/5 | 64 | 5/5 | 5/5 | 207.4 | 1006.1 | 4.856× |
| 4K Glass | 16 | 5/5 | 16 | 5/5 | 5/5 | 407.0 | 5925.3 | 14.560× |
| 4K Turntable | 512 | 0/5 | — | — | — | — | — | — |
| 4K Robot arm | 56 | 5/5 | 56 | 5/5 | 5/5 | 739.4 | 4344.4 | 5.861× |
| 4K Flange | 56 | 5/5 | 56 | 5/5 | 5/5 | 696.2 | 4323.3 | 6.179× |
| 4K Relay | 64 | 4/5 | 72 | 5/5 | 4/5 | 928.7 | 5391.5 | 5.824× |

Both turntables have coincident bottle-base faces. At the original ceiling of 512 spp each passed 0/5. Mean PSNR at 1080p and 4K respectively was 33.259 vs 42.786 dB / 33.284 vs 44.216 dB. Both remain in the case counts and are excluded from matched speedups.

### Caps that missed set B

| Case | Cap | Pass | Missed seed | Native PSNR / SSIM | Cycles PSNR / SSIM |
|:--|--:|--:|--:|--:|--:|
| 1080p Flange | 56 | 4/5 | 1572607 | 53.586237 / 0.997953357 | 53.626470 / 0.997791473 |
| 4K Relay | 64 | 4/5 | 3381238 | 46.438341 / 0.986144988 | 46.340097 / 0.986146212 |

## Quality headroom

PSNR in dB and SSIM are means on set B at the listed final caps, or 512 for the turntable diagnostics. Each margin is the smallest **unrounded** native minus Cycles score over five seeds, taken separately for each metric. A small positive number can round away on display.

| Case | Native PSNR / SSIM | Cycles PSNR / SSIM | B min Δ dB | B min Δ SSIM | C min Δ dB | C min Δ SSIM |
|:--|--:|--:|--:|--:|--:|--:|
| 1080p Glass | 47.525 / 0.98724 | 47.210 / 0.98503 | +0.24850 | +0.00209560 | +0.20742 | +0.00202823 |
| 1080p Caustics | 46.120 / 0.98344 | 45.687 / 0.97942 | +0.39635 | +0.00384268 | +0.34895 | +0.00369785 |
| 1080p Turntable | 33.259 / 0.98534 | 42.786 / 0.97885 | -9.62909 | +0.00621836 | — | — |
| 1080p Robot arm | 54.182 / 0.99797 | 53.895 / 0.99794 | +0.23188 | +0.00002545 | +0.08209 | +0.00002246 |
| 1080p Flange | 53.881 / 0.99801 | 53.594 / 0.99778 | +0.18800 | +0.00020029 | +0.18573 | +0.00019673 |
| 1080p Pavilion | 51.649 / 0.99591 | 51.583 / 0.99589 | +0.04412 | +0.00001848 | +0.06439 | +0.00001444 |
| 1080p Zephyr | 41.987 / 0.99304 | 41.617 / 0.99263 | +0.27076 | +0.00028939 | +0.21547 | +0.00018497 |
| 1080p Amber | 47.421 / 0.99706 | 47.174 / 0.99685 | +0.13066 | +0.00015765 | +0.09997 | +0.00017283 |
| 1080p Relay | 45.066 / 0.98600 | 44.855 / 0.98581 | +0.17085 | +0.00012477 | +0.11937 | +0.00008019 |
| 4K Glass | 47.953 / 0.98716 | 47.744 / 0.98517 | +0.18398 | +0.00194717 | +0.16511 | +0.00187259 |
| 4K Turntable | 33.284 / 0.98603 | 44.216 / 0.98065 | -10.99724 | +0.00530660 | — | — |
| 4K Robot arm | 55.110 / 0.99811 | 55.048 / 0.99811 | +0.01941 | +0.00000537 | +0.00128 | +0.00000295 |
| 4K Flange | 54.765 / 0.99804 | 54.603 / 0.99773 | +0.11850 | +0.00029228 | +0.06822 | +0.00027321 |
| 4K Relay | 46.491 / 0.98619 | 46.326 / 0.98611 | +0.14239 | +0.00001347 | +0.12035 | -0.00001445 |

## Selection and measurement

- Set A (8829741, 8090572, 5445891, 16676905, 4908652) determined the starting caps in 8-sample steps on [the parent](https://github.com/flowith-ai/neoblender/commit/73f9c6fc77e1b10ef408b3c9f118f66df9d59491). No times from that run enter this table.
- Set B (6142091, 14636891, 14481158, 3381238, 1572607) checks those caps. On a miss, raise the cap by 8 and rerun all five pairs. Use only the first passing cap for the time comparison. This validates specific caps on the measured test set. It does not prove a minimum on other seeds.
- Pavilion had already been checked at 64 spp on set B. A retry also reuses set B. We therefore fixed five more seeds before running B. Set C (14190408, 6408130, 9392169, 12460811, 6297730) checks each set B cap once without changing the set B timings. Its Relay miss prompted the separate follow-up on D.
- Windows, RTX 5090 Laptop GPU, Blender 5.3.0. Both renderers trace and denoise with OptiX, adaptive threshold 0.01 and automatic minimum samples. Use frame 0, AgX, no dithering, and the same lossless EXR environments or solid backgrounds as the previous comparison. Each scene and size has its own fixed, undenoised, non-adaptive 2,048-sample Cycles reference.
- Compare RGB PSNR at three decimals and 7 × 7 per-channel SSIM at five decimals against the same seed in Cycles at 64 samples. Both raw scores must also meet or exceed Cycles on every seed. Average scores never determine acceptance.
- On sets B, D and E, alternate the first engine across the five seeds for each case. Start a new process for each side, warm up once, then time three complete renders through PNG output and take their median. No identical-frame skips. The ms columns are medians over seeds. Speedup is the median of within-pair Cycles / native ratios. Geometric means include every match, even a slower one.

## Default shadow edge

At a grazing angle the interpolated normal of a smooth convex surface can face the light while the triangle points away. The old default treated the ray as transmission and rejected reflected light along triangle edges. Both still modes and resident animation now use the same tangent-plane estimate of the shadow origin on these faces. It only applies to lights sampled exclusively by direct light sampling. Transmission, contact pairs, back faces and competing BSDF hits retain their previous treatment.

[Beam](../../../bench/volume/beam.nb), 64 samples, default CUDA on both sides, compared with [73f9c6fc](https://github.com/flowith-ai/neoblender/commit/73f9c6fc77e1b10ef408b3c9f118f66df9d59491). The timing change is the median of ten paired after / before ratios minus one. Each case has five pairs in each order.

| Case | Pairs | Before ms | After ms | Paired change |
|:--|--:|--:|--:|--:|
| 1080p Still | 10 | 114.47 | 114.51 | +0.113% |
| 1080p Movie | 10 | 115.59 | 115.23 | -0.168% |
| 4K Still | 10 | 486.18 | 486.22 | +0.112% |
| 4K Movie | 10 | 484.68 | 485.04 | -0.235% |

The [OptiX hardware test](../../../crates/neoblender-render/tests/optix_quality.rs) removes fog and denoising. A coarse sphere lost 124 clearly lit pixels compared with a finer mesh in both the CUDA still and the first resident frame. After the fix each lost zero, with zero opposite flips. A separate CPU check on Windows also lost 46 pixels on that synthetic test, unchanged between builds. The denoised CPU Beam image looks smooth. The patch changes only CUDA visibility.

For stills, repeat set A in reverse engine order for a second pass. Use the same warm and PNG timing procedure as above. For movies, prepend `timeline(fps=24,start=0,end=7)` to Beam and append `oscillate(orb, axis="z", amp=0.055, freq=1.0, 0..7)`. Use the [same benchmark driver](../../../crates/neoblender-render/examples/gpu_bench.rs) on both builds, `anim` with interval 1, `BENCH_REQUIRE_GPU=1`, `TEMPORAL=1` and `BENCH_ANIM_PNG_TIMING=1`. Each side renders eight moving frames in one uninterrupted OptiX session, one build and seven refits. Time the median of frames 1–7 through their individual PNG writes.

At seed 8829741 the fixed 1080p Beam score went from 56.275 dB / 0.99821 to 57.645 dB / 0.99837. At 64 spp the default changed 18,103 pixels in Beam at 1080p and 56,927 at 4K. The other 18 supported checks matched the parent byte for byte, including all 14 EXR cases, both precision scenes, Arch and Product. On the first quality-mode check of 4K Beam, 139 pixels differed by one code value. Two repeat pairs and the undenoised comparison matched exactly.

Both builds rejected eight extra local-volume tests on CUDA (smoke, crescent, flask, profile, kite, lantern, rose_feet and window). No CPU fallback counts as a successful CUDA render.

### Other default stills at 64 spp

The same 14 baseline cases were also timed with the quality flag **off** at 64 samples. All 140 paired PNGs matched byte for byte. The largest median increase was 0.254%. This measures the cost of the shadow fix on unrelated scenes. It uses a different baseline from the Cycles comparison.

| Case | Pairs | Before ms | After ms | Paired change |
|:--|--:|--:|--:|--:|
| 1080p Robot arm | 10 | 176.77 | 176.40 | -0.150% |
| 1080p Flange | 10 | 170.54 | 170.98 | -0.020% |
| 1080p Pavilion | 10 | 202.21 | 201.99 | +0.026% |
| 1080p Zephyr | 10 | 230.29 | 230.50 | +0.122% |
| 1080p Relay | 10 | 193.37 | 192.34 | -0.421% |
| 4K Robot arm | 10 | 741.59 | 740.19 | -0.172% |
| 4K Flange | 10 | 696.19 | 696.90 | +0.185% |
| 4K Relay | 10 | 782.20 | 779.57 | -0.330% |
| 1080p Glass | 10 | 293.77 | 292.92 | -0.218% |
| 1080p Caustics | 10 | 240.68 | 239.94 | -0.204% |
| 1080p Amber | 10 | 137.51 | 137.04 | -0.050% |
| 4K Glass | 10 | 1195.99 | 1193.14 | -0.223% |
| 1080p Turntable | 10 | 464.84 | 465.53 | +0.254% |
| 4K Turntable | 10 | 1839.25 | 1840.63 | +0.160% |
