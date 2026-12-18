[한국어](../docs/architecture-and-modules.md) · [English](architecture-and-modules.md) · [日本語](../docs-ja/architecture-and-modules.md) · [简体中文](../docs-zh-CN/architecture-and-modules.md)

> This is a translation of the Korean document.

# Architecture, Module Structure & System Integration

## 1. Project Architecture & Runtime Stack
- **Package:** `audition_rs` (`v0.1.0`)
- **Language & Edition:** Rust (Edition 2021)
- **GUI & Graphics Framework:** `eframe` / `egui 0.29` (`wgpu` hardware-accelerated backend)
- **Typography & Localization:** Crisp Korean UI based on the Windows system Malgun Gothic font (`malgun.ttf`)
- **Audio Output Engine:** `cpal 0.15` (low-latency cross-platform audio streaming)
- **Audio Decoding / File I/O:**
  - `hound 3.5` (high-speed lossless WAV 16/24/32-bit int and 32-bit float encoding/decoding)
  - `symphonia 0.5` (built-in general-purpose audio decoder for OGG Vorbis, MP3, FLAC, AAC, etc.)
- **Native File Dialog:** `rfd 0.15` (supports WAV, OGG, MP3, FLAC filters)

## 2. Core Module Structure
- `src/audio/buffer.rs`: Per-channel sample buffer, multi-level peak mipmaps, DSP editing operations, silence insertion, tone generator
- `src/audio/marker.rs`: Marker data model and color palette
- `src/audio/playback.rs`: CPAL low-latency playback engine (linear-interpolation resampling), atomic playhead/peak meter controller, output-latency-compensated `playhead_sample()`
- `src/audio/tempo.rs`: Automatic BPM & offset estimation (`OnsetEnvelope`, `TempoEstimate`), tap tempo (`TapTempo`)
- `src/audio/io.rs`: Hound (WAV) and Symphonia (OGG, MP3, FLAC, etc., gapless) decoding, `WavFormat` (16/24/32-bit int & 32-bit float) WAV export
- `src/ui/theme.rs`: Audition dark & mint theme and Malgun Gothic Korean font setup
- `src/ui/waveform_view/`: Main waveform editor view (split into submodules by responsibility)
  - `mod.rs`: `WaveformView` struct, layout orchestration (`show`), shared coordinate helpers (`time_to_x`, `pixel_to_sample`, `current_time`)
  - `state.rs`: `WaveformViewState` (viewport/zoom/pan/selection state), `BpmSettings` (BPM tick & snap calculations), `OverviewDragMode`
  - `timecode.rs`: Timecode formatting functions (`format_precise_timestamp`, etc., 4 decimal places)
  - `toolbar.rs`: Zoom toolbar, long-press continuous move buttons, BPM control bar (offset, snap, beat jump)
  - `overview.rs`: Top minimap overview & viewport jog wheel (pan/resize)
  - `input.rs`: Wheel zoom/pan, hand-tool panning, playhead scrubbing (with beat snap), selection drag, edge auto-scroll
  - `ruler.rs`: Dynamic ruler (prevents text overlap) & BPM measure/beat grid
  - `waveform.rs`: 3-tier oscilloscope waveform rendering (sample curve / peak trace / envelope) & dB scale
  - `overlays.rs`: Selection region, marker, and playhead pin overlays
- `src/ui/transport_bar.rs`: Korean transport bar (4-decimal timecode display, volume slider, dual VU meters)
- `src/app/`: Top-level application (split into submodules by responsibility)
  - `mod.rs`: `AuditionApp` struct, initialization, `eframe::App::update` panel dispatch
  - `history.rs`: Undo/Redo snapshot stack (up to 30 levels)
  - `file_ops.rs`: Audio open / WAV save dialogs
  - `edit_ops.rs`: Cut/copy/paste/delete, add marker, insert silence, DSP (gain, normalize, fade, silence)
  - `shortcuts.rs`: Keyboard shortcut handling
  - `menu_bar.rs`: Unified menu bar (Korean)
  - `panels.rs`: Transport/status bar, insert-silence modal, left marker sidebar (4 decimal places), center waveform area

## 3. Explorer "Open With" / Drag & Drop
- **Automatic loading via CLI argument:** If the first launch argument (`argv[1]`) is a file, it is loaded automatically at startup (`AuditionApp::new` → `open_path`).
- **Drag & Drop:** Dragging and dropping an audio file onto the window loads it immediately (`dropped_files` handled in `update`).
- **`register_open_with.ps1`:** Registers `Applications\audition_rs.exe` + `AuditionRS.Audio` ProgID under `HKCU\Software\Classes` so the app appears in the right-click "Open with" menu for `wav`/`ogg`/`mp3`/`flac`/`m4a`/`aac` (no administrator privileges required; pass `-Unregister` to remove).
