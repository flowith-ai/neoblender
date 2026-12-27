# Metal 静帧画质

[English](metal-stills.md) · [项目首页](../README.zh-CN.md)

下表只列渲染完整且通过预设画质门槛的场景。[完整结果和未通过项见 #72](https://github.com/realDerekNee/neoblender/pull/72)。测试版本为 `4bc4a94f`，平台为 Apple M6。每组用相同的种子、相机和采样上限，开启自适应采样与降噪，用独立的高采样 Cycles 参考图计算误差。

| 场景 | 分辨率 | 采样上限 | 种子数 | 噪声比 | NRMSE 比 | 最大能量偏差 | 最大单通道偏差 |
|---|---:|---:|---:|---:|---:|---:|---:|
| Phone | 1280×720 | 256 spp | 1 | 0.9928 | 0.9927 | 0.003% | 0.232% |
| Classroom | 1920×1080 | 96 spp | 3 | 0.9524 | 0.9527 | 0.180% | 0.200% |
| Junk Shop | 2160×1080 | 96 spp | 1 | 0.9103 | 0.9105 | 0.291% | 0.364% |

噪声和归一化均方根误差（NRMSE）均按每个种子的 NeoBlender 误差除以对应的 Cycles 5.3 误差，再取平均。小于 1 表示误差较低。每张图的能量偏差上限为 2%，单通道上限为 3%。Phone 左侧亮边的 220 对相邻行中，22 对的峰值亮度跳变达到 10 个 8 位灰阶，低于 25 对的上限。

Phone 使用种子 365，Junk Shop 使用 17431，Classroom 使用 17431、69061、91387。Cycles 对照含 Metal 和 CPU 渲染，本组数据只用于比较画质。

- *The Junk Shop* 的作者是 Alex Treviño，原始概念 Anaïs Maamar，CC BY，[出处](https://download.blender.org/archive/gallery/blender-splash-screens/blender-2-81/)
- *Classroom* 的作者是 Christophe Seux，[CC0](https://creativecommons.org/publicdomain/zero/1.0/)，[出处](https://web.archive.org/web/20250529132156/https://www.blender.org/download/demo-files/)

Phone 采用原生波前追踪的共享相机，Classroom 和 Junk Shop 采用可选实例渲染路径。验证范围限于这些路径和表中采样上限。本组图片只用于画质判定。

下图直接取自种子 365 的 Phone 成片。与上一候选相比，金属亮边的断点减少，峰值亮度也有一定下降。

![Phone 原图，1280×720](images/readme/phone-365.png)
