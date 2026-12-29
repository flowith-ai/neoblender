# 皮纹、细金属边与网页预览

[English](README.md) · [交互总览](https://nnq65geuv2gawsv3-pg.agentspace.page/#zh) · [项目首页](../../../../README.zh-CN.md) · [上一组测试](../README.zh-CN.md)

**[放大相机皮纹](https://njedjyjtmpo3ksbr-pg.agentspace.page/#zh/35/128/default/2/photo/0/leather)** · **[逐帧看金属高光](https://yotizjlzgz2ifnlq-pg.agentspace.page/#zh/relay-46/prev/silver/4/1/0)** · **[用自己的浏览器测速](https://mpwvuvxihur3fdwn-pg.agentspace.page/#zh/relay/800/12/4)**

看镜头右侧的棕色皮革。表面有一层平滑清漆，底下的皮纹凹凸不平。下图从左到右是旧版 NeoBlender、新版 NeoBlender 和 Cycles，都是 [Amber](../../../../examples/optics/amber-motion.nb) 第 35 帧，CPU 渲染，采样上限 128。点击查看 800 × 600 原图。

<p><a href="images/f35-128-default-before.png"><img src="images/f35-128-default-before.png" width="32%" alt="旧版 NeoBlender，棕色机身皮革"></a> <a href="images/f35-128-default-after.png"><img src="images/f35-128-default-after.png" width="32%" alt="新版 NeoBlender，独立计算清漆和皮纹"></a> <a href="images/f35-128-cycles.png"><img src="images/f35-128-cycles.png" width="32%" alt="相同相机机位的 Blender Cycles 画面"></a></p>

## 哪些细节更接近 Cycles？

调试用第 20、21 帧，复核用未参与调参的**第 4、35、52、60 帧**。每个机位都用同一张独立的 Cycles 512 采样图作参照。表中是四帧亮度误差的等权平均，越低越好。Cycles 列给出它在较低采样上限时和自己参考图的差距。

| 区域 | 采样上限 | 旧版 | 新版 | Cycles | NeoBlender 误差变化 |
|:--|--:|--:|--:|--:|--:|
| 可见皮纹 | 12 | 5.179 | 4.326 | 4.416 | -16.5% |
| 皮纹高频误差 | 12 | 3.644 | 3.241 | 3.309 | -11.1% |
| 整图 | 12 | 2.869 | 2.808 | 2.870 | -2.1% |
| 可见皮纹 | 128 | 3.804 | 2.628 | 2.801 | -30.9% |
| 皮纹高频误差 | 128 | 2.609 | 2.159 | 2.297 | -17.2% |
| 整图 | 128 | 1.869 | 1.765 | 1.651 | -5.5% |

**128 采样时，默认反射设置下的整图仍落后于 Cycles。** 在可见皮纹这一小块，新版误差低于同采样 Cycles。这一结果同时受噪声、场景转换、着色和色彩管理影响，不能直接推断哪张更好看。另做一组[匹配反射设置的测试](https://njedjyjtmpo3ksbr-pg.agentspace.page/#zh/35/128/pinned/2/photo/0/leather)，两版 NeoBlender 都指定 `render_settings(clamp_indirect=10, filter_glossy=1)`，128 采样整图误差从 **1.758 降到 1.632**。在 [第 20 帧](https://njedjyjtmpo3ksbr-pg.agentspace.page/#zh/20/128/pinned/2/photo/0/leather) 和 [第 21 帧](https://njedjyjtmpo3ksbr-pg.agentspace.page/#zh/21/128/pinned/2/photo/0/leather)，原有的 5.6% 和 3.6% 差距消失。四个留出机位的整图误差也都略低于同采样 Cycles，差幅仅 **0.49%–2.27%**。这些小差异对参考图的噪声很敏感。

- **怎么避开遮挡。** 将同一块皮面投影到每个机位，在 Blender 内逐像素检查视线是否先碰到机身，再向内缩两像素。[最后一个机位](https://njedjyjtmpo3ksbr-pg.agentspace.page/#zh/60/128/default/4/mask/0/leather) 只剩 993 个有效像素，不能把前面的镜筒算进皮纹。
- **怎么找到原因。** 在 Cycles 中只改机身材质，固定 512 采样。清漆接平滑法线与原图逐像素一致，接底层皮纹会让测试区域平均亮 0.58 级。单独关闭凹凸阴影修正会让它亮 0.70 级。新版 CPU 和 Web 沿三角形方向采样高度，让清漆保留平滑的反光，并根据局部坡度修正漫反射遮挡。
- **哪里还有损失。** 初版让建筑屋檐出现暗条。保留浅纹材质中平滑部分的亮度后，96 采样屋檐误差从 **3.001 回到 1.411**，旧版是 **1.368**。[六个补充场景](controls.csv) 来自 [examples](../../../../examples) 01–04 和 [bench/scenes](../../../../bench/scenes) q01–q02，F0，480 × 360。CPU 静帧、Web 单线程 `renderPathtrace` 都对照各自场景的 Cycles 256 采样图。另在关闭凹凸的六景检查 160 × 96 画面，Web 两版 RGBA 逐字节相同。

| 整图误差 | CPU · 12 | CPU · 96 | Web · 12 | Cycles · 12 |
|:--|--:|--:|--:|--:|
| 法兰 | 1.2305 → 1.2418 | 0.8459 → 0.8463 | 2.2993 → 2.2959 | 1.1057 |
| 转台 | 3.9229 → 3.9170 | 3.6554 → 3.6505 | 6.5447 → 6.5245 | 2.4514 |
| 机械臂 | 1.2185 → 1.2171 | 0.8375 → 0.8374 | 2.4744 → 2.4714 | 1.0854 |
| 建筑亭廊 | 1.4689 → 1.4677 | 1.0355 → 1.0411 | 3.5249 → 3.5237 | 1.2526 |
| 玻璃透射 | 1.3586 → 1.3581 | 1.0164 → 1.0162 | 3.3340 → 3.3356 | 1.2822 |
| 焦散 | 1.3885 → 1.3885 | 1.0848 → 1.0848 | 7.5044 → 7.5044 | 1.5998 |

误差采用显示亮度均方根误差，Rec.709 系数，范围 0–255。高频误差先从误差图中减去高斯模糊结果，σ 为 1 像素，半径为 3。[72 行数据](quality.csv) 另有 RGB 误差、有符号偏差、P95、细节能量、PNG 哈希和两个更宽的区域。[机位与可见区域](cameras.json) · [逐图复算](verify.py) · [六景复算](verify_controls.py)。

## 浏览器和 Node

[完整 Web 包](../../../../npm/README.md#render-a-frame-in-parallel) 提供两个可选接口。`createPreviewPool()` 适合连出多张图，`renderPreviewParallel()` 只出一张。单线程走原有的 `advance()`。并行时，各线程使用相同的坐标、采样顺序和随机种子，分别计算不同行。只有汇总线程保留整张图，等所有行到齐再统一降噪和调色。浏览器需要支持模块工作线程和 WebAssembly，无需共享内存、WebGPU 或安装原生程序。

| 环境 | 场景 | 1 线程 | 2 线程 | 4 线程 | 1 → 4 |
|:--|:--|--:|--:|--:|--:|
| Chrome | Relay | 20.44 s | — | 5.61 s | 3.64× |
| Chrome | Amber | 31.12 s | — | 9.20 s | 3.38× |
| Chrome | Zephyr | 24.43 s | — | 6.49 s | 3.77× |
| Node | Relay | 9.59 s | 5.09 s | 2.71 s | 3.54× |
| Node | Amber | 14.49 s | 7.92 s | 4.33 s | 3.35× |
| Node | Zephyr | 12.58 s | 5.88 s | 3.67 s | 3.42× |

统一用 800 × 600、每像素固定 12 采样、种子 120、最多五次反弹、解析近似 AgX、0 EV、guided 降噪。Relay 取第 30 帧，Amber 和 Zephyr 取第 20 帧。**每景在两种环境、所有参与测试的线程数下，RGBA 逐字节一致**。表内倍率是 NeoBlender 自身的并行加速。原生 CPU 静帧使用另一套采样和降噪设置。

- [Chrome 159](chrome.csv) 每景交换顺序跑两轮。表中为单次出图中位数，含场景构建、追踪、合并、降噪和回传，单列模块加载与线程池启动，排除绘制和比对。每对共享一个新建线程池，整对时间在两行中重复记录。
- [Node 24.3.0](node.csv) 每景用全部六种线程顺序各跑一轮，模块预先编译，每次计入线程创建和回收。请在同一环境内比较。完整 WASM 为 3,629,874 字节，gzip -9 后为 1,385,277 字节。
- **小图有例外。** Chrome 中 320 × 240、2 采样的 Relay 从 0.746 秒降到 0.362 秒，但新建线程池就需要 1.672 秒。连续出图可以复用。切到[计入启动](https://mpwvuvxihur3fdwn-pg.agentspace.page/#zh/relay/320/2/4/fresh)，单张缩略图反而从 1.70 秒变成 2.20 秒。800 × 600、12 采样的 Relay 同样计入启动，仍从 **23.82 秒降到 8.38 秒**。[单次调用](one-shot.csv) 计入 WASM 加载、编译、线程创建和回收，场景脚本与入口代码已提前加载，浏览器可能命中缓存。每个线程数取四次中位数。第一批部分时间与其他应用的渲染重叠，单独看第二批两次复核，缩略图为 1.67 → 2.20 秒，大图为 22.75 → 8.17 秒。
- **内存。** 1600 × 1200、2 采样的 Relay 在 Node 中运行，四线程进程峰值从每个线程保存完整图像的实验版 696 MiB 降到 491 MiB。新版单线程为 353 MiB。这是内部方案对照，各取三次中位数。 [独立进程峰值](worker-memory.csv)。每个线程仍要保存一份场景和加速结构，内存紧张时建议降低线程数。

## CPU 静帧峰值内存

默认的 `oidn-still` 现在可以将整幅图切成带重叠区的长条，复用设备缓冲区。两张引导图先拼完整，彩色图再降噪，各区域共享同一曝光。其他降噪网络和设备沿用原方案。[尺寸范围与适用条件](../../../CPU_RENDERING.md)。

| 分辨率 | 峰值 RSS，MiB | 降噪，毫秒 | 命令总时间，秒 |
|:--|--:|--:|--:|
| 1280 × 720 | 780.4 → 532.9 (-31.7%) | 439.9 → 513.0 | 3.827 → 4.087 (+6.8%) |
| 1920 × 1080 | 1,053.0 → 830.6 (-21.1%) | 1,105.8 → 1,256.6 | 10.040 → 9.462 (-5.8%) |

三景机位与 Web 相同，采样上限 12。每景每个分辨率交替跑四对，每格是每版 12 次独立进程的中位数。24 对高清图中有 23 对降噪变慢。上表按版本分别取中位数，混合了各景成本与后台负载。改为同景、同轮逐对求总耗时比再取中位数，720p **慢 2.2%**，1080p **慢 0.2%**，不能依照表中最后一格断言加速。**38 对 PNG 全部逐字节一致**，含上表 24 对和 14 对奇数宽高、竖幅、尺寸边界与其他降噪设置的检查。结论限于本次输入和本机 OIDN 版本。[原始耗时与哈希](memory.csv)。

## CPU 零快门动画

上一轮在 [Relay](../../../../examples/optics/relay-motion.nb) 第 46–51 帧发现银色旋钮边缘的闪动略有回退。新版可选时域滤波会沿着细边寻找同一物体的相邻像素，只有静止反光明显比运动估计更可靠时才采用它。[放大并跟踪银色顶圈](https://yotizjlzgz2ifnlq-pg.agentspace.page/#zh/relay-46/prev/silver/8/1/0)。

| 模式 | 银色顶圈 46–51 | 另四段整图闪动 | 大变化区域 | 单帧误差 |
|:--|--:|--:|--:|--:|
| 前帧 | 2.186 → 2.039 (-6.7%) | 2.746 → 2.681 (-2.4%) | 10.906 → 10.683 | 2.589 → 2.561 |
| 前后帧 | 2.009 → 1.852 (-7.8%) | 2.635 → 2.596 (-1.5%) | 10.620 → 10.413 | 2.526 → 2.506 |
| 前帧，省略种子 | 2.835 → 2.529 (-10.8%) | 3.206 → 3.082 (-3.9%) | 12.305 → 11.963 | 2.539 → 2.488 |

每段六帧，800 × 600，12 采样。前帧模式用 `--temporal-filter`，前后帧模式用 `--temporal-filter=centered`。除注明省略外，都指定 `--seed 120`。时域滤波仍需显式开启，限 CPU 降噪和零快门。另四段为 Relay 16–21、54–59，以及 [Amber](../../../../examples/optics/amber-motion.nb) 和 [Zephyr](../../../../examples/optics/zephyr-motion.nb) 各自的 20–25 帧。

先求每帧与独立的 NeoBlender 144 采样参考图的亮度差，再计算相邻帧亮度差变化的均方根。参考图用高质量 OIDN，关闭时域滤波。这能扣除参考里的镜头和物体运动。大变化区域只保留参考亮度变化至少 12 级的位置。CSV 还列出变化幅度的投影斜率和接近静止区域的误差，便于检查拖影。参考图噪声和遮挡变化仍会影响读数。银色顶圈用模型上 101 个点投影到每一帧，围绕移动的棱线采样 9 像素宽的窄带。

原先固定在屏幕上的银边窗口从 2.609 降到 **2.457**，也低于上一轮改动前的 2.58。改为跟踪模型后，前帧模式的银边误差在第 16–21 帧从 1.148 降到 1.054，第 54–59 帧从 1.651 降到 1.551。三种模式下，五段短片的整图误差变化指标都改善了。

63 对测量中有两处小幅回退。[镜片蓝色反光](https://yotizjlzgz2ifnlq-pg.agentspace.page/#zh/amber-20/prev/blue/8/1/0)在前帧模式下从 5.749 升到 5.751，[白色反光](https://yotizjlzgz2ifnlq-pg.agentspace.page/#zh/amber-20/center/white/8/1/0)在前后帧模式下从 11.355 升到 11.358。前帧模式的大变化区域平均投影斜率从 0.870 降至 0.867，说明数值改善并不能排除少量运动细节损失。

[单独复测耗时](clip-time.csv)时选用前帧模式和固定种子，Relay 取第 46–51 帧，Zephyr、Amber 各取第 20–25 帧，每景交换顺序重跑两次。六对测试中，时域滤波按配对差值取中位数，每帧多花 0.25 毫秒。整段总耗时的配对中位变化为 −0.11%，可视为基本持平。十二段重渲的 MP4 分别与同版本首次输出逐字节相同。

无损 RGB 影片解码后，与页面使用的无损 WebP 逐像素核对。[区域数据](temporal.csv) · [影片哈希](recordings.csv) · [相机](track.jsonl) · [机位导出代码](track.rs) · [复算](verify_motion.py)。

## 复测

2026 年 12 月 28 日 UTC，Mac mini M4 Pro，64 GiB，macOS 27.0.1，arm64，Blender 5.3.0。原生 release 构建，关闭常驻服务，限制四个 CPU 渲染线程，显卡未参与。Web 数据取自本机 Node 和 Chrome，计时任务串行排队。机器仍在日常使用，期间有其他应用编译和渲染。所有轮次均保留，Node、单次调用和原生耗时会受后台负载影响。

- 原生基线 [`0ab667da`](https://github.com/flowith-ai/neoblender/commit/0ab667da) 与 [`83c5fa95`](https://github.com/flowith-ai/neoblender/commit/83c5fa95) 的相关渲染代码相同。材质改动为 [`b6b729dd`](https://github.com/flowith-ai/neoblender/commit/b6b729dd) 和 [`4d5e23ef`](https://github.com/flowith-ai/neoblender/commit/4d5e23ef)。
- 内存测试比较 [`4d5e23ef`](https://github.com/flowith-ai/neoblender/commit/4d5e23ef) 和 [`af4a01f8`](https://github.com/flowith-ai/neoblender/commit/af4a01f8)，其间静帧路径变化为 [`7ffb868f`](https://github.com/flowith-ai/neoblender/commit/7ffb868f)。时域测试比较同一对版本，动画路径变化为 [`af4a01f8`](https://github.com/flowith-ai/neoblender/commit/af4a01f8)。
- Web 并行为 [`d7d36119`](https://github.com/flowith-ai/neoblender/commit/d7d36119)。线程数对照使用同一份 WASM，SHA-256 为 `d49c5484df28eec67aef924bc2967c7d8e6ba9f12574b83ff023d0ea3165bf03`。

按下面的命令重新生成 `.blend` 并渲染第 35 帧，Cycles 12 采样的 480,000 个像素与发布的原图完全一致。

CPU 静帧使用 800 × 600、同一份 Blender AgX 色彩表（`cube-57-ff0deee5`）、0 EV、零快门、CPU OIDN。自适应采样阈值 0.01，最低采样自动。12 采样时，NeoBlender 用 Balanced 处理引导图，彩色图用 High。128 采样时显式选择 `NB_DENOISER=quality`。另在新版 CPU 默认反射设置下撤掉这个参数，重渲六个机位。[六对 PNG 完全相同](auto-filter.csv)，相机带透射镜片，自动选择了 `oidn-quality`。Cycles 使用 High 和 Accurate，512 采样参考图关闭自适应，种子 51043。比较中保持场景内容不变。Web 测速需要先在本机构建[完整 WASM 包](../../../../npm/README.md)。

```bash
# From the checkout root. BEFORE and AFTER point to different release builds
# of 4d5e23ef and af4a01f8 built with cargo build --release --locked -p neoblender-cli.
export NB_DISABLE_METAL=1 NB_OIDN_DEVICE=cpu NEOBLENDER_DAEMON=0
export OIDN_NUM_THREADS=4 RAYON_NUM_THREADS=4
D=docs/benchmarks/2026-12-28/cpu-detail
python3 "$D/run_memory.py" "$BEFORE" "$AFTER" --checks > measured-rss.csv

# One camera view and a lossless temporal clip.
NB_DENOISER=quality "$AFTER" eval examples/optics/amber-motion.nb --device cpu \
  -W 800 -H 600 --frame 35 -s 128 --pathtrace camera.png --json
NB_VIDEO_RGB=1 "$AFTER" eval examples/optics/relay-motion.nb --device cpu \
  -W 800 -H 600 -s 12 --mp4-pathtrace --mp4-range 46:51 --seed 120 \
  --temporal-filter --mp4 dial.mp4 --json

# Regenerate the independent Cycles frame from a trusted shot.
export NEOBLENDER_BLENDER="$(command -v blender)"
bridge="$PWD/docs/benchmarks/2026-12-27/cycles_control.py"
camera="$PWD/$D/cy_frames.py"
out="$(mktemp -d)"
NEOBLENDER_BLENDER_MODE=oneshot "$AFTER" eval examples/optics/amber-motion.nb \
  --device cpu --frame 20 -W 960 -H 600 --out "$out/bridge.blend" --json
blender --background --offline-mode --factory-startup --disable-autoexec --threads 4 \
  --python-exit-code 1 --python "$bridge" -- prepare amber "$out"
(cd "$out" && blender --background --offline-mode --factory-startup --disable-autoexec \
  --threads 4 "$out/shot.blend" --python-exit-code 1 --python "$camera" -- 35 12 128 512)

# Repeat each Node round in a fresh process.
for scene in relay amber zephyr; do
  for offset in 0 1 2 3 4 5; do
    node bench/wasm_workers.mjs "$scene" 1 800 12 "$offset"
  done
done
node bench/wasm_workers.mjs relay 1 1600 2 0 4
```

运行 [summary.py](summary.py) 可用仓库里的 CSV 复算汇总。需要核对像素时，从对比页下载源图和脚本，在材质目录执行 `python3 verify.py --check`、`python3 verify_controls.py --check`，在动画目录执行 `python3 verify_motion.py --check`。脚本需要 NumPy 和 Pillow，静帧另需 SciPy。
