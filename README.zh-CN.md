[한국어](README.md) · [English](README.en.md) · [日本語](README.ja.md) · [简体中文](README.zh-CN.md)

> 本文是韩文 README 的翻译。

<div align="center">

# 🎧 Audition-RS

**Adobe Audition 风格的波形（Waveform）音频编辑器 — 纯 Rust 实现**

内置面向音游制谱 / 偏移调整的 **BPM 节拍网格** 和 **0.1ms 超高精度时间码**

![Rust](https://img.shields.io/badge/Rust-2021-orange?logo=rust)
![egui](https://img.shields.io/badge/GUI-egui%200.29%20(wgpu)-blue)
![Platform](https://img.shields.io/badge/Platform-Windows-0078D6?logo=windows)

[**⬇ 下载单文件 exe（Releases）**](https://github.com/magjangin/audio-editer-hwa/releases/latest)

</div>

---

## ✨ 主要功能

### 🌊 波形编辑
- **示波器式波形渲染** — 像 Audition 一样以连续曲线绘制，即使高倍缩放，振荡周期和瞬态也清晰可见
- 多级峰值 mipmap，长曲目也能流畅缩放/滚动
- 剪切 · 复制 · 粘贴 · 删除，**Undo/Redo（30 步）**
- 增益、标准化、淡入/淡出、静音化、**插入静音**
- 添加标记 / 侧边栏标记列表

### 🎵 音游 BPM 节拍网格
- 基于小节长度 `240 / BPM`（BMS 的 tick 公式）的小节线（橙色）和拍线（天蓝色，1/4 ~ 1/64）
- **📍 将当前位置设为第 0 小节** — 一键同步偏移
- **⏮ 上一拍 / 下一拍 ⏭** 跳转 & 自动居中
- **🧲 节拍磁吸** — 播放头吸附到最近的拍
- **🔎 BPM 自动估算** — 分析底鼓、军鼓的起音，给出 BPM 和第 0 小节偏移的建议（倍速/半速可用 `×2`/`÷2` 修正）
- **👆 敲击测速（T）** — 跟着节拍敲击来测量 BPM，也用作自动估算判断倍速的基准
- **偏移 −1 拍 / +1 拍** — 将强拍逐拍移动

### ⏱ 超高精度时间码
- 时间码、选区、标尺、标记全部以 **小数点后四位（0.0001 秒）** 显示
- 根据缩放倍率使标签不重叠的动态标尺

### 🖱 操作性
- 抓住标尺上的红色播放头标针进行 **拖动预听（scrubbing）**，到达边缘时自动滚动
- 顶部小地图视口可像 **飞梭（jog wheel）** 一样拖动
- 长按 `◀ 이동` / `이동 ▶`（移动）可连续滚动

### 📂 文件
- 打开：**WAV, OGG, MP3, FLAC, M4A/AAC**（symphonia / hound）
- 保存：WAV
- 可通过 **资源管理器的“打开方式”**、拖到 exe 上、**拖放到窗口** 直接打开

---

## 🚀 安装 & 运行

### 方法 1 — 单文件 exe（推荐）
1. 从 [Releases](https://github.com/magjangin/audio-editer-hwa/releases/latest) 下载 `audition_rs.exe`
2. 放到任意文件夹后运行 — **无需安装，也无需运行时（VC++ 可再发行组件包）**

> Windows 10/11 x64，韩文 UI 使用系统字体 `맑은 고딕`（Malgun Gothic）。

### 方法 2 — 从源码构建
```powershell
git clone https://github.com/magjangin/audio-editer-hwa.git
cd audio-editer-hwa
cargo build --release
# → target\release\audition_rs.exe
```

### 注册到右键“打开方式”（可选）
以 exe 所在位置为基准运行：
```powershell
powershell -ExecutionPolicy Bypass -File .\register_open_with.ps1 -ExePath .\audition_rs.exe
# 取消注册
powershell -ExecutionPolicy Bypass -File .\register_open_with.ps1 -Unregister
```
只注册到当前用户（HKCU），因此不需要管理员权限。

---

## ⌨ 快捷键

| 键 | 操作 |
|---|---|
| `Space` | 播放 / 暂停 |
| `Home` | 回到开头 |
| `M` | 在当前位置添加标记 |
| `Ctrl + A` | 全选 |
| `Ctrl + Z` / `Ctrl + Y` | 撤销 / 重做 |
| `Ctrl + X` / `C` / `V` | 剪切 / 复制 / 粘贴 |
| `Delete` / `Backspace` | 删除选区 |
| `Ctrl + O` / `Ctrl + S` | 打开 / 保存为 WAV（MP3、OGG 等原文件不会被覆盖，而是另存为其他名称） |
| `Ctrl + Shift + S` | 另存为 |
| 鼠标滚轮 | 以光标为中心缩放 |
| `Shift + 滚轮` | 水平滚动 |
| `Alt + 滚轮` | 放大/缩小振幅 |
| 中键 / 右键拖动 | 抓手工具平移 |

---

## 🛠 技术栈

| 领域 | 库 |
|---|---|
| GUI | `eframe` / `egui 0.29`（wgpu） |
| 音频输出 | `cpal 0.15` |
| 解码 | `hound 3.5`（WAV），`symphonia 0.5`（OGG/MP3/FLAC/AAC） |
| 文件对话框 | `rfd 0.15` |

```
src/
├─ audio/        缓冲区、mipmap、DSP、标记、CPAL 播放引擎、文件 I/O
├─ ui/
│  ├─ waveform_view/  工具栏、小地图、输入、标尺、波形、覆盖层
│  ├─ transport_bar.rs
│  └─ theme.rs
└─ app/          应用状态、Undo/Redo、文件/编辑命令、快捷键、菜单、面板
```

---

<div align="center">

Made by **화영왕 (Hwa-young-wang)** · Muse Dash Archive & Custom Project

</div>
