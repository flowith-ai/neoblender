# NeoBlender 与 Blender 同机对照

[English](README.md) · [回到项目首页](../../../README.zh-CN.md) · [CSV](metrics.csv) · [JSON](results.json) · [PNG SHA-256](images.csv)

这是首页数据的来源。2026 年 12 月 27 日，在一台 64 GB Mac mini M4 Pro（macOS 27.0.1）上，测试 [NeoBlender `9474ce93`](https://github.com/flowith-ai/neoblender/commit/9474ce9313f69bfa6ebf21efb637417c77aa8068) 的 release 构建和 Blender 5.3.0（`02f0899d78e3`）。下文只比较 CPU 静帧和脚本导出。

**[在线对比三景原图](https://ycfadzbaog3jkkzv-pg.agentspace.page/#zh)**，拖动分界线看局部细节，或切换采样上限和误差参考图。点击下表的档位可查看单张 PNG。离线查看时，下载本目录（含 `images/`）并在浏览器里打开 [compare.html](compare.html)。

## 原始静帧与误差

两边均为四个渲染线程、800 × 600、8 位 RGB PNG、AgX、0 EV、零快门。固定相机姿态。两边均开 CPU OIDN、自适应阈值 0.01、最少样本自动。表中数字为采样上限。12 上限时 NeoBlender 自动使用 Fast，Cycles 用 High 和 Accurate。标有 High 的 NeoBlender 组指定 `NB_DENOISER=quality`。24 上限按自动策略处理，相机选择高质量，其余两景选择 Fast。

**怎么看。** 启动至写出 PNG 并退出的墙钟用时和单进程峰值 RSS 分别取中位数。“自身”一列对照各自的高采样图，“共用”统一对照 Cycles 高采样图，数值越小越好。末两列记录固定区域的碎点率。

### Amber · 第 20 帧

[场景脚本](https://github.com/flowith-ai/neoblender/blob/9474ce9313f69bfa6ebf21efb637417c77aa8068/examples/optics/amber-motion.nb) · [NeoBlender 512](images/amber-nr.png) · [Cycles 512](images/amber-cr.png)

<p><a href="images/amber-n128.png"><img width="49%" src="images/amber-n128.png" alt="NeoBlender · 相机的银色机身、皮纹与镜片反光"></a> <a href="images/amber-c128.png"><img width="49%" src="images/amber-c128.png" alt="Cycles · 相机的银色机身、皮纹与镜片反光"></a></p>

| PNG | 次数 | 秒 | MiB | 自身 | 共用 | 白色反光 | 蓝色反光 |
| :-- | --: | --: | --: | --: | --: | --: | --: |
| [Neo 12 Auto](images/amber-neo.png) | 4 | 1.91 | 228.0 | 3.37 | 3.42 | 4.76% | 1.67% |
| [Cycles 12](images/amber-cycles.png) | 4 | 3.60 | 1071.3 | 2.77 | 2.77 | 6.67% | 2.70% |
| [Neo 12 High](images/amber-nh.png) | 3 | 2.25 | 518.9 | 2.90 | 3.01 | 4.02% | 0.81% |
| [Neo 16 High](images/amber-n16.png) | 3 | 2.84 | 515.9 | 2.65 | 2.78 | 3.17% | 0.90% |
| [Neo 24 Auto](images/amber-more.png) | 3 | 3.97 | 513.1 | 2.43 | 2.57 | 3.28% | 0.77% |
| [Neo 128 High](images/amber-n128.png) | 2 | 17.78 | 528.4 | 1.63 | 1.87 | 2.33% | 0.51% |
| [Cycles 128](images/amber-c128.png) | 2 | 27.50 | 1071.8 | 1.55 | 1.55 | 2.96% | 0.68% |

### Zephyr · 第 20 帧

[场景脚本](https://github.com/flowith-ai/neoblender/blob/9474ce9313f69bfa6ebf21efb637417c77aa8068/examples/optics/zephyr-motion.nb) · [NeoBlender 512](images/zephyr-nr.png) · [Cycles 512](images/zephyr-cr.png)

<p><a href="images/zephyr-n128.png"><img width="49%" src="images/zephyr-n128.png" alt="NeoBlender · 风扇的黄铜网罩与橙色叶片"></a> <a href="images/zephyr-c128.png"><img width="49%" src="images/zephyr-c128.png" alt="Cycles · 风扇的黄铜网罩与橙色叶片"></a></p>

| PNG | 次数 | 秒 | MiB | 自身 | 共用 | 金圈内缘 | 网罩 |
| :-- | --: | --: | --: | --: | --: | --: | --: |
| [Neo 12 Auto](images/zephyr-neo.png) | 4 | 1.63 | 227.6 | 3.59 | 3.81 | 17.99% | 10.95% |
| [Cycles 12](images/zephyr-cycles.png) | 4 | 3.20 | 1062.5 | 2.92 | 2.92 | 12.58% | 7.79% |
| [Neo 12 High](images/zephyr-nh.png) | 3 | 1.97 | 515.5 | 3.11 | 3.32 | 16.10% | 7.35% |
| [Neo 16 High](images/zephyr-n16.png) | 3 | 2.49 | 515.8 | 2.90 | 3.12 | 13.69% | 7.20% |
| [Neo 24 Auto](images/zephyr-more.png) | 3 | 3.15 | 222.8 | 3.07 | 3.34 | 13.69% | 8.51% |
| [Neo 128 High](images/zephyr-n128.png) | 2 | 13.23 | 528.0 | 1.97 | 2.25 | 5.08% | 4.75% |
| [Cycles 128](images/zephyr-c128.png) | 2 | 21.25 | 1062.0 | 1.87 | 1.87 | 7.17% | 4.58% |

### Relay · 第 30 帧

[场景脚本](https://github.com/flowith-ai/neoblender/blob/9474ce9313f69bfa6ebf21efb637417c77aa8068/examples/optics/relay-motion.nb) · [NeoBlender 512](images/relay-nr.png) · [Cycles 512](images/relay-cr.png)

<p><a href="images/relay-n128.png"><img width="49%" src="images/relay-n128.png" alt="NeoBlender · 银色旋钮对焦，橙色和青色旋钮虚焦"></a> <a href="images/relay-c128.png"><img width="49%" src="images/relay-c128.png" alt="Cycles · 银色旋钮对焦，橙色和青色旋钮虚焦"></a></p>

| PNG | 次数 | 秒 | MiB | 自身 | 共用 | 银色顶圈 | 青色槽纹 |
| :-- | --: | --: | --: | --: | --: | --: | --: |
| [Neo 12 Auto](images/relay-neo.png) | 4 | 1.35 | 230.6 | 2.51 | 2.57 | 0.97% | 0.00% |
| [Cycles 12](images/relay-cycles.png) | 4 | 3.17 | 1068.5 | 2.09 | 2.09 | 0.32% | 0.00% |
| [Neo 12 High](images/relay-nh.png) | 3 | 1.69 | 523.7 | 2.19 | 2.25 | 0.11% | 0.00% |
| [Neo 16 High](images/relay-n16.png) | 3 | 2.13 | 523.4 | 1.93 | 2.00 | 0.16% | 0.00% |
| [Neo 24 Auto](images/relay-more.png) | 3 | 2.61 | 227.4 | 2.00 | 2.05 | 0.22% | 0.00% |
| [Neo 128 High](images/relay-n128.png) | 2 | 13.43 | 530.7 | 1.07 | 1.16 | 0.16% | 0.00% |
| [Cycles 128](images/relay-c128.png) | 2 | 24.06 | 1069.5 | 1.05 | 1.05 | 0.05% | 0.00% |

### 换一帧，再看一次

探索组用 NeoBlender 16 High 对 Cycles 12 High，每景再各跑一次相邻帧。以下只列下一帧。两帧的结果都显示，用自身参考图时 NeoBlender 的误差更小，用共用参考图时只有 Relay 更小。每组只补测了一次，不用它算首页速度。

| 下一帧 | 秒，Neo / Cycles | 自身，Neo / Cycles | 共用，Neo / Cycles |
| :-- | --: | --: | --: |
| Amber F21 | 2.95 / 3.67 | 2.66 / 2.79 | 2.82 / 2.79 |
| Zephyr F21 | 2.51 / 3.27 | 2.93 / 2.99 | 3.18 / 2.99 |
| Relay F31 | 2.19 / 3.39 | 1.90 / 2.05 | 1.98 / 2.05 |

## 脚本与几何

| 脚本和速度比 | Neo | Blender 新启 / 常驻 |
|:--|--:|--:|
| [五孔板](inputs/hs01_plate_holes.py) · 15.75× | **48.5** | 764.6 / 220.6 |
| [雪人](inputs/sc05_snowman.py) · 12.67× | **48.0** | 608.4 / 59.1 |
| [产品布景](inputs/ml01_product_shot.py) · 12.35× | 47.7 | 589.2 / **38.6** |
| [置物架](inputs/sc02_shelf_align.py) · 12.13× | 47.8 | 579.3 / **32.1** |
| [倒角块](inputs/hs02_rounded_block.py) · 12.40× | 46.4 | 575.7 / **28.3** |
| [立方体](inputs/cube.py) · 12.45× | 46.1 | 574.1 / **27.3** |

表内耗时单位为毫秒，速度比只比较双方新启进程。每份脚本均清空场景并写出 `output.glb`。NeoBlender 在独立进程下走 `--native-only`，每项 6 次。Blender 后台独立启动各 3 次。两边交替运行。另起三个 Blender 进程，每个进程跑三轮，在进程内计入读脚本、重置、建模和导出。每个进程的第一轮预热不计。新进程的比较包含启动代价，未清系统文件缓存。

| 几何 | 三角形，Neo / Blender | 包围盒最大差值，mm | 体积差，% |
| :-- | --: | --: | --: |
| 立方体 | 12 / 12 | 0.0000000 | 0.00000000 |
| 五孔板 | 736 / 765 | 0.0000000 | 0.00000003 |
| 倒角块 | 44 / 44 | 0.0000000 | 0.00000283 |
| 产品布景 | 2460 / 2460 | 0.0000238 | 0.00003804 |
| 置物架 | 160 / 160 | 0.0000370 | 0.00000458 |
| 雪人 | 6670 / 6670 | 0.0006557 | 0.00011357 |

包围盒按六个边界坐标中最大绝对差计算。体积按各网格有向体积的绝对值求和，以 Blender 为分母。拓扑、三角剖分、法线和材质可能不同。[五孔板 DSL](inputs/plate.nb) 是单独的另一种实现，只计 GLB 导出，八次中位数 5.15 毫秒。

## 复算数据

从仓库根目录运行。第一条只用 Python 3 标准库。第二条还需要 Pillow、NumPy 和 SciPy。两条都不启动 Blender。

```bash
python3 docs/benchmarks/2026-12-27/verify.py
python3 docs/benchmarks/2026-12-27/verify.py --pixels
```

- [metrics.csv](metrics.csv) 有 137 条独立进程记录，以及三个常驻 Blender 进程内部的 18 次预热和 36 次实测。137 个进程里，建模相关 65 个，渲染相关 72 个。归档的 Cycles 参考图另行生成。
- 墙钟从进程启动计至退出。单进程峰值 RSS 取 macOS `wait4` 返回的字节数除以 1,048,576。它不反映全机内存压力。除四个渲染线程外，程序还可能使用辅助线程。12 样本组两边各四次，交替执行。128 样本组第二轮倒序，每侧只有两次，结果会有波动。
- [results.json](results.json) 保存中位数、范围、边界、面数、取样区域和误差。[images.csv](images.csv) 列出各组第一次渲染和参考图的原文件与公开副本的校验值。九张 Cycles PNG 只去掉了带本机路径的 `File` 元数据字段，保留色彩配置和压缩后的像素数据。每种设置下，重复渲染解码后的 RGB 均一致。
- 独立参考图种子为 51043。NeoBlender 自适应采样，上限 512。Cycles 固定 512。两张参考图之间的差异也包括桥接、着色和显示变换的影响。参考图本身仍有采样误差。
- 对 0–255 的显示值按 `0.2126 R + 0.7152 G + 0.0722 B` 计算亮度，再求亮度差的均方根。碎点率的算法是从亮度差里扣除标准差为 1 像素的高斯平滑量，统计固定窗口内残差绝对值超过 10 的像素占比。这个指标能捕捉细碎噪点，也会受边缘偏移影响。
- [verify.py](verify.py) 检查各设置的第一张图和文件校验值，复算脚本与渲染中位数，还可选用六张参考图重新评估 21 张测试图。探索组的相邻帧只保留了 CSV 和 JSON 数值。
- [delivery.json](delivery.json) 另存上一轮的动画内存和本地 Chrome 查看器计时，这两组与本次 CPU 对照独立。

## 重新渲染一组对照

先按 [main 编译说明](../../../README.zh-CN.md#快速上手)准备程序。实测使用的源码为 [`9474ce93`](https://github.com/flowith-ai/neoblender/commit/9474ce9313f69bfa6ebf21efb637417c77aa8068)，严格复现时另行构建该版本并保留本目录的文档脚本。把 `neoblender` 和 Blender 5.3 的 `blender` 放到 `PATH` 中。在 Bash 中运行，每个场景使用新的输出目录。以下以 Amber 第 20 帧为例。

**先准备工程，这一步不计时。** 桥接器先导出动画，再由 [cycles_control.py](cycles_control.py) 只把物体和世界导入出厂场景，保留 Blender 的积分器与显示设置。只使用可信的输入文件。

```bash
name=amber
frame=20
out="$(mktemp -d)"
suite="$PWD/docs/benchmarks/2026-12-27"
export RAYON_NUM_THREADS=4 OIDN_NUM_THREADS=4
export NB_DISABLE_METAL=1 NB_OIDN_DEVICE=cpu NEOBLENDER_DAEMON=0
export NEOBLENDER_BLENDER="$(command -v blender)"
blend=(blender --background --offline-mode --factory-startup --disable-autoexec --threads 4)

NEOBLENDER_BLENDER_MODE=oneshot neoblender eval "examples/optics/$name-motion.nb" \
  --device cpu --frame 20 -W 960 -H 600 --out "$out/bridge.blend" --json
"${blend[@]}" --python-exit-code 1 --python "$suite/cycles_control.py" -- prepare "$name" "$out"
```

**再单独计时。** 两边都启动新进程，第二次颠倒顺序。要保留每次的成图，记得更换输出名。

```bash
time env NB_DENOISER=quality neoblender eval "examples/optics/$name-motion.nb" \
  --device cpu --frame "$frame" -s 128 --pathtrace "$out/neo-128.png" --json
time "${blend[@]}" "$out/shot.blend" --python-exit-code 1 \
  --python "$suite/cycles_control.py" -- render "$name" "$out" 128
```

换风扇时设 `name=zephyr`、`frame=20`，换旋钮时设 `name=relay`、`frame=30`。三者桥接导出都保持第 20 帧，辅助脚本根据场景名选择出图帧。测 12 样本自动降噪组时，去掉 `NB_DENOISER=quality`，将两边上限都改为 12。通过 JSON 核对实际设备和降噪器，缺少 OIDN 时的回退结果应分开记录。

## 重新导出五孔板

这里两边都重新启动。两份脚本生成的文件都叫 `output.glb`，分别在两个目录运行以便保留。

```bash
script="$PWD/docs/benchmarks/2026-12-27/inputs/hs01_plate_holes.py"
dest="$(mktemp -d)"
mkdir "$dest/neo" "$dest/blender"
(cd "$dest/neo" && time neoblender bpy "$script" --native-only)
(cd "$dest/blender" && time blender --background --offline-mode --factory-startup \
  --disable-autoexec --threads 4 --python-exit-code 1 --python "$script")
```
