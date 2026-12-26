//! BPM / 0-measure offset estimation and tap tempo (rhythm-game charting aid).
//!
//! Auto estimation pipeline:
//! 1. Onset envelope (~1ms blocks): mono + <150Hz low band (kicks). Onset strength at a
//!    block boundary = log rise of mean energy from the 10ms before to the 2ms after it
//!    (knee at 10% of the ±0.5s level), so the peak sits on the attack start.
//! 2. Tempo: autocorrelation of the 5ms max-pooled, local-mean-removed envelope over
//!    the BPM range, with a mild log-normal prior around 140 BPM, parabolic peak fit.
//! 3. Refine: BPM within ±2% in 0.01 steps, scored by how sharply the envelope piles
//!    up when folded modulo the beat period (a wrong BPM smears the pile as it drifts).
//! 4. Octave: the signal alone cannot tell 87 from 174 (kick 1/3 + snare 2/4 repeats every
//!    two beats; snare/kick strength ≈ hat/beat strength). The result is folded into the
//!    octave closest to the tap-tempo BPM if there is one, else into [105, 210) BPM.
//! 5. Phase: fold the 1ms envelope at the final BPM; the pile's peak is the beat phase.
//!    The offset is the first beat whose onset reaches half the median beat onset
//!    (music start). The downbeat (measure start) may still be off by whole beats.

use std::ops::Range;
use std::time::Instant;

use super::buffer::AudioBuffer;

/// Energy window before a block boundary (blocks of ~1ms).
const BEFORE_BLOCKS: usize = 10;
/// Energy window after a block boundary.
const AFTER_BLOCKS: usize = 2;
/// Half width of the local loudness window onsets are normalized by (~0.5s).
const LEVEL_BLOCKS: usize = 500;
/// Log-compression knee as a fraction of the local level.
const LEVEL_KNEE: f64 = 0.1;
/// Max-pool factor for the tempo search envelope (~5ms hop).
const COARSE_POOL: usize = 5;
/// Shortest region worth analysing (seconds).
pub const MIN_ANALYSIS_SEC: f64 = 3.0;

pub const DEFAULT_MIN_BPM: f64 = 70.0;
pub const DEFAULT_MAX_BPM: f64 = 280.0;
/// Without a tap hint, results are folded into [PREFERRED_MIN_BPM, 2 × PREFERRED_MIN_BPM),
/// the octave most rhythm-game songs are charted in.
pub const PREFERRED_MIN_BPM: f64 = 105.0;

#[derive(Clone, Debug, PartialEq)]
pub struct TempoEstimate {
    /// BPM to apply (snapped to an integer when the raw value is within 0.05 of one).
    pub bpm: f64,
    /// Unsnapped estimate.
    pub raw_bpm: f64,
    /// Time of the first beat at the music start (seconds, whole-buffer time).
    pub offset_sec: f64,
}

/// Onset strength envelope of an analysed region.
pub struct OnsetEnvelope {
    env: Vec<f32>,
    block_sec: f64,
    start_sec: f64,
    /// `num_samples()` of the analysed buffer, to detect that it has been edited since.
    pub source_len: usize,
}

impl OnsetEnvelope {
    /// Returns `None` when the region is shorter than [`MIN_ANALYSIS_SEC`].
    pub fn analyze(buf: &AudioBuffer, range: Range<usize>) -> Option<Self> {
        let total = buf.num_samples();
        let start = range.start.min(total);
        let end = range.end.min(total);
        if buf.sample_rate == 0 || buf.num_channels() == 0 || end <= start {
            return None;
        }
        let sr = buf.sample_rate as f64;
        if ((end - start) as f64) < MIN_ANALYSIS_SEC * sr {
            return None;
        }

        let block = ((sr / 1000.0).round() as usize).max(1);
        let n_blocks = (end - start) / block;
        let inv_ch = 1.0 / buf.num_channels() as f32;
        let lp_a = 1.0 - (-2.0 * std::f32::consts::PI * 150.0 / sr as f32).exp();

        // Per-block energy: full band and low band.
        let mut e_full = vec![0.0f64; n_blocks];
        let mut e_low = vec![0.0f64; n_blocks];
        let mut lp = 0.0f32;
        for b in 0..n_blocks {
            let (mut full, mut low) = (0.0f64, 0.0f64);
            for i in start + b * block..start + (b + 1) * block {
                let raw = buf.channels.iter().map(|ch| ch[i]).sum::<f32>() * inv_ch;
                let x = if raw.is_finite() { raw } else { 0.0 };
                lp += lp_a * (x - lp);
                full += (x * x) as f64;
                low += (lp * lp) as f64;
            }
            e_full[b] = full;
            e_low[b] = low;
        }

        let mut env = vec![0.0f32; n_blocks];
        for e in [&e_full, &e_low] {
            let mut prefix = vec![0.0f64; n_blocks + 1];
            for b in 0..n_blocks {
                prefix[b + 1] = prefix[b] + e[b];
            }
            // Floor well below the average level so near-silence does not produce onsets.
            let floor = prefix[n_blocks] / n_blocks as f64 * 1e-3 + 1e-12;
            let mean = |a: usize, b: usize| (prefix[b] - prefix[a]) / (b - a) as f64;
            let measurable = n_blocks.saturating_sub(AFTER_BLOCKS);
            for (b, out) in env.iter_mut().enumerate().take(measurable).skip(BEFORE_BLOCKS) {
                let before = mean(b - BEFORE_BLOCKS, b);
                let after = mean(b, b + AFTER_BLOCKS);
                // Log ratio with a floor at a fraction of the local (±0.5s) level, i.e.
                // log(1 + E / k·level) compression: loud attacks score by their log rise,
                // while a quiet hat in a sparse mix stays small instead of rating as high
                // as the kick (which turns 8th-note hats into "beats" and doubles the BPM).
                let level = mean(b.saturating_sub(LEVEL_BLOCKS), (b + LEVEL_BLOCKS).min(n_blocks));
                let knee = level * LEVEL_KNEE + floor;
                let rise = ((after + knee) / (before + knee)).ln() as f32;
                // Max (not sum) of the bands, so a kick (rising in both) does not count
                // double against a snare (full band only) in the beat strengths.
                *out = out.max(rise);
            }
        }

        Some(Self {
            env,
            block_sec: block as f64 / sr,
            start_sec: start as f64 / sr,
            source_len: total,
        })
    }

    /// `octave_hint`: a rough BPM (tap tempo) choosing which octave (×2 / ÷2) to report.
    pub fn estimate(&self, min_bpm: f64, max_bpm: f64, octave_hint: Option<f64>) -> Option<TempoEstimate> {
        let coarse: Vec<f32> = self
            .env
            .chunks(COARSE_POOL)
            .map(|c| c.iter().copied().fold(0.0, f32::max))
            .collect();
        let hop = self.block_sec * COARSE_POOL as f64;
        let bpm0 = autocorr_tempo(&coarse, hop, min_bpm, max_bpm)?;
        if !bpm0.is_finite() || bpm0 <= 0.0 {
            return None;
        }

        // Refine around the autocorrelation estimate.
        let mut best = (bpm0, f64::MIN);
        let mut bpm = bpm0 * 0.98;
        while bpm <= bpm0 * 1.02 {
            let score = fold_contrast(&coarse, hop, 60.0 / bpm);
            if score > best.1 {
                best = (bpm, score);
            }
            bpm += 0.01;
        }

        // Octave (see module docs): nearest to the tap hint, else into the preferred range.
        let raw_bpm = match octave_hint.filter(|h| h.is_finite() && *h > 0.0) {
            Some(hint) => best.0 * 2f64.powi((hint / best.0).log2().round() as i32),
            None => {
                let mut b = best.0;
                while b < PREFERRED_MIN_BPM {
                    b *= 2.0;
                }
                while b >= PREFERRED_MIN_BPM * 2.0 {
                    b /= 2.0;
                }
                b
            }
        };

        let bpm = if (raw_bpm - raw_bpm.round()).abs() < 0.05 {
            raw_bpm.round()
        } else {
            (raw_bpm * 100.0).round() / 100.0
        };
        Some(TempoEstimate {
            bpm,
            raw_bpm,
            offset_sec: self.offset_for(bpm),
        })
    }

    /// First beat (seconds, whole-buffer time) at the music start for a given BPM:
    /// the earliest beat whose onset is at least half the median beat onset.
    pub fn offset_for(&self, bpm: f64) -> f64 {
        if !bpm.is_finite() || bpm <= 0.0 {
            return self.start_sec;
        }
        let period = 60.0 / bpm;
        let mut phase = self.beat_phase(bpm);
        // A beat a hair before the region start (e.g. music starting at exactly 0s).
        if phase > period - 0.003 {
            phase -= period;
        }
        let strengths = self.beat_strengths(phase, period);
        let threshold = median(strengths.clone()) * 0.5;
        let k = strengths.iter().position(|&s| s >= threshold).unwrap_or(0);
        self.start_sec + phase + k as f64 * period
    }

    /// Peak onset within ±3ms of each beat `phase + k * period` (region-relative seconds).
    /// Beats inside the unmeasurable first `BEFORE_BLOCKS` copy the next beat's value.
    fn beat_strengths(&self, phase: f64, period: f64) -> Vec<f32> {
        const TOL: isize = 3;
        let duration = self.env.len() as f64 * self.block_sec;
        let mut out = Vec::new();
        let mut unmeasured = 0usize;
        let mut t = phase;
        while t < duration {
            let c = (t / self.block_sec).round() as isize;
            if c - TOL < BEFORE_BLOCKS as isize {
                unmeasured += 1;
            } else {
                let (a, b) = ((c - TOL) as usize, ((c + TOL + 1) as usize).min(self.env.len()));
                let s = self.env[a..b].iter().copied().fold(0.0f32, f32::max);
                for _ in 0..unmeasured {
                    out.push(s);
                }
                unmeasured = 0;
                out.push(s);
            }
            t += period;
        }
        out
    }

    /// Beat phase in [0, period) relative to the region start: peak of the 1ms envelope
    /// folded modulo the beat period.
    fn beat_phase(&self, bpm: f64) -> f64 {
        let period = 60.0 / bpm;
        let bins = ((period / self.block_sec).round() as usize).max(8);
        let mut fold = vec![0.0f64; bins];
        for (i, &v) in self.env.iter().enumerate() {
            let phase = (i as f64 * self.block_sec) % period;
            fold[((phase / period) * bins as f64) as usize % bins] += v as f64;
        }
        let smooth: Vec<f64> = (0..bins)
            .map(|b| fold[(b + bins - 1) % bins] + 2.0 * fold[b] + fold[(b + 1) % bins])
            .collect();
        let peak = (0..bins).max_by(|&a, &b| smooth[a].total_cmp(&smooth[b])).unwrap_or(0);

        // Parabolic interpolation of the peak bin.
        let (l, c, r) = (smooth[(peak + bins - 1) % bins], smooth[peak], smooth[(peak + 1) % bins]);
        let denom = l - 2.0 * c + r;
        let delta = if denom.abs() > 1e-12 { (0.5 * (l - r) / denom).clamp(-0.5, 0.5) } else { 0.0 };
        ((peak as f64 + delta) / bins as f64 * period).rem_euclid(period)
    }
}

fn median(mut v: Vec<f32>) -> f32 {
    if v.is_empty() {
        return 0.0;
    }
    v.sort_by(f32::total_cmp);
    v[v.len() / 2]
}

/// Autocorrelation tempo (BPM) of an onset envelope sampled every `hop` seconds.
fn autocorr_tempo(env: &[f32], hop: f64, min_bpm: f64, max_bpm: f64) -> Option<f64> {
    if !hop.is_finite() || hop <= 0.0 || !min_bpm.is_finite() || !max_bpm.is_finite() || min_bpm <= 0.0 || max_bpm <= min_bpm {
        return None;
    }
    // Remove the local mean (~1s) so loud sections do not dominate.
    let half = ((0.5 / hop) as usize).max(1);
    let mut prefix = vec![0.0f64; env.len() + 1];
    for (i, &v) in env.iter().enumerate() {
        prefix[i + 1] = prefix[i] + v as f64;
    }
    let c: Vec<f64> = (0..env.len())
        .map(|i| {
            let (a, b) = (i.saturating_sub(half), (i + half + 1).min(env.len()));
            (env[i] as f64 - (prefix[b] - prefix[a]) / (b - a) as f64).max(0.0)
        })
        .collect();

    let lag_min = ((60.0 / max_bpm / hop).floor() as usize).max(2);
    let lag_max = (60.0 / min_bpm / hop).ceil() as usize;
    if lag_max + 2 >= c.len() {
        return None;
    }

    let weighted: Vec<f64> = (lag_min - 1..=lag_max + 1)
        .map(|lag| {
            let r: f64 = c[..c.len() - lag].iter().zip(&c[lag..]).map(|(a, b)| a * b).sum::<f64>()
                / (c.len() - lag) as f64;
            let bpm = 60.0 / (lag as f64 * hop);
            let prior = (-0.5 * (bpm / 140.0).log2().powi(2)).exp();
            r * prior
        })
        .collect();

    // weighted[j] is lag (lag_min - 1 + j); search only inside [lag_min, lag_max].
    let j = (1..weighted.len() - 1).max_by(|&a, &b| weighted[a].total_cmp(&weighted[b]))?;
    if weighted[j] <= 0.0 {
        return None;
    }
    let (l, m, r) = (weighted[j - 1], weighted[j], weighted[j + 1]);
    let denom = l - 2.0 * m + r;
    let delta = if denom.abs() > 1e-12 { (0.5 * (l - r) / denom).clamp(-0.5, 0.5) } else { 0.0 };
    let lag = (lag_min - 1 + j) as f64 + delta;
    Some(60.0 / (lag * hop))
}

/// How sharply `env` piles up when folded modulo `period` (peak / mean of the fold).
fn fold_contrast(env: &[f32], hop: f64, period: f64) -> f64 {
    let bins = ((period / hop).round() as usize).max(8);
    let mut fold = vec![0.0f64; bins];
    for (i, &v) in env.iter().enumerate() {
        let phase = (i as f64 * hop) % period;
        fold[((phase / period) * bins as f64) as usize % bins] += v as f64;
    }
    let mean = fold.iter().sum::<f64>() / bins as f64;
    let peak = (0..bins)
        .map(|b| fold[(b + bins - 1) % bins] + 2.0 * fold[b] + fold[(b + 1) % bins])
        .fold(0.0, f64::max)
        / 4.0;
    if mean > 0.0 { peak / mean } else { 0.0 }
}

/// Tap tempo: BPM from the least-squares slope of tap times (robust to single sloppy taps).
#[derive(Default)]
pub struct TapTempo {
    taps: Vec<Instant>,
}

impl TapTempo {
    /// A pause longer than this starts a new tap series.
    const RESET_GAP_SEC: f64 = 2.0;
    const MAX_TAPS: usize = 32;
    pub const MIN_TAPS: usize = 4;

    pub fn tap(&mut self) {
        self.tap_at(Instant::now());
    }

    fn tap_at(&mut self, t: Instant) {
        if let Some(&last) = self.taps.last() {
            if t.saturating_duration_since(last).as_secs_f64() > Self::RESET_GAP_SEC {
                self.taps.clear();
            }
        }
        self.taps.push(t);
        if self.taps.len() > Self::MAX_TAPS {
            self.taps.remove(0);
        }
    }

    pub fn count(&self) -> usize {
        self.taps.len()
    }

    pub fn bpm(&self) -> Option<f64> {
        if self.taps.len() < Self::MIN_TAPS {
            return None;
        }
        let t0 = self.taps[0];
        let n = self.taps.len() as f64;
        let ts: Vec<f64> = self.taps.iter().map(|t| t.duration_since(t0).as_secs_f64()).collect();
        let mean_i = (n - 1.0) / 2.0;
        let mean_t = ts.iter().sum::<f64>() / n;
        let (mut num, mut den) = (0.0, 0.0);
        for (i, t) in ts.iter().enumerate() {
            let di = i as f64 - mean_i;
            num += di * (t - mean_t);
            den += di * di;
        }
        let interval = num / den;
        (den > 0.0 && interval.is_finite() && interval > 0.0).then(|| 60.0 / interval)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    /// Kick-like bursts on every beat starting at `offset`, quieter hats on the off-beats.
    fn click_track(bpm: f64, offset: f64, secs: f64, sr: u32) -> AudioBuffer {
        let n = (secs * sr as f64) as usize;
        let period = 60.0 / bpm;
        let mut ch = vec![0.0f32; n];
        let mut add_burst = |t: f64, freq: f32, amp: f32, decay: f32| {
            let s0 = (t * sr as f64).round() as usize;
            for k in 0..(sr as usize / 10) {
                if s0 + k >= n {
                    break;
                }
                let tt = k as f32 / sr as f32;
                ch[s0 + k] += (2.0 * std::f32::consts::PI * freq * tt).sin() * amp * (-tt * decay).exp();
            }
        };
        let mut t = offset;
        while t < secs {
            add_burst(t, 60.0, 0.8, 30.0);
            add_burst(t + period / 2.0, 7000.0, 0.15, 80.0);
            t += period;
        }
        AudioBuffer::new(sr, vec![ch.clone(), ch])
    }

    /// Drum loop over a bass drone + noise: kick on 1 and 3 plus the "and" of 2,
    /// snare on 2 and 4, 16th hats. The kick/snare alternation is the classic half-tempo trap.
    fn drum_loop(bpm: f64, offset: f64, secs: f64, sr: u32) -> AudioBuffer {
        let n = (secs * sr as f64) as usize;
        let period = 60.0 / bpm;
        let mut rng = 0x1234_5678u32;
        let mut noise = move || {
            rng ^= rng << 13;
            rng ^= rng >> 17;
            rng ^= rng << 5;
            rng as f32 / u32::MAX as f32 * 2.0 - 1.0
        };
        let mut ch: Vec<f32> = (0..n)
            .map(|i| (2.0 * std::f32::consts::PI * 55.0 * i as f32 / sr as f32).sin() * 0.15 + noise() * 0.01)
            .collect();
        // (time, tone Hz, amplitude, decay /s, noise mix)
        let mut hit = |t: f64, freq: f32, amp: f32, decay: f32, mix: f32| {
            let s0 = (t * sr as f64).round() as usize;
            for k in 0..(sr as usize / 8).min(n.saturating_sub(s0)) {
                let tt = k as f32 / sr as f32;
                let tone = (2.0 * std::f32::consts::PI * freq * tt).sin();
                ch[s0 + k] += (tone * (1.0 - mix) + noise() * mix) * amp * (-tt * decay).exp();
            }
        };
        let mut t = offset;
        let mut beat = 0;
        while t < secs {
            match beat % 4 {
                0 | 2 => hit(t, 55.0, 0.9, 25.0, 0.05),
                _ => hit(t, 200.0, 0.5, 20.0, 0.7),
            }
            if beat % 4 == 1 {
                hit(t + period / 2.0, 55.0, 0.6, 25.0, 0.05);
            }
            for q in 0..4 {
                hit(t + period * q as f64 / 4.0, 8000.0, if q == 0 { 0.12 } else { 0.07 }, 90.0, 0.9);
            }
            t += period;
            beat += 1;
        }
        AudioBuffer::new(sr, vec![ch.clone(), ch])
    }

    fn check(buf: &AudioBuffer, hint: Option<f64>, bpm: f64, offset: f64) {
        let env = OnsetEnvelope::analyze(buf, 0..buf.num_samples()).unwrap();
        let est = env.estimate(DEFAULT_MIN_BPM, DEFAULT_MAX_BPM, hint).unwrap();
        assert!((est.bpm - bpm).abs() < 0.02, "bpm {bpm}: got {:?}", est);
        assert!((est.offset_sec - offset).abs() < 0.003, "offset {offset}: got {:?}", est);
    }

    #[test]
    fn finds_bpm_and_offset_of_clicks() {
        for (bpm, offset) in [(174.0, 0.3127), (128.0, 1.05), (151.5, 0.48)] {
            check(&click_track(bpm, offset, 30.0, 44100), None, bpm, offset);
        }
    }

    #[test]
    fn finds_bpm_and_offset_of_drum_loops() {
        for (bpm, offset) in [(174.0, 0.3127), (128.0, 1.05), (151.5, 0.48), (200.0, 0.2), (140.0, 2.37)] {
            check(&drum_loop(bpm, offset, 40.0, 44100), None, bpm, offset);
        }
    }

    #[test]
    fn octave_follows_tap_hint_else_preferred_range() {
        let slow = drum_loop(95.0, 0.71, 40.0, 44100);
        // No hint: folded into [105, 210).
        check(&slow, None, 190.0, 0.71);
        // A rough tap (here 97) picks the octave; the precise BPM still comes from the audio.
        check(&slow, Some(97.0), 95.0, 0.71);
        check(&drum_loop(174.0, 0.3127, 40.0, 44100), Some(84.0), 87.0, 0.3127);
    }

    #[test]
    fn demo_track_is_128_bpm() {
        let buf = AudioBuffer::generate_demo_track(44100, 15.0);
        let env = OnsetEnvelope::analyze(&buf, 0..buf.num_samples()).unwrap();
        let est = env.estimate(DEFAULT_MIN_BPM, DEFAULT_MAX_BPM, None).unwrap();
        assert_eq!(est.bpm, 128.0, "{:?}", est);
        assert!(est.offset_sec.abs() < 0.003, "{:?}", est);
    }

    #[test]
    fn too_short_region_is_rejected() {
        let buf = click_track(120.0, 0.0, 2.0, 44100);
        assert!(OnsetEnvelope::analyze(&buf, 0..buf.num_samples()).is_none());
    }

    #[test]
    fn offset_for_guards_non_finite_and_zero_bpm() {
        let buf = click_track(120.0, 0.0, 5.0, 44100);
        let env = OnsetEnvelope::analyze(&buf, 0..buf.num_samples()).unwrap();
        assert_eq!(env.offset_for(0.0), 0.0);
        assert_eq!(env.offset_for(-120.0), 0.0);
        assert_eq!(env.offset_for(f64::NAN), 0.0);
        assert_eq!(env.offset_for(f64::INFINITY), 0.0);
    }

    #[test]
    fn estimate_guards_invalid_bounds_and_non_finite_samples() {
        let mut buf = click_track(120.0, 0.0, 5.0, 44100);
        buf.channels[0][100] = f32::NAN;
        buf.channels[0][200] = f32::INFINITY;
        let env = OnsetEnvelope::analyze(&buf, 0..buf.num_samples()).unwrap();
        assert!(env.estimate(0.0, 200.0, None).is_none());
        assert!(env.estimate(200.0, 100.0, None).is_none());
        assert!(env.estimate(f64::NAN, 200.0, None).is_none());
        let est = env.estimate(DEFAULT_MIN_BPM, DEFAULT_MAX_BPM, Some(f64::INFINITY));
        assert!(est.is_some());
    }

    #[test]
    fn tap_tempo_fits_slope_and_resets_after_pause() {
        let t0 = Instant::now();
        let mut tap = TapTempo::default();
        // 150 BPM = 0.4s, with +-10ms human jitter.
        for (i, jitter) in [0i64, 8, -6, 10, -9, 3, -2, 7].iter().enumerate() {
            tap.tap_at(t0 + Duration::from_millis((i as i64 * 400 + 50 + jitter) as u64));
        }
        let bpm = tap.bpm().unwrap();
        assert!((bpm - 150.0).abs() < 1.0, "{bpm}");

        tap.tap_at(t0 + Duration::from_secs(10));
        assert_eq!(tap.count(), 1);
        assert!(tap.bpm().is_none());
    }
}
