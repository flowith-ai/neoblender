# RTX 5090 Laptop GPU · 64 samples and a new holdout

**16 of 16 cases stayed within the 2% time limit.** The isolated baseline had 13 over the limit. 80/80 seed comparisons matched or exceeded both previous-default quality scores.

With the same caps as [F](../2027-01-01-optix-default/DEFAULT.md), G passed 60/60 checks across the 12 previously matched cases. Geometric means across complete, qualifying original groups were 5.82× / 7.66× at 1080p / 4K. All 12 matching original rows finished sooner than Cycles. Original turntable 0/10 at 512. Separate lifted control 10/10 at 64.

## Fixed 64 · previous default as the control

Both blocks independently alternate the old default (#101, a2ba9e1a) and the tested build. Times include PNG output, in ms. The two old columns are their respective controls. Each delta is the median of five within-pair changes. The last two columns show the worst new-minus-old margin over seeds.

| Scene | old A | #104 | Δ | old B | new | Δ | pass | Δ dB | Δ SSIM |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Flange 1080p | 170.61 | 191.07 | +12.36% | 171.02 | 170.21 | -0.55% | 5/5 | +0.22807 | +0.0000546 |
| Turntable 1080p | 461.92 | 498.59 | +8.54% | 459.25 | 455.18 | -1.53% | 5/5 | +0.00774 | +0.0001352 |
| Robot arm 1080p | 175.70 | 198.54 | +13.16% | 176.17 | 177.30 | +0.76% | 5/5 | +0.32487 | +0.0000615 |
| Pavilion 1080p | 202.42 | 227.45 | +12.98% | 202.41 | 190.00 | -6.25% | 5/5 | +0.05252 | +0.0000445 |
| Zephyr 1080p | 229.75 | 168.59 | -26.63% | 229.87 | 168.31 | -26.78% | 5/5 | +0.50553 | +0.0007426 |
| Amber 1080p | 137.23 | 105.91 | -22.29% | 136.40 | 105.58 | -22.11% | 5/5 | +0.18120 | +0.0000381 |
| Relay 1080p | 193.16 | 192.87 | +0.15% | 192.36 | 193.22 | +0.45% | 5/5 | +0.01502 | +0.0001088 |
| Beam 1080p | 114.29 | 139.36 | +21.42% | 114.37 | 76.59 | -33.00% | 5/5 | +1.40682 | +0.0003039 |
| Glass 1080p | 290.21 | 326.64 | +11.93% | 291.24 | 293.38 | +0.85% | 5/5 | +0.10548 | +0.0000963 |
| Caustics 1080p | 238.86 | 255.54 | +6.98% | 239.68 | 218.23 | -8.74% | 5/5 | +0.04999 | +0.0000577 |
| Flange 4K | 695.17 | 782.10 | +12.62% | 695.43 | 699.75 | +0.31% | 5/5 | +0.21635 | +0.0000406 |
| Turntable 4K | 1831.64 | 1960.88 | +7.06% | 1832.45 | 1822.11 | -0.79% | 5/5 | +0.00097 | +0.0000934 |
| Robot arm 4K | 736.09 | 831.61 | +12.89% | 736.66 | 737.94 | +0.16% | 5/5 | +0.30158 | +0.0000368 |
| Relay 4K | 777.36 | 789.99 | +2.20% | 775.46 | 787.09 | +1.42% | 5/5 | +0.06313 | +0.0000481 |
| Beam 4K | 485.34 | 589.25 | +21.60% | 486.82 | 292.88 | -40.14% | 5/5 | +1.07507 | +0.0002307 |
| Glass 4K | 1184.69 | 1316.06 | +10.91% | 1191.96 | 1197.73 | +1.10% | 5/5 | +0.08238 | +0.0000472 |

One of 80 individual pairs exceeded 2% (robot arm, 1080p, seed 8829741, +2.17%). Its group median was +0.76%. The worst group was Relay at 4K (+1.42%). All 80 new PNGs differed from the pre-quality default. The fixed test uses the original five development seeds. G is the separate test of the previously frozen matched-quality caps.

## G · Cycles 64 on the same seed

| Scene | spp | OptiX ms | Cycles ms | pass | min Δ dB | min Δ SSIM | Cycles / NB |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Glass 1080p | 24 | 121.66 | 1151.58 | 5/5 | +0.05658 | +0.0018414 | 9.47× |
| Caustics 1080p | 16 | 75.47 | 931.38 | 5/5 | +0.23462 | +0.0036942 | 12.32× |
| Turntable 1080p | 512 | 3452.65 | 1615.77 | 0/5 | -9.61194 | +0.0061766 | — |
| Robot arm 1080p | 56 | 166.87 | 765.47 | 5/5 | +0.07961 | +0.0000109 | 4.60× |
| Flange 1080p | 64 | 172.18 | 759.89 | 5/5 | +0.14697 | +0.0002089 | 4.42× |
| Pavilion 1080p | 72 | 234.47 | 775.62 | 5/5 | +0.10376 | +0.0000308 | 3.32× |
| Zephyr 1080p | 64 | 174.46 | 892.71 | 5/5 | +0.38785 | +0.0003709 | 5.09× |
| Amber 1080p | 48 | 92.66 | 586.09 | 5/5 | +0.28535 | +0.0001071 | 6.28× |
| Relay 1080p | 64 | 193.53 | 1008.41 | 5/5 | +0.11321 | +0.0001107 | 5.24× |
| Turntable + 0.5 mm 1080p | 64 | 413.37 | 1632.35 | 5/5 | +2.10106 | +0.0069343 | 3.95× |
| Glass 4K | 16 | 382.96 | 5890.32 | 5/5 | +0.15561 | +0.0018716 | 15.38× |
| Turntable 4K | 512 | 13913.96 | 7853.83 | 0/5 | -11.10230 | +0.0048399 | — |
| Robot arm 4K | 64 | 737.05 | 4323.20 | 5/5 | +0.08659 | +0.0000089 | 5.88× |
| Flange 4K | 56 | 661.08 | 4395.53 | 5/5 | +0.07069 | +0.0002732 | 6.68× |
| Relay 4K | 80 | 955.28 | 5431.45 | 5/5 | +0.15398 | +0.0000996 | 5.69× |
| Turntable + 0.5 mm 4K | 64 | 1717.38 | 8029.00 | 5/5 | +1.76140 | +0.0054185 | 4.69× |

## Changes and limits

Reuse four light-selection weights in registers. A disabled environment behaves like a constant world. Denoised scenes with a visible transmissive material use the alias proposal with both denoiser orientations above preview budgets. This decision is film-wide and can apply even when the refractive object is small.

Denoised stills with a mapped world and automatic settings test convergence once, after 48 of 49–64 samples or 64 of 65–80 samples. The untraced fraction is at most 1/4. The heuristic weights the observed half/full difference by 1/4 when estimating its contribution to the final mean. This makes the internal cutoff 0.20 instead of 0.05 for that check. It can miss rare bright paths. Explicit thresholds or positive minima bypass it. Constant environments keep the existing 0.01 setting.

For an ordered map, first count pixels that would keep tracing with full 3×3 dilation. If more than half the film remains active, an isolated near miss (<1.5 times the cutoff) continues by itself. Clusters and larger errors retain all neighbours. Region edits replay the film decision. Raw defaults, animation scheduling and the NB_OPTIX_QUALITY=0 escape hatch remain unchanged.

Removing the second pass missed the Cycles bar on the flange at 4K/56 and the pavilion at 1080p/72. Always narrowing the halo lost 0.0005–0.0067 dB on three pavilion seeds against the old 64-sample default. A looser constant-world stop lost 0.0064 dB on one Relay seed. None of those variants ships.

## Reproduction

Windows, RTX 5090 Laptop GPU. Render code f63303133c17. The follow-up MCP cache-key edit does not affect the benchmark binary. Same GPU with OptiX denoising, automatic adaptive sampling, AgX, no dithering. Cycles 5.3.0 uses the 0.01 threshold. No background compilation during the measurements. One warm-up and three complete fresh PNGs per side and seed, using each warm median. No previous-frame skips.

Against each fixed, raw, non-adaptive Cycles 2048 reference, both RGB PSNR (3 decimals) and SSIM (5 decimals) and their unrounded values must meet the paired control. Only 5/5 qualifies. All matched original scenes enter the geometric mean of median paired ratios, including losses. The lifted copy is excluded. The table retains the coplanar original, whose coincident surfaces yield different visibility in the two renderers. No cap changes after drawing G.

A · 8829741, 8090572, 5445891, 16676905, 4908652
G · 2475656, 15510544, 8704715, 9695890, 10695130
SHA-256 · `ef0f0bd7224163b99a5dfbbad4043a5404fa045a7a3eb80df9d6d07faa66ecda`
