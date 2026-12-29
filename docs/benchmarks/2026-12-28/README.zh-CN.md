# M4 Pro 实测 · CPU 画质、动画、批量导出和 Web 预览

**[交互总览](https://nnq65geuv2gawsv3-pg.agentspace.page/#zh)** · [后续实测](cpu-detail/README.zh-CN.md) · [浏览器并行](https://mpwvuvxihur3fdwn-pg.agentspace.page/#zh/relay/800/12/4) · [皮纹与清漆](https://njedjyjtmpo3ksbr-pg.agentspace.page/#zh/35/128/default/2/photo/0/leather) · [银色旋钮跟踪](https://yotizjlzgz2ifnlq-pg.agentspace.page/#zh/relay-46/prev/silver/4/1/0)

[English](README.md) · [返回 NeoBlender](../../../README.zh-CN.md) · **[在线比较原图](https://gl5fzbtrkuaa4lhr-pg.agentspace.page/#zh)** · [逐次计时](metrics.csv) · [汇总](results.json) · [复算](verify.py) · [动画逐帧对比](https://gcwsqb756rqq2x2t-pg.agentspace.page/#zh)

改进矩形灯采样和 CPU 静帧降噪后，三幅图在 12 采样下相对同一张旧版高采样参考图的亮度误差降低 **21%–22%**。[放大风扇网罩交叉处](https://gl5fzbtrkuaa4lhr-pg.agentspace.page/#zh/zephyr/12/old/6/1) 可以直接观察变化。六个 Python 脚本用新批量命令导出六份 GLB，连启动的中位用时为 58.3 毫秒。

## 测试版本

| 版本 | 测试内容 |
| :-- | :-- |
| [`a9b60493`](https://github.com/flowith-ai/neoblender/commit/a9b60493e397225aa682b0b86246660373831f54) | 本轮优化前的 main |
| [`75f38f83`](https://github.com/flowith-ai/neoblender/commit/75f38f83d8a037f7345d0d5b2fa4acdd7f698d93) | CPython 适配器字节码、矩形灯采样、CPU 静帧降噪 |
| [`ac1d0132`](https://github.com/flowith-ai/neoblender/commit/ac1d0132c0c857592231acd3921adb87376baa73) | 批量导出原生 GLB，另测 17 个画面 |
| [`0ab667da`](https://github.com/flowith-ai/neoblender/commit/0ab667daf44e66ec441daf485217f9d0565fb045) | 大图 CPU 降噪内存控制 |
| [`94600a76`](https://github.com/flowith-ai/neoblender/commit/94600a76f900a17b3625ea1de02ebd63072444c1) | WebAssembly 预览渲染器编译优化 |

测试于 2026 年 12 月 28 日 UTC 开始，在一台 Mac mini M4 Pro 上进行，64 GiB 内存、macOS 27.0.1、arm64、CPython 3.12.11、Blender 5.3.0（`02f0899d78e3`）。采用 release 构建，四个 CPU 渲染线程，关闭 NeoBlender 常驻进程。前三组测量针对本地静帧和导出。后文单独比较动画片段和单线程 WebAssembly。所有数据均不覆盖 GPU 渲染。

## 查看原图

两边均输出 800 × 600 RGB8 PNG，AgX、0 EV、零快门时长，开启自适应采样，阈值 0.01、最小采样自动，使用 CPU OIDN。两版 NeoBlender 读取相同的本机 AgX 色彩表。12 采样时，旧版默认使用 Fast，新版的辅助图用 Balanced 预滤、颜色用 High。Cycles 全程使用 High 和 Accurate。128 采样时，NeoBlender 也显式选择 High 和 Accurate。

- **秒数和 MiB** 分别取中位数，计时从进程启动到 PNG 写完并退出。峰值进程 RSS 由 macOS `wait4` 记录。12 采样每项跑六次，覆盖三种程序的六种顺序。128 采样每项轮换跑三次。采样数是上限，实际路径数和材质实现会有差异。
- **固定**以旧版 NeoBlender 的 512 参考图为准，两版的比较目标相同。**各自**以对应引擎及版本的 512 参考图为准。**Cycles** 统一以 Cycles 的 512 参考图为准，还会计入场景转换、色彩和着色差异。
- 误差为显示图按 Rec.709 系数计算的亮度均方根误差，范围 0–255，越低越接近参考。参考图种子为 51043，两版 NeoBlender 自适应采样上限均为 512，Cycles 固定采 512 次。参考图本身仍有噪声。
- 表格最后两列是相对**各自**参考图的局部高频异常率。先将亮度差减去它的高斯模糊结果（σ 为 1 像素，半径 3，边界反射），再统计绝对残差超过 10 的像素比例。窗口沿用[上轮对照](../2026-12-27/README.zh-CN.md)。在线页可给两项指标同时改选统一参考图。

### Amber · F20

[场景](../../../examples/optics/amber-motion.nb) · [放大 6×](https://gl5fzbtrkuaa4lhr-pg.agentspace.page/#zh/amber/12/old/6/0) · [旧版 512](../2026-12-27/images/amber-nr.png) · [新版 512](images/amber-512.png) · [Cycles 512](../2026-12-27/images/amber-cr.png)

从左到右为旧版、新版和 Cycles，采样上限为 12。

<p><a href="../2026-12-27/images/amber-neo.png"><img src="../2026-12-27/images/amber-neo.png" width="32%" alt="Amber · 旧版 · 12 spp"></a> <a href="images/amber-12.png"><img src="images/amber-12.png" width="32%" alt="Amber · 新版 · 12 spp"></a> <a href="../2026-12-27/images/amber-cycles.png"><img src="../2026-12-27/images/amber-cycles.png" width="32%" alt="Amber · Cycles · 12 spp"></a></p>

| PNG | s | MiB | 固定 | 各自 | Cycles | 白反光 | 蓝反光 |
| :-- | --: | --: | --: | --: | --: | --: | --: |
| [旧版 12](../2026-12-27/images/amber-neo.png) | 1.94 | 225.7 | 3.371 | 3.371 | 3.422 | 4.76% | 1.67% |
| [新版 12](images/amber-12.png) | 2.17 | 460.0 | 2.617 | 2.610 | 2.757 | 3.92% | 0.90% |
| [Cycles 12](../2026-12-27/images/amber-cycles.png) | 3.73 | 1082.6 | 2.956 | 2.772 | 2.772 | 6.67% | 2.70% |
| [旧版 128](../2026-12-27/images/amber-n128.png) | 18.53 | 528.2 | 1.633 | 1.633 | 1.873 | 2.33% | 0.51% |
| [新版 128](images/amber-128.png) | 18.25 | 526.5 | 1.513 | 1.493 | 1.768 | 2.65% | 0.47% |
| [Cycles 128](../2026-12-27/images/amber-c128.png) | 28.88 | 1082.4 | 1.872 | 1.552 | 1.552 | 2.96% | 0.68% |

### Zephyr · F20

[场景](../../../examples/optics/zephyr-motion.nb) · [放大 6×](https://gl5fzbtrkuaa4lhr-pg.agentspace.page/#zh/zephyr/12/old/6/0) · [旧版 512](../2026-12-27/images/zephyr-nr.png) · [新版 512](images/zephyr-512.png) · [Cycles 512](../2026-12-27/images/zephyr-cr.png)

从左到右为旧版、新版和 Cycles，采样上限为 12。

<p><a href="../2026-12-27/images/zephyr-neo.png"><img src="../2026-12-27/images/zephyr-neo.png" width="32%" alt="Zephyr · 旧版 · 12 spp"></a> <a href="images/zephyr-12.png"><img src="images/zephyr-12.png" width="32%" alt="Zephyr · 新版 · 12 spp"></a> <a href="../2026-12-27/images/zephyr-cycles.png"><img src="../2026-12-27/images/zephyr-cycles.png" width="32%" alt="Zephyr · Cycles · 12 spp"></a></p>

| PNG | s | MiB | 固定 | 各自 | Cycles | 金圈 | 网罩 |
| :-- | --: | --: | --: | --: | --: | --: | --: |
| [旧版 12](../2026-12-27/images/zephyr-neo.png) | 1.64 | 227.3 | 3.593 | 3.593 | 3.810 | 17.99% | 10.95% |
| [新版 12](images/zephyr-12.png) | 1.86 | 457.9 | 2.824 | 2.767 | 3.058 | 13.17% | 7.16% |
| [Cycles 12](../2026-12-27/images/zephyr-cycles.png) | 3.31 | 1073.7 | 3.143 | 2.918 | 2.918 | 12.58% | 7.79% |
| [旧版 128](../2026-12-27/images/zephyr-n128.png) | 13.32 | 526.6 | 1.968 | 1.968 | 2.251 | 5.08% | 4.75% |
| [新版 128](images/zephyr-128.png) | 13.11 | 525.0 | 1.840 | 1.694 | 2.134 | 3.26% | 3.27% |
| [Cycles 128](../2026-12-27/images/zephyr-c128.png) | 21.81 | 1073.2 | 2.274 | 1.872 | 1.872 | 7.17% | 4.58% |

### Relay · F30

[场景](../../../examples/optics/relay-motion.nb) · [放大 6×](https://gl5fzbtrkuaa4lhr-pg.agentspace.page/#zh/relay/12/old/6/0) · [旧版 512](../2026-12-27/images/relay-nr.png) · [新版 512](images/relay-512.png) · [Cycles 512](../2026-12-27/images/relay-cr.png)

从左到右为旧版、新版和 Cycles，采样上限为 12。

<p><a href="../2026-12-27/images/relay-neo.png"><img src="../2026-12-27/images/relay-neo.png" width="32%" alt="Relay · 旧版 · 12 spp"></a> <a href="images/relay-12.png"><img src="images/relay-12.png" width="32%" alt="Relay · 新版 · 12 spp"></a> <a href="../2026-12-27/images/relay-cycles.png"><img src="../2026-12-27/images/relay-cycles.png" width="32%" alt="Relay · Cycles · 12 spp"></a></p>

| PNG | s | MiB | 固定 | 各自 | Cycles | 银边 | 细槽 |
| :-- | --: | --: | --: | --: | --: | --: | --: |
| [旧版 12](../2026-12-27/images/relay-neo.png) | 1.37 | 230.4 | 2.510 | 2.510 | 2.567 | 0.97% | 0.00% |
| [新版 12](images/relay-12.png) | 1.54 | 464.4 | 1.949 | 1.921 | 2.017 | 0.16% | 0.00% |
| [Cycles 12](../2026-12-27/images/relay-cycles.png) | 3.30 | 1080.3 | 2.128 | 2.090 | 2.090 | 0.32% | 0.00% |
| [旧版 128](../2026-12-27/images/relay-n128.png) | 13.25 | 537.0 | 1.074 | 1.074 | 1.157 | 0.16% | 0.00% |
| [新版 128](images/relay-128.png) | 13.37 | 533.0 | 0.998 | 0.889 | 1.087 | 0.05% | 0.00% |
| [Cycles 128](../2026-12-27/images/relay-c128.png) | 24.19 | 1079.8 | 1.212 | 1.051 | 1.051 | 0.05% | 0.00% |

### 改进和代价

采样上限 12、参考图固定时，三景的整图误差降低 21.4%–22.4%。同一标准下，风扇网罩的异常率从 10.95% 降至 7.16%，金圈从 17.99% 降至 13.95%。每张图多用 172–235 毫秒和 231–234 MiB 峰值内存。需要更轻的降噪时可设置 `NB_OIDN_QUALITY=fast`，新的灯光采样仍然生效。新默认降噪适用于有 CPU OIDN、采样上限 12–64、65,536–2,097,152 像素的独立 CPU 静帧。[选择条件](../../CPU_RENDERING.md)

共用 Cycles 参考图时，12 采样的相机和旋钮误差更低，风扇仍高 4.8%。128 采样对旧版固定参考图的误差改善了 6.5%–7.4%，但统一使用 Cycles 参考图后，NeoBlender 的误差仍比 Cycles 高 3.4%–14.0%。局部也有退步。128 采样时，相机白反光相对固定参考多一个异常像素，比例从 2.33% 变为 2.43%。异常率不能单独代表锐度。

[另 17 个画面](validation.csv) 各用旧版 CPU High、上限 256、种子 51043 的参考图比较两版 12 采样。三张取上述三景的下一帧，800 × 600。其余 14 张取自样例和图库，400 × 300，覆盖玻璃、室内和浑天仪等场景。误差均有降低，降幅 7.3%–24.3%，中位数 17.1%。这些是单张复核，部分样例参与过开发，不计入 Cycles 测速。

### 想贴近 Cycles 的反射效果

**[切换两种反射设置，下载场景](https://etndktonurzhjxb7-pg.agentspace.page/#zh/zephyr/128/default/3/1/0)** · [逐图误差和 SHA-256](cycles-match.csv)

这三个原始 `.nb` 场景均未设置 Cycles 参数。希望匹配 Cycles 时，可在脚本末尾加入一行。

```text
render_settings(clamp_indirect=10, filter_glossy=1)
```

10 和 1 与当前默认数值相同。显式设置会让[渲染器](../../../crates/neoblender-render/src/pathtracer/transport.rs)使用 Cycles 的方向性反射处理，影响粗糙表面的光泽。要保留现有镜头的外观，请保留原配置。已带有 Cycles 设置的导入场景另有处理。

以同一张 Cycles 512 图为准，指定参数后 12 组的亮度误差比 NeoBlender 默认参数低 2.0%–14.3%。与相同采样上限的 Cycles 比，12 采样六帧都更接近参考，128 采样时相机两帧仍高 3.6% 和 5.6%。换用 NeoBlender 默认参数的 512 参考图，三景首帧在 128 采样时都是原配置的误差更小。

| 场景 | 上限 | 默认参数 | 指定参数 | Cycles | 指定参数相对 Cycles |
| :-- | --: | --: | --: | --: | --: |
| [Amber F20](https://etndktonurzhjxb7-pg.agentspace.page/#zh/amber/12/cycles/3/0/0) | 12 | 2.757 | 2.674 | 2.772 | -3.5% |
| [Amber F20](https://etndktonurzhjxb7-pg.agentspace.page/#zh/amber/128/cycles/3/0/0) | 128 | 1.768 | 1.640 | 1.552 | +5.6% |
| [Amber F21](https://etndktonurzhjxb7-pg.agentspace.page/#zh/amber/12/cycles/3/0/1) | 12 | 2.791 | 2.705 | 2.785 | -2.9% |
| [Amber F21](https://etndktonurzhjxb7-pg.agentspace.page/#zh/amber/128/cycles/3/0/1) | 128 | 1.771 | 1.643 | 1.586 | +3.6% |
| [Zephyr F20](https://etndktonurzhjxb7-pg.agentspace.page/#zh/zephyr/12/cycles/3/0/0) | 12 | 3.058 | 2.850 | 2.918 | -2.3% |
| [Zephyr F20](https://etndktonurzhjxb7-pg.agentspace.page/#zh/zephyr/128/cycles/3/0/0) | 128 | 2.134 | 1.838 | 1.872 | -1.8% |
| [Zephyr F21](https://etndktonurzhjxb7-pg.agentspace.page/#zh/zephyr/12/cycles/3/0/1) | 12 | 3.080 | 2.863 | 2.987 | -4.1% |
| [Zephyr F21](https://etndktonurzhjxb7-pg.agentspace.page/#zh/zephyr/128/cycles/3/0/1) | 128 | 2.118 | 1.815 | 1.885 | -3.7% |
| [Relay F30](https://etndktonurzhjxb7-pg.agentspace.page/#zh/relay/12/cycles/3/0/0) | 12 | 2.017 | 1.976 | 2.090 | -5.5% |
| [Relay F30](https://etndktonurzhjxb7-pg.agentspace.page/#zh/relay/128/cycles/3/0/0) | 128 | 1.087 | 1.033 | 1.051 | -1.7% |
| [Relay F31](https://etndktonurzhjxb7-pg.agentspace.page/#zh/relay/12/cycles/3/0/1) | 12 | 1.993 | 1.954 | 2.049 | -4.6% |
| [Relay F31](https://etndktonurzhjxb7-pg.agentspace.page/#zh/relay/128/cycles/3/0/1) | 128 | 1.079 | 1.024 | 1.071 | -4.3% |

每景另取下一帧复核，其他测试条件同上。NeoBlender 使用 `0ab667da` 的 CPU 版本，12 采样用默认降噪，128 采样选 `NB_DENOISER=quality`。这组只比较画面，与首页默认场景的测速分开。CSV 中的图像路径相对[对照页](https://etndktonurzhjxb7-pg.agentspace.page/#zh)。

[单独测试棚景](https://etndktonurzhjxb7-pg.agentspace.page/cove.zip)时去掉风扇，保留原来的五盏灯和环境光，160 × 120、固定 512 采样、关闭自适应和降噪。背景的平均亮度偏差从 +1.007 降到 +0.023 级。仅使用主灯或环境光时也能复现差异。原始反射模型下，两边都将背景折射率设为 1，偏差缩小到 −0.003 级。

### 1080p 复核

**[查看 12 张原图](https://gl5fzbtrkuaa4lhr-pg.agentspace.page/fullhd/index.html#zh/zephyr/after/before/3/1)** · [57 次测量及文件摘要](fullhd.csv)

只比较 NeoBlender CPU。换成 16:9 画幅，使用 Zephyr F18、Amber F40、Relay F49，采样上限 12，种子 3049。参考为旧版 CPU High、上限 256、种子 51043。比较旧版 `a9b60493`、新版 `0ab667da` 的 Fast 和默认档。每档六次，三档的六种顺序各一次，同一配置的 PNG 逐字节相同。参考图各一张。时间和峰值内存分别取中位数，系统负载有波动。CSV 中的 PNG 文件名相对对照页。

三景的默认档亮度误差比旧版低 21.4%–27.6%，多用 0.75–1.19 秒和 221–224 MiB。Fast 档的误差降低 10.3%–13.8%，峰值内存与旧版相差不到 2 MiB。

## 大图降噪内存

风扇 F20，采样上限 12。这里比较 `ac1d0132` 与 `0ab667da`，只改变 CPU OIDN 的临时内存预算。4K 默认两版均选择 Fast，High 使用 `NB_DENOISER=quality`。每一行的前后和重复输出均逐字节一致。预算按每个滤镜计算，进程还需要存放胶片、几何和其他缓冲。[16 次原始记录](memory.csv)

| 分辨率 · 降噪 | 每版次数 | 前 → 后 · MiB | 前 → 后 · 秒 |
| :-- | --: | --: | --: |
| 1920 × 1080 · High | 3 | 1,702 → 1,107 | 8.81 → 8.88 |
| 3840 × 2160 · High | 3 | 3,807 → 1,921 | 34.87 → 36.12 |
| 3840 × 2160 · Auto | 2 | 2,090 → 1,540 | 29.02 → 30.17 |

## 六个 Python 脚本导出 GLB

每行是一份可信脚本。两版 NeoBlender 单独运行时都使用 `bpy --native-only`。新进程按启动至导出退出计时，常驻 Blender 只计进程内执行脚本至写完 GLB。每个程序每份脚本新启四次。常驻 Blender 启动四个会话，每个先热身一轮，再正反顺序测两轮，表中取八次中位数。不同引擎的三角形、材质和文件大小可能有差异。逐字节校验只用于不同版本与调用方式的 NeoBlender。

| 脚本 · 毫秒 | 旧版 | 新版 | Blender 新启 | Blender 常驻 |
| :-- | --: | --: | --: | --: |
| [cube](../2026-12-27/inputs/cube.py) | 50.7 | 30.7 | 672.8 | 22.1 |
| [hs01_plate_holes](../2026-12-27/inputs/hs01_plate_holes.py) | 51.5 | 32.6 | 870.5 | 221.7 |
| [hs02_rounded_block](../2026-12-27/inputs/hs02_rounded_block.py) | 52.1 | 29.1 | 674.3 | 23.8 |
| [ml01_product_shot](../2026-12-27/inputs/ml01_product_shot.py) | 51.0 | 31.3 | 678.3 | 34.7 |
| [sc02_shelf_align](../2026-12-27/inputs/sc02_shelf_align.py) | 54.6 | 30.7 | 676.8 | 26.8 |
| [sc05_snowman](../2026-12-27/inputs/sc05_snowman.py) | 54.0 | 32.5 | 710.4 | 54.9 |

批量命令复用原生几何和 GLB 回读。在 Unix 上，加载器为每份脚本派生独立子进程，前一份脚本对模块的修改不会传给下一份。其他平台逐个启动解释器。请使用新目录。[兼容范围与失败处理](../../BPY_COMPAT.md)

- 在 `ac1d0132` 上交替测 12 轮，两边都开 `--json`。批量命令中位耗时 **58.30 毫秒**，分别启动六次的总耗时中位数为 **196.55 毫秒**，吞吐量提升至 **3.37 倍**。Blender 每轮六份脚本的进程内用时之和取中位数为 384.51 毫秒。两版原生 GLB 和[四个 Python 版本](interpreters.csv)中各批次的对应文件逐字节相同。
- **首次启动有波动。** 第一批耗时 3,245.74 毫秒，已计入统计，CLI 内部只记录了 70.18 毫秒。后 11 次耗时为 53–71 毫秒。另取[六份新复制的可执行文件](startup.csv)，各自首次和第二次批量运行的中位数为 171 和 57 毫秒。CLI 计时之外的延迟原因尚未确认。新进程也可能命中操作系统缓存。
- [metrics.csv](metrics.csv) 含 247 条命令和 72 次进程内观测，后者包含 24 次热身。六次单独运行的时间按轮次求和。批量输出的文件摘要按上表顺序排列。峰值 RSS 是单个进程的统计，不代表整棵进程树的合计。

### 一批导出 240 份文件

把前述六个脚本重复到 6、60 和 240 份，每份单独命名。使用 `0ab667da` 轮换三种规模，各测三次。中位用时为 **58.8、300.0 和 1,108.9 毫秒**。九批共 918 份 GLB 均与各自的单独导出文件逐字节一致。将第 240 个脚本换成不受支持的导入后，整批失败，没有发布任何文件或遗留暂存目录。这组结果衡量同类脚本的批量开销，六个样例不能代表所有 Blender 脚本。

[十次记录](batch-scale.csv) · [复测脚本](../../../bench/bpy_batch_check.py)

## 动画、轻量档与 Web 预览

### 运动中的细节

**[三栏同步播放，放大到 6×](https://gcwsqb756rqq2x2t-pg.agentspace.page/#zh/shutter/1/3/0)** · [逐帧明细](animation-frames.csv) · [各段与局部窗口](animation.csv)

| 片段 | 亮度误差 · 旧 → 新 | 帧间误差 · 旧 → 新 | 帧间降幅 |
| :-- | --: | --: | --: |
| [风扇 · 半帧快门 · F34–39](https://gcwsqb756rqq2x2t-pg.agentspace.page/#zh/shutter/1/3/0) | 3.633 → 3.264 | 4.522 → 4.138 | 8.5% |
| [相机 · 推镜 · F20–25](https://gcwsqb756rqq2x2t-pg.agentspace.page/#zh/dolly/1/3/0) | 3.486 → 3.148 | 4.552 → 4.175 | 8.3% |
| [旋钮 · 拉焦 · F28–33](https://gcwsqb756rqq2x2t-pg.agentspace.page/#zh/focus/2/3/0) | 2.424 → 2.193 | 1.816 → 1.730 | 4.8% |
| [旋钮 · 时域滤波 · F46–51](https://gcwsqb756rqq2x2t-pg.agentspace.page/#zh/temporal/2/6/0) | 2.424 → 2.181 | 1.697 → 1.581 | 6.8% |

旧版 `a9b60493` 和新版 `0ab667da` 在 800 × 600 下使用 CPU OIDN、AgX、种子 120 和 12 采样上限。两版都使用原有的动画降噪路径。风扇采用 0.5 帧快门和 12 个运动步。最后一段两版都开启 CPU 时域滤波。每段的参考由旧版独立渲染，种子 51043，采样上限 144，High 加 Accurate，关闭时域滤波。逐帧解码无损 RGB 视频，核对全部 72 张原图的像素。

帧间误差以相邻两帧的亮度变化减去参考片对应的变化，对五对图的全部像素取均方根。20 对画面的整帧指标均下降。时域滤波片段里，银色旋钮上沿窗口从 2.58 微升到 2.61。局部窗口位置固定，物体和焦点会移动。这个指标受参考噪声、边缘、色差和运动影响，不能单独判断拖影。录制阶段还有其他工作负载，表中只比较画面。

### 内存紧张时

[放大网罩，对比轻量和默认档](https://gl5fzbtrkuaa4lhr-pg.agentspace.page/#zh/zephyr/12/fast/6/1)。下表是[单独一组轮换复测](low-memory.csv)。三列分别是旧版默认、新版设置 `NB_OIDN_QUALITY=fast`、新版默认。每项六次。固定同一张旧版 512 参考图，追踪 12 采样静帧，单独计时含进程启动和写盘。

| 场景 | 亮度误差 | 峰值 MiB | 耗时 ms |
| :-- | --: | --: | --: |
| Amber | 3.371 → 3.009 → 2.617 | 226 → 227 → 459 | 1,958 → 1,999 → 2,243 |
| Zephyr | 3.593 → 3.249 → 2.824 | 223 → 224 → 456 | 1,686 → 1,682 → 1,972 |
| Relay | 2.510 → 2.235 → 1.949 | 228 → 230 → 462 | 1,412 → 1,393 → 1,605 |

轻量档保留新的矩形灯采样，整图误差比旧版低 9.6%–10.9%，但相机白反光、蓝反光和银色旋钮上沿的局部高频异常率分别上升 0.42、0.04 和 0.11 个百分点。要看细金属边，优先用新版默认档。

### WebAssembly 预览

**[查看六帧的原始采样、降噪输出和高采样参考](https://klhbmgm4iwa3eixy-pg.agentspace.page/#zh/zephyr/0/guided/3/0)**。点「显示测量框」可以核对统计范围。

同一台 M4 Pro，单个工作线程。800 × 600，AgX 表 `cube-57-ff0deee5`、种子 120、5 次反弹，先累积 4 再加 8 采样。每帧只追踪一次，分别读取原始和 guided 画面。三景各取两帧，第一帧和后续帧分别对照旧版 CPU 512 与 256 参考。Web 预览沿用原有的降噪算法，改进来自矩形灯采样。此处没有使用 WebGPU。

| 画面 | 原始误差 · 旧 → 新 | guided 误差 · 旧 → 新 |
| :-- | --: | --: |
| Amber F20 | 9.631 → 8.153 | 4.208 → 4.009 |
| Amber F21 | 9.695 → 8.205 | 4.179 → 4.004 |
| Zephyr F20 | 9.004 → 7.070 | 3.975 → 3.662 |
| Zephyr F21 | 9.153 → 7.199 | 4.040 → 3.744 |
| Relay F30 | 11.893 → 9.630 | 3.157 → 3.003 |
| Relay F31 | 11.854 → 9.606 | 3.138 → 2.989 |

[逐帧数据与 RGBA 摘要](wasm.csv)用 Node 24.3.0 测得。整帧误差分别降低 15.3%–21.5% 和 4.2%–7.9%。局部仍有例外。F21 风扇金圈的 guided 异常率上升 0.13 个百分点。

#### 12 采样预览耗时

[第一轮计时](wasm-time.csv)发现，只有采样改进时，`7df3726b` 比 `a9b60493` 多花 0.9%–3.2% 时间。随后在完整的 `wasm-release` 中单独把渲染器的编译优化从 `s` 提到 `3`。下表比较 `a9b60493` 与 [`94600a76`](https://github.com/flowith-ai/neoblender/commit/94600a76f900a17b3625ea1de02ebd63072444c1)。预热后每版每景测四次，取中位数。每次计时包含路径追踪、最后一次 guided 降噪及 RGBA 输出，排除加载、场景解析、预览初始化、哈希和绘制。

| 场景 | [Node 逐采样](wasm-paired.csv) · 秒 | [Chrome 逐采样](wasm-chrome-paired.csv) · 秒 | [Chrome 逐帧](wasm-chrome.csv) · 秒 |
| :-- | --: | --: | --: |
| Amber F20 | 18.80 → 16.57 | 16.46 → 14.39 | 18.17 → 14.82 |
| Zephyr F20 | 13.82 → 12.47 | 12.79 → 11.19 | 12.54 → 12.30 |
| Relay F30 | 12.44 → 10.70 | 11.52 → 9.41 | 14.22 → 10.36 |

**逐采样。** Node 24.3.0 和 Chrome 159 单个 Worker 在每次采样后交换两个版本的执行顺序，每个环境的 12 对预览全部变快。三景的中位耗时分别降低 9.8%–14.0% 和 12.5%–18.3%。

**逐帧。** 先做的 Chrome 复测轮换完整预览，每帧分 4 + 8 采样，有其他任务同时运行。新版 Amber 在 13.95–25.43 秒之间，有一对变慢，Zephyr 有两对变慢。两种调度和机器负载不同，读数分开列出。这些测试无法预测其他设备或网页的耗时。三组试验每组 48 个原始和 guided 像素摘要都与各自版本的画质测试吻合。单独切换编译设置，六景共 184,320 像素也完全一致。

使用 Rust 1.96.0、wasm-bindgen 0.2.130 和 Binaryen 134 的 `wasm-opt -Oz`。完整的 .wasm 从 3,389,336 增至 3,614,131 字节，`gzip -n -9` 压缩后从 1,308,005 增至 1,378,206 字节，多 68.6 KiB（5.37%）。只计模块本身。需要小体积时可设 `PROFILE=wasm-min`。 将精简版编译设置[独立出来](https://github.com/flowith-ai/neoblender/commit/33d81274f4a6645ef178e171e1c026818704453b)后，同一工具链下的 `wasm-min` 与 `7df3726b` 逐字节相同，压缩后 1,165,724 字节。

## 复测

请保留相邻的两个日期目录。校验文件只需 Python 3，复算画面另需 NumPy、Pillow 和 SciPy。本地克隆后用浏览器打开[对照页](compare.html)即可离线查看。[上轮说明](../2026-12-27/README.zh-CN.md)里有更多采样档位和 Blender 场景准备命令。沿用的 Cycles 和旧版测试图都已重跑并确认解码后的 RGB 相同，Cycles 参考图来自上轮存档。

在仓库根目录执行下列命令。把 release 版程序放在 PATH 中，确保本机可使用 CPU OIDN 和同一份 Blender AgX 色彩表。不同版本请用不同输出目录。另两景为 `zephyr` 第 20 帧和 `relay` 第 30 帧。

```bash
suite=docs/benchmarks/2026-12-28
inputs=docs/benchmarks/2026-12-27/inputs
python3 "$suite/verify.py" --pixels
export RAYON_NUM_THREADS=4 OIDN_NUM_THREADS=4 NEOBLENDER_DAEMON=0
export NB_DISABLE_METAL=1 NB_DEVICE=cpu NB_OIDN_DEVICE=cpu
unset NB_DENOISER NB_OIDN_QUALITY NB_OIDN_PREFILTER NB_ADAPTIVE
out="$(mktemp -d)"
name=amber
frame=20
scene="examples/optics/$name-motion.nb"
time neoblender eval "$scene" --device cpu --frame "$frame" -s 12 --pathtrace "$out/default.png" --json
time env NB_DENOISER=quality neoblender eval "$scene" --device cpu --frame "$frame" -s 128 --pathtrace "$out/high.png" --json
NB_DENOISER=quality neoblender eval "$scene" --device cpu --frame "$frame" -s 512 --seed 51043 --pathtrace "$out/reference.png" --json
time neoblender bpy --batch "$out/models" "$inputs"/*.py --json
python3 bench/bpy_batch_check.py "$(command -v neoblender)" > "$out/batch-scale.csv"
time env NB_DENOISER=quality neoblender eval examples/optics/zephyr-motion.nb --device cpu --frame 20 -s 12 -W 3840 -H 2160 --pathtrace "$out/uhd.png" --json
```

Cycles 使用[同一个控制脚本](../2026-12-27/cycles_control.py)，将 Blender 5.3.0 放入 PATH。场景转换只做一次，之后每次新启动计时。

```bash
tool="$PWD/docs/benchmarks/2026-12-27/cycles_control.py"
export NEOBLENDER_BLENDER="$(command -v blender)"
blend=(blender --background --offline-mode --factory-startup --disable-autoexec --threads 4)
NEOBLENDER_BLENDER_MODE=oneshot neoblender eval "$scene" --device cpu --frame 20 -W 960 -H 600 --out "$out/bridge.blend" --json
"${blend[@]}" --python-exit-code 1 --python "$tool" -- prepare "$name" "$out"
for cap in 12 128 512; do
  time "${blend[@]}" "$out/shot.blend" --python-exit-code 1 --python "$tool" -- render "$name" "$out" "$cap"
done
```

复测动画前先按上述命令设置 CPU 环境。请使用支持 libx264rgb 的 FFmpeg。在旧版上将种子改为 51043、采样上限改为 144，设置 `NB_DENOISER=quality`，可以生成独立参考。其他片段的范围和开关见上表。

```bash
NB_VIDEO_RGB=1 neoblender eval examples/optics/zephyr-motion.nb --device cpu \
  -W 800 -H 600 --seed 120 -s 12 --shutter 0.5 --motion-steps 12 \
  --mp4-pathtrace --mp4-range 34:39 --mp4 "$out/zephyr.mp4" --json
ffmpeg -v error -i "$out/zephyr.mp4" -pix_fmt rgb24 -f rawvideo pipe:1 | shasum -a 256
```

可在[动画页](https://gcwsqb756rqq2x2t-pg.agentspace.page/#zh)逐帧打开 PNG。下载页底的四个 ZIP，将内容解压到同一位置，保留 `frames/` 目录下的全部 72 张原图。在校验命令上加 `--motion-dir /path/to/frames` 可以重新计算两种动画误差。

在两个检出目录各运行一次构建命令。新的[预览计时脚本](../../../bench/wasm_preview_ab.mjs)接受两个构建好的 npm 目录。只比较编译设置时用 `--identical` 逐字节检查原始和 guided 输出。换成 `a9b60493` 测整轮变化时去掉此选项，保留每版内的重复性检查。用 `--quick` 可缩小到 192 × 144 进行冒烟测试。

```bash
npm/scripts/build-wasm.sh
NB_AGX_LUT=/path/to/AgX_Base_sRGB.cube \
  node bench/wasm_preview_ab.mjs /path/to/7df3726b/npm ./npm --identical > "$out/preview.csv"
```

[Web 对比页](https://klhbmgm4iwa3eixy-pg.agentspace.page/#zh/zephyr/0/guided/3/0)提供两帧 × 三景的 24 张原始和降噪输出，以及 6 张参考图。下载页面底部的三个 ZIP，在另一个位置解压到同一 `frames/` 目录中。加上 `--web-dir /path/to/frames` 可以复核 RGBA、参考图摘要及每帧的亮度和局部误差。
