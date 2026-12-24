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

    let format = match (spec.sample_format, spec.bits_per_sample) {
        (hound::SampleFormat::Float, 32) => {
            let mut ch = 0;
            for sample in reader.samples::<f32>() {
                channels[ch].push(sample?);
                ch = (ch + 1) % num_channels;
            }
            WavFormat::Float32
        }
        (hound::SampleFormat::Int, 16) => {
            let mut ch = 0;
            for sample in reader.samples::<i16>() {
                channels[ch].push(sample? as f32 / 32768.0);
                ch = (ch + 1) % num_channels;
            }
            WavFormat::Int16
        }
        (hound::SampleFormat::Int, 24) => {
            let mut ch = 0;
            for sample in reader.samples::<i32>() {
                channels[ch].push(sample? as f32 / 8388608.0);
                ch = (ch + 1) % num_channels;
            }
            WavFormat::Int24
        }
        (hound::SampleFormat::Int, 32) => {
            let mut ch = 0;
            for sample in reader.samples::<i32>() {
                channels[ch].push(sample? as f32 / 2147483648.0);
                ch = (ch + 1) % num_channels;
            }
            WavFormat::Int32
        }
        _ => return Err(anyhow!("Unsupported WAV sample format")),
    };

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

    Ok(AudioBuffer::new(sample_rate, channel_data))
}

pub fn save_wav<P: AsRef<Path>>(path: P, buffer: &AudioBuffer, format: WavFormat) -> Result<()> {
    let num_channels = buffer.num_channels();
    if num_channels == 0 || buffer.num_samples() == 0 {
        return Err(anyhow!("Cannot save empty audio buffer"));
    }

    let (bits_per_sample, sample_format) = match format {
        WavFormat::Int16 => (16, hound::SampleFormat::Int),
        WavFormat::Int24 => (24, hound::SampleFormat::Int),
        WavFormat::Int32 => (32, hound::SampleFormat::Int),
        WavFormat::Float32 => (32, hound::SampleFormat::Float),
    };
    let spec = WavSpec {
        channels: num_channels as u16,
        sample_rate: buffer.sample_rate,
        bits_per_sample,
        sample_format,
    };

    let mut writer = WavWriter::create(path, spec)?;
    let total_samples = buffer.num_samples();

    for i in 0..total_samples {
        for ch in 0..num_channels {
            let s = buffer.channels[ch][i];
            match format {
                WavFormat::Int16 => writer.write_sample((s.clamp(-1.0, 1.0) * 32767.0) as i16)?,
                WavFormat::Int24 => writer.write_sample((s.clamp(-1.0, 1.0) * 8388607.0) as i32)?,
                WavFormat::Int32 => writer.write_sample((s.clamp(-1.0, 1.0) as f64 * 2147483647.0) as i32)?,
                WavFormat::Float32 => writer.write_sample(s)?,
            }
        }
    }

    writer.finalize()?;
    Ok(())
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
}
