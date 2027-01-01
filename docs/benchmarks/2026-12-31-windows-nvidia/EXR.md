# Matching Cycles under the same environment lighting

[中文](EXR.zh-CN.md) · [Relay retest](RELAY.md) · [Original Windows run](README.md) · [Export fix](https://github.com/flowith-ai/neoblender/pull/85)

**NeoBlender matched Cycles and finished sooner in 8 of 9 scenes at 1080p and 4 of 5 at 4K.** The geometric mean speedup across matches was **3.96×** and **5.35×**, respectively. Both turntables missed the target.

**The native images stayed identical.** The Blender exporter used to truncate RGBE mantissas when packing a preset world into a `.blend`. Cycles received slightly darker lighting than the native renderer. Re-exporting with [b5889277](https://github.com/flowith-ai/neoblender/commit/b5889277e08cdd7ab028c11a1476add8987f1df0) preserves the original floating-point texels in lossless OpenEXR. The six preset scenes now share the same world data. Zephyr, Amber and Relay use solid backgrounds and were unchanged.

**The old reference images still give the old scores.** With the original selection rule, the older lighting produced 6/9 and 3/5 faster matches. The improved counts measure the effect of correcting the comparison. Native PNGs matched [0349278d](https://github.com/flowith-ai/neoblender/commit/0349278d3f992ad2de52f10792efc3d59add6dcd) byte for byte at all 98 scene, resolution and cap combinations. Across 84 native timing pairs at 64 samples, the geometric mean time ratio was 0.99994.

## Lowest verified caps passing all five seeds

On one RTX 5090 Laptop GPU under Windows, both engines used OptiX tracing and denoising, AgX and adaptive sampling at 0.01. Each export used its own undenoised, non-adaptive 2,048-sample Cycles reference. We screened 12, 32, 64, 96, 128, 256 and 512 samples against Cycles 5.3.0 at 64, comparing RGB PSNR (3 decimals) and SSIM (5 decimals) on the default seeds. For the table we took the lowest tested cap that also matched **both unrounded scores on all five additional seeds** (211, 3187, 11213, 29873, 51047). We checked the next cap, 96, wherever 64 passed screening but missed a seed.

| Resolution | Scene | Native cap | Native ms | Cycles 64 ms | Matched speedup |
|:--|:--|--:|--:|--:|--:|
| 1080p | Glass | 32 | 152.4 | 1,157.5 | **7.59×** |
| 1080p | Caustics | 32 | 129.4 | 936.2 | **7.19×** |
| 1080p | Turntable | Miss | — | — | — |
| 1080p | Robot arm | 96 | 256.3 | 768.7 | **2.99×** |
| 1080p | Flange | 96 | 246.7 | 765.7 | **3.10×** |
| 1080p | Pavilion | 96 | 304.3 | 789.3 | **2.59×** |
| 1080p | Zephyr | 96 | 303.9 | 893.5 | **2.94×** |
| 1080p | Amber | 64 | 135.9 | 583.9 | **4.29×** |
| 1080p | Relay | 96 | 274.7 | 1,001.4 | **3.65×** |
| 4K | Glass | 32 | 612.6 | 5,928.0 | **9.72×** |
| 4K | Turntable | Miss | — | — | — |
| 4K | Robot arm | 96 | 1,083.0 | 4,415.9 | **4.08×** |
| 4K | Flange | 96 | 1,025.0 | 4,450.6 | **4.36×** |
| 4K | Relay | 96 | 1,137.5 | 5,365.7 | **4.73×** |

Each time is the median of three warm runs through PNG output. We alternated engine order and took the median of the three paired Cycles / native ratios before averaging across scenes. The turntable missed PSNR even at 512 samples, scoring 33.253 vs 42.876 dB at 1080p and 33.291 vs 44.210 dB at 4K. Both misses are excluded from the means.

### Where 64 samples fell short

| Case | Speed at 64 | Seeds passing at 64 | Speed at 96 | Seeds passing at 96 |
|:--|--:|--:|--:|--:|
| 1080p Flange | 4.57× | 1/5 | 3.10× | 5/5 |
| 1080p Relay | 5.31× | 4/5 | 3.65× | 5/5 |
| 4K Flange | 6.41× | 2/5 | 4.36× | 5/5 |

Keeping the three default-seed selections at 64 would give 4.35× and 5.89×. The 96-sample follow-up reused the five seeds. The table describes this test set and does not change renderer defaults.
