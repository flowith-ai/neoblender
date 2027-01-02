<h1 align="center">NeoBlender</h1>

<p align="center"><strong>写一份脚本，生成 3D 模型、渲染图和动画。</strong><br>
为 AI Agent 和批量任务设计。一个 Rust 程序，支持命令行、MCP 和 HTTP。</p>

<p align="center"><a href="README.md">English</a> · <a href="#快速上手">复现封面</a> · <a href="#跑分">和 Blender 对比</a> · <a href="#nvidia-渲染">NVIDIA 跑分</a> · <a href="#作品展">作品展</a> · <a href="SKILL.md">Agent 指南</a> · <a href="#适用边界">适用边界</a></p>

<p align="center">
  <a href="docs/images/readme/scenes/solstice.nb"><img src="docs/images/readme/solstice.png" width="100%" alt="《至日》金色浑仪环抱着青绿色大理石星球，拱廊和灯光倒映在水面上。点击查看完整场景源码。"></a><br>
  <a href="https://github.com/flowith-ai/neoblender/blob/bcdea236cee982b4d0d4eae5840824eae44728a0/docs/benchmarks/2027-01-01-optix-64/RESULTS.md"><picture>
    <source media="(max-width: 640px)" srcset="docs/benchmarks/2027-01-01-optix-default/speed-zh-mobile.svg">
    <img src="docs/benchmarks/2027-01-01-optix-default/speed-zh.svg" width="100%" alt="NVIDIA RTX 5090 Laptop GPU 与 Cycles 同等画质对比。4K 玻璃最高达 15.38 倍。1080p 九景赢八景，达标组几何平均 5.82 倍。4K 五景赢四景，达标组几何平均 7.66 倍。">
  </picture></a><br>
  <a href="docs/benchmarks/2027-01-02-m5-max/RESULTS.zh-CN.md"><picture>
    <source media="(max-width: 640px)" srcset="docs/benchmarks/2027-01-02-m5-max/speed-zh-mobile.svg">
    <img src="docs/benchmarks/2027-01-02-m5-max/speed-zh.svg" width="100%" alt="Apple M5 Max 同画质渲染，最快达到 Cycles 的 3.33×。峰值来自 1080p 法兰。1080p 有 4/10 景更快，4K 有 2/3 景更快。">
  </picture></a><br>
  <a href="#跑分"><picture>
    <source media="(max-width: 640px)" srcset="docs/benchmarks/2026-12-28/speed-zh-mobile.svg">
    <img src="docs/benchmarks/2026-12-28/speed-zh.svg" width="100%" alt="六个支持的 bpy 脚本每次新启动导出 GLB，速度为 Blender 的 21.7–26.7 倍。三张 CPU 静帧采样上限为 128，速度为 Cycles 的 1.58–1.81 倍，峰值内存降低 50.6%–51.4%。">
  </picture></a>
</p>

<p align="center"><sub><a href="docs/images/readme/scenes/solstice.nb">《至日》场景源码</a> · NeoBlender 直接渲染 · 1600 × 640 · 96 spp · 无需外部素材<br>
<a href="https://github.com/flowith-ai/neoblender/blob/bcdea236cee982b4d0d4eae5840824eae44728a0/docs/benchmarks/2027-01-01-optix-64/RESULTS.md">NVIDIA 完整结果</a> · 倍速取达标场景的几何平均。两个分辨率下都只有原转台未达标。<br>
<a href="docs/benchmarks/2027-01-02-m5-max/RESULTS.zh-CN.md">Mac 全部结果</a> · 各景须通过五个新种子的两项画质检查。均值包含达标但较慢的场景。<br>
<a href="docs/benchmarks/2026-12-28/README.zh-CN.md">M4 Pro 测试</a> · 与 Blender 5.3.0 对比 GLB 导出、CPU 渲染和峰值内存。<a href="https://gl5fzbtrkuaa4lhr-pg.agentspace.page/#zh">拖动分隔线对比 CPU 三景原图</a>。</sub></p>

## 为什么用 NeoBlender

- **想让 Agent 直接交付模型？** 拿五孔板举例，一次调用就能拿到 GLB 模型、标注尺寸的 SVG、四视图和 JSON 报告，还能检查网格是否水密。[看实际文件](#一条命令交付四份结果)
- **要批量生成模型？** 一条命令运行六个支持的 Python 脚本，导出六份 GLB 的中位耗时为 **58 毫秒**。常驻 Blender 跑完同组脚本需要 **385 毫秒**。[看逐项与批量耗时](#脚本导出-glb)。
- **用 CPU 出图？** 四线程渲染下方的相机，NeoBlender 用了 **18.25 秒、526 MiB**，Cycles 用了 **28.88 秒、1,082 MiB**。[放大看镜片反光](https://gl5fzbtrkuaa4lhr-pg.agentspace.page/#zh/amber/128/cycles/6/1)。
- **用 NVIDIA 出图？** 在 RTX 5090 Laptop GPU 上，以同等画质渲染 [4K 玻璃](https://github.com/flowith-ai/neoblender/blob/bcdea236cee982b4d0d4eae5840824eae44728a0/docs/benchmarks/2027-01-01-optix-64/RESULTS.md)，NeoBlender 用 **0.38 秒**，Cycles 用 **5.89 秒**。
- **用 Mac 出图？** 在 Apple M5 Max 上，[1080p 法兰](docs/benchmarks/2027-01-02-m5-max/RESULTS.zh-CN.md) 的同画质渲染速度达到 Cycles 的 **3.33×**。共享机三对实测范围为 1.70–3.90×。取中位数那一对，NeoBlender 用时 2.14 秒，Cycles 用时 7.13 秒。两边都已预热，计时包含 PNG 写入。
- **在网页里出图？** 在 Chrome 里用四个工作线程，Relay 从 20.44 秒缩短到 **5.61 秒**，新建线程池另需 1.49 秒。[用自己的电脑实测](https://mpwvuvxihur3fdwn-pg.agentspace.page/#zh/relay/800/12/4)。
- **成品还要给美术精修？** 借助 Blender 导出可编辑的 `.blend`，然后在 Blender 里继续手工建模、做模拟或搭复杂节点。

可以用简洁的 `.nb` 场景脚本起步，也能复用[原生支持的 Python 脚本](docs/BPY_COMPAT.md)。建模、检查、导出 GLB 和路径追踪都可以在没装 Blender 的机器上完成。

## 快速上手

从 [main](https://github.com/flowith-ai/neoblender/tree/main) 编译。需要稳定版 Rust 和 Python 3，macOS 还需要 Xcode 或命令行工具。以下命令用 Bash，MP4 编码另需 FFmpeg。

```bash
git clone --depth 1 --branch main https://github.com/flowith-ai/neoblender.git
cd neoblender
# On macOS select the SDK matched to the active developer toolchain.
if [ "$(uname -s)" = Darwin ]; then export SDKROOT="$(xcrun --sdk macosx --show-sdk-path)"; fi
cargo build --locked --release -p neoblender-cli --bin neoblender
export PATH="$PWD/target/release:$PATH"
neoblender doctor
```

**先试小图。** 这一条用 CPU 渲染 800 × 320 的封面预览。试着修改[脚本](docs/images/readme/scenes/solstice.nb)里 `globe` 的颜色，或者改变太阳方向。

```bash
mkdir -p out
neoblender eval docs/images/readme/scenes/solstice.nb --device cpu --seed 42 \
  --look agx-punchy --pathtrace out/solstice.png -W 800 -H 320 -s 8
```

<details>
<summary>复现 1600 × 640 封面，或切换显卡</summary>

```bash
NB_DISABLE_METAL=1 NB_OIDN_DEVICE=cpu NB_DENOISER=quality \
neoblender eval docs/images/readme/scenes/solstice.nb --device cpu --seed 42 \
  --look agx-punchy --pathtrace out/solstice-full.png -W 1600 -H 640 -s 96 --json
```

封面使用 CPU 和 Open Image Denoise（OIDN）高质量模式。用 `neoblender doctor` 检查本机环境，确认 JSON 中的 `denoiser` 为 `oidn-quality`。缺少该库时降噪效果可能不同。Apple 芯片可用 Metal，NVIDIA 用户参见 [CUDA 与 OptiX 编译说明](docs/NVIDIA.md)。

</details>

### 一条命令交付四份结果

下面这份[六行脚本](docs/benchmarks/2026-12-27/inputs/plate.nb)切出一个中心孔和四个安装孔。改一处半径，就能重新生成模型、预览和图纸。

```text
units("m")
plate = box(1.2,0.8,0.1)
  | cut(cyl(0.15,0.3,segs=48))
  | cut(cyl(0.05,0.3,segs=32), at=[(-0.45,-0.25,0),(-0.45,0.25,0),(0.45,-0.25,0),(0.45,0.25,0)])
  | ground()
  | mat("brushed_steel",base_color=(0.64,0.67,0.72),metallic=0.95,roughness=0.3)
```

```bash
neoblender eval docs/benchmarks/2026-12-27/inputs/plate.nb \
  --lint --json --out out/plate.glb --draw out/plate.svg \
  --render out/plate.png --view quad -W 800 -H 460 > out/plate.json
```

[GLB 模型](docs/benchmarks/2026-12-27/plate.glb) · [四视图](docs/benchmarks/2026-12-27/plate.png) · [尺寸图](docs/benchmarks/2026-12-27/plate.svg) · [JSON 报告](docs/benchmarks/2026-12-27/plate.json)

检查结果为 **736 个三角形、网格水密、GLB 回读通过**。程序可直接读取 `summary.objects.plate.wt` 和 `artifacts[0].readback.clean`。

**接入 Agent。** 把 [SKILL.md](SKILL.md) 交给能运行命令的 Agent，或将 `neoblender mcp` 注册为标准输入输出方式的 MCP 服务。五个工具的定义总共约占 1,480 个 schema token。直接运行可信 Python 脚本时，用 `--native-only` 检查原生支持情况。

```bash
neoblender bpy examples/05_bpy_compat.py --native-only --json --out out/part.glb
```

[更多调用示例](#给-agent-和脚本的参考) · [支持的 bpy 操作](docs/BPY_COMPAT.md) · [CPU 渲染指南](docs/CPU_RENDERING.md)

## 跑分

**[在线对比三景，支持 1×、3× 和 6× 放大](https://gl5fzbtrkuaa4lhr-pg.agentspace.page/#zh)** · [测法和 30 张原图](docs/benchmarks/2026-12-28/README.zh-CN.md) · [逐次计时](docs/benchmarks/2026-12-28/metrics.csv) · [复算脚本](docs/benchmarks/2026-12-28/verify.py)

NeoBlender [75f38f83](https://github.com/flowith-ai/neoblender/commit/75f38f83d8a037f7345d0d5b2fa4acdd7f698d93) 与 Blender 5.3.0 在同一台 Mac mini M4 Pro（64 GiB）上运行。CPU 静帧计时包含启动、读入和输出。速度比按耗时中位数计算。[NVIDIA 渲染对比](#nvidia-渲染)另用一台搭载 RTX 5090 Laptop GPU 的 Windows 11 笔记本，进程预热后计时。每景倍速取五个种子各自耗时比的中位数。

### CPU 渲染

两边都用四个 CPU 渲染线程、AgX、自适应采样和 OIDN。下图的**采样上限为 128**，两边都开 High 画质和 Accurate 预滤。点击可查看 800 × 600 原图。

<table>
  <tr><th width="50%">NeoBlender</th><th width="50%">Blender Cycles</th></tr>
  <tr><td colspan="2" align="center"><a href="https://gl5fzbtrkuaa4lhr-pg.agentspace.page/#zh/amber/128/cycles/3/0"><b>Amber · F20</b></a> &nbsp; · &nbsp; 1.58×</td></tr>
  <tr>
    <td align="center" width="50%"><a href="docs/benchmarks/2026-12-28/images/amber-128.png"><img src="docs/benchmarks/2026-12-28/images/amber-128.png" width="100%" alt="NeoBlender · Amber · F20 · 128 spp"></a><br><b>18.25 s</b> · 526 MiB</td>
    <td align="center" width="50%"><a href="docs/benchmarks/2026-12-27/images/amber-c128.png"><img src="docs/benchmarks/2026-12-27/images/amber-c128.png" width="100%" alt="Cycles · Amber · F20 · 128 spp"></a><br><b>28.88 s</b> · 1,082 MiB</td>
  </tr>
  <tr><td colspan="2" align="center"><a href="https://gl5fzbtrkuaa4lhr-pg.agentspace.page/#zh/zephyr/128/cycles/3/0"><b>Zephyr · F20</b></a> &nbsp; · &nbsp; 1.66×</td></tr>
  <tr>
    <td align="center" width="50%"><a href="docs/benchmarks/2026-12-28/images/zephyr-128.png"><img src="docs/benchmarks/2026-12-28/images/zephyr-128.png" width="100%" alt="NeoBlender · Zephyr · F20 · 128 spp"></a><br><b>13.11 s</b> · 525 MiB</td>
    <td align="center" width="50%"><a href="docs/benchmarks/2026-12-27/images/zephyr-c128.png"><img src="docs/benchmarks/2026-12-27/images/zephyr-c128.png" width="100%" alt="Cycles · Zephyr · F20 · 128 spp"></a><br><b>21.81 s</b> · 1,073 MiB</td>
  </tr>
  <tr><td colspan="2" align="center"><a href="https://gl5fzbtrkuaa4lhr-pg.agentspace.page/#zh/relay/128/cycles/3/0"><b>Relay · F30</b></a> &nbsp; · &nbsp; 1.81×</td></tr>
  <tr>
    <td align="center" width="50%"><a href="docs/benchmarks/2026-12-28/images/relay-128.png"><img src="docs/benchmarks/2026-12-28/images/relay-128.png" width="100%" alt="NeoBlender · Relay · F30 · 128 spp"></a><br><b>13.37 s</b> · 533 MiB</td>
    <td align="center" width="50%"><a href="docs/benchmarks/2026-12-27/images/relay-c128.png"><img src="docs/benchmarks/2026-12-27/images/relay-c128.png" width="100%" alt="Cycles · Relay · F30 · 128 spp"></a><br><b>24.19 s</b> · 1,080 MiB</td>
  </tr>
</table>

**画面差多少？** NeoBlender 的峰值内存比 Cycles 低 **50.6%–51.4%**。统一用 Cycles 512 采样图作参考，128 采样下 NeoBlender 的亮度误差仍高 3%–14%。场景转换、材质和滤波都会影响结果。Cycles 读取预先转换的 `.blend`，NeoBlender 读取 `.nb` 源文件。

**采样上限为 12 时**，两版共用旧版 NeoBlender 的高采样参考图，新版 CPU 默认设置把整图亮度误差降低了 **21%–22%**，每张图多用 0.17–0.23 秒和约 230 MiB 内存。[放大对比风扇金圈](https://gl5fzbtrkuaa4lhr-pg.agentspace.page/#zh/zephyr/12/old/6/0)。改用同一张 Cycles 参考图，NeoBlender 在相机和旋钮上更接近参考，Cycles 在风扇上更接近。 内存紧张时可用 `NB_OIDN_QUALITY=fast`，[切换对比轻量档](https://gl5fzbtrkuaa4lhr-pg.agentspace.page/#zh/zephyr/12/fast/6/1)。

| CPU 预览 · 上限 12 spp | NeoBlender | Cycles | 亮度误差 · Neo / Cycles¹ |
| :-- | --: | --: | --: |
| [Amber · F20](https://gl5fzbtrkuaa4lhr-pg.agentspace.page/#zh/amber/12/cycles/3/0) | 2.17 s | 3.73 s | 2.757 / 2.772 |
| [Zephyr · F20](https://gl5fzbtrkuaa4lhr-pg.agentspace.page/#zh/zephyr/12/cycles/3/0) | 1.86 s | 3.31 s | 3.058 / 2.918 |
| [Relay · F30](https://gl5fzbtrkuaa4lhr-pg.agentspace.page/#zh/relay/12/cycles/3/0) | 1.54 s | 3.30 s | 2.017 / 2.090 |

¹ 亮度均方根误差越低，越接近同一张 Cycles 512 参考图。两边都开了自适应采样，相同上限下实际光线数可能不同。[另外 17 个画面的复核](docs/benchmarks/2026-12-28/validation.csv) · [上轮 12–128 采样测试](docs/benchmarks/2026-12-27/README.zh-CN.md)。

**需要贴近 Cycles 的光泽？** [下载指定参数的三个场景](https://etndktonurzhjxb7-pg.agentspace.page/#zh/zephyr/128/default/3/1/0)。同一张 Cycles 512 参考图下，128 采样时风扇和旋钮的四帧比 Cycles 更接近参考，当时相机两帧的误差高出 3.6% 和 5.6%。[修正皮纹和清漆后](https://njedjyjtmpo3ksbr-pg.agentspace.page/#zh/35/128/pinned/2/photo/0/leather)，同样的反射设置下，六个相机机位的误差都略低于同采样 Cycles。四个未参与调参的机位平均为 **1.632 对 1.651**。默认反射设置仍有差距。[查看全部结果和设置](docs/benchmarks/2026-12-28/README.zh-CN.md#想贴近-cycles-的反射效果) · [1080p 新旧版对比](https://gl5fzbtrkuaa4lhr-pg.agentspace.page/fullhd/index.html#zh/amber/after/before/3/0)。

**出 4K 大图时**，限制 CPU 降噪临时内存后，风扇场景在 3840 × 2160、12 采样、High 画质和 Accurate 预滤下，进程峰值从 **3,807 降至 1,921 MiB**，PNG 逐字节相同。用时从 34.87 秒增至 36.12 秒。[NeoBlender 前后对照](docs/benchmarks/2026-12-28/memory.csv)。

### 浏览器预览和 CPU 细节

在这台 M4 Pro 上，Chrome 用四个已启动的工作线程渲染三景，出图速度为单线程的 **3.38–3.77 倍**。分辨率 800 × 600，每像素 12 采样。逐字节对比 RGBA，三景完全一致。每景交换顺序测两次。下表不含下载和建池，[计入启动](https://mpwvuvxihur3fdwn-pg.agentspace.page/#zh/relay/320/2/4/fresh)时，Relay 大图仍从 23.82 秒降到 8.38 秒，320 × 240 的 2 采样小图则从 1.70 秒变成 2.20 秒。

| Chrome 场景 | 1 线程 | 4 线程 | 新建线程池 |
|:--|--:|--:|--:|
| Relay | 20.44 s | 5.61 s | 1.49 s |
| Amber | 31.12 s | 9.20 s | 1.40 s |
| Zephyr | 24.43 s | 6.49 s | 1.56 s |

**[放大看相机皮纹](https://njedjyjtmpo3ksbr-pg.agentspace.page/#zh/35/128/default/2/photo/0/leather)**。原生 CPU 测试中，四个未参与调参的机位在 128 采样下，皮纹相对 Cycles 512 参考的亮度误差下降 **30.9%**。整图从 1.87 降至 1.76，Cycles 同采样为 1.65。

**[看银色顶圈的逐帧对比](https://yotizjlzgz2ifnlq-pg.agentspace.page/#zh/relay-46/prev/silver/4/1/0)**。开启 CPU 时域滤波后，Relay 第 46–51 帧沿旋钮边缘测得的帧间误差下降 **6.7%**。720p 和 1080p 静帧的峰值内存分别下降 **31.7% 和 21.1%**，代价是降噪耗时增加。

**[交互总览](https://nnq65geuv2gawsv3-pg.agentspace.page/#zh)** · [自己跑浏览器测试](https://mpwvuvxihur3fdwn-pg.agentspace.page/#zh/relay/800/12/4) · [线程池用法](npm/README.md#render-a-frame-in-parallel) · [测法、原图和表现变差的区域](docs/benchmarks/2026-12-28/cpu-detail/README.zh-CN.md)

### 脚本导出 GLB

一条命令跑完六个支持的脚本只用 **58.3 毫秒**，分别启动 NeoBlender 合计 196.5 毫秒，在已启动的 Blender 里运行合计 384.5 毫秒。批处理中的每份脚本都单独在子进程里执行，六份 GLB 均与原生单独导出逐字节一致。[批量模式说明](docs/BPY_COMPAT.md#export-a-group-of-scripts)。

```bash
neoblender bpy --batch models docs/benchmarks/2026-12-27/inputs/*.py --json
```

请使用新目录和可信脚本。上方数字为中位数。第一次批量启动耗时 3.25 秒，其后 11 次为 53–71 毫秒。[单独复测首次启动](docs/benchmarks/2026-12-28/startup.csv)。

| 单个脚本 · 毫秒 | Neo | Blender 新启动 | Blender 常驻 |
| :-- | --: | --: | --: |
| [五孔板](docs/benchmarks/2026-12-27/inputs/hs01_plate_holes.py) | **32.6** | 870.5 | 221.7 |
| [雪人](docs/benchmarks/2026-12-27/inputs/sc05_snowman.py) | **32.5** | 710.4 | 54.9 |
| [产品布景](docs/benchmarks/2026-12-27/inputs/ml01_product_shot.py) | **31.3** | 678.3 | 34.7 |
| [置物架](docs/benchmarks/2026-12-27/inputs/sc02_shelf_align.py) | 30.7 | 676.8 | **26.8** |
| [倒角块](docs/benchmarks/2026-12-27/inputs/hs02_rounded_block.py) | 29.1 | 674.3 | **23.8** |
| [立方体](docs/benchmarks/2026-12-27/inputs/cube.py) | 30.7 | 672.8 | **22.1** |

单跑立方体、倒角块和置物架时，已启动的 Blender 仍更快。原生路径支持 [bpy 的一部分](docs/BPY_COMPAT.md)，两边的网格拓扑可能不同。需要完全遵循 Blender 行为时，用 `--blender-only`。

在[上一轮测试](docs/benchmarks/2026-12-27/README.zh-CN.md)中，换成[六行 DSL](docs/benchmarks/2026-12-27/inputs/plate.nb)，只导出 GLB 的耗时中位数是 **5.15 毫秒**，共新启八次。五孔板的包围盒和体积在测量精度内一致，三角形数量有差异（736 对 765）。四视图和图纸的耗时另计。

### Agent

四个模型在项目的 24 道题上用 NeoBlender 脚本作答，首次通过率为 **98.6–100%**，用 `bpy` 时为 **90.3–94.4%**。通过需要代码能执行、几何与参考匹配，还要过孔径、相机摆位或机械臂能否到达目标等逐题检查。

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/readme/chart-agents-zh-dark.svg">
  <img src="docs/images/readme/chart-agents-zh-light.svg" width="100%"
       alt="点图：各 Claude 模型一次写对的比例，DSL 98.6–100%，bpy 90.3–94.4%；条形图：每个答案的代码 token，DSL 177–244，bpy 532–785。">
</picture>

每次回答的**代码量为 177–244 个 token**，`bpy` 为 532–785 个。DSL 需要附带指南，输入更长，约 4,290 对 1,440 个 token。团队曾根据同一组题调整指南，Python 侧沿用此前的运行结果。这组数据只反映熟悉题型上的表现。[分模型成绩](bench/eval/results/sub_v3/summary.md) · [评测设计](bench/eval/README.md)

### 动画和网页交付

**[逐帧对比风扇、相机和旋钮](https://gcwsqb756rqq2x2t-pg.agentspace.page/#zh/shutter/1/3/0)**。在这四段 12 采样 CPU 短片里，相对独立高采样参考的帧间误差降低了 **4.8%–8.5%**。20 对相邻帧的整图指标全部改善。这组旧测试中，开启时域滤波的银边局部略差。[后续修正与跟踪测量](https://yotizjlzgz2ifnlq-pg.agentspace.page/#zh/relay-46/prev/silver/4/1/0)。[逐帧读数](docs/benchmarks/2026-12-28/animation-frames.csv)

用[一次调用](interop/three/README.md#multiple-outputs)交付 MP4、GLB 和 USDA。一个包含 1,036,800 个三角形的场景输出 720p 视频时，峰值内存降低 **41.7%**。这里对照的是同一台 M4 Pro 上的[两个 NeoBlender 版本](https://github.com/flowith-ai/neoblender/compare/13bbe027...45e6d39d)。

| 导出任务 | 耗时，旧版 → 新版 | 峰值内存，MiB |
|:--|--:|--:|
| 12 帧 · 1280 × 720 · 4 spp | 12.89 → **12.34 秒** | 932 → **543** |
| 12 帧 · Relay · 640 × 400 · 4 spp | 3.61 → 3.58 秒 | 111 → 111 |
| 120 帧 · 逐帧曝光 · 192 × 120 · 2 spp | 18.46 → **2.01 秒** | 2,419 → **398** |

每行取三组对测的中位数。前两项同时采样命令行和编码进程，估算合计峰值。低分辨率组用于观察导出开销，使用场景快照，另带一张预览图，用 `wait4` 测峰值。9.2 倍只适用于这一项。

**[WebAssembly 预览原图对比](https://klhbmgm4iwa3eixy-pg.agentspace.page/#zh/zephyr/0/guided/3/0)**。六帧 800 × 600 图在 12 采样下的 guided 亮度误差降低 **4.2%–7.9%**。新旧版本每次采样交换运行顺序，三景的预览中位耗时在 Chrome 缩短 **12.5%–18.3%**，在 Node 缩短 **9.8%–14.0%**。按整帧轮换时，Chrome 的 12 组中有 3 组变慢。压缩后的完整版模块增加 68.6 KiB。[两种测法与逐次记录](docs/benchmarks/2026-12-28/README.zh-CN.md#webassembly-预览)

**让看图的人也能转动镜头。** [网页导出工具](interop/web/README.md)把 Blender 场景转换成浏览器查看器能加载的资源。先用烘焙好的照明显示首帧，转动镜头后再用路径追踪出图。

| [![教室，查看器首次显示](docs/benchmarks/2026-12-27/classroom-open.png)](docs/benchmarks/2026-12-27/classroom-open.png) | [![教室，转动镜头后重新渲染](docs/benchmarks/2026-12-27/classroom-render.png)](docs/benchmarks/2026-12-27/classroom-render.png) |
|:--:|:--:|
| 首帧 · **170 毫秒** | 拖转后渲染 · 64 spp · **9.01 秒** |

教室场景由 Christophe Seux 创作（[CC0](https://creativecommons.org/publicdomain/zero/1.0/)）。在 M4 Pro 上用 Chrome 本地实测 [`2b8c5b9b`](https://github.com/flowith-ai/neoblender/commit/2b8c5b9b)，每个包测一次，最终渲染走 WebGPU。Classroom、Monster 和 OGIVE 从挂载查看器到显示首帧用时 **110–170 毫秒**，不计转换、浏览器启动、传输和解包。[三景读数和导出计时](docs/benchmarks/2026-12-27/delivery.json)

### Metal 静帧画质

Phone、Classroom 和 Junk Shop 在 Apple M6 上完整出图并通过画质检查。[查看误差、采样上限和场景署名](docs/metal-stills.zh-CN.md)。这组独立测试只比较画质。

### NVIDIA 渲染

**4K 玻璃场景下，同等画质的渲染速度达到 Cycles 的 15.38 倍。**

同等画质下，NeoBlender 在 1080p 九景中赢了八景，在 4K 五景中赢了四景。达标场景的几何平均倍速分别为 **5.82×** 和 **7.66×**。原转台的瓶底和台面重合，两个分辨率下都是 **0/5**。把瓶底抬高 0.5 毫米后，两组都是 5/5，单列对照，不计入均值。[全部 14 组结果、转台对照和测法](https://github.com/flowith-ai/neoblender/blob/bcdea236cee982b4d0d4eae5840824eae44728a0/docs/benchmarks/2027-01-01-optix-64/RESULTS.md)

| [<img src="docs/benchmarks/2027-01-01-optix-default/glass-nb.webp" width="640" alt="透明与磨砂玻璃球">](docs/benchmarks/2027-01-01-optix-default/glass-nb.webp) | [<img src="docs/benchmarks/2027-01-01-optix-default/amber-nb.webp" width="640" alt="Amber 相机的镜头和金属机身">](docs/benchmarks/2027-01-01-optix-default/amber-nb.webp) | [<img src="docs/benchmarks/2027-01-01-optix-default/relay-nb.webp" width="640" alt="Relay 音频控制台上的三枚旋钮">](docs/benchmarks/2027-01-01-optix-default/relay-nb.webp) |
| :---: | :---: | :---: |
| **玻璃**<br>4K **15.38×** | **Amber**<br>1080p **6.28×** | **Relay**<br>4K **5.69×** |
| 0.38 秒<br>Cycles 5.89 秒 | 93 毫秒<br>Cycles 586 毫秒 | 0.96 秒<br>Cycles 5.43 秒 |

本次使用 [NeoBlender 的 NVIDIA 默认静帧设置](https://github.com/flowith-ai/neoblender/pull/110)，无需 `--optix-quality`。先固定各场景的采样上限，再用 G 组的五个新种子与 Cycles 64 采样逐一比较。每个种子的 PSNR 和 SSIM 都要达标。耗时取中位数，倍速取五个种子各自耗时比的中位数。两边在同一台 Alienware 18 Area-51（Windows 11，RTX 5090 Laptop GPU）上使用 OptiX 追踪和降噪，开启自适应采样。交替计时至写完 PNG，不含启动与场景加载。

**启动优化**仅在这台笔记本上测过，五景从启动到退出的平均耗时在有缓存时从 448 降至 378 毫秒，在空缓存时从 1,134 降至 674 毫秒。[此前 Linux 六景测试](docs/benchmarks/2026-12-28-nvidia/README.zh-CN.md)使用 RTX PRO 6000 Blackwell，1080p 同为 64 采样上限时，Cycles 耗时为 NeoBlender 的 3.97–5.38 倍。

### GPU 历史测试

[查看 Spring 分屏、十景数据和画质门槛](docs/images/readme/README.zh-CN.md)。2026 年 12 月 21 日的旧版 Metal 测试中，十景有五景通过画质检查且更快，另有三景未过画质门槛、两景未完成。**各景的采样和降噪设置不同。**

更早的六个仓库示例按目标画质选择采样与降噪组合。高画质档中，M4 Pro 上的速度为 Cycles 的 1.26–2.71 倍，Linux RTX PRO 6000 上为 3.2–5.7 倍。两组来自不同批次，不能据此比较两张显卡，也不能用来预测新版默认速度。[逐项结果与设备设置](docs/images/readme/README.zh-CN.md#上一代引擎v02-dev三档画质apple-和-nvidia)

## 作品展

点击作品可以查看脚本。这里的动画和透明图用了不同的画幅、快门和采样设置。上方的三组计时只对应跑分表内的静帧。

### 动画示例 · Zephyr

[![橙色扇叶在固定的黄铜网罩后方转动](docs/images/zephyr.webp)](examples/07_zephyr.nb)

[Zephyr 风扇](examples/07_zephyr.nb)的四片叶片挂在同一转轴下，镜头独立环绕。快门持续 0.8 帧。MP4 取第 0 至 59 帧，GLB 保留第 60 帧的闭合关键帧，循环时长 2.5 秒。

<details>
<summary>同时导出风扇的 GLB 和带运动模糊的 MP4</summary>

```bash
mkdir -p out
NB_DISABLE_METAL=1 NB_OIDN_DEVICE=cpu neoblender eval examples/07_zephyr.nb --device cpu \
  --out out/zephyr.glb --mp4 out/zephyr.mp4 --mp4-range 0:59 --mp4-pathtrace \
  --shutter 0.8 --motion-steps 16 -s 32 -W 640 -H 384 --look agx-punchy --json
```

上面的命令用于预览。这里展示的动画由 1280 × 768 的母版缩小，每像素采样 128 次，每帧曝光取 64 个姿态。详见 [CPU 运动模糊](docs/CPU_RENDERING.md#motion-blur-in-cpu-movies)。

</details>

### 微距拉焦 · Relay

[![第 0、36、71 帧依次对焦橙色、银色和青色旋钮](docs/images/relay.png)](examples/09_relay.nb)

[Relay](examples/09_relay.nb) 的镜头一边横移，一边从 63 mm 变焦到 69 mm。焦点先从近处的橙色旋钮移到中间的银色旋钮，短暂停留后再移向后方的青色旋钮。上图取自第 0、36、71 帧，每像素采样 144 次。

<details>
<summary>给相机焦点和光圈加关键帧</summary>

```sh
neoblender eval examples/09_relay.nb --device cpu --mp4 relay.mp4 \
  --mp4-pathtrace -W 800 -H 480 -s 48 --look agx-punchy
```

用 `anim_cam("macro",8..32,focus=(451,504),fstop=(3.25,2.75),ease="smooth")` 同时设置对焦距离和光圈。焦距用毫米，对焦距离用场景单位，这个样例的场景单位也是毫米。Studio 可以预览变焦，路径追踪还能看到景深变化。详见[镜头动画](docs/CPU_RENDERING.md#changing-focal-length-and-focus-during-a-shot)。

</details>

### 渲染一次，试三种布光

<table>
<tr><td width="33%"><img src="docs/images/meridian-gold.png" alt="天球仪，柔和金光"></td><td width="33%"><img src="docs/images/meridian-amber.png" alt="天球仪，橙色逆光"></td><td width="33%"><img src="docs/images/meridian-violet.png" alt="天球仪，紫蓝补光"></td></tr>
<tr><td align="center">柔和金光</td><td align="center">橙色逆光</td><td align="center">紫蓝补光</td></tr>
</table>

原生 CLI 将[天球仪](examples/06_meridian_lightmix.nb)的主光、补光、轮廓光和环境光分层保存在一个 EXR 里。改[调光参数](examples/06_meridian_edits.jsonl)后，只需重跑第二条命令。

<details>
<summary>使用 LightMix 保存灯光，再批量调色</summary>

```bash
mkdir -p out
NB_DISABLE_METAL=1 NB_OIDN_DEVICE=cpu neoblender eval examples/06_meridian_lightmix.nb \
  --device cpu -W 480 -H 288 -s 96 --look agx-punchy \
  --lightmix out/meridian.exr --exr-compression zip --pathtrace out/original.png
NB_DISABLE_METAL=1 NB_OIDN_DEVICE=cpu neoblender relight out/meridian.exr \
  --batch examples/06_meridian_edits.jsonl --out out/looks --json
```

每行参数都从同一份原始照明开始，按顺序生成 `edit_0.png`、`edit_1.png` 和 `edit_2.png`。亮度用数字，颜色用 RGB 三个倍率。移动灯、改材质或换相机后，需要重新采集。详见 [LightMix 用法](docs/CPU_RENDERING.md#light-groups)。

</details>

<details>
<summary>透明背景、镜头反射和接触阴影 · Amber 35</summary>

### 透明产品图 · Amber 35

[![银黑色相机，镜片泛青，橙色快门，背景透明](docs/images/amber.png)](examples/08_amber.nb)

CPU 路径追踪可直接输出[透明 PNG](docs/CPU_RENDERING.md#transparent-png-stills)，使用直通 Alpha。合成时可以自由换底色，镜片和金属上的棚灯反射会保留。

```bash
NB_DISABLE_METAL=1 NB_OIDN_DEVICE=cpu neoblender eval examples/08_amber.nb --device cpu \
  --pathtrace out/amber.png --transparent --seed 42 --glass-samples 192 -s 96 -W 720 -H 576 --json
```

给上面的命令加上 `--contact-shadow 0,0.49,0.9`，就能在机身下方保留[柔和的接触阴影](docs/CPU_RENDERING.md#contact-shadows-on-transparent-pngs)。三个参数依次为水平面的高度、遮挡距离上限和阴影强度，主体和阴影以外的区域仍然透明。

</details>

<details>
<summary>室内、机械臂、齿轮箱、玻璃展亭和静物的实测图</summary>

<table>
  <tr>
    <td width="50%" align="center"><img src="docs/images/readme/work-product.jpg" alt="面霜罐、磨砂滴管瓶和绿色软管放在石材和石膏台上，一道窗光斜穿画面。"><br><sub><b>护肤品静物：窗光</b><br>1600×1000, 256 spp · M4 Pro 上 <b>5.5 秒</b></sub></td>
    <td width="50%" align="center"><img src="docs/images/readme/work-interior.jpg" alt="简约客厅：沙发、落地灯、圆几；低角度的阳光从高窗照进来，在橡木地板和墙上留下光斑。"><br><sub><b>午后阳光的客厅</b><br>1600×1000, 64 spp · M4 Pro 上 <b>1.9 秒</b></sub></td>
  </tr>
  <tr>
    <td width="50%" align="center"><img src="docs/images/readme/work-machine.jpg" alt="拉丝铝行星齿轮箱，盖子放在一边，太阳轮上一圈黄绿色点缀。"><br><sub><b>行星齿轮箱：拉丝铝</b><br>1600×1000, 64 spp · M4 Pro 上 <b>0.9 秒</b></sub></td>
    <td width="50%" align="center"><img src="docs/images/readme/work-robot.jpg" alt="石墨色底座上的白色工业机械臂，伸向一排玻璃块，深色影棚。"><br><sub><b>工业机械臂（IK 与 Blender 一致）</b><br>1600×1000, 64 spp · M4 Pro 上 <b>2.4 秒</b></sub></td>
  </tr>
  <tr>
    <td colspan="2" align="center"><img width="50%" src="docs/images/readme/work-arch.jpg" alt="平屋顶玻璃展亭，木质核心筒，倒映在黄昏天空下的水池里。"><br><sub><b>黄昏的玻璃展亭</b><br>1600×1000, 64 spp · M4 Pro 上 <b>2.3 秒</b></sub></td>
  </tr>
</table>

这组旧版图库在 M4 Pro 上使用 Metal，运行三次取中位数，包含启动、建模、渲染、降噪和保存 PNG。[场景和命令](docs/images/readme/scenes)

</details>

## 功能清单

<picture>
  <source media="(max-width: 600px) and (prefers-color-scheme: dark)" srcset="docs/images/readme/flow-zh-narrow-dark.svg">
  <source media="(max-width: 600px)" srcset="docs/images/readme/flow-zh-narrow-light.svg">
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/readme/flow-zh-dark.svg">
  <img src="docs/images/readme/flow-zh-light.svg" width="100%" alt="三种入口：NeoBlender DSL（.nb）、你的 bpy 脚本（.py，原生运行）、运行中的 three.js 网页（WebGL 捕获）。同一套场景 IR：网格内核、骨骼、动画、检查。导出：图片和视频（PNG、MP4/GIF、SVG 图纸）、3D 文件（.glb、.usda、.obj、.stl、.3mf），以及经 Blender 的原生 .blend（可选）。">
</picture>

**把制作过程分享给同事。** 开启 [Live](live/README.md) 前确认场景可以共享。持有房间链接的人可以看到操作和渲染。

<details>
<summary>建模、绑定、渲染、格式和自动化接口</summary>

**建模**
- 基本体（`box`、`cyl`、`cone`、`prism`、`sphere`、`torus`、`capsule`、`plane`）、`extrude`、`revolve`、`loft`、`tube`，以及 `load` 导入 `.glb` / `.obj` / `.stl` 素材。
- 水密布尔运算（`cut`、`union`、`intersect`、`merge`）：双精度、双 BVH，接缝附近用广义环绕数兜底，每个结果都检查开放边和非流形边。
- 多段倒角和圆角（带布尔孔的面上也能做）、Loop 细分、加厚/抽壳、减面、镜像、线性和环形阵列、实例化。
- 不用写坐标的摆放（`ground`、`on`、`align`、`beside`、`fit`）和语义化选边（`top_rim`、`sharp`、`vertical` 等）。
- 检查：水密、亏格、体积、零件之间的穿插和悬空间隙、镜头覆盖和裁切、动画里的时间问题；没问题时不输出任何内容。

**动画和骨骼**
- 关键帧插值：线性、缓动、三次、贝塞尔、弹簧、弹跳、阶跃；`turntable`、`orbit_cam`、`dolly_cam`、`follow_path`、`oscillate`。
- 骨架的 FK 和 IK。IK 解算器是按 Blender 默认（Legacy）IK 的行为重新实现的：每一帧每根骨头和 Blender 自己的 IK 约束相差小于 0.001 毫米、0.0002°，极向目标和 `chain` 长度都包括在内。
- 带 1–4 个骨骼权重的蒙皮网格（来自 bpy）；约束 `track_to`、`copy_location`、`copy_rotation`、`limit_location`、`limit_rotation`。
- 路径追踪动画：增量 BVH 更新（每帧小于 0.3 毫秒）、快门运动模糊、抑制闪烁的时域滤波；输出 MP4 和 GIF；带运动轨迹的 3×3 动画缩略图用于快速检查。

**材质和渲染**
- Principled BSDF：多重散射 GGX 金属和电介质玻璃、透射、清漆、自发光、透明度，木纹/大理石/噪波/棋盘格/拉丝等程序纹理（解析法求凹凸），各向异性和噪波节点图（CPU 路径）。
- 面光、太阳光、点光、聚光；影棚、阴天、日落、霓虹等环境；景深；用光谱 MIS 的均匀雾；Blender 的 AgX 色彩变换（装了 Blender 时直接用它的 LUT）。
- 渲染后端包括 **Metal**（硬件光追，wavefront 或 megakernel）、**NVIDIA**（RT 核上的 OptiX + CUDA 着色，Turing 及更新，Linux 和 Windows 都能编译）、**CPU**（4 叉 BVH）。都用 Owen 扰乱的 Sobol 采样和自适应采样。
- 降噪器：手写的 Metal UNet（用 OIDN 自己的权重）、Intel OIDN、OptiX AI 降噪，以及 A-Trous 兜底。
- CPU 影棚光栅预览（四视图或任意相机），在付出路径追踪的时间之前先看几何；带尺寸标注的四视图 SVG 图纸。

**bpy 兼容**
- `neoblender bpy script.py` 通过严格的捕获层把可信的 bpy 脚本转成同一套场景 IR：基本体、BMesh、修改器（阵列、倒角、加厚、减面、封闭网格布尔）、Principled 材质和简单的噪波节点图、灯光、动画相机、关键帧和动作、带权重和 IK 的骨架、glTF 导出。
- 不支持的调用绝不悄悄模拟：整个脚本交给真 Blender（加 `--native-only` 时告诉你原因）。`--check-native` 只检查不导出；`--ir` 把场景存下来给 `neoblender render` 用。

**导入导出**
- 纯 Rust：`.glb`（PBR、实例化、关键帧和骨骼动画）、`.usda`、`.obj`、`.stl`、`.3mf`、PNG、SVG、MP4/GIF（FFmpeg）。
- 经 Blender：原生 `.blend`（集合、共享网格、节点材质、骨架、IK 约束、F 曲线动作）、Cycles 和 EEVEE 渲染；`neoblender inspect file.blend` 把已有工程变成一份精简的 JSON 摘要。

**three.js 互通**
- `neoblender three import <网址|目录|index.html>` 在无界面 Chrome 里捕获一个正在运行的 WebGL 页面：求值后的几何、动画、贴图、相机背景、光照重放和雾，转成同一套 IR，可以用路径追踪器渲染或导出；`neoblender three export` 生成一个查看器。复现不了的特性会列在捕获结果里，不会悄悄近似。见 [interop/three](interop/three/README.md)。

**命令行和常驻进程**
- 一个程序：`eval`、`render`、`bpy`、`three`、`inspect`、`blender`、`daemon`、`doctor`、`mcp`、`serve`。
- `neoblender daemon start` 让 GPU、内核和降噪器保持热状态；同一版本、同样设置时 `eval`/`render` 自动转给它，否则在本进程里跑。`NEOBLENDER_DAEMON=auto` 按需自动拉起。

**接入 Agent**
- 多个命令支持 `--json`：stdout 只有一个 JSON（`schema: "neoblender-cli-v1"`），产物带真实路径、字节数和渲染统计，出错有错误码和修复提示，后面的步骤失败时前面已经写好的产物照样列出。
- MCP 服务（`neoblender mcp`，5 个合并工具，约 1,480 个 schema token）、HTTP 服务（`neoblender serve`：`/health`、`/eval`、`/observe`、`/render`）、事务式快照和回滚。
- [SKILL.md](SKILL.md)（Agent 用的说明，也可以 `neoblender skill`）、[llms.txt](llms.txt)、用于约束解码的 [GBNF 语法](grammar/neoblender.gbnf)，以及 [npm/](npm/README.md) 里的私有 WebAssembly / npm 包。
- [渐进预览](npm/README.md#progressive-previews) 可以沿用场景中的相机逐步增加采样，调整曝光时直接复用已有画面。[CPU 渲染指南](docs/CPU_RENDERING.md) 介绍了缓存行为和复测方法。

</details>

## 适用边界

- **手工创作保留 Blender。** NeoBlender 没有桌面编辑器。雕刻、物理模拟、毛发、几何节点、形态键、UV 编辑和复杂材质节点仍适合用 Blender。
- **只运行可信的 Python。** 原生适配器可以执行[兼容性测试集](docs/BPY_COMPAT.md)里 363 份脚本中的 346 份。开发时用过这批脚本，覆盖范围限于这些任务。布尔运算、倒角和法线可能有差异。遇到不支持的用法，可以交给已安装的 Blender，指定 `--native-only` 会禁用回退。
- **按目标设备验收。** 部分着色特性和动画滤波依赖 CPU。GPU 的实际支持取决于驱动、场景和编译选项。[NVIDIA 数据](#nvidia-渲染)来自一台搭载 RTX 5090 Laptop GPU 的 Windows 11 笔记本。常驻服务支持 macOS 和 Linux。
- **关键镜头要复核。** 运动中的玻璃仍可能出现零星亮点。原生 IK 实现了 Blender 传统解算器的部分控制项。复杂绑定和必须严格匹配的材质应在 Blender 里确认。

## 给 Agent 和脚本的参考

<details>
<summary>MCP、HTTP 和连续编辑</summary>

```bash
# Claude Code: add the MCP server to this project (.mcp.json), then approve it when Claude Code starts
claude mcp add --scope project neoblender -- "$PWD/target/release/neoblender" mcp

# Any other MCP client: command = /path/to/neoblender, args = ["mcp"] (stdio)

# HTTP worker on 127.0.0.1
mkdir -p out
neoblender serve --port 8765 &
worker=$!
curl -s localhost:8765/health
curl -s -X POST localhost:8765/eval -d '{"code":"part = box(0.6,0.4,0.1) | cut(cyl(0.08,0.3)) | ground()\ncam(\"hero\", frame=\"all\")"}'
curl -s -X POST localhost:8765/render -d '{"mode":"pathtrace","width":640,"height":360,"samples":16}' -o out/http.png
kill "$worker"
```

MCP 服务提供 5 个工具：`nb_eval`（一次调用完成建模、检查、预览和导出）、`nb_observe`（场景变化、单个零件的拓扑/贴合/取景、导出检查、测量、与参考图比对）、`nb_render`（预览、动画缩略图、路径追踪、Cycles/EEVEE、MP4）、`nb_blend`（查看或写出 `.blend`，受控的 bpy）、`nb_tx`（快照 / 回滚）。

在同一个 MCP、HTTP 或 npm 会话里设置 `reset: false`，后续只发送修改的部分。用 `nb_tx` 保存快照或回滚。

</details>

<details>
<summary>写一份转台脚本，导出 GLB、静帧和 MP4</summary>

```bash
mkdir -p out
cat > out/quick.nb <<'NB'
units("m")
base = box(1.4, 0.8, 0.12) | bevel(0.02) | ground() | material("walnut")
part = box(0.7, 0.5, 0.12) | cut(cyl(0.09, 0.4, segs=32), at=[(-0.2,0,0),(0.2,0,0)]) | bevel(0.008) | on(base) | material("brushed_steel")
glass = sphere(0.16) | on(part) | material("clear_glass")
env("studio_softbox", strength=1.2)
cam("hero", frame="all", angle=(38,25), fill=0.8)
timeline(fps=24, frames=48)
turntable(part, 0..48, deg=180)
NB
neoblender eval out/quick.nb --lint --json --out out/quick.glb --pathtrace out/quick.png -W 960 -H 540 -s 16
neoblender eval out/quick.nb --json --mp4 out/quick.mp4 --mp4-pathtrace -W 640 -H 360 -s 8
```

</details>

<details>
<summary>用 Python 创建倒角、材质和相机</summary>

```bash
mkdir -p out
cat > out/hello_bpy.py <<'PY'
import bpy

bpy.ops.wm.read_factory_settings(use_empty=True)

bpy.ops.mesh.primitive_cube_add(size=1.0, location=(0, 0, 0.5))
block = bpy.context.active_object
bevel = block.modifiers.new("Bevel", "BEVEL")
bevel.width = 0.08
bevel.segments = 4
bpy.ops.object.modifier_apply(modifier="Bevel")

steel = bpy.data.materials.new("Steel")
steel.use_nodes = True
bsdf = steel.node_tree.nodes["Principled BSDF"]
bsdf.inputs["Base Color"].default_value = (0.8, 0.8, 0.82, 1.0)
bsdf.inputs["Metallic"].default_value = 1.0
bsdf.inputs["Roughness"].default_value = 0.25
block.data.materials.append(steel)

bpy.ops.mesh.primitive_plane_add(size=6.0)

bpy.ops.object.light_add(type="AREA", location=(2.0, -2.0, 3.0))
bpy.context.active_object.data.energy = 400.0

bpy.ops.object.camera_add(location=(3.2, -3.2, 2.4), rotation=(1.1, 0.0, 0.785))
bpy.context.scene.camera = bpy.context.active_object
PY
neoblender bpy out/hello_bpy.py --native-only --json --out out/hello.glb --pathtrace out/hello.png -W 640 -H 480 -s 16
```

全程不启动 Blender。加了 `--native-only` 时，脚本超出原生支持范围会直接说明原因。比如修改器没应用就导出 GLB，结果会和 Blender 导出器不一样，所以它宁可拒绝也不猜；这个脚本先应用倒角就是这个原因。去掉 `--native-only`，这类脚本会自动交给真 Blender；`--blender-only` 强制用 Blender，方便对照。也可以试试 `neoblender bpy examples/05_bpy_compat.py --native-only --pathtrace out/bpy.png`。

</details>

<details>
<summary>编辑检查、JSON、Blender 桥和 three.js</summary>

**编辑和验收。** 同一个 DSL 会话里，`on(base)` 会跟随后续对底座的编辑。用 `follow=false` 可以只摆放一次。原生 CLI 的 `eval --require-expect` 和 MCP 的 `nb_eval`（`require_expect: true`）在没有验收条件或验收失败时跳过输出，MCP 同时回滚本次编辑。DSL 导出 GLB 时将 IK 烘焙为旋转轨道，回读时检查通道、时间与关键帧数值。符合条件的布尔操作经几何校验后会保留为可编辑的 Blender 修改器。详见[使用限制和复测步骤](docs/AGENT_DELIVERY.md)。

**JSON 约定。** `eval`、`render`、`bpy`、`three`、`inspect`、`blender` 都支持 `--json`：stdout 只有一个 JSON 对象（`schema: "neoblender-cli-v1"`、`ok`、`artifacts`，失败时有 `error`）。退出码**和**产物列表都要检查。每个完成的产物都带实际路径、字节数和可用的渲染/导出统计；诊断信息走 stderr。`summary.objects.*.wt` 表示网格是否水密，`--lint` 会加上贴合和拓扑诊断。`requested_spp` 是请求的采样数，不代表自适应采样器在每个像素上实际采了多少。

**Blender 桥。** 要导出可编辑的 Blender 文件，需要一个能用的 Blender 5.x，或兼容的无界面 bpy 环境。导出前先用 `neoblender blender ping --json` 检查。需要时设置 `NEOBLENDER_BLENDER=/path/to/blender`（macOS 上是 `/Applications/Blender.app/Contents/MacOS/Blender`）或 `NEOBLENDER_BPY_PYTHON=/path/to/python`（装了 bpy 的）。并行会话要各自用一个短而不同的 `NEOBLENDER_BLENDER_SOCKET=/tmp/nb-your-task.sock`，不要在同时进行的编辑任务之间共用一个常驻进程。常驻 Blender 起不来或连不上时（比如沙箱禁止本地 socket，或在 Windows 上），桥会改为每个请求单独起一个 Blender 进程（`blender ping --json` 里显示 `"bridge_mode": "oneshot"`）。

```bash
neoblender blender ping --json
neoblender eval examples/02_studio_product_turntable.nb --blend out/scene.blend --json
neoblender inspect out/scene.blend --json
neoblender blender shutdown
```

**沙箱。** Blender 和 three.js 会用本地子进程和 socket。Agent 的沙箱可能禁止启动 Blender，或禁止为浏览器捕获绑定本地 HTTP 端口；崩溃或 `EACCES/EPERM` 不能说明场景有问题。在检查/捕获成功之前，先停下依赖它的步骤；针对失败的那条命令申请正常的执行权限再重试，不要关闭沙箱或修改安全设置。three.js 辅助程序从当前代码目录（或程序所在的代码目录）查找，也可以用 `NEOBLENDER_THREE_HOME=/path/to/interop/three` 指定；该目录里必须已经成功执行过 `npm ci`。Chrome 找不到时设置 `NEOBLENDER_CHROME`。带查询参数的本地路径要加引号。捕获出的 JSON 会记录哪些特性是精确的、近似的、跳过的，承诺完全还原之前先看一下。新写原生 bpy 场景时，脚本开头先 `bpy.ops.wm.read_factory_settings(use_empty=True)`；完整写法见 [原生 bpy 和 three.js 动画的做法](SKILL.md#reliable-native-bpy-animation-and-editable-export)。

```bash
(cd interop/three && npm ci)
neoblender three import 'interop/three/fixtures/index.html?case=product&variant=0' --out out/three.json --frames 3 --fps 30 --width 320 --height 240 --json
neoblender render out/three.json --pathtrace out/three.png --out out/three.glb -s 4 --json
```

bpy 入口是严格的原生子集，不支持的脚本会退回真 Blender（加了 `--native-only` 则不退回）。three.js 入口捕获求值后的三角形几何和动画；任意着色器、纹理、后处理等不支持的特性会报告出来，不会被当作精确结果。旧的 `.hb` 脚本和 `hb` / `hyperblend` 命令名仍然可用。

</details>

<details>
<summary>常驻渲染、玻璃采样、时域滤波和运动模糊</summary>

**热渲染。** 每个 `neoblender eval` / `render` 进程都要从头初始化 GPU（Metal 设备、内核和降噪器；NVIDIA 上是 CUDA 上下文和 OptiX 模块）。连续渲很多张时，保持一个同版本的热进程：

```bash
neoblender daemon start        # warms up once; exits after 30 min idle (--idle-timeout SECS, 0 = never)
neoblender eval examples/01_precision_flange.nb --pathtrace out/a.png -W 640 -H 480 -s 16 --json   # unchanged command, served warm
neoblender daemon status --json
neoblender daemon stop         # --all also stops daemons left by other builds
```

同版本的常驻进程在跑时，`eval` 和 `render` 会把参数、工作目录、umask、环境变量和 stdin/stdout/stderr 交给它，由它运行同一份代码：图片逐字节相同，`--json` 内容和退出码相同，相对路径按调用方的目录解析。凡是做不到这一点的情况都会静默改为在本进程里运行：没有常驻进程、版本不同（socket 按程序身份命名，程序重新编译后旧的常驻进程会退出）、沙箱禁止 socket、常驻进程忙于别的命令超过大约一次冷启动的时间（它一次只跑一条命令）、`NB_*`/`HB_*`/`OIDN_*` 设置和常驻进程不同、或者在沙箱里的调用方连到沙箱外的常驻进程。`NEOBLENDER_DAEMON=0` 关闭转发；`NEOBLENDER_DAEMON=auto` 在没有常驻进程时自动在后台起一个（空闲 10 分钟退出）。中断一条命令（Ctrl-C、超时）也会在常驻进程里停止它。socket 放在每个用户自己的临时目录或 `$XDG_RUNTIME_DIR` 下的私有目录 `neoblender-<uid>`（权限 0700），可以用 `NEOBLENDER_DAEMON_DIR` 改。常驻进程拥有启动它的人的权限，所以要在使用它的 Agent 所在的同一个沙箱里启动。支持 macOS 和 Linux；Windows 上命令始终在本进程运行。`python3 bench/cli_latency.py --out results/` 测冷/热的整条命令耗时，并检查输出是否一致。

**更多命令**

```bash
# Lint, export, studio 4-view quad, SVG drawing and path trace in one call
neoblender eval examples/02_studio_product_turntable.nb --lint --out out/product.glb \
  --render out/quad.png --view quad --draw out/product.svg --pathtrace out/product.png -W 800 -H 600 -s 16

# 玻璃瓶身每像素共采样 24 次，其余区域 12 次。
neoblender eval examples/02_studio_product_turntable.nb --device cpu \
  --pathtrace out/glass.png --glass-samples 24 -s 12 -W 640 -H 480 --json

# CPU 在零快门时可用前后两帧降低闪烁。输出会延迟一帧。
neoblender eval examples/02_studio_product_turntable.nb --device cpu \
  --mp4 out/steady.mp4 --mp4-pathtrace --temporal-filter=centered \
  --glass-samples 24 -s 12 -W 640 -H 480 --json

# 路径追踪视频，快门持续半帧。CPU 每像素的 16 次采样分给 4 个姿态，每个姿态 4 次。
neoblender eval examples/02_studio_product_turntable.nb --mp4 out/product.mp4 --mp4-pathtrace \
  --shutter 0.5 --motion-steps 4 -W 800 -H 600 -s 16

# 单独重算第 17 至 28 帧，CPU 采样种子和胶片颗粒与完整时间线对齐。
neoblender eval examples/02_studio_product_turntable.nb --device cpu \
  --mp4 out/cut.mp4 --mp4-pathtrace --mp4-range 17:28 -W 640 -H 360 -s 8

# Native .blend and a Blender Cycles render of the same scene (needs Blender 5.x)
neoblender eval examples/02_studio_product_turntable.nb --blend out/product.blend --cycles out/cycles.png
```

拍玻璃产品时，可以先看 [CPU 采样实测](docs/CPU_RENDERING.md#more-samples-on-visible-glass)。额外采样只跟随相机直接看见的透射表面，也适用于 LightMix、局部重渲染和路径追踪视频。背景有精细纹理时，注意保留足够的基础采样。

</details>

## 架构

<details>
<summary>从场景到成品，查看模块分工</summary>

```mermaid
flowchart LR
    DSL["NeoBlender DSL (.nb)<br/>CLI / MCP / HTTP / WASM"] --> IR["neoblender-ir<br/>Double-Precision Scene, Mesh,<br/>Material, Rig, Anim & Constraints"]
    BPY["bpy Python<br/>Strict native adapter"] --> IR
    THREE["three.js WebGL<br/>Sampled scene capture"] --> IR
    IR --> KERNEL["neoblender-kernel<br/>Dual-BVH CSG · Multi-Loop Bevel<br/>Loop Subsurf · Shell · FK/IK Solver"]
    KERNEL --> RENDER["neoblender-render<br/>Metal · OptiX/CUDA · CPU path tracers<br/>Metal NN / OIDN / OptiX denoisers<br/>Studio Raster · SVG · FFmpeg MP4"]
    KERNEL --> EXPORT["neoblender-export<br/>glTF (.glb) · OpenUSD (.usda)<br/>OBJ · STL · 3MF"]
    IR -. "Unix Socket JSON-RPC<br/>(Optional)" .-> BRIDGE["neoblender-bridge + neoblender_bridge<br/>Native .blend Compiler<br/>Cycles / EEVEE"]
```

| Crate | 作用 |
| :--- | :--- |
| `crates/neoblender-ir` | 双精度的场景、网格、材质、灯光、相机、骨骼、动画和约束 IR |
| `crates/neoblender-kernel` | 水密基本体、双 BVH 布尔、多段倒角、Loop 细分、抽壳、FK/IK 解算、检查 |
| `crates/neoblender-render` | Metal 和 NVIDIA（OptiX + CUDA）路径追踪器、CPU BVH4 追踪器、降噪器、时域滤波、影棚光栅、SVG、MP4 |
| `crates/neoblender-export` | 纯 Rust 的 `.glb`、`.usda`、`.obj`、`.stl`、`.3mf` 导入导出 |
| `crates/neoblender-dsl` | 声明式管道 + 时间线 + 骨骼/约束 DSL，O(1) 快照 |
| `crates/neoblender-bridge` | 到无界面 Blender 的常驻 Unix socket JSON-RPC 桥（`neoblender_bridge/`）|
| `crates/neoblender-cli` | 统一的 `neoblender` 程序（命令行、MCP stdio 服务、HTTP 服务、常驻进程）|
| `npm/` | 私有的 WebAssembly 包（本地打包安装）|

</details>

## 文档

- [架构](docs/ARCHITECTURE.md) · [NVIDIA 后端](docs/NVIDIA.md) · [和 Cycles 的 PBR 对齐](docs/PBR_PARITY.md) · [bpy 兼容](docs/BPY_COMPAT.md) · [早期跑分（第 4 轮，M4 Max）](docs/BENCHMARKS.md)
- [Agent DSL 参考](SKILL.md) · [GBNF 语法](grammar/neoblender.gbnf) · [three.js 互通](interop/three/README.md) · [大模型评测框架](bench/eval/README.md)
- [贡献指南](CONTRIBUTING.md) · [行为准则](CODE_OF_CONDUCT.md) · [安全](SECURITY.md) · [更新日志](CHANGELOG.md)
- [CPU 渲染](docs/CPU_RENDERING.md) · [网页导出](interop/web/README.md) · [实测数据和原图](docs/benchmarks/2026-12-28/README.zh-CN.md) · [图库场景](docs/images/readme/scenes) · [历史图表生成脚本](docs/images/readme/src)

## 许可证

NeoBlender 采用 [Apache License 2.0](LICENSE)。`crates/neoblender-render/weights/` 里附带的 OIDN fast-RT 权重同样采用 Apache-2.0。借用其他项目的代码和设计见[第三方说明](THIRD_PARTY_NOTICES.md)。
