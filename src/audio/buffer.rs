use std::ops::Range;
use std::sync::atomic::{AtomicU64, Ordering};

static BUFFER_REVISION: AtomicU64 = AtomicU64::new(1);

fn next_revision() -> u64 {
    BUFFER_REVISION.fetch_add(1, Ordering::Relaxed)
}

#[derive(Clone, Debug)]
pub struct PeakSample {
    pub min: f32,
    pub max: f32,
    pub rms: f32,
}

#[derive(Clone, Debug)]
pub struct MipmapLevel {
    pub block_size: usize,
    /// Channel-indexed peaks: channels[ch][block_idx]
    pub peaks: Vec<Vec<PeakSample>>,
}

#[derive(Clone, Debug)]
pub struct AudioBuffer {
    pub sample_rate: u32,
    /// channels[channel_index][sample_index] in range -1.0 ..= 1.0
    pub channels: Vec<Vec<f32>>,
    pub mipmaps: Vec<MipmapLevel>,
    /// 버퍼 내용이 바뀔 때마다 고유하게 증가하는 개정 번호 (파형 피크 캐시 무효화용).
    pub revision: u64,
}

impl AudioBuffer {
    pub const MIPMAP_FACTORS: &'static [usize] = &[64, 256, 1024, 4096];

    pub fn new(sample_rate: u32, channels: Vec<Vec<f32>>) -> Self {
        let mut buffer = Self {
            sample_rate,
            channels,
            mipmaps: Vec::new(),
            revision: next_revision(),
        };
        buffer.rebuild_mipmaps();
        buffer
    }

    pub fn empty(sample_rate: u32, num_channels: usize) -> Self {
        let channels = (0..num_channels).map(|_| Vec::new()).collect();
        Self {
            sample_rate,
            channels,
            mipmaps: Vec::new(),
            revision: next_revision(),
        }
    }

    pub fn num_channels(&self) -> usize {
        self.channels.len()
    }

    pub fn num_samples(&self) -> usize {
        self.channels.first().map(|ch| ch.len()).unwrap_or(0)
    }

    pub fn duration_seconds(&self) -> f32 {
        if self.sample_rate == 0 {
            0.0
        } else {
            self.num_samples() as f32 / self.sample_rate as f32
        }
    }

    pub fn sample_to_time(&self, sample: usize) -> f32 {
        if self.sample_rate == 0 {
            0.0
        } else {
            sample as f32 / self.sample_rate as f32
        }
    }

    pub fn time_to_sample(&self, time: f32) -> usize {
        if !time.is_finite() || time <= 0.0 {
            0
        } else {
            let max = self.num_samples();
            ((time as f64 * self.sample_rate as f64).min(max as f64)) as usize
        }
    }

    pub fn rebuild_mipmaps(&mut self) {
        self.revision = next_revision();
        self.mipmaps.clear();
        let num_ch = self.num_channels();
        if num_ch == 0 || self.num_samples() == 0 {
            return;
        }

        // Level 0 scans raw samples once; higher levels aggregate the previous level
        // with exact sample-count weighting for the trailing partial block.
        let mut prev_factor: usize = 1;
        for (level_idx, &factor) in Self::MIPMAP_FACTORS.iter().enumerate() {
            let mut ch_peaks = Vec::with_capacity(num_ch);
            if level_idx == 0 {
                for ch in &self.channels {
                    let chunks = ch.chunks(factor);
                    let mut peaks = Vec::with_capacity(chunks.len());
                    for chunk in chunks {
                        let mut min = 0.0f32;
                        let mut max = 0.0f32;
                        let mut sum_sq = 0.0f64;
                        for &s in chunk {
                            if !s.is_finite() {
                                continue;
                            }
                            if s < min { min = s; }
                            if s > max { max = s; }
                            let sf = s as f64;
                            sum_sq += sf * sf;
                        }
                        let rms = (sum_sq / chunk.len() as f64).sqrt() as f32;
                        peaks.push(PeakSample { min, max, rms });
                    }
                    ch_peaks.push(peaks);
                }
            } else {
                let ratio = factor / prev_factor;
                let prev_peaks = &self.mipmaps[level_idx - 1].peaks;
                for (ch_idx, prev_ch) in prev_peaks.iter().enumerate() {
                    let ch_len = self.channels[ch_idx].len();
                    let n_blocks = ch_len.div_ceil(factor);
                    let mut peaks = Vec::with_capacity(n_blocks);
                    for (out_idx, chunk) in prev_ch.chunks(ratio).enumerate() {
                        let mut min = 0.0f32;
                        let mut max = 0.0f32;
                        let mut weighted_sq = 0.0f64;
                        let mut total_count: usize = 0;
                        let base_prev_idx = out_idx * ratio;
                        for (j, p) in chunk.iter().enumerate() {
                            if p.min < min { min = p.min; }
                            if p.max > max { max = p.max; }
                            let sample_start = (base_prev_idx + j) * prev_factor;
                            let count = ch_len.saturating_sub(sample_start).min(prev_factor);
                            let r = p.rms as f64;
                            weighted_sq += r * r * count as f64;
                            total_count += count;
                        }
                        let rms = if total_count > 0 {
                            (weighted_sq / total_count as f64).sqrt() as f32
                        } else {
                            0.0
                        };
                        peaks.push(PeakSample { min, max, rms });
                    }
                    ch_peaks.push(peaks);
                }
            }
            self.mipmaps.push(MipmapLevel {
                block_size: factor,
                peaks: ch_peaks,
            });
            prev_factor = factor;
        }
    }

    /// Query min/max/rms peaks across a range of samples for a given pixel width.
    /// Chooses the optimal mipmap level to achieve O(pixel_width) drawing speed.
    #[cfg(test)]
    pub fn get_peaks(
        &self,
        channel: usize,
        start_sample: usize,
        end_sample: usize,
        target_buckets: usize,
    ) -> Vec<PeakSample> {
        let mut out = Vec::new();
        self.fill_peaks_into(channel, start_sample, end_sample, target_buckets, &mut out);
        out
    }

    /// Reuses `out`'s heap capacity to avoid per-frame allocations when querying peaks.
    /// Uses `f64` bucket indexing so files larger than 16M samples keep exact alignment.
    pub fn fill_peaks_into(
        &self,
        channel: usize,
        start_sample: usize,
        end_sample: usize,
        target_buckets: usize,
        out: &mut Vec<PeakSample>,
    ) {
        out.clear();
        let ch_data = match self.channels.get(channel) {
            Some(c) => c,
            None => return,
        };

        if target_buckets == 0 || start_sample >= end_sample || start_sample >= ch_data.len() {
            return;
        }
        let end_sample = end_sample.min(ch_data.len());
        let span = end_sample - start_sample;
        let samples_per_bucket = span as f64 / target_buckets as f64;

        out.reserve(target_buckets);

        // Find appropriate mipmap level if sample density is high
        let best_level = self.mipmaps.iter().rev().find(|m| {
            (m.block_size as f64) <= samples_per_bucket * 0.75
                && m.peaks.get(channel).is_some_and(|p| !p.is_empty())
        });

        if let Some(level) = best_level {
            let ch_peaks = &level.peaks[channel];
            let b_size = level.block_size;
            for i in 0..target_buckets {
                let bucket_start = start_sample + ((i as f64 * samples_per_bucket) as usize);
                let bucket_end = (start_sample + (((i + 1) as f64 * samples_per_bucket) as usize)).min(end_sample);
                if bucket_start >= bucket_end {
                    continue;
                }

                let b_start_idx = (bucket_start / b_size).min(ch_peaks.len());
                let b_end_idx = bucket_end.div_ceil(b_size).min(ch_peaks.len());
                if b_start_idx >= b_end_idx {
                    continue;
                }

                let mut min = 0.0f32;
                let mut max = 0.0f32;
                let mut rms_sum = 0.0f32;
                let mut count = 0;

                for p in &ch_peaks[b_start_idx..b_end_idx] {
                    if p.min < min { min = p.min; }
                    if p.max > max { max = p.max; }
                    rms_sum += p.rms * p.rms;
                    count += 1;
                }

                let rms = if count > 0 { (rms_sum / count as f32).sqrt() } else { 0.0 };
                out.push(PeakSample { min, max, rms });
            }
        } else {
            // Direct sample scan for zoomed-in view
            for i in 0..target_buckets {
                let bucket_start = start_sample + ((i as f64 * samples_per_bucket) as usize);
                let bucket_end = (start_sample + (((i + 1) as f64 * samples_per_bucket) as usize)).min(end_sample);
                if bucket_start >= bucket_end {
                    continue;
                }
                let slice = &ch_data[bucket_start..bucket_end];
                let mut min = 0.0f32;
                let mut max = 0.0f32;
                let mut sum_sq = 0.0f32;
                for &s in slice {
                    if s < min { min = s; }
                    if s > max { max = s; }
                    sum_sq += s * s;
                }
                let rms = (sum_sq / slice.len() as f32).sqrt();
                out.push(PeakSample { min, max, rms });
            }
        }
    }

    // --- Audio Editing Operations ---

    pub fn copy_range(&self, range: Range<usize>) -> AudioBuffer {
        let total = self.num_samples();
        let start = range.start.min(total);
        let end = range.end.min(total);
        if start >= end {
            return Self::empty(self.sample_rate, self.num_channels());
        }

        let mut channels = Vec::with_capacity(self.num_channels());
        for ch in &self.channels {
            channels.push(ch[start..end].to_vec());
        }

        Self::new(self.sample_rate, channels)
    }

    pub fn delete_range(&mut self, range: Range<usize>) {
        let total = self.num_samples();
        let start = range.start.min(total);
        let end = range.end.min(total);
        if start >= end {
            return;
        }

        for ch in &mut self.channels {
            ch.drain(start..end);
        }
        self.rebuild_mipmaps();
    }

    pub fn cut_range(&mut self, range: Range<usize>) -> AudioBuffer {
        let copied = self.copy_range(range.clone());
        self.delete_range(range);
        copied
    }

    pub fn paste_at(&mut self, position: usize, clip: &AudioBuffer) {
        if clip.num_samples() == 0 || self.num_channels() == 0 {
            return;
        }
        let pos = position.min(self.num_samples());
        for ch_idx in 0..self.num_channels() {
            let clip_ch = clip.channels.get(ch_idx).or_else(|| clip.channels.first());
            if let Some(src) = clip_ch {
                self.channels[ch_idx].splice(pos..pos, src.iter().copied());
            }
        }
        self.rebuild_mipmaps();
    }

    pub fn silence_range(&mut self, range: Range<usize>) {
        let total = self.num_samples();
        let start = range.start.min(total);
        let end = range.end.min(total);
        if start >= end {
            return;
        }

        for ch in &mut self.channels {
            for s in &mut ch[start..end] {
                *s = 0.0;
            }
        }
        self.rebuild_mipmaps();
    }

    pub fn insert_silence(&mut self, position: usize, count_samples: usize) {
        if count_samples == 0 || self.num_channels() == 0 {
            return;
        }
        let pos = position.min(self.num_samples());
        for ch in &mut self.channels {
            ch.splice(pos..pos, std::iter::repeat_n(0.0f32, count_samples));
        }
        self.rebuild_mipmaps();
    }

    pub fn apply_gain_range(&mut self, range: Range<usize>, gain_linear: f32) {
        if !gain_linear.is_finite() {
            return;
        }
        let total = self.num_samples();
        let start = range.start.min(total);
        let end = range.end.min(total);
        if start >= end {
            return;
        }

        for ch in &mut self.channels {
            for s in &mut ch[start..end] {
                *s = (*s * gain_linear).clamp(-1.0, 1.0);
            }
        }
        self.rebuild_mipmaps();
    }

    pub fn normalize_range(&mut self, range: Range<usize>, target_peak_linear: f32) {
        if !target_peak_linear.is_finite() || target_peak_linear < 0.0 {
            return;
        }
        let total = self.num_samples();
        let start = range.start.min(total);
        let end = range.end.min(total);
        if start >= end {
            return;
        }

        let mut max_abs = 0.0f32;
        for ch in &self.channels {
            for &s in &ch[start..end] {
                let abs = s.abs();
                if abs > max_abs {
                    max_abs = abs;
                }
            }
        }

        if max_abs > 0.00001 {
            let multiplier = target_peak_linear / max_abs;
            self.apply_gain_range(start..end, multiplier);
        }
    }

    pub fn fade(&mut self, range: Range<usize>, fade_in: bool) {
        let total = self.num_samples();
        let start = range.start.min(total);
        let end = range.end.min(total);
        if start >= end {
            return;
        }
        let len = (end - start) as f32;

        for ch in &mut self.channels {
            for (idx, s) in ch[start..end].iter_mut().enumerate() {
                let factor = if fade_in {
                    idx as f32 / len
                } else {
                    1.0 - (idx as f32 / len)
                };
                *s *= factor;
            }
        }
        self.rebuild_mipmaps();
    }

    /// Generates a rich demo track: Stereophonic electronic synth arpeggio + pad + beats
    pub fn generate_demo_track(sample_rate: u32, duration_secs: f32) -> Self {
        if sample_rate == 0 || !duration_secs.is_finite() || duration_secs <= 0.0 {
            return Self::empty(sample_rate, 2);
        }
        const MAX_DEMO_SAMPLES: usize = 64 * 1024 * 1024;
        let total_samples = ((sample_rate as f64 * duration_secs as f64).min(MAX_DEMO_SAMPLES as f64)) as usize;
        let mut left = Vec::with_capacity(total_samples);
        let mut right = Vec::with_capacity(total_samples);

        // Chord frequencies (C-minor: C4, Eb4, G4, Bb4)
        let chord = [261.63, 311.13, 392.00, 466.16, 523.25];
        let bpm = 128.0;
        let samples_per_beat = ((sample_rate as f32 * (60.0 / bpm)) as usize).max(1);
        let step_samples = (samples_per_beat / 4).max(1); // 16th notes

        for i in 0..total_samples {
            let t = i as f32 / sample_rate as f32;
            let step = (i / step_samples) % chord.len();
            let note_freq = chord[step];
            let note_t = (i % step_samples) as f32 / sample_rate as f32;

            // Pluck envelope
            let env = (-note_t * 12.0).exp();

            // Synth tone with panning
            let pan = (t * 1.5).sin();
            let left_pan = (1.0 - pan) * 0.5;
            let right_pan = (1.0 + pan) * 0.5;

            let synth = (note_freq * t * 2.0 * std::f32::consts::PI).sin() * env * 0.35;
            // Pad base note
            let pad = (130.81 * t * 2.0 * std::f32::consts::PI).sin() * 0.15;

            // Kick drum on beats
            let beat_idx = i % samples_per_beat;
            let kick_t = beat_idx as f32 / sample_rate as f32;
            let kick_env = (-kick_t * 25.0).exp();
            let kick_freq = 150.0 * (-kick_t * 30.0).exp() + 45.0;
            let kick = (kick_freq * kick_t * 2.0 * std::f32::consts::PI).sin() * kick_env * 0.45;

            let l_sample = (synth * left_pan + pad * 0.8 + kick).clamp(-1.0, 1.0);
            let r_sample = (synth * right_pan + pad * 0.8 + kick).clamp(-1.0, 1.0);

            left.push(l_sample);
            right.push(r_sample);
        }

        Self::new(sample_rate, vec![left, right])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hierarchical_mipmaps_match_direct_rms_with_partial_tail() {
        // Non-multiple of 4096 so every mipmap level has a partial tail block.
        let samples: Vec<f32> = (0..5003).map(|i| ((i as f32) * 0.031).sin() * 0.8).collect();
        let buf = AudioBuffer::new(44100, vec![samples.clone()]);
        assert_eq!(buf.mipmaps.len(), AudioBuffer::MIPMAP_FACTORS.len());

        for level in &buf.mipmaps {
            let expected_blocks = samples.len().div_ceil(level.block_size);
            assert_eq!(level.peaks[0].len(), expected_blocks);
            for (b_idx, chunk) in samples.chunks(level.block_size).enumerate() {
                let mut min = 0.0f32;
                let mut max = 0.0f32;
                let mut sum_sq = 0.0f64;
                for &s in chunk {
                    min = min.min(s);
                    max = max.max(s);
                    sum_sq += (s as f64) * (s as f64);
                }
                let rms = (sum_sq / chunk.len() as f64).sqrt() as f32;
                let p = &level.peaks[0][b_idx];
                assert!((p.min - min).abs() < 1e-6);
                assert!((p.max - max).abs() < 1e-6);
                assert!((p.rms - rms).abs() < 1e-5, "block_size={} idx={}: {} vs {}", level.block_size, b_idx, p.rms, rms);
            }
        }
    }

    #[test]
    fn guards_non_finite_and_zero_rate_inputs() {
        let mut buf = AudioBuffer::new(44100, vec![vec![0.5, f32::NAN, -0.5]]);
        assert_eq!(buf.time_to_sample(f32::NAN), 0);
        assert_eq!(buf.time_to_sample(-1.0), 0);
        assert_eq!(buf.time_to_sample(f32::INFINITY), 0);
        assert_eq!(buf.time_to_sample(10.0), 3);

        buf.normalize_range(0..3, f32::NAN);
        buf.normalize_range(0..3, f32::INFINITY);
        buf.normalize_range(0..3, -1.0);
        assert_eq!(buf.channels[0][0], 0.5);

        assert!(buf.mipmaps[0].peaks[0][0].rms.is_finite());

        assert_eq!(AudioBuffer::generate_demo_track(0, 1.0).num_samples(), 0);
        assert_eq!(AudioBuffer::generate_demo_track(44100, f32::NAN).num_samples(), 0);
        assert_eq!(AudioBuffer::generate_demo_track(44100, 0.0).num_samples(), 0);
        assert_eq!(AudioBuffer::generate_demo_track(44100, -2.0).num_samples(), 0);
    }

    #[test]
    fn revision_advances_on_mutation_and_fill_peaks_reuses_buffer() {
        let mut buf = AudioBuffer::new(44100, vec![vec![0.25; 1024]]);
        let r0 = buf.revision;
        buf.apply_gain_range(0..512, 2.0);
        assert_ne!(buf.revision, r0);

        let expected = buf.get_peaks(0, 0, 1024, 32);
        let mut reused = Vec::with_capacity(64);
        buf.fill_peaks_into(0, 0, 1024, 32, &mut reused);
        assert_eq!(reused.len(), expected.len());
        assert!(reused.capacity() >= 64);
        for (a, b) in reused.iter().zip(&expected) {
            assert!((a.min - b.min).abs() < 1e-6);
            assert!((a.max - b.max).abs() < 1e-6);
            assert!((a.rms - b.rms).abs() < 1e-6);
        }
    }
}
