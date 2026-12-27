# GPU 测试档案

[English](README.md) · [当前首页](../../../README.zh-CN.md) · [CPU 和脚本实测](../../benchmarks/2026-12-27/README.zh-CN.md)

这里保存当时的画面和数据，测试版本、设备和采样规则随批次变化。请只在同一行比较。横幅的 3.7 倍只对应 Spring 一景。

## 跑分

2026 年 12 月 21 日，Mac mini M4 Pro，Metal 对 Metal。以下为旧版 `9ef956ac` 的热帧结果。档案中的“同画质”指通过表内的图像误差门槛。两边采用相同采样设置的对照见[独立 CPU 测试](../../benchmarks/2026-12-27/README.zh-CN.md)。

| 场景组 | 结果 |
|:--|:--|
| 十个场景 | <!-- results:why-inline -->10 个场景中 5 个同画质更快（[见跑分](#跑分)）<!-- /results:why-inline --> |

Spring 是这组里速度比最高的一景，NeoBlender 用 12 个样本，Cycles 固定 32 个样本并关闭自适应采样与降噪。下方拼图两侧在计时后做了相同的降噪。

### 12 月 21 日全部十个测试场景

五个场景通过画质检查且用时更短，三个场景未通过画质检查，两个未完成。表格记录的是特定版本的热帧耗时。**各场景的 Cycles 设置有差异**，这些倍数无法预测两个渲染器都开默认设置时的速度。[查看各项设置](#这个版本怎么测的)。

<!-- results:hero -->
<p align="center">
  <img src="./hero-zh.jpg" width="100%" alt="NeoBlender 在本次测试中最快的场景达到 Cycles 的 3.7 倍速度。Spring（Blender Studio）第 5 帧，2164×1080，左侧 NeoBlender 用时 3.5 s，右侧 Cycles 用时 12.8 s。">
</p>

<p align="center">Spring 的 Cycles 计时采用固定 32 样本，关闭自适应采样和降噪。计时后对横幅两侧作相同降噪。 <a href="./compare-zh.jpg">查看降噪前的对比</a></p>
<!-- /results:hero -->

<!-- results:scoreboard -->
<picture>
  <source media="(prefers-color-scheme: dark)" srcset="./scoreboard-zh-dark.svg">
  <img src="./scoreboard-zh-light.svg" width="100%" alt="10 个场景中 5 个同画质快过 Blender Cycles。Spring 3.68×、手机 2.12×、Classroom 1.24×、Monster 1.24×、Junk Shop 1.04×、香水：200% 细节未过、巴塞罗那馆：噪声和偏差超限、独行僧：慢于 Cycles，噪声和偏差超限、赛车：未完成（部分合成输入不受支持）、扫描地貌：未完成（部分几何查询不受支持）。">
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
| 场景 | Cycles | NeoBlender | 同画质倍数，或没过的原因 |
|---|---:|---:|---|
| Spring（Blender Studio 制作场景） | 12.8 s | 3.5 s | **3.68×** |
| 手机（产品布光与高光） | 1,507 ms | 712 ms | **2.12×** |
| Classroom（室内间接光） | 3.0 s | 2.4 s | **1.24×** |
| Monster（毛发与场景照明） | 1,917 ms | 1,550 ms | **1.24×** |
| Junk Shop（Blender Studio 制作场景） | 2.4 s | 2.3 s | **1.04×** |
| 香水（玻璃、暗部与倒影） | — | — | 200% 细节未过 |
| 巴塞罗那馆（建筑、阳光与玻璃，没调过） | — | — | 噪声和偏差超限 |
| 独行僧（室内外与曝光，没调过） | — | — | 慢于 Cycles，噪声和偏差超限 |
| 赛车（车漆与反射，没调过） | — | — | 未完成（部分合成输入不受支持） |
| 扫描地貌（风景与地貌，没调过） | — | — | 未完成（部分几何查询不受支持） |

**机器**：Mac mini M4 Pro（20 核 GPU，64 GB）。**引擎**：NeoBlender Metal 对 Cycles Metal，Blender 5.3.0。**同画质门槛**：对照同一张高样本 Cycles 参考图，噪声不高于 Cycles，整图偏差 ≤2%（每通道 ≤3%）。**版本**：FREEZE-2 `9ef956ac45db03830974ec944cadf104a9fc4a34`（`explore/renderer-integrated`），所有场景同机同批。
<!-- /results:suite-table -->

<!-- results:scene-credits -->
**场景来源与授权**

- Spring：© Blender Foundation | cloud.blender.org/spring，[CC BY 4.0](https://creativecommons.org/licenses/by/4.0/)，[出处](https://studio.blender.org/projects/spring/pages/about/)
- Classroom：作者 Christophe Seux，[CC0](https://creativecommons.org/publicdomain/zero/1.0/)，[出处](https://web.archive.org/web/20250529132156/https://www.blender.org/download/demo-files/)
- Monster：Monster Under the Bed，作者 Metin Seven，基于 Blake Stevenson 的 2D 概念图，CC BY，[出处](https://web.archive.org/web/20250529132156/https://www.blender.org/download/demo-files/)
- Junk Shop：The Junk Shop，作者 Alex Treviño，原始概念 Anaïs Maamar，CC BY，[出处](https://download.blender.org/archive/gallery/blender-splash-screens/blender-2-81/)
- 巴塞罗那馆：Barcelona Pavillion，eMirage 的建筑可视化示例，CC BY，[出处](https://web.archive.org/web/20250529132156/https://www.blender.org/download/demo-files/)
- 独行僧：Lone Monk，作者 Carlo Bergonzini / Monorender，CC BY，Lone Monk .blend, README text block: “CC-BY | Creator: Carlo Bergonzini / Monorender”
- 赛车：Racing Car，作者 Pokedstudio，CC BY-SA，[出处](https://web.archive.org/web/20250529132156/https://www.blender.org/download/demo-files/)
- 扫描地貌：Scanlands，作者 Piotr Krynski，CC BY-SA，[出处](https://web.archive.org/web/20250529132156/https://www.blender.org/download/demo-files/)

横幅将 Spring 同一帧的两张渲染图裁切、降噪、拼接并加上标注。画质评测使用降噪前的输出。
<!-- /results:scene-credits -->

### 这个版本怎么测的

- **四个工程场景。** [Spring](https://github.com/realDerekNee/neoblender/blob/4626229d5bd0a48913369483e6342d6ee4f376af/reports/renderer-integrated/r14/final2/final/huge/spring/cycles/result.json)、[Junk Shop](https://github.com/realDerekNee/neoblender/blob/4626229d5bd0a48913369483e6342d6ee4f376af/reports/renderer-integrated/r14/final2/final/huge/junk/cycles/result.json)、[Classroom](https://github.com/realDerekNee/neoblender/blob/4626229d5bd0a48913369483e6342d6ee4f376af/reports/renderer-integrated/r14/final2/final/huge/classroom/cycles/result.json) 和 [Monster](https://github.com/realDerekNee/neoblender/blob/4626229d5bd0a48913369483e6342d6ee4f376af/reports/renderer-integrated/r14/final2/final/huge/monster/cycles/result.json) 的 Cycles 都固定每像素 32 个样本，关闭自适应采样和渲染降噪。四景各跑三次，去掉第一次，取两次热帧的中位数。[NeoBlender 四景均用 12 样本](https://github.com/realDerekNee/neoblender/blob/4626229d5bd0a48913369483e6342d6ee4f376af/reports/renderer-integrated/r14/final2/final/hot.csv)。前两景执行工程合成，后两景开启 OIDN 降噪。
- **手机。** [Cycles](https://github.com/realDerekNee/neoblender/blob/4626229d5bd0a48913369483e6342d6ee4f376af/reports/renderer-integrated/r14/final2/final/stills/phone_dark/cycles/record.json) 开启自适应采样，阈值 0.05，上限 256，并开启 Open Image Denoise。[NeoBlender](https://github.com/realDerekNee/neoblender/blob/4626229d5bd0a48913369483e6342d6ee4f376af/reports/renderer-integrated/r14/final2/final/phone_dark-trials.csv) 的阈值为 0.017，上限 144，也开启降噪。请逐行对比时间。
- **版本和硬件。** [完整记录](https://github.com/realDerekNee/neoblender/blob/4626229d5bd0a48913369483e6342d6ee4f376af/reports/renderer-integrated/r14/final2/README-DATA.md) 对应 FREEZE-2 `9ef956ac`，同一台 Mac mini M4 Pro，GPU 任务依次运行。
- **画质门槛。** 两边对同一张高样本 Cycles 参考打分：NeoBlender 的噪声不能高于 Cycles，整图偏差不超过 2%，每个通道不超过 3%。
- **物理。** FREEZE-2 自己复跑了物理审查：CPU 和 Metal、产品档和严格档各 45/45，小灯各 6/6。更完整的审查跑在上一个冻结版 FREEZE `556902f7` 上：1,000 个随机场景对拍 Cycles 5.3 CPU，开间接钳制（R5 设置）979/987（99.19%）通过，关掉钳制（R6）929/987（94.12%）；白炉 9/9；固定预算空间检查 7/9（两张折射图仍超限）。

<!-- results:records-table -->
<!-- /results:records-table -->

<!-- results:records-note -->
<!-- /results:records-note -->

### 上一代引擎（v0.2-dev）：三档画质，Apple 和 NVIDIA

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="./chart-speed-zh-dark.svg">
  <img src="./chart-speed-zh-light.svg" width="100%"
       alt="条形图：六个场景、三档画质下，NeoBlender 在 Apple M4 Pro 和 NVIDIA RTX PRO 6000 上比 Cycles 快多少倍。">
</picture>

RTX PRO 6000 上，NeoBlender 高画质比 Cycles 快 3.2–5.7 倍（中档 4.1–6.2 倍，预览 4.6–7.1 倍）。Mac 上预览快 5.3–7.4 倍、中档快 2.3–4.5 倍，但高画质**只快 1.3–2.7 倍**。原因在降噪器：到 128 spp 这一档，Mac 上的 NeoBlender 要用高质量的 OIDN 网络，它在 CPU 上跑（720p 一张约 0.6 秒），而 Metal 上自带的 GPU 网络只有 OIDN 的 "fast" 权重；NVIDIA 上用的是跑在 GPU 上的 OptiX 降噪。下一步是把 OIDN 高质量权重搬到 Metal 上跑。

<details>
<summary>数据表</summary>

| 场景 | Mac 预览 | Mac 中档 | Mac 高画质 | NVIDIA 预览 | NVIDIA 中档 | NVIDIA 高画质 |
|---|---:|---:|---:|---:|---:|---:|
| 玻璃（`q01`）| 5.37× | 3.38× | 2.03× | 5.6× | 4.2× | 3.5× |
| 焦散（`q02`）| 5.33× | 3.40× | 1.48× | 5.1× | 4.5× | 5.7× |
| 产品转台 | 6.05× | 4.49× | 2.71× | 4.6× | 5.0× | 4.3× |
| 机械臂 | 7.38× | 4.20× | 2.23× | 7.1× | 6.2× | 3.5× |
| 精密法兰 | 7.09× | 3.82× | 2.08× | 5.5× | 4.1× | 3.2× |
| 展亭 | 5.76× | 2.30× | 1.26× | 5.4× | 4.5× | 3.2× |

Mac：Mac mini M4 Pro（14 核 CPU、20 核 GPU），NeoBlender Metal 对 Cycles Metal（Blender 5.3.0，MetalRT）。玻璃、焦散：第 16 轮，合入英伟达第 5 轮后 NeoBlender 一侧重跑过。转台、机械臂、法兰、展亭：12-16 重跑，此前它们的相机拉宽到所有物体都在 16:9 画面内，法兰的螺栓也改成坐进孔里（v0.2-dev e7f56da）。NVIDIA：RTX PRO 6000 Blackwell（96 GB），NeoBlender OptiX + CUDA 对 Cycles OptiX，英伟达第 3 轮（提交 3527c95），这四个场景用的还是改之前的相机和螺栓（没有重跑）。Mac 高画质档的实际耗时举例：转台 2.04 秒对 5.54 秒，机械臂 0.87 秒对 1.93 秒，展亭 1.43 秒对 1.80 秒。
</details>

### 计时怎么保证公平

- **比同画质，不比同采样数。** 两个渲染器各自把每个场景渲到 16384 spp，每张图都对**自己的**收敛图算 PSNR。三档画质定义为 NeoBlender 默认设置在 4、16、128 spp 时达到的 PSNR。每一档里，两边各取达到这个画质最快的配置：固定采样或自适应采样、任一种降噪器（Cycles：OIDN 或 OptiX；NeoBlender：Metal NN、OIDN 或 OptiX），在实测点之间按对数时间插值。
- **同一台机器，两边都是热状态。** 两边都是 1280×720。NeoBlender 在同一进程内渲染；Cycles 在同一个 Blender 进程里、开持久数据渲染，两边都不算启动时间。Mac 上每段计时开始前，确认没有别的进程占用超过 150% CPU、1 分钟负载低于 6；12-16 那次重跑还在计时期间每 10 秒检查一次，期间有别的进程超过这个占用就作废重跑。
- **这组场景的收敛结果。** 收敛图相差：法兰 57.9 dB、机械臂 56.4、展亭 54.8、玻璃 53.1、焦散 52.2 dB。转台按设计不同（36.6 dB）：花瓶完全贴在底座上的地方 Cycles 会发黑，NeoBlender 对齐的是 10 微米间隙的参考图（见 [PBR_PARITY.md](../../PBR_PARITY.md)）。
- **场景都是本项目自己的。** 六个场景都来自本仓库（`bench/scenes/`、`examples/`），只用 NeoBlender 原生能渲的功能；复杂着色节点图、毛发、粒子等会交给 Blender 的功能不在对比里，也还没有第三方或 Blender 官方演示场景。
- **先修掉了两个让 Cycles 吃亏的测量问题**（Mac 那一轮）：Blender 5.x 里 `sample_offset` 必须同时打开 `use_sample_subset` 才生效，修之前分块渲的 Cycles "16384 spp" 参考图实际只有约 1024 spp；另外 Cycles 直接出图带抖动，对着不带抖动的参考图算，PSNR 被封顶在约 53.6 dB。两处修完后 Cycles 高画质档的分数上升，NeoBlender 的倍数随之下降，图表里是修正后的数字。

自己重跑：Mac 上 `python3 bench/mac_vs_cycles.py --out DIR`，NVIDIA 机器上 `python3 bench/nvidia_vs_cycles.py --out DIR` （编译步骤写在脚本开头）。

### 高采样画面对照

<table>
  <tr>
    <td><img src="./split-q02_caustics.jpg" alt="焦散场景：线左边是 Cycles，右边是 NeoBlender，焦散光斑跨过分界线没有可见的变化。"></td>
    <td><img src="./split-03_robot_arm_ik.jpg" alt="机械臂场景：左半 Cycles，右半 NeoBlender。"></td>
  </tr>
</table>

线左边是 Cycles，右边是 NeoBlender，都是收敛图。NeoBlender 对齐 Cycles 的规则（GGX 多重散射、玻璃、分层、光源采样、接触）连同测试都写在 [docs/PBR_PARITY.md](../../PBR_PARITY.md)。CPU、Metal、NVIDIA 三个后端渲出同一张图：GPU 对 CPU 的一致性测试要求超过 50 dB。

### 动画

<p align="center"><img src="./anim-nvidia.jpg" width="80%" alt="转台动画第 0、30、60 帧：NeoBlender 8 spp 每帧 24.3 毫秒，旁边是 Cycles 32 spp 每帧 290 毫秒。"></p>

动画会把场景留在 GPU 上，每帧只更新动了的部分。RTX PRO 6000 上，转台 8 spp 每帧 **24.3 毫秒**；Cycles 达到同样画质要每帧 182 毫秒：**快 7.5 倍**（64 spp 画质下快 7.2 倍）。机械臂场景里，Cycles 最低档（16 spp）的画质就已经超过 NeoBlender 8 spp，所以那里最多快 9.4 倍；64 spp 画质下快 3.9 倍。Mac 上 61 帧 640×480 的转台动画 12 spp 共 1.6 秒。（NVIDIA 这几帧还是转台改之前、离得更近的相机。）（Cycles 那一列花瓶底部偏暗，就是上面说的完全贴合处的差别。）

### 延迟

| | 之前 | 之后 |
|---|---:|---:|
| 全新的 NVIDIA 机器上第一次出图（没有 OptiX 缓存），转台 / 玻璃 / 机械臂 | 10.5 / 5.6 / 4.6 秒 | **2.1 / 2.0 / 2.0 秒** |
| Mac，单次命令行出图，冷进程对 `neoblender daemon`：法兰 640×480、16 spp | 82.0 毫秒 | **50.6 毫秒** |
| 同上，转台 | 125.7 毫秒 | **73.3 毫秒** |
| 同上，`render` 一个存好的场景 IR | 50.6 毫秒 | **15.4 毫秒** |

Agent 经常在全新的沙箱里启动，冷启动和热状态一样重要。常驻进程在跑时，`eval` 和 `render` 会转给它，输出文件和 JSON 逐字节相同。

### 早期常驻 Blender 对照

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="./chart-bpy-zh-dark.svg">
  <img src="./chart-bpy-zh-light.svg" width="100%"
       alt="条形图：每个 bpy 脚本的整条命令耗时，NeoBlender 原生 66–82 毫秒，常驻 Blender 70–379 毫秒。">
</picture>

第 15 轮在 MacBook 与 Blender 5.2.3 上测了常驻进程。与本次 5.3.0 的六项脚本、运行环境和程序版本均有区别。请使用[新的冷启动与常驻对照](../../benchmarks/2026-12-27/README.zh-CN.md)评估当前工作流。
