# Metal still image quality

[简体中文](metal-stills.zh-CN.md) · [Project overview](../README.md)

Only complete renders that passed the predefined quality checks appear below. [See #72 for all outcomes and limitations](https://github.com/realDerekNee/neoblender/pull/72). We tested `4bc4a94f` on Apple M6. Each pair used the same seed, camera and sample cap, with adaptive sampling and denoising enabled. Both images were scored against an independent high-sample Cycles reference.

| Scene | Resolution | Sample cap | Seeds | Noise ratio | NRMSE ratio | Max energy error | Max channel error |
|---|---:|---:|---:|---:|---:|---:|---:|
| Phone | 1280×720 | 256 spp | 1 | 0.9928 | 0.9927 | 0.003% | 0.232% |
| Classroom | 1920×1080 | 96 spp | 3 | 0.9524 | 0.9527 | 0.180% | 0.200% |
| Junk Shop | 2160×1080 | 96 spp | 1 | 0.9103 | 0.9105 | 0.291% | 0.364% |

For each seed, we divided NeoBlender's noise and normalized root mean square error (NRMSE) by the corresponding Cycles 5.3 results, then averaged the ratios. Values below 1 mean lower error. Absolute energy and per-channel errors must stay within 2% and 3% respectively on every frame. On the left rim of Phone, peak luminance changed by at least 10 levels on an 8-bit scale in 22 of 220 adjacent row pairs, below the limit of 25.

Phone used seed 365, Junk Shop used 17431 and Classroom used 17431, 69061 and 91387. The Cycles controls include both Metal and CPU renders. These results measure image quality only.

- *The Junk Shop* by Alex Treviño, original concept by Anaïs Maamar, CC BY, [source](https://download.blender.org/archive/gallery/blender-splash-screens/blender-2-81/)
- *Classroom* by Christophe Seux, [CC0](https://creativecommons.org/publicdomain/zero/1.0/), [source](https://web.archive.org/web/20250529132156/https://www.blender.org/download/demo-files/)

The Phone image uses the native shared wavefront camera. Classroom and Junk Shop use the optional instanced renderer. The checks cover these paths at the stated sample caps. These images were not used for timing.

The source image below is the unmodified return for Phone, seed 365. Its rim has fewer gaps than on the preceding candidate, with some reduction in peak luminance.

![Phone at its native 1280×720 resolution](images/readme/phone-365.png)
