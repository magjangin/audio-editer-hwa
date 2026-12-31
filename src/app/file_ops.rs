use std::path::PathBuf;
use std::sync::mpsc::{self, TryRecvError};
use std::sync::Arc;
use std::thread;
use std::time::Duration;

use super::{AuditionApp, PendingIo};
use crate::audio::buffer::AudioBuffer;
use crate::audio::io::{load_audio_file, save_wav, WavFormat};

impl AuditionApp {
    pub(super) fn is_io_busy(&mut self) -> bool {
        if self.pending_io.is_some() {
            self.status_message = "이전 파일 작업이 완료될 때까지 기다려 주세요.".to_string();
            true
        } else {
            false
        }
    }

    pub(super) fn poll_pending_io(&mut self, ctx: &egui::Context) {
        let Some(job) = self.pending_io.take() else {
            return;
        };
        match job {
            PendingIo::Open { path, rx } => match rx.try_recv() {
                Ok(result) => match result {
                    Ok((buf, wav_format)) => self.apply_loaded_buffer(path, buf, wav_format),
                    Err(e) => self.status_message = format!("파일 열기 실패: {}", e),
                },
                Err(TryRecvError::Empty) => {
                    self.pending_io = Some(PendingIo::Open { path, rx });
                    ctx.request_repaint_after(Duration::from_millis(50));
                }
                Err(TryRecvError::Disconnected) => {
                    self.status_message = "파일 열기 작업이 예기치 않게 중단되었습니다.".to_string();
                }
            },
            PendingIo::Save { path, format, rx } => match rx.try_recv() {
                Ok(result) => match result {
                    Ok(()) => {
                        self.status_message = format!(
                            "WAV 파일 저장 완료 ({}): {:?}",
                            format.label(),
                            path.file_name().unwrap_or_default()
                        );
                        self.current_filepath = Some(path);
                        self.current_wav_format = Some(format);
                    }
                    Err(e) => self.status_message = format!("저장 실패: {}", e),
                },
                Err(TryRecvError::Empty) => {
                    self.pending_io = Some(PendingIo::Save { path, format, rx });
                    ctx.request_repaint_after(Duration::from_millis(50));
                }
                Err(TryRecvError::Disconnected) => {
                    self.status_message = "파일 저장 작업이 예기치 않게 중단되었습니다.".to_string();
                }
            },
        }
    }

    fn apply_loaded_buffer(&mut self, path: PathBuf, buf: AudioBuffer, wav_format: Option<WavFormat>) {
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

    pub(super) fn open_file_dialog(&mut self) {
        if self.is_io_busy() {
            return;
        }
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

    /// Synchronous open used only at startup for command-line `argv[1]`.
    pub(super) fn open_path_sync(&mut self, path: PathBuf) {
        match load_audio_file(&path) {
            Ok((buf, wav_format)) => self.apply_loaded_buffer(path, buf, wav_format),
            Err(e) => {
                self.status_message = format!("파일 열기 실패: {}", e);
            }
        }
    }

    /// Loads an audio file in a background thread so large files keep the UI responsive
    /// and duplicate open/save requests are prevented.
    pub(super) fn open_path(&mut self, path: PathBuf) {
        if self.is_io_busy() {
            return;
        }
        let (tx, rx) = mpsc::channel();
        let bg_path = path.clone();
        self.status_message = format!("파일 여는 중: {:?}", path.file_name().unwrap_or_default());
        self.pending_io = Some(PendingIo::Open { path, rx });
        thread::spawn(move || {
            let res = load_audio_file(&bg_path).map_err(|e| e.to_string());
            let _ = tx.send(res);
        });
    }

    /// Ctrl+S: overwrites the current file only when it is a WAV we know the format of.
    /// Anything else (MP3/OGG/FLAC source, demo track) goes through "Save As" so the
    /// original file is never overwritten with WAV bytes.
    pub(super) fn save_file_dialog(&mut self) {
        if self.is_io_busy() {
            return;
        }
        match (self.current_filepath.clone(), self.current_wav_format) {
            (Some(path), Some(format)) => self.save_to(path, format),
            _ => self.save_as_dialog(),
        }
    }

    /// Ctrl+Shift+S: always asks for a destination. Keeps the source WAV bit depth
    /// (16-bit for non-WAV sources).
    pub(super) fn save_as_dialog(&mut self) {
        if self.is_io_busy() {
            return;
        }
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
        if self.is_io_busy() {
            return;
        }
        let (tx, rx) = mpsc::channel();
        let buffer = Arc::clone(&self.controller.buffer);
        let bg_path = path.clone();
        self.status_message = format!(
            "WAV 파일 저장 중 ({}): {:?}",
            format.label(),
            path.file_name().unwrap_or_default()
        );
        self.pending_io = Some(PendingIo::Save { path, format, rx });
        thread::spawn(move || {
            let res = match buffer.read() {
                Ok(guard) => save_wav(&bg_path, &guard, format).map_err(|e| e.to_string()),
                Err(_) => Err("오디오 버퍼 잠금 실패".to_string()),
            };
            let _ = tx.send(res);
        });
    }
}

impl Drop for AuditionApp {
    fn drop(&mut self) {
        // 저장 중 창을 닫아도 임시 파일 교체까지 마친 뒤 종료되도록 대기한다.
        if let Some(PendingIo::Save { rx, .. }) = self.pending_io.take() {
            let _ = rx.recv();
        }
    }
}
