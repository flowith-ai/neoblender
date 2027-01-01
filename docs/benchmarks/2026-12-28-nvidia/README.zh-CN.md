# 一张 NVIDIA 显卡，三个版本，六景对照 Cycles

> 本页的等画质结果基于偏暗的 Cycles 参考图，同采样上限的耗时不受影响。[查看修正光照后的 Windows 复测](../2026-12-31-windows-nvidia/EXR.zh-CN.md)。

**[放大看原图和动画](https://nrf66y55xqjadgzv-pg.agentspace.page/#zh/arm/compare)** · [English](README.md) · [编译说明](../../NVIDIA.md)

2026 年 12 月 28 日。NeoBlender 新版在 37 组静帧测试中全部缩短了热渲染时间，玻璃、大量实例和峰值显存受益尤为明显。和 Cycles 比画质时，双方上限同为 64 采样，有两景同时达到两项指标。允许 NeoBlender 改变采样上限后，六景中四景达标。

## 升级前后

| 测试 | 旧版 | 新版 | 范围 |
|:--|--:|--:|:--|
| 1080p，九景各测 12、64、128 采样 | 1.000× | **1.126×** | 27 组均提速，取耗时比的几何平均 |
| 3840 × 2160，五景各测 16、64 采样 | 1.000× | **1.107×** | 10 组均提速，同一口径 |
| 4K 玻璃透射，64 采样 | 671.71 ms | **516.55 ms** | 耗时减少 23.1% |
| 4K Relay，64 采样 | 432.80 ms | **392.02 ms** | 耗时减少 9.4% |
| 4K 显存峰值，16 采样，OptiX 降噪 | 7,454–7,458 MiB | **4,820–4,824 MiB** | 三景各省 2,634 MiB |
| 900 个实例，新进程内第一次渲染 | 810.22 ms | **437.35 ms** | 4 采样，前后使用同一光照算法 |
| 同一场景，重复渲染 | 216.87 ms | **68.54 ms** | 大量几何体的这项测试提速 3.16× |

**硬件和版本**　单张 NVIDIA RTX PRO 6000 Blackwell Server Edition，系统报告 97,887 MiB 显存，开启 ECC，功率上限 600 W。Ubuntu 24.04 x86-64，Xeon 6776P，24 个虚拟 CPU。驱动 615.71.10，CUDA 13.4.92，OptiX 9.0.0，Rust 1.101.0，Blender 5.3.0。没有测 Windows、GeForce 或多卡。主机速度、文件系统和驱动缓存都会影响数字。

| 数据标签 | 渲染代码 | 用途 |
|:--|:--|:--|
| `base` | [`31e736ab`](https://github.com/flowith-ai/neoblender/commit/31e736ab) | 原主线，保留旧光照采样 |
| `correct` | [`35a067ca`](https://github.com/flowith-ai/neoblender/commit/35a067ca) | 修正光照，未加本轮 CUDA 提速 |
| `final` | [`8e0c8f6c`](https://github.com/flowith-ai/neoblender/commit/8e0c8f6c) | 优化后的渲染器 |

计时构建指定 `NB_CUDA_SASS=120`，同时保留 compute_75 PTX。后续测试和构建调整没有改动着色内核。[自动选择目标架构](https://github.com/flowith-ai/neoblender/commit/b00fdfa8)后，`cuobjdump` 确认包含 SM 75、86、89、120 及 PTX。两个构建在同一张 Blackwell 上的 27 张 1080p PNG 逐字节一致。见[编译和复核记录](portability.txt)。

**分开验证光照与性能**　HDR 环境采样及有限大小的点光源、太阳光源反射改为与 CPU 一致。相对原版，37 张有 26 张 PNG 变化。以仅修正光照的版本做对照，后续提速改动的 37 张 PNG 全部逐字节一致。光源测试中，OptiX 相对 CPU 的 PSNR 从 28.05 提升到 56.69 dB，两组反射测试中 407 和 837 个高光像素的平均绝对误差均为零。但与 Cycles 参考图比，64 采样时五景 PSNR 下降了 0.003–0.087 dB，转台保留三位小数时不变。

**热渲染**　1080p 包括下方六景及 [Zephyr](../../../examples/07_zephyr.nb)、[Amber](../../../examples/08_amber.nb) 和 [Relay](../../../examples/09_relay.nb)。4K 取玻璃、转台、机械臂、法兰和 Relay。按场景及轮次轮换三个构建的运行顺序。每个版本、每景、每轮起一个进程，逐档预热一次，之后五次取中位数，再取三轮中位数。从已求值的场景帧计到显示像素，不含写文件。对每个场景和采样档位计算旧版耗时除以新版耗时，等权取几何平均。没有据此估算置信区间。[汇总](stills.csv) · [1080p 的 243 条记录](stills-1080.csv) · [4K 的 90 条记录](stills-2160.csv)

## 同卡对比 Cycles 5.3.0

双方用 OptiX 追踪，开启 GPU 降噪和 AgX，自适应阈值为 0.01，最小采样数自动。NeoBlender 种子为 42，首次收敛检查在第 80 个样本，所以 12 和 64 采样会跑满。相同上限不保证相同光线数。Cycles 打开导出的 `.blend`，开常驻数据，关抖动，PNG 压缩设为零。NeoBlender 用原脚本和自带 PNG 编码器。都在常驻进程内每档预热一帧，取后五次**计至 PNG 写出**的耗时中位数。包括场景同步、降噪、色彩转换和编码，不含进程启动、脚本解析和导出场景。两边编码器与同步开销不同。数据中保留的旧字段 `cycles_estimate_ms` 扣除了额外一次存图的时间，所有下列比值均未使用它。

| 1080p · OptiX 降噪 | NB 64 ms | Cycles 64 ms | Cycles / NB | PSNR dB，NB / Cycles | SSIM，NB / Cycles | NB 最快达标上限 | 达标时耗时比 |
|:--|--:|--:|--:|--:|--:|--:|--:|
| 玻璃透射 | 131.70 | 645.69 | 4.90× | 47.604 / 47.270 | .98733 / .98514 | 64 | 4.90× |
| 焦散 | 113.75 | 548.98 | 4.83× | 46.610 / 45.448 | .98360 / .97815 | 12 | 17.65× |
| 产品转台 | 223.94 | 889.95 | 3.97× | 33.089 / 41.674 | .98140 / .97586 | 未达标 | — |
| 机械臂 | 88.20 | 467.04 | 5.30× | 53.294 / 54.247 | .99771 / .99798 | 未达标 | — |
| 精密法兰 | 82.37 | 443.29 | 5.38× | 52.835 / 53.740 | .99783 / .99787 | 256 | 1.44× |
| 建筑 | 100.21 | 464.55 | 4.64× | 50.573 / 51.458 | .99525 / .99572 | 256 | 1.48× |

最后一列固定 Cycles 64 采样的结果，用其耗时除以 NeoBlender 同时达到两项指标的最快实测时间。两边都与同一张 Cycles 2,048 采样、关闭自适应和降噪的参考图比。NeoBlender 取 12、32、64、96、128、256、512 七档，不插值。17.65× 仅对应焦散的 12 对 64 采样。Cycles 调整配置也可能用更短的时间达标。PSNR 和 SSIM 按 8 位成片 RGB 计算，各保留三位和五位小数。这些整图指标无法保证局部观感相同或物理结果完全准确。

- [机械臂](https://nrf66y55xqjadgzv-pg.agentspace.page/#zh/arm/compare)在 512 采样时 PSNR 已有 54.767 dB，但 SSIM 为 0.99787，略低于 0.99798。
- [转台](https://nrf66y55xqjadgzv-pg.agentspace.page/#zh/turntable/refs/4/505/600/50)在 512 采样时只有 33.229 dB。两边都用 2,048 采样关闭降噪，仍只有 33.216 dB。单独把 Cycles 里玻璃瓶抬高 10 微米，与 NeoBlender 参考图的 PSNR 升到 46.542 dB，说明画面对接触位置非常敏感。正式数据全部使用原位置。[放大看瓶底](https://nrf66y55xqjadgzv-pg.agentspace.page/#zh/turntable/gap/4/505/600/50) · [实验数据](contact.csv)
- NeoBlender 自身的无降噪参考图用仅修正光照版，独立种子 43601。为完整记录抖动设置，Cycles 参考图重渲过一次。每景两次仅 120–184 个像素变化，最大通道差为 1/255。正式成绩统一用第二次。[参考图数据](references.csv) · [重复性](ref-repeat.csv)
- [36 组对比](quality.csv)包括 12、64、128 采样下的 GPU OIDN。NeoBlender 在 64 采样及以下选 fast，更高选 high。Cycles 请求 GPU 滤镜，内部质量档可能不同。达标表只算 OptiX 降噪。[NB 写图计时](png-timings.csv) · [相同上限](optix-pairs.csv) · [全部 42 个点](optix-caps.csv) · [达标及未达标场景](matched.csv)

## 首次渲染、显存和动画

- **冷启动**　1080p、12 采样，每景每种降噪状态交替测四对。每次为 `gpu_bench` 新进程单独创建空 `OPTIX_CACHE_PATH`，只渲一帧，从启动计到写图并退出。未清其他驱动或文件系统缓存。三景各自的中位数在开启 OptiX 降噪时从 1.98–2.03 秒降至 1.78–1.88 秒。关闭降噪后跳过不需要的引导图，从 1.99–2.04 秒降至 0.63–0.69 秒。[48 条记录](startup.csv)
- **密集几何**　30 × 30 个球，1,324,812 个三角形，12 个主机线程，1080p。用 `correct` 与 `final` 测五对，每个进程测首次渲染及随后五次命中。命中检查从 59.85 降至 10.43 ms，未命中时准备和上传从 315.74 降至 67.34 ms。十张图的哈希相同。[完整记录](geometry.csv)
- **显存**　玻璃、转台和 Relay，16 采样，开关降噪各测。用 `nvidia-smi --query-compute-apps=pid,used_memory --format=csv,noheader,nounits -lms 10` 对新进程采样，短暂峰值可能遗漏。计时另跑，不开监测。用 `NB_WF_PATHS=4194304` 缩小批次时，至少保留整帧。开启 OptiX 降噪时 1080p 峰值降至 1,658–1,662 MiB，4K 降至 3,616–3,620 MiB。三对交替测试中，耗时分别增加约 13–15% 和 5–7%。累加顺序变化使通道值最多相差 1/255。[显存记录](memory.csv) · [小批次代价](batch.csv)
- **动画**　两景各 61 帧，1080p、12 采样。[每轮数据](animation.csv)记录单帧中位数，不含初始化和 PNG 编码。指定时域滤波时，四对测试的中位数分别从 25.16 降至 21.35 ms 和从 52.10 降至 48.71 ms。旧机械臂遇到移动发光物后改用独立 GPU 帧，丢失连续滤波历史，只代表原工作流程。新版包括关闭时域滤波在内的 16 轮全部 61/61 帧常驻 OptiX。两段[独立样片](videos.csv)分别是 16 和 32 采样，半帧快门，四个运动步，30 fps。
- **真机测试**　渲染器库 574 项通过，0 失败，24 项忽略。单独检查了 CPU OIDN 静帧及局部重绘的曝光一致性。Compute Sanitizer 检查了 16 组波前布局，以及降噪缓存复用、移动发光网格与贴图替换。覆盖奇数画幅、尾批、降噪开关、透明、雾和透射。[硬件记录](validation.txt)

## 自行复测

从仓库根目录开始，只暴露一块 GPU，清掉其他测试遗留的渲染设置。见 [NVIDIA 编译指南](../../NVIDIA.md)。快速测试仅需 Python 3.10 以上标准库。所有构建指向同一份 Blender，确保 AgX 查找表相同。

```bash
export CUDA_PATH=/usr/local/cuda OPTIX_ROOT="$HOME/optix-dev"
export NEOBLENDER_BLENDER=/path/to/blender-5.3.0-linux-x64/blender
export SEED=42
cargo build --release --locked -p neoblender-cli --features cuda --bin neoblender
cargo build --release --locked -p neoblender-render --features cuda --example gpu_bench
cargo test --release --locked -p neoblender-render --features cuda --lib -- --test-threads=1 --show-output
python3 bench/nvidia_stills.py > quick.csv
```

把 `BASE` 和 `LIGHTING` 指向前两个提交各自编出的 `gpu_bench`。三版本轮换测试单独存放每次的输出，若与仅修正光照版相比像素发生变化则报错。已用真机的 333 条数据回放核对。波前压力测试需要安装 Compute Sanitizer。

```bash
GB=target/release/examples/gpu_bench
python3 bench/nvidia_stills.py --base "$BASE" --lighting "$LIGHTING" \
  --candidate "$GB" --suite all --trials 3 > stills-raw.csv
python3 bench/nvidia_cache.py "$LIGHTING" "$GB" --pairs 5 > geometry.jsonl
python3 bench/nvidia_wavefront.py "$LIGHTING" "$GB" --sanitize
BENCH_REQUIRE_GPU=1 NB_DENOISER=optix TEMPORAL=1 \
  "$GB" anim examples/03_robot_arm_ik.nb 1920 1080 12 out/arm 10
```

对比 Cycles 时，在虚拟环境里安装 NumPy、Pillow、scikit-image，选一个新的输出目录。`png` 阶段从记录生成三份 OptiX 表。要跑两种 NeoBlender 降噪器，把 `--nb-adapt-denoisers optix` 换成 `--nb-adapt-denoisers optix,oidn`。完全复现自身参考图时，用仅修正光照版单独跑 `nbref` 阶段。旧版 `report` 的插值与计时规则不同。

```bash
python3 bench/test_nvidia_vs_cycles.py
python3 bench/nvidia_vs_cycles.py --out out/nvidia --w 1920 --h 1080 --runs 6 \
  --stages export,ref,nbref,cycles,nb_adapt,png --ref-spp 2048 --nb-ref-seed 43601 \
  --cyc-spp 12,64,128 --nb-adapt 0.01 --nb-adapt-denoisers optix \
  --nb-adapt-spp 12,32,64,96,128,256,512 --png-target 64
```

无需 GPU 和额外依赖即可运行 `python3 docs/benchmarks/2026-12-28-nvidia/verify.py` 核验数据。离线包里可用上述三个 Python 包运行 `python3 data/verify.py assets --pixels`，核对 54 张图的 RGB 哈希并重算 52 组 PSNR 和 SSIM，包括两套参考图、64 采样对照和瓶底实验。[图像清单](images.csv) · [核验脚本](verify.py)
