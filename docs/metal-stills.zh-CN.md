# Metal 静帧画质

[English](metal-stills.md) · [项目首页](../README.zh-CN.md)

## 在 Mac 上渲染静帧

```sh
neoblender eval examples/03_robot_arm_ik.nb -W 1920 -H 1080 -s 64 --pathtrace arm.png --json
neoblender eval examples/03_robot_arm_ik.nb -W 1920 -H 1080 -s 64 --pathtrace arm.png --region 590,320,534,277
```

命令行、Studio 原生 `/render` 和 MCP 的 `nb_render` 都通过 `pathtrace` 使用这条路径。自动选设备时留空种子。需要固定种子时同时指定 `--device gpu`，或在请求中写 `device: "gpu"`。只指定种子会选 CPU。命令行的 JSON 结果中，`device` 为 `metal` 且 `denoiser` 为 `oidn-symmetric-metal` 表示已完成两遍降噪。

默认条件为支持光线追踪的 Metal 设备、支持输入缩放的 Metal OIDN、开启降噪、至少 12 采样、整帧 262,144 至 8,847,360 像素。环境光有序采样，矩形灯按受光点选取，镜头使用独立的采样维度。普通表面采用方向相关的着色方式，涉及透明度时保留场景原有的着色方式。两遍降噪使用相反的图像方向和不同的输入缩放，在线性 HDR 空间取平均。最后利用颜色方差、法线和反照率保护边缘，抑制平整区域的残余噪声。

只有邻域内的着色法线近乎相同，才启用额外的 5×5 平滑。凹凸纹理沿用原有的平面判断。即使法线和反照率都平坦，亮度变化明显且方向一致时也会保留细影和反光条纹。有透射且没有透明覆盖时，默认直接为每像素计算 8 个辅助样本。该数量与成片采样上限相互独立。

支持 UHD 和 DCI 4K。超过 2,097,152 像素时，每个 OIDN 滤镜的工作内存目标为 384 MB。整进程还会用到场景、成片和其他缓冲区。渲染前会检查 Metal 建议工作集和系统内存压力，只保留一套按整帧测光的滤镜，反向输入分块上传。实际内存仍取决于场景复杂度和其他应用。

在符合静帧条件的场景中，`--no-denoise` 保留与降噪版一致的涂层着色方式，无需加载 OIDN。原始图沿用原有的采样方式和透明度规则。切换着色方式后先重渲整帧，再做局部修改，以免留下接缝。

如果要给其他应用留出内存，可以在启动前设置 `NB_METAL_STILL_BUDGET_MIB`。该值以 MiB 为单位，只能调低选择静帧路径时使用的 Metal 建议工作集上限。例如设为 `4096` 时，4K 静帧会自动走旧路径。该值不限制整个进程的内存占用，无效输入会沿用设备建议值。

局部重渲沿用原片的设备、采样、相机、显示变换和曝光。只追踪所选区域和周围留边。原片有渲染记录时，复用整帧测光值，以原尺寸运行 OIDN，让卷积分块对齐。框外像素保持不变。切换降噪设置后，先重渲整帧。

原生静帧中，场景含有透明罩漆且没有透明度混合时，CPU、Metal 和内存不足时的回退路径都采用相同的方向相关着色。该约定对整帧生效，包括二次反射、局部重渲和 LightMix。与旧 CPU 结果相比，即使只在反射中出现罩漆，亮度也可能变化。在旧图上修改局部前请先重渲整帧。可选渲染核心、参考模式、网页和动画的约定不变。

在启动命令行、Studio 或 MCP 进程前设 `NB_METAL_QUALITY=0` 可恢复旧的采样与降噪路径。尺寸、采样数、可用内存或 OIDN 不满足条件时自动沿用原路径。手动指定的降噪器仍然优先。

## 早期画质测量

下表只列渲染完整且通过预设画质门槛的场景。[完整结果和未通过项见 #72](https://github.com/flowith-ai/neoblender/pull/72)。测试版本为 `4bc4a94f`，平台为 Apple M6。每组用相同的种子、相机和采样上限，开启自适应采样与降噪，用独立的高采样 Cycles 参考图计算误差。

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
