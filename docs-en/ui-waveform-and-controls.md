[한국어](../docs/ui-waveform-and-controls.md) · [English](ui-waveform-and-controls.md) · [日本語](../docs-ja/ui-waveform-and-controls.md) · [简体中文](../docs-zh-CN/ui-waveform-and-controls.md)

> This is a translation of the Korean document.

# Waveform UI Design, Rendering & Shortcuts/Interaction

## 1. Waveform View & UI Design Rationale
1. **Rhythm-Game Charting / Offset-Tool BPM Beat Grid (BPM & Beat Measure Grid System)**
   - Embeds the beat calculation engine and visualization pipeline from `H:\source\repos\offset tool`:
     - Measure length: `measureDuration = 240.0 / Bpm` (based on the BMS tick formula)
     - Beat interval: `tickIntervalSeconds = (240.0 / Bpm) / BeatDivision`
     - Measure line: `#F59E0B` (Amber solid line) with measure number badges (`#000`, `#001`, ...)
     - Beat sub-division line: `#38BDF8` (Sky dashed line; high-zoom divisions `1/4`, `1/8`, `1/16`, `1/32`, `1/64`)
     - **One-click offset sync:** Clicking `📍 현재 위치를 0마디로 설정` ("Set current position as measure 0") immediately creates the `#000` measure line at the current playhead position (ms).
     - **Beat jump buttons:** Clicking `⏮ 이전 비트` / `다음 비트 ⏭` ("Previous beat / Next beat") jumps immediately to the target beat and auto-centers the view.
     - **🧲 Snap to Beat:** Snaps the playhead crisply to the nearest BPM beat when clicking or dragging.
     - **High-zoom beat guide:** Displays bidirectional beat-position indicator badges even when zoomed in so far that no beat line fits on screen.

2. **Four-Decimal-Place Ultra-Precise Timecode & Ruler (0.1 ms / 100 μs Precision)**
   - Bottom timecode (`00:00:04.1214 / 00:03:06.1182`), selection duration (`선택 구간: 00:00:00.0096`), timeline ruler (`00:04.1250`), and marker list all display time to **four decimal places (0.0001 s units)**.
   - The timecode formatter (`timecode.rs`) rounds to an integer multiple of `0.0001 s` first before splitting into hours/minutes/seconds. Rounding only the fractional part causes missing-carry bugs where `4.99996 s` turns into `00:00:04.0000`.

3. **Audition-Identical Oscilloscope Waveform Rendering**
   - Completely removes the old blocky, dense vertical comb-bar fill.
   - Just like Adobe Audition, renders the audio signal flow as a continuous, **crisp neon-emerald curve (Continuous Oscilloscope Waveform Curve)** across three tiers (sample curve / peak trace / envelope) so oscillation cycles, harmonics, and transients stay visible at both high and medium zoom levels.
   - Places a subtle reference line at zero crossing so polarity crossings are easy to identify visually.

4. **Direct Playhead Grab & Real-Time Scrubbing**
   - Places a prominent red inverted-triangle playhead pin on the top timeline ruler and redesigns hit-testing priority so grabbing the pin or ruler **grabs the playhead marker and scrubs smoothly left and right instead of creating a selection**.
   - Auto-scrolls the entire viewport smoothly when dragging reaches the screen edges.

5. **Top Viewport Marker Jog-Wheel Scrubbing & Toolbar Long-Press Continuous Scroll**
   - Places intuitive **`◀ 이동`**, **`이동 ▶`** ("Move") buttons on the toolbar; **holding a button down scrolls continuously and smoothly like a jog wheel**.
   - Dragging the viewport box in the top minimap overview scrolls the waveform 1:1 continuously.

6. **Dynamic Ruler Auto-Spacing (No Overlapping Labels)**
   - A dynamic step algorithm (`0.0001 s` – `60 s` precision scales) enforces a minimum `96 px` visual gap between labels so time numbers never overlap at extreme zoom-in or zoom-out.

7. **Blocking Shortcuts During Text Input (`shortcuts.rs`)**
   - When `ctx.wants_keyboard_input()` is true, only `Ctrl+S` / `Ctrl+Shift+S` / `Ctrl+O` are handled and all other shortcuts are skipped.
   - Without this guard, pressing `Backspace` while editing a marker name would delete the audio selection, and `Space`, `M`, or `Ctrl+A/C/V` would be hijacked as edit commands.
   - Because `consume_key` ignores Shift when matching, `Ctrl+Shift+S` is checked before `Ctrl+S`.

## 2. Shortcuts & Interaction Guide
- **`🎵 BPM 그리드` (BPM Grid) toggle**:
  - Enabling the button activates BPM (default 120), beat division (`1/4` – `1/64`), offset (ms), beat snap, and beat jump controls.
  - **`📍 현재 위치를 0마디로 설정`** (Set current position as measure 0): Immediately creates the `#000` measure line at the current playhead position.
  - **`⏮ 이전 비트` / `다음 비트 ⏭`** (Previous beat / Next beat): Jumps directly to the beat line and auto-centers the view.
  - **`🧲 비트 자석 스냅`** (Magnetic beat snap): Snaps the playhead directly onto beat lines.
  - **`🔎 BPM 자동 추정`** (Auto-estimate BPM): Analyzes the full track (or selection if ≥ 3 s) and proposes BPM & offset → `적용` (Apply); use `×2`/`÷2` if the multiple is off.
  - **`👆 탭 (T)`** (Tap): Tap along to the beat 4+ times to display the tap BPM → `탭 적용` (Apply tap). Tapping beforehand guides the multiple chosen by auto-estimation.
  - **`오프셋 −1박` / `+1박`** (Offset −1 beat / +1 beat): Shifts measure 0 (downbeat) by one beat.
- **Grabbing the red Playhead marker**: Grab the red pin on the top timeline ruler and drag left/right to scrub.
- **Toolbar move buttons**: Click **`◀ 이동`** / **`이동 ▶`** to nudge left/right, or hold to scroll continuously.
- **Top viewport marker (jog wheel)**: Grab the viewport box and drag left/right for 1:1 continuous waveform scrolling.
- **Mouse wheel**: Zoom in/out centered on the cursor.
- **`Shift + mouse wheel`**: Horizontal scroll.
- **`Alt + mouse wheel`**: Zoom vertical amplitude in/out.
- **Middle mouse button or right-click drag**: Hand-tool panning.
- `Space`: Play / Pause
- `Home`: Move playhead to the very beginning
- **`M`**: Add Marker at current position
- `Ctrl + A`: Select all
- `Ctrl + Z` / `Ctrl + Y`: Undo / Redo
- `Ctrl + X` / `Ctrl + C` / `Ctrl + V`: Cut / Copy / Paste
- `Delete` / `Backspace`: Delete selection
- `Ctrl + O`: Open audio file (WAV, OGG, MP3, FLAC, etc.)
- `Ctrl + S`: Save WAV file (overwrites at the same bit depth if originally WAV; otherwise opens Save As)
- `Ctrl + Shift + S`: Save As (`.wav` extension enforced)
