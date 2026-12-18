[한국어](../docs/architecture-and-modules.md) · [English](../docs-en/architecture-and-modules.md) · [日本語](../docs-ja/architecture-and-modules.md) · [简体中文](architecture-and-modules.md)

> 本文档为韩语原版的翻译。

# 架构、模块结构与系统集成

## 1. 项目架构与运行时栈
- **Package:** `audition_rs` (`v0.1.0`)
- **Language & Edition:** Rust (Edition 2021)
- **GUI & Graphics Framework:** `eframe` / `egui 0.29`（`wgpu` 硬件加速后端）
- **Typography & Localization:** 基于 Windows 系统字体 Malgun Gothic（`malgun.ttf`）的清晰韩文 UI
- **Audio Output Engine:** `cpal 0.15`（低延迟跨平台音频流输出）
- **Audio Decoding / File I/O:**
  - `hound 3.5`（无损 WAV 16/24/32-bit int 与 32-bit Float 高速编码/解码）
  - `symphonia 0.5`（内置 OGG Vorbis、MP3、FLAC、AAC 等通用音频解码器）
- **Native File Dialog:** `rfd 0.15`（支持 WAV、OGG、MP3、FLAC 过滤器）

## 2. 核心模块结构
- `src/audio/buffer.rs`: 分声道采样缓冲区、多级峰值 mipmap、DSP 编辑运算、插入静音、音调生成器
- `src/audio/marker.rs`: 标记（Marker）数据模型及调色板
- `src/audio/playback.rs`: CPAL 低延迟播放引擎（线性插值重采样）、原子化播放头/峰值电平表控制器、带输出延迟补偿的 `playhead_sample()`
- `src/audio/tempo.rs`: BPM 与偏移自动估算（`OnsetEnvelope`、`TempoEstimate`）、敲击测速（`TapTempo`）
- `src/audio/io.rs`: Hound（WAV）与 Symphonia（OGG、MP3、FLAC 等，无缝隙 gapless）解码、`WavFormat`（16/24/32-bit int 与 32-bit float）WAV 导出
- `src/ui/theme.rs`: Audition 深色与薄荷绿主题及 Malgun Gothic 韩文字体配置
- `src/ui/waveform_view/`: 主波形编辑器视图（按职责拆分为子模块）
  - `mod.rs`: `WaveformView` 结构体、布局编排（`show`）、公共坐标辅助函数（`time_to_x`、`pixel_to_sample`、`current_time`）
  - `state.rs`: `WaveformViewState`（视口/缩放/平移/选区状态）、`BpmSettings`（BPM tick 与吸附计算）、`OverviewDragMode`
  - `timecode.rs`: 时间码格式化函数（`format_precise_timestamp` 等，保留 4 位小数）
  - `toolbar.rs`: 缩放工具栏、长按连续移动按钮、BPM 控制栏（偏移、吸附、节拍跳转）
  - `overview.rs`: 顶部小地图概览与视口飞梭滚轮（平移/调整大小）
  - `input.rs`: 滚轮缩放/平移、抓手工具平移、播放头拖动预听（节拍吸附）、选区拖动、边缘自动滚动
  - `ruler.rs`: 动态标尺（防文字重叠）与 BPM 小节/节拍网格
  - `waveform.rs`: 示波器波形三层渲染（采样曲线 / 峰值轨迹 / 包络）与 dB 刻度
  - `overlays.rs`: 选区、标记、播放头标针覆盖层
- `src/ui/transport_bar.rs`: 韩文走带控制栏（4 位小数时间码显示、音量滑块、双路 VU 表）
- `src/app/`: 顶层应用（按职责拆分为子模块）
  - `mod.rs`: `AuditionApp` 结构体、初始化、`eframe::App::update` 面板分发
  - `history.rs`: Undo/Redo 快照栈（最多 30 步）
  - `file_ops.rs`: 打开音频 / 保存 WAV 对话框
  - `edit_ops.rs`: 剪切/复制/粘贴/删除、添加标记、插入静音、DSP（增益、标准化、淡入淡出、静音化）
  - `shortcuts.rs`: 键盘快捷键处理
  - `menu_bar.rs`: 统一菜单栏（韩文）
  - `panels.rs`: 走带/状态栏、插入静音模态框、左侧标记侧边栏（4 位小数）、中央波形区域

## 3. 资源管理器“打开方式” / 拖放打开
- **启动参数自动加载:** 如果第一个启动参数（`argv[1]`）是文件，启动时自动加载（`AuditionApp::new` → `open_path`）。
- **拖放（Drag & Drop）:** 将音频文件拖放到窗口上即可立即加载（在 `update` 中处理 `dropped_files`）。
- **`register_open_with.ps1`:** 在 `HKCU\Software\Classes` 中注册 `Applications\audition_rs.exe` + `AuditionRS.Audio` ProgID，使其出现在 `wav`/`ogg`/`mp3`/`flac`/`m4a`/`aac` 右键“打开方式”列表中（无需管理员权限，使用 `-Unregister` 可取消注册）。
