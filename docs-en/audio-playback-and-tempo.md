[한국어](../docs/audio-playback-and-tempo.md) · [English](audio-playback-and-tempo.md) · [日本語](../docs-ja/audio-playback-and-tempo.md) · [简体中文](../docs-zh-CN/audio-playback-and-tempo.md)

> This is a translation of the Korean document.

# Audio Playback, File I/O & BPM/Offset Estimation

## 1. Playback Accuracy = Offset Accuracy (`playback.rs`)
- **Fractional-position linear interpolation resampling:** When the source sample rate differs from the device sample rate (e.g. a 44.1 kHz file on a Windows default 48 kHz device), audio is played back using **fractional-position (`f64`) linear interpolation**.
  - *Caution:* Previously, `rate_ratio.round()` rounded the ratio to 1, causing playback to run 8.8% faster and higher in pitch.
- **Output latency compensation (`PlayClock`):** `current_sample` is the position the callback will *write next*, so it leads the actually audible position by (buffer + output latency).
  - The UI, markers, and `📍 현재 위치를 0마디로 설정` ("Set Measure 0") all use `PlaybackController::playhead_sample()` (the latency-compensated position computed from `PlayClock`, based on `cpal` `OutputCallbackInfo` timestamps recorded by the callback).
  - Pausing rewinds the playhead to the position that was actually heard.
  - The latency estimate represents the "queued device buffer" length of `cpal` WASAPI. Hardware latency of the device itself (such as Bluetooth) is not included.
  - Because the callback stores the position via `compare_exchange` at the end, if the UI seeks during playback, the UI's seek value wins.

## 2. MP3/OGG Gapless Decoding (`io.rs`)
- Trims encoder delay and padding using Symphonia `FormatOptions { enable_gapless: true }`.
- **Measured result:** When a 1.0-second click WAV was encoded with LAME 192k:
  - Gapless off → click landed at sample 45205 (`+1105` samples ≈ `+25.06ms`)
  - Gapless on → click landed at sample 44100 exactly, with the total length matching the original 88200 samples

## 3. Saving Never Destroys the Original (`file_ops.rs`)
- `Ctrl+S` overwrites the path **only when the file was opened as WAV or already saved as WAV** (`current_wav_format` is `Some`).
- MP3/OGG/FLAC originals and demo tracks are routed to `다른 이름으로 저장` ("Save As", `Ctrl+Shift+S`), defaulting to `<original_name>.wav`.
- The saved bit depth follows the format of the opened WAV (16/24/32-bit int, 32-bit float). Non-WAV originals default to 16-bit.
- `🎵 신스 데모 트랙 생성` ("Generate Synth Demo Track") clears `current_filepath` (otherwise `Ctrl+S` would overwrite the previously opened file with the demo).

## 4. Automatic BPM & Offset Estimation + Tap Tempo (`src/audio/tempo.rs`, second row of the BPM bar)
### Estimation Pipeline
1. From 1 ms block energy (full-band + ≤150 Hz low-band), take the logarithmic rise from "preceding 10 ms → following 2 ms" (knee = 10% of the ±0.5 s average volume) as the onset, choosing the larger of the two bands.
2. Autocorrelation of 5 ms downsampled onsets (70–280 BPM, with a weak prior centered at 140 BPM).
3. Refine across ±2% in 0.01 BPM steps by measuring "how tightly onsets stack onto a single phase when folded by the beat period".
4. Determine the tempo multiple (octave/halving/doubling).
5. Fold the 1 ms onsets by the final BPM to compute phase (beat position) → the first beat exceeding half the median per-beat onset strength = offset.

### Correction Rules & Tempo-Multiple Division of Labor
- If within `0.05` of an integer BPM, snap to the integer. Any edit that changes audio length (`source_len` mismatch) discards the result.
- **Tempo multiple is not decided from audio alone.** If a tap BPM (4+ taps) exists, pick the closest multiple; otherwise fold into the `105–210 BPM` range. Manual `×2`/`÷2` is the exception (recomputes offset). Tap handles approximate BPM & tempo multiple, while auto-estimation handles fine BPM & offset.
- Downbeat (first beat of a measure) is not estimated → shift beat-by-beat with the `오프셋 −1박` / `+1박` ("Offset −1 beat / +1 beat") buttons.

### Tap Tempo (`TapTempo`)
- Works via the `T` key (when the BPM grid is enabled) or the `👆 탭` ("Tap") button.
- Computes BPM from the least-squares slope of tap timestamps so a single sloppy tap causes less jitter.
- Resets after a 2-second pause; keeps the most recent 32 taps.
- `egui` input is per-frame, introducing up to one frame (`≈16ms`) of jitter per tap, which is averaged out by regression.

### Measured Performance & Limitations
- Measured on synthetic audio (`cargo test`): across click tracks and drum loops (kick on beats 1 & 3 + off-beat, snare on beats 2 & 4, 16th-note hi-hats, bass drone + noise), BPM error is `±0.02` and offset error is `±3ms` (mostly `1–1.5ms`).
- Analyzing a 3-minute song takes `0.64s` in debug / `0.12s` in release (executed synchronously on the UI thread).
- **Caveat:** Not yet validated against real-world songs.

### Dead Ends (Failed Auto Tempo-Multiple Heuristics)
- **Log-ratio onset + summed bands:** Kick scored in both bands, getting 2× the snare's score → alternating kick/snare looked like a 2-beat period, misclassifying half tempo (`174→87`, `151.5→75.75`, `200→100`, `140→70`).
- **Log-ratio (global floor) + max across bands:** When the background is silent, quiet hi-hats become as loud as kicks, turning 8th-note hi-hats into beats (`128→256`).
- **Linear energy rise / surrounding volume:** Low-band kicks overwhelm everything and the snare nearly disappears.
- **"Midpoint strength ≥ 50% of beat strength → ×2" / "large even/odd beat strength difference → ÷2":** The kick/snare strength ratio (`≈0.5`) overlapped with the hi-hat/beat strength ratio (half-tempo `0.45–0.54` vs normal `0.24–0.49`), making separation impossible under any threshold. `140 BPM` even dropped down to `70`.
