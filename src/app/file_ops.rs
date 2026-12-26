use super::AuditionApp;
use crate::audio::io::{load_audio_file, save_wav, WavFormat};
use std::path::PathBuf;

impl AuditionApp {
    pub(super) fn open_file_dialog(&mut self) {
        let Some(path) = rfd::FileDialog::new()
            .add_filter("모든 지원 오디오 (*.wav;*.ogg;*.mp3;*.flac;*.m4a)", &["wav", "ogg", "mp3", "flac", "m4a", "aac"])
            .add_filter("WAV 무손실 오디오 (*.wav)", &["wav"])
            .add_filter("OGG Vorbis 오디오 (*.ogg)", &["ogg"])
            .add_filter("MP3 오디오 (*.mp3)", &["mp3"])
            .add_filter("FLAC 무손실 오디오 (*.flac)", &["flac"])
            .pick_file()
        else {
            return;
        };

        self.open_path(path);
    }

    /// Loads an audio file from disk (used by the open dialog, command-line
    /// arguments from Windows "Open with" / file association, and drag & drop).
    pub(super) fn open_path(&mut self, path: PathBuf) {
        match load_audio_file(&path) {
            Ok((buf, wav_format)) => {
                let duration = buf.duration_seconds();
                let num_ch = buf.num_channels();
                let rate = buf.sample_rate;
                self.controller.stop();
                self.controller.set_loop_range(None);
                self.controller.replace_buffer(buf);
                self.undo_stack.clear();
                self.redo_stack.clear();
                self.markers.clear();
                self.marker_counter = 1;
                self.waveform_state.reset_view_to_fit(duration);
                self.waveform_state.selection = None;
                self.waveform_state.tempo = Default::default();
                self.status_message = format!(
                    "파일 로드 완료: {:?} ({} Hz, {} 채널, {:.2}초)",
                    path.file_name().unwrap_or_default(),
                    rate,
                    num_ch,
                    duration
                );
                self.current_filepath = Some(path);
                self.current_wav_format = wav_format;
            }
            Err(e) => {
                self.status_message = format!("파일 열기 실패: {}", e);
            }
        }
    }

    /// Ctrl+S: overwrites the current file only when it is a WAV we know the format of.
    /// Anything else (MP3/OGG/FLAC source, demo track) goes through "Save As" so the
    /// original file is never overwritten with WAV bytes.
    pub(super) fn save_file_dialog(&mut self) {
        match (self.current_filepath.clone(), self.current_wav_format) {
            (Some(path), Some(format)) => self.save_to(path, format),
            _ => self.save_as_dialog(),
        }
    }

    /// Ctrl+Shift+S: always asks for a destination. Keeps the source WAV bit depth
    /// (16-bit for non-WAV sources).
    pub(super) fn save_as_dialog(&mut self) {
        let mut dialog = rfd::FileDialog::new().add_filter("WAV 오디오 (*.wav)", &["wav"]);
        match &self.current_filepath {
            Some(cur) => {
                if let Some(dir) = cur.parent() {
                    dialog = dialog.set_directory(dir);
                }
                let stem = cur.file_stem().and_then(|s| s.to_str()).unwrap_or("내보내기");
                dialog = dialog.set_file_name(format!("{}.wav", stem));
            }
            None => dialog = dialog.set_file_name("내보내기.wav"),
        }

        let Some(mut path) = dialog.save_file() else {
            return;
        };
        let is_wav = path
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| e.eq_ignore_ascii_case("wav"));
        if !is_wav {
            path.set_extension("wav");
        }

        let format = self.current_wav_format.unwrap_or(WavFormat::Int16);
        self.save_to(path, format);
    }

    fn save_to(&mut self, path: PathBuf, format: WavFormat) {
        let Ok(guard) = self.controller.buffer.read() else {
            return;
        };
        match save_wav(&path, &guard, format) {
            Ok(_) => {
                drop(guard);
                self.status_message = format!(
                    "WAV 파일 저장 완료 ({}): {:?}",
                    format.label(),
                    path.file_name().unwrap_or_default()
                );
                self.current_filepath = Some(path);
                self.current_wav_format = Some(format);
            }
            Err(e) => {
                self.status_message = format!("저장 실패: {}", e);
            }
        }
    }
}
