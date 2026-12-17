[한국어](README.md) · [English](README.en.md) · [日本語](README.ja.md) · [简体中文](README.zh-CN.md)

> This is a translation of the Korean README.

<div align="center">

# 🎧 Audition-RS

**An Adobe Audition-style waveform audio editor — written in pure Rust**

Built-in **BPM beat grid** and **0.1ms ultra-precise timecode** for rhythm game charting / offset work

![Rust](https://img.shields.io/badge/Rust-2021-orange?logo=rust)
![egui](https://img.shields.io/badge/GUI-egui%200.29%20(wgpu)-blue)
![Platform](https://img.shields.io/badge/Platform-Windows-0078D6?logo=windows)

[**⬇ Download the standalone exe (Releases)**](https://github.com/magjangin/audio-editer-hwa/releases/latest)

</div>

---

## ✨ Key features

### 🌊 Waveform editing
- **Oscilloscope-style waveform rendering** — drawn as a continuous curve like Audition, so oscillation cycles and transients stay sharp even at high zoom
- Multi-level peak mipmaps for smooth zooming/scrolling even on long songs
- Cut · copy · paste · delete, **Undo/Redo (30 levels)**
- Gain, normalize, fade in/out, silence, **insert silence**
- Add markers / marker list in the sidebar

### 🎵 Rhythm game BPM beat grid
- Measure lines (orange) and beat lines (sky blue, 1/4 – 1/64) based on a measure length of `240 / BPM` (the BMS tick formula)
- **📍 Set current position as measure 0** — one-click offset sync
- **⏮ Previous beat / Next beat ⏭** jumps & auto-centering
- **🧲 Magnetic beat snap** — the playhead snaps to the nearest beat
- **🔎 Automatic BPM estimation** — analyzes kick and snare attacks to suggest the BPM and the measure-0 offset (correct double/half tempo with `×2`/`÷2`)
- **👆 Tap tempo (T)** — tap along to the beat to measure the BPM; also used as the reference for picking the tempo multiple in automatic estimation
- **Offset −1 beat / +1 beat** — move the downbeat one beat at a time

### ⏱ Ultra-precise timecode
- Timecode, selection range, ruler and markers are all shown to **four decimal places (0.0001 s)**
- A dynamic ruler whose labels do not overlap at any zoom level

### 🖱 Handling
- Grab the red playhead pin on the ruler to **scrub**, with auto-scroll at the edges
- **Jog wheel** dragging of the viewport in the minimap at the top
- Hold `◀ 이동` / `이동 ▶` (Move) for continuous scrolling

### 📂 Files
- Open: **WAV, OGG, MP3, FLAC, M4A/AAC** (symphonia / hound)
- Save: WAV
- Open files directly via **Explorer's "Open with"**, by dragging onto the exe, or by **drag & drop onto the window**

---

## 🚀 Installation & running

### Option 1 — Standalone exe (recommended)
1. Download `audition_rs.exe` from [Releases](https://github.com/magjangin/audio-editer-hwa/releases/latest)
2. Put it in any folder and run it — **no installation or runtime (VC++ Redistributable) required**

> Windows 10/11 x64. The Korean UI uses the system font `맑은 고딕` (Malgun Gothic).

### Option 2 — Build from source
```powershell
git clone https://github.com/magjangin/audio-editer-hwa.git
cd audio-editer-hwa
cargo build --release
# → target\release\audition_rs.exe
```

### Register in the right-click "Open with" menu (optional)
Run from the same location as the exe:
```powershell
powershell -ExecutionPolicy Bypass -File .\register_open_with.ps1 -ExePath .\audition_rs.exe
# Unregister
powershell -ExecutionPolicy Bypass -File .\register_open_with.ps1 -Unregister
```
It is registered for the current user (HKCU) only, so administrator rights are not required.

---

## ⌨ Shortcuts

| Key | Action |
|---|---|
| `Space` | Play / pause |
| `Home` | Go to start |
| `M` | Add a marker at the current position |
| `Ctrl + A` | Select all |
| `Ctrl + Z` / `Ctrl + Y` | Undo / redo |
| `Ctrl + X` / `C` / `V` | Cut / copy / paste |
| `Delete` / `Backspace` | Delete selection |
| `Ctrl + O` / `Ctrl + S` | Open / save as WAV (MP3, OGG and other originals are not overwritten; they are saved under another name) |
| `Ctrl + Shift + S` | Save as |
| Mouse wheel | Zoom around the cursor |
| `Shift + wheel` | Horizontal scroll |
| `Alt + wheel` | Zoom amplitude in/out |
| Middle button / right-click drag | Pan with the hand tool |

---

## 🛠 Tech stack

| Area | Library |
|---|---|
| GUI | `eframe` / `egui 0.29` (wgpu) |
| Audio output | `cpal 0.15` |
| Decoding | `hound 3.5` (WAV), `symphonia 0.5` (OGG/MP3/FLAC/AAC) |
| File dialogs | `rfd 0.15` |

```
src/
├─ audio/        Buffers, mipmaps, DSP, markers, CPAL playback engine, file I/O
├─ ui/
│  ├─ waveform_view/  Toolbar, minimap, input, ruler, waveform, overlay
│  ├─ transport_bar.rs
│  └─ theme.rs
└─ app/          App state, Undo/Redo, file/edit commands, shortcuts, menus, panels
```

---

<div align="center">

Made by **화영왕 (Hwa-young-wang)** · Muse Dash Archive & Custom Project

</div>
