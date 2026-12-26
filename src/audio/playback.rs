use std::ops::Range;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, RwLock};
use std::time::{Duration, Instant};
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{SampleFormat, Stream};

use super::buffer::AudioBuffer;

/// Written by the audio callback: when the first frame of its latest buffer reaches
/// the speakers. `current_sample` is where the *next* buffer starts (ahead of what
/// is heard by one buffer + output latency); this lets the UI show the heard position.
#[derive(Clone, Copy, Debug)]
struct PlayClock {
    /// Source position (fractional samples) of the first frame of the latest buffer.
    start_sample: f64,
    /// Estimated wall-clock time that frame is heard.
    plays_at: Instant,
    /// Value stored into `current_sample` at the end of that callback.
    end_sample: usize,
    src_rate: u32,
    /// Loop wrap inside that buffer: (loop_end, loop_start).
    wrap: Option<(usize, usize)>,
    /// First buffer after a seek / resume: nothing before it was audible.
    fresh: bool,
}

#[derive(Clone)]
pub struct PlaybackController {
    pub current_sample: Arc<AtomicUsize>,
    pub is_playing: Arc<AtomicBool>,
    pub is_looping: Arc<AtomicBool>,
    pub loop_range: Arc<RwLock<Option<Range<usize>>>>,
    pub meter_l: Arc<AtomicU32>,
    pub meter_r: Arc<AtomicU32>,
    pub master_volume: Arc<AtomicU32>,
    pub buffer: Arc<RwLock<AudioBuffer>>,
    clock: Arc<Mutex<Option<PlayClock>>>,
}

impl PlaybackController {
    pub fn new(initial_buffer: AudioBuffer) -> Self {
        Self {
            current_sample: Arc::new(AtomicUsize::new(0)),
            is_playing: Arc::new(AtomicBool::new(false)),
            is_looping: Arc::new(AtomicBool::new(false)),
            loop_range: Arc::new(RwLock::new(None)),
            meter_l: Arc::new(AtomicU32::new(0)),
            meter_r: Arc::new(AtomicU32::new(0)),
            master_volume: Arc::new(AtomicU32::new(1.0f32.to_bits())),
            buffer: Arc::new(RwLock::new(initial_buffer)),
            clock: Arc::new(Mutex::new(None)),
        }
    }

    pub fn play(&self) {
        self.is_playing.store(true, Ordering::SeqCst);
    }

    /// Pauses and parks the playhead where playback was actually heard.
    pub fn pause(&self) {
        let heard = self.playhead_sample();
        self.is_playing.store(false, Ordering::SeqCst);
        self.current_sample.store(heard, Ordering::SeqCst);
    }

    pub fn stop(&self) {
        self.is_playing.store(false, Ordering::SeqCst);
        let loop_start = self.loop_range.read().ok().and_then(|r| r.as_ref().map(|x| x.start));
        self.current_sample.store(loop_start.unwrap_or(0), Ordering::SeqCst);
    }

    pub fn toggle_play(&self) {
        if self.is_playing.load(Ordering::SeqCst) {
            self.pause();
        } else {
            self.play();
        }
    }

    /// Playhead position the user is hearing right now (output latency compensated).
    /// Equals `current_sample` while paused. Use this for display, markers and offsets.
    pub fn playhead_sample(&self) -> usize {
        let cur = self.current_sample.load(Ordering::SeqCst);
        if !self.is_playing.load(Ordering::SeqCst) {
            return cur;
        }
        let Some(clock) = self.clock.lock().ok().and_then(|c| *c) else {
            return cur;
        };
        // Seeked since the last callback: the clock describes old audio.
        if clock.end_sample != cur || clock.src_rate == 0 {
            return cur;
        }

        let now = Instant::now();
        let elapsed = match now.checked_duration_since(clock.plays_at) {
            Some(d) => d.as_secs_f64(),
            None => -clock.plays_at.duration_since(now).as_secs_f64(),
        };
        let heard = clock.start_sample + elapsed * clock.src_rate as f64;
        if !heard.is_finite() {
            return cur;
        }
        let heard = if clock.fresh {
            heard.max(clock.start_sample)
        } else {
            heard
        };
        let heard = heard.max(0.0) as usize;

        match clock.wrap {
            Some((loop_end, loop_start)) if heard >= loop_end => (heard - loop_end + loop_start).min(cur),
            Some(_) => heard,
            None => heard.min(cur),
        }
    }

    pub fn seek(&self, sample: usize) {
        let max_samples = self.buffer.read().map(|b| b.num_samples()).unwrap_or(0);
        let clamped = sample.min(max_samples);
        self.current_sample.store(clamped, Ordering::SeqCst);
    }

    pub fn set_loop_range(&self, range: Option<Range<usize>>) {
        if let Ok(mut r) = self.loop_range.write() {
            *r = range;
        }
    }

    pub fn set_looping(&self, looping: bool) {
        self.is_looping.store(looping, Ordering::SeqCst);
    }

    pub fn get_peaks(&self) -> (f32, f32) {
        let l = f32::from_bits(self.meter_l.load(Ordering::Relaxed));
        let r = f32::from_bits(self.meter_r.load(Ordering::Relaxed));
        (l, r)
    }

    pub fn set_volume(&self, vol: f32) {
        if !vol.is_finite() {
            return;
        }
        self.master_volume.store(vol.clamp(0.0, 2.0).to_bits(), Ordering::Relaxed);
    }

    pub fn get_volume(&self) -> f32 {
        f32::from_bits(self.master_volume.load(Ordering::Relaxed))
    }

    pub fn replace_buffer(&self, new_buf: AudioBuffer) {
        if let Ok(mut buf_guard) = self.buffer.write() {
            *buf_guard = new_buf;
            self.current_sample.store(0, Ordering::SeqCst);
        }
    }
}

pub struct AudioPlaybackEngine {
    pub controller: PlaybackController,
    _stream: Stream,
}

impl AudioPlaybackEngine {
    pub fn try_new(initial_buffer: AudioBuffer) -> anyhow::Result<Self> {
        let controller = PlaybackController::new(initial_buffer);
        let host = cpal::default_host();
        let device = host
            .default_output_device()
            .ok_or_else(|| anyhow::anyhow!("No audio output device found"))?;

        let supported_config = device.default_output_config()?;
        let sample_rate = supported_config.sample_rate().0;
        let channels = supported_config.channels();

        let ctrl_clone = controller.clone();
        let mut state = StreamState::default();

        let err_fn = |err| eprintln!("Audio stream error: {}", err);

        let stream = match supported_config.sample_format() {
            SampleFormat::F32 => device.build_output_stream(
                &supported_config.config(),
                move |data: &mut [f32], info: &cpal::OutputCallbackInfo| {
                    let latency = output_latency(info);
                    write_audio_data(data, channels as usize, sample_rate, latency, &ctrl_clone, &mut state);
                },
                err_fn,
                None,
            )?,
            SampleFormat::I16 => {
                let mut temp = Vec::new();
                device.build_output_stream(
                    &supported_config.config(),
                    move |data: &mut [i16], info: &cpal::OutputCallbackInfo| {
                        let latency = output_latency(info);
                        temp.resize(data.len(), 0.0f32);
                        write_audio_data(&mut temp, channels as usize, sample_rate, latency, &ctrl_clone, &mut state);
                        for (out, &sample) in data.iter_mut().zip(temp.iter()) {
                            let s = if sample.is_finite() { sample.clamp(-1.0, 1.0) } else { 0.0 };
                            *out = (s * 32767.0) as i16;
                        }
                    },
                    err_fn,
                    None,
                )?
            }
            SampleFormat::U16 => {
                let mut temp = Vec::new();
                device.build_output_stream(
                    &supported_config.config(),
                    move |data: &mut [u16], info: &cpal::OutputCallbackInfo| {
                        let latency = output_latency(info);
                        temp.resize(data.len(), 0.0f32);
                        write_audio_data(&mut temp, channels as usize, sample_rate, latency, &ctrl_clone, &mut state);
                        for (out, &sample) in data.iter_mut().zip(temp.iter()) {
                            let s = if sample.is_finite() { sample.clamp(-1.0, 1.0) } else { 0.0 };
                            *out = ((s * 0.5 + 0.5) * 65535.0) as u16;
                        }
                    },
                    err_fn,
                    None,
                )?
            }
            _ => return Err(anyhow::anyhow!("Unsupported sample format")),
        };

        stream.play()?;

        Ok(Self {
            controller,
            _stream: stream,
        })
    }
}

/// Per-stream state owned by the audio callback.
#[derive(Default)]
struct StreamState {
    /// Fractional part of the source read position (resampling phase).
    frac: f64,
    /// `current_sample` this callback stored last time; a mismatch means the UI seeked.
    last_pos: usize,
    was_playing: bool,
}

/// Time from this callback until its first frame is played (cpal estimate: queued device buffer).
fn output_latency(info: &cpal::OutputCallbackInfo) -> Duration {
    let ts = info.timestamp();
    ts.playback.duration_since(&ts.callback).unwrap_or_default()
}

/// Linear interpolation between `ch[pos]` and `ch[pos + 1]`.
fn lerp_sample(ch: &[f32], pos: usize, frac: f64) -> f32 {
    let a = ch.get(pos).copied().unwrap_or(0.0);
    let b = ch.get(pos + 1).copied().unwrap_or(a);
    a + (b - a) * frac as f32
}

fn write_audio_data(
    output: &mut [f32],
    device_channels: usize,
    device_sample_rate: u32,
    latency: Duration,
    ctrl: &PlaybackController,
    state: &mut StreamState,
) {
    if !ctrl.is_playing.load(Ordering::Relaxed) {
        output.fill(0.0);
        ctrl.meter_l.store(0.0f32.to_bits(), Ordering::Relaxed);
        ctrl.meter_r.store(0.0f32.to_bits(), Ordering::Relaxed);
        state.was_playing = false;
        return;
    }

    let buf_guard = match ctrl.buffer.read() {
        Ok(g) => g,
        Err(_) => {
            output.fill(0.0);
            return;
        }
    };

    let total_samples = buf_guard.num_samples();
    let src_rate = buf_guard.sample_rate;
    if total_samples == 0
        || src_rate == 0
        || device_channels == 0
        || device_sample_rate == 0
        || buf_guard.channels.is_empty()
    {
        output.fill(0.0);
        return;
    }

    // Source samples to advance per device frame (e.g. 44100 / 48000 = 0.91875).
    let step = src_rate as f64 / device_sample_rate as f64;
    if !step.is_finite() || step <= 0.0 {
        output.fill(0.0);
        return;
    }
    let start_pos = ctrl.current_sample.load(Ordering::Relaxed);
    let fresh = start_pos != state.last_pos || !state.was_playing;
    if fresh {
        state.frac = 0.0;
    }
    let mut pos = start_pos;
    let mut frac = state.frac;
    let start_sample = pos as f64 + frac;
    let mut wrap = None;

    let looping = ctrl.is_looping.load(Ordering::Relaxed);
    let loop_range = ctrl.loop_range.read().ok().and_then(|r| r.clone());

    let (loop_start, loop_end) = match loop_range {
        Some(r) if r.end > r.start => (r.start, r.end.min(total_samples)),
        _ => (0, total_samples),
    };

    let volume = f32::from_bits(ctrl.master_volume.load(Ordering::Relaxed));
    let mut max_l = 0.0f32;
    let mut max_r = 0.0f32;

    let frames = output.len() / device_channels;
    let ch0 = &buf_guard.channels[0];
    let ch1 = if buf_guard.channels.len() > 1 {
        &buf_guard.channels[1]
    } else {
        ch0
    };

    for frame in 0..frames {
        if pos >= total_samples || (looping && pos >= loop_end) {
            if looping {
                wrap.get_or_insert((loop_end, loop_start));
                pos = loop_start;
                frac = 0.0;
            } else {
                ctrl.is_playing.store(false, Ordering::Relaxed);
                pos = 0;
                frac = 0.0;
                // Zero remaining frames
                let rem_idx = frame * device_channels;
                output[rem_idx..].fill(0.0);
                break;
            }
        }

        let l_sample = lerp_sample(ch0, pos, frac) * volume;
        let r_sample = lerp_sample(ch1, pos, frac) * volume;

        if l_sample.abs() > max_l { max_l = l_sample.abs(); }
        if r_sample.abs() > max_r { max_r = r_sample.abs(); }

        let out_idx = frame * device_channels;
        if device_channels >= 2 {
            output[out_idx] = l_sample;
            output[out_idx + 1] = r_sample;
            for extra in 2..device_channels {
                output[out_idx + extra] = 0.0;
            }
        } else if device_channels == 1 {
            output[out_idx] = (l_sample + r_sample) * 0.5;
        }

        // Advance the fractional read position (resampling)
        frac += step;
        let whole = frac.floor();
        if whole.is_finite() && whole >= 0.0 {
            pos = pos.saturating_add(whole as usize);
            frac -= whole;
        } else {
            frac = 0.0;
        }
    }

    // Keep a seek the UI made while this callback was running.
    let stored = ctrl
        .current_sample
        .compare_exchange(start_pos, pos, Ordering::SeqCst, Ordering::SeqCst)
        .is_ok();
    state.frac = frac;
    state.last_pos = pos;
    state.was_playing = true;

    if stored {
        if let Ok(mut clock) = ctrl.clock.try_lock() {
            *clock = Some(PlayClock {
                start_sample,
                plays_at: Instant::now() + latency,
                end_sample: pos,
                src_rate,
                wrap,
                fresh,
            });
        }
    }

    ctrl.meter_l.store(max_l.to_bits(), Ordering::Relaxed);
    ctrl.meter_r.store(max_r.to_bits(), Ordering::Relaxed);
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Runs the callback over `frames` device frames in 512-frame buffers.
    fn render(ctrl: &PlaybackController, device_rate: u32, frames: usize) -> Vec<f32> {
        let mut state = StreamState::default();
        let mut out = Vec::new();
        for _ in 0..frames / 512 {
            let mut buf = vec![0.0f32; 512 * 2];
            write_audio_data(&mut buf, 2, device_rate, Duration::ZERO, ctrl, &mut state);
            out.extend(buf.chunks(2).map(|f| f[0]));
        }
        out
    }

    #[test]
    fn plays_44k1_source_at_real_speed_on_48k_device() {
        let src = AudioBuffer::new(44100, vec![vec![0.0; 44100 * 3]; 2]);
        let ctrl = PlaybackController::new(src);
        ctrl.play();
        render(&ctrl, 48000, 48000 / 512 * 512);
        let advanced = ctrl.current_sample.load(Ordering::SeqCst) as f64;
        let expected = (48000 / 512 * 512) as f64 * 44100.0 / 48000.0;
        assert!((advanced - expected).abs() <= 1.0, "advanced {advanced}, expected {expected}");
    }

    #[test]
    fn interpolates_between_samples() {
        // Ramp 0,1,2,... -> half-rate playback must produce the in-between values.
        let ramp: Vec<f32> = (0..4096).map(|i| i as f32 / 4096.0).collect();
        let ctrl = PlaybackController::new(AudioBuffer::new(24000, vec![ramp.clone(), ramp]));
        ctrl.play();
        let out = render(&ctrl, 48000, 512);
        assert!((out[1] - 0.5 / 4096.0).abs() < 1e-6);
        assert!((out[3] - 1.5 / 4096.0).abs() < 1e-6);
    }

    #[test]
    fn pause_keeps_playhead_and_seek_during_play_wins() {
        let ctrl = PlaybackController::new(AudioBuffer::new(48000, vec![vec![0.0; 48000]; 2]));
        ctrl.play();
        render(&ctrl, 48000, 1024);
        assert!(ctrl.playhead_sample() <= ctrl.current_sample.load(Ordering::SeqCst));
        ctrl.seek(100);
        assert_eq!(ctrl.playhead_sample(), 100);
        ctrl.pause();
        assert_eq!(ctrl.current_sample.load(Ordering::SeqCst), 100);
    }

    #[test]
    fn write_audio_data_guards_zero_channels_and_rate() {
        let ctrl = PlaybackController::new(AudioBuffer::new(48000, vec![vec![0.5; 64]; 2]));
        ctrl.play();
        let mut state = StreamState::default();
        let mut out = vec![1.0f32; 16];
        write_audio_data(&mut out, 0, 48000, Duration::ZERO, &ctrl, &mut state);
        assert!(out.iter().all(|&s| s == 0.0));
        out.fill(1.0);
        write_audio_data(&mut out, 2, 0, Duration::ZERO, &ctrl, &mut state);
        assert!(out.iter().all(|&s| s == 0.0));
    }
}
