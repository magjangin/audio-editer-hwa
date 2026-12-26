use std::sync::atomic::{AtomicU64, Ordering};
use std::fs::File;
use std::path::Path;
use anyhow::{anyhow, Result};
use hound::{WavReader, WavSpec, WavWriter};
use symphonia::core::audio::SampleBuffer;
use symphonia::core::codecs::{DecoderOptions, CODEC_TYPE_NULL};
use symphonia::core::errors::Error as SymphoniaError;
use symphonia::core::formats::FormatOptions;
use symphonia::core::io::MediaSourceStream;
use symphonia::core::meta::MetadataOptions;
use symphonia::core::probe::Hint;

use super::buffer::AudioBuffer;

/// 디코딩 시 과도한 메모리 할당(OOM)을 막기 위한 총 샘플 수 상한 (f32 기준 8 GiB, 48kHz 스테레오 약 6.2시간).
/// 512Mi 샘플이면 48kHz 스테레오 93분에서 막혀 긴 믹스를 열지 못한다.
const MAX_TOTAL_SAMPLES: usize = 2 * 1024 * 1024 * 1024;

static TEMP_SEQ: AtomicU64 = AtomicU64::new(0);

/// Windows 예약 장치명(CON, PRN, AUX, NUL, CONIN$, CONOUT$, COM1..9, LPT1..9)과
/// 끝 점/공백·빈 파일명·디렉터리 경로를 차단한다.
pub fn validate_output_path(path: &Path) -> Result<()> {
    if path.as_os_str().is_empty() {
        return Err(anyhow!("출력 파일 경로가 비어 있습니다."));
    }
    if path.is_dir() {
        return Err(anyhow!("출력 경로가 디렉터리입니다: {}", path.display()));
    }
    let file_name = path
        .file_name()
        .and_then(|n| n.to_str())
        .ok_or_else(|| anyhow!("유효하지 않은 출력 파일 이름입니다."))?;
    if file_name.is_empty() || file_name.ends_with('.') || file_name.ends_with(' ') {
        return Err(anyhow!(
            "출력 파일 이름은 비어 있거나 점(.)·공백으로 끝날 수 없습니다: {}",
            file_name
        ));
    }
    let stem = file_name
        .split('.')
        .next()
        .unwrap_or(file_name)
        .trim_end_matches([' ', '.'])
        .to_ascii_uppercase();
    let is_reserved = matches!(
        stem.as_str(),
        "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$"
            | "COM1" | "COM2" | "COM3" | "COM4" | "COM5" | "COM6" | "COM7" | "COM8" | "COM9"
            | "LPT1" | "LPT2" | "LPT3" | "LPT4" | "LPT5" | "LPT6" | "LPT7" | "LPT8" | "LPT9"
    );
    if is_reserved {
        return Err(anyhow!(
            "Windows 예약 장치명은 파일 이름으로 사용할 수 없습니다: {}",
            file_name
        ));
    }
    Ok(())
}

/// 디코더가 채널별로 미세하게 다른 길이를 돌려준 경우 공통 최소 길이로 맞춘다.
fn truncate_channels_to_min(channels: &mut [Vec<f32>]) {
    if let Some(min_len) = channels.iter().map(Vec::len).min() {
        for ch in channels {
            ch.truncate(min_len);
        }
    }
}

/// WAV 샘플 포맷. 열었던 WAV를 같은 비트심도로 다시 저장하는 데 쓴다.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WavFormat {
    Int16,
    Int24,
    Int32,
    Float32,
}

impl WavFormat {
    pub fn label(self) -> &'static str {
        match self {
            WavFormat::Int16 => "16-bit",
            WavFormat::Int24 => "24-bit",
            WavFormat::Int32 => "32-bit",
            WavFormat::Float32 => "32-bit float",
        }
    }
}

/// Loads an audio file. The second value is the source WAV format when the file
/// was read as a WAV by Hound (`None` for MP3/OGG/FLAC etc.).
pub fn load_audio_file<P: AsRef<Path>>(path: P) -> Result<(AudioBuffer, Option<WavFormat>)> {
    let path_ref = path.as_ref();
    let ext = path_ref
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_lowercase();

    // Fast-path: Hound WAV reader
    if ext == "wav" {
        if let Ok(loaded) = load_wav_hound(path_ref) {
            return Ok(loaded);
        }
    }

    // Universal Symphonia loader (MP3, FLAC, OGG, WAV, etc.)
    Ok((load_audio_symphonia(path_ref)?, None))
}

fn load_wav_hound(path: &Path) -> Result<(AudioBuffer, Option<WavFormat>)> {
    let mut reader = WavReader::open(path)?;
    let spec = reader.spec();
    let num_channels = spec.channels as usize;
    let sample_rate = spec.sample_rate;
    if num_channels == 0 || sample_rate == 0 {
        return Err(anyhow!("Invalid WAV header: zero channels or sample rate"));
    }

    let mut channels: Vec<Vec<f32>> = (0..num_channels).map(|_| Vec::new()).collect();
    let mut total_pushed: usize = 0;

    let format = match (spec.sample_format, spec.bits_per_sample) {
        (hound::SampleFormat::Float, 32) => {
            let mut ch = 0;
            for sample in reader.samples::<f32>() {
                total_pushed = total_pushed
                    .checked_add(1)
                    .filter(|&n| n <= MAX_TOTAL_SAMPLES)
                    .ok_or_else(|| anyhow!("Audio file exceeds maximum supported size"))?;
                channels[ch].push(sample?);
                ch = (ch + 1) % num_channels;
            }
            WavFormat::Float32
        }
        (hound::SampleFormat::Int, 16) => {
            let mut ch = 0;
            for sample in reader.samples::<i16>() {
                total_pushed = total_pushed
                    .checked_add(1)
                    .filter(|&n| n <= MAX_TOTAL_SAMPLES)
                    .ok_or_else(|| anyhow!("Audio file exceeds maximum supported size"))?;
                channels[ch].push(sample? as f32 / 32768.0);
                ch = (ch + 1) % num_channels;
            }
            WavFormat::Int16
        }
        (hound::SampleFormat::Int, 24) => {
            let mut ch = 0;
            for sample in reader.samples::<i32>() {
                total_pushed = total_pushed
                    .checked_add(1)
                    .filter(|&n| n <= MAX_TOTAL_SAMPLES)
                    .ok_or_else(|| anyhow!("Audio file exceeds maximum supported size"))?;
                channels[ch].push(sample? as f32 / 8388608.0);
                ch = (ch + 1) % num_channels;
            }
            WavFormat::Int24
        }
        (hound::SampleFormat::Int, 32) => {
            let mut ch = 0;
            for sample in reader.samples::<i32>() {
                total_pushed = total_pushed
                    .checked_add(1)
                    .filter(|&n| n <= MAX_TOTAL_SAMPLES)
                    .ok_or_else(|| anyhow!("Audio file exceeds maximum supported size"))?;
                channels[ch].push(sample? as f32 / 2147483648.0);
                ch = (ch + 1) % num_channels;
            }
            WavFormat::Int32
        }
        _ => return Err(anyhow!("Unsupported WAV sample format")),
    };

    truncate_channels_to_min(&mut channels);
    Ok((AudioBuffer::new(sample_rate, channels), Some(format)))
}

fn load_audio_symphonia(path: &Path) -> Result<AudioBuffer> {
    let src = File::open(path)?;
    let mss = MediaSourceStream::new(Box::new(src), Default::default());

    let mut hint = Hint::new();
    if let Some(ext) = path.extension().and_then(|e| e.to_str()) {
        hint.with_extension(ext);
    }

    let meta_opts: MetadataOptions = Default::default();
    // Gapless: MP3(LAME/Xing 헤더)·OGG 등의 인코더 딜레이/패딩을 잘라내 원곡과 같은 0초 기준을 맞춘다.
    let fmt_opts = FormatOptions {
        enable_gapless: true,
        ..Default::default()
    };

    let probed = symphonia::default::get_probe()
        .format(&hint, mss, &fmt_opts, &meta_opts)
        .map_err(|e| anyhow!("Failed to probe audio format: {}", e))?;

    let mut format = probed.format;
    let track = format
        .tracks()
        .iter()
        .find(|t| t.codec_params.codec != CODEC_TYPE_NULL)
        .ok_or_else(|| anyhow!("No supported audio track found"))?;

    let track_id = track.id;
    let sample_rate = track
        .codec_params
        .sample_rate
        .ok_or_else(|| anyhow!("Missing sample rate"))?;
    let channels_count = track
        .codec_params
        .channels
        .map(|c| c.count())
        .unwrap_or(2);
    if sample_rate == 0 || channels_count == 0 {
        return Err(anyhow!("Invalid audio stream parameters: zero channels or sample rate"));
    }

    let dec_opts: DecoderOptions = Default::default();
    let mut decoder = symphonia::default::get_codecs()
        .make(&track.codec_params, &dec_opts)
        .map_err(|e| anyhow!("Failed to create audio decoder: {}", e))?;

    let mut sample_buf: Option<SampleBuffer<f32>> = None;
    let mut channel_data: Vec<Vec<f32>> = (0..channels_count).map(|_| Vec::new()).collect();
    let mut total_pushed: usize = 0;

    loop {
        let packet = match format.next_packet() {
            Ok(packet) => packet,
            Err(SymphoniaError::IoError(e)) if e.kind() == std::io::ErrorKind::UnexpectedEof => {
                break;
            }
            Err(SymphoniaError::ResetRequired) => {
                decoder.reset();
                continue;
            }
            Err(e) => return Err(anyhow!("Packet read error: {}", e)),
        };

        if packet.track_id() != track_id {
            continue;
        }

        match decoder.decode(&packet) {
            Ok(decoded) => {
                if sample_buf.is_none() {
                    let spec = *decoded.spec();
                    let duration = decoded.capacity() as u64;
                    sample_buf = Some(SampleBuffer::new(duration, spec));
                }

                if let Some(buf) = &mut sample_buf {
                    buf.copy_interleaved_ref(decoded);
                    let samples = buf.samples();
                    total_pushed = total_pushed
                        .checked_add(samples.len())
                        .filter(|&n| n <= MAX_TOTAL_SAMPLES)
                        .ok_or_else(|| anyhow!("Audio file exceeds maximum supported size"))?;
                    let chs = channels_count;
                    for (i, &s) in samples.iter().enumerate() {
                        let ch_idx = i % chs;
                        if ch_idx < channel_data.len() {
                            channel_data[ch_idx].push(s);
                        }
                    }
                }
            }
            Err(SymphoniaError::IoError(_)) => break,
            Err(SymphoniaError::DecodeError(_)) => continue,
            Err(e) => return Err(anyhow!("Decode failure: {}", e)),
        }
    }

    truncate_channels_to_min(&mut channel_data);
    Ok(AudioBuffer::new(sample_rate, channel_data))
}

pub fn save_wav<P: AsRef<Path>>(path: P, buffer: &AudioBuffer, format: WavFormat) -> Result<()> {
    let target_path = path.as_ref();
    validate_output_path(target_path)?;

    let num_channels = buffer.num_channels();
    let total_samples = buffer.num_samples();
    if num_channels == 0 || total_samples == 0 {
        return Err(anyhow!("Cannot save empty audio buffer"));
    }
    if buffer.sample_rate == 0 {
        return Err(anyhow!("Cannot save audio buffer with zero sample rate"));
    }
    if buffer.channels.iter().any(|c| c.len() != total_samples) {
        return Err(anyhow!("Cannot save audio buffer with mismatched channel lengths"));
    }

    let channels_u16 = u16::try_from(num_channels)
        .map_err(|_| anyhow!("Too many audio channels for WAV: {}", num_channels))?;
    let (bits_per_sample, sample_format) = match format {
        WavFormat::Int16 => (16, hound::SampleFormat::Int),
        WavFormat::Int24 => (24, hound::SampleFormat::Int),
        WavFormat::Int32 => (32, hound::SampleFormat::Int),
        WavFormat::Float32 => (32, hound::SampleFormat::Float),
    };
    let spec = WavSpec {
        channels: channels_u16,
        sample_rate: buffer.sample_rate,
        bits_per_sample,
        sample_format,
    };

    // 같은 폴더의 고유 임시 파일에 완전히 쓴 뒤 교체해, 저장 도중 실패해도 원본 WAV가 잘리지 않게 한다.
    let seq = TEMP_SEQ.fetch_add(1, Ordering::Relaxed);
    let mut temp_name = target_path
        .file_name()
        .map(|n| n.to_os_string())
        .ok_or_else(|| anyhow!("유효하지 않은 출력 파일 이름입니다."))?;
    temp_name.push(format!(".{}.{}.tmp", std::process::id(), seq));
    let temp_path = target_path.with_file_name(temp_name);

    let write_result = (|| -> Result<()> {
        let mut writer = WavWriter::create(&temp_path, spec)?;

        for i in 0..total_samples {
            for ch in 0..num_channels {
                let s = buffer.channels[ch][i];
                let finite = if s.is_finite() { s } else { 0.0 };
                let clamped = finite.clamp(-1.0, 1.0);
                match format {
                    WavFormat::Int16 => writer.write_sample((clamped * 32767.0) as i16)?,
                    WavFormat::Int24 => writer.write_sample((clamped * 8388607.0) as i32)?,
                    WavFormat::Int32 => writer.write_sample((clamped as f64 * 2147483647.0) as i32)?,
                    WavFormat::Float32 => writer.write_sample(finite)?,
                }
            }
        }

        writer.finalize()?;
        std::fs::rename(&temp_path, target_path)?;
        Ok(())
    })();

    if write_result.is_err() {
        let _ = std::fs::remove_file(&temp_path);
    }
    write_result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wav_round_trip_keeps_format() {
        let dir = std::env::temp_dir();
        let samples: Vec<f32> = (0..1000).map(|i| ((i as f32) * 0.01).sin() * 0.9).collect();
        let buf = AudioBuffer::new(44100, vec![samples.clone(), samples]);

        for (format, tol) in [
            (WavFormat::Int16, 1.0 / 16384.0),
            (WavFormat::Int24, 1.0 / 4_000_000.0),
            (WavFormat::Int32, 1e-6),
            (WavFormat::Float32, 0.0),
        ] {
            let path = dir.join(format!("audition_rs_test_{:?}.wav", format));
            save_wav(&path, &buf, format).unwrap();
            let (loaded, loaded_format) = load_audio_file(&path).unwrap();
            std::fs::remove_file(&path).ok();

            assert_eq!(loaded_format, Some(format));
            assert_eq!(loaded.num_samples(), buf.num_samples());
            let max_err = loaded.channels[0]
                .iter()
                .zip(&buf.channels[0])
                .map(|(a, b)| (a - b).abs())
                .fold(0.0f32, f32::max);
            assert!(max_err <= tol, "{:?}: max error {}", format, max_err);
        }
    }

    #[test]
    fn save_wav_guards_non_finite_and_cleans_temp() {
        let dir = std::env::temp_dir();
        let file_name = format!("audition_rs_nonfinite_{}.wav", std::process::id());
        let path = dir.join(&file_name);
        let buf = AudioBuffer::new(44100, vec![vec![f32::NAN, f32::INFINITY, f32::NEG_INFINITY, 0.5]]);
        save_wav(&path, &buf, WavFormat::Int16).unwrap();

        let tmp_prefix = format!("{}.", file_name);
        let has_leftover_tmp = std::fs::read_dir(&dir)
            .unwrap()
            .filter_map(|e| e.ok())
            .any(|e| {
                let n = e.file_name().to_string_lossy().into_owned();
                n.starts_with(&tmp_prefix) && n.ends_with(".tmp")
            });
        assert!(!has_leftover_tmp);

        let (loaded, fmt) = load_audio_file(&path).unwrap();
        std::fs::remove_file(&path).ok();
        assert_eq!(fmt, Some(WavFormat::Int16));
        assert_eq!(loaded.channels[0][0], 0.0);
        assert_eq!(loaded.channels[0][1], 0.0);
        assert_eq!(loaded.channels[0][2], 0.0);
        assert!((loaded.channels[0][3] - 0.5).abs() < 0.001);
    }

    #[test]
    fn save_wav_float32_sanitizes_non_finite_and_keeps_headroom() {
        let dir = std::env::temp_dir();
        let path = dir.join(format!("audition_rs_f32_san_{}.wav", std::process::id()));
        let buf = AudioBuffer::new(44100, vec![vec![f32::NAN, f32::INFINITY, f32::NEG_INFINITY, 1.25]]);
        save_wav(&path, &buf, WavFormat::Float32).unwrap();

        let (loaded, fmt) = load_audio_file(&path).unwrap();
        std::fs::remove_file(&path).ok();
        assert_eq!(fmt, Some(WavFormat::Float32));
        assert_eq!(loaded.channels[0][0], 0.0);
        assert_eq!(loaded.channels[0][1], 0.0);
        assert_eq!(loaded.channels[0][2], 0.0);
        assert_eq!(loaded.channels[0][3], 1.25);
    }

    #[test]
    fn validate_output_path_blocks_reserved_and_bad_names() {
        for bad in [
            "",
            "CON",
            "con.wav",
            "PRN.wav",
            "aux.1.wav",
            "NUL.wav",
            "CONIN$.wav",
            "CONOUT$.wav",
            "COM1.wav",
            "LPT9.wav",
            "trailing_dot.",
            "trailing_space ",
        ] {
            assert!(validate_output_path(Path::new(bad)).is_err(), "expected error for {bad:?}");
        }
        assert!(validate_output_path(Path::new("control.wav")).is_ok());
        assert!(validate_output_path(Path::new("my_song.wav")).is_ok());
    }

    #[test]
    fn save_wav_rejects_zero_rate_and_jagged_channels() {
        let dir = std::env::temp_dir();
        let path = dir.join(format!("audition_rs_badbuf_{}.wav", std::process::id()));
        let zero_rate = AudioBuffer::new(0, vec![vec![0.1; 16]]);
        assert!(save_wav(&path, &zero_rate, WavFormat::Int16).is_err());

        let jagged = AudioBuffer::new(44100, vec![vec![0.1; 16], vec![0.1; 8]]);
        assert!(save_wav(&path, &jagged, WavFormat::Int16).is_err());
        assert!(!path.exists());
    }
}
