use egui::{Color32, Ui};

use super::WaveformView;
use crate::ui::theme::AuditionTheme;

impl<'a> WaveformView<'a> {
    pub(super) fn draw_zoom_toolbar(&mut self, ui: &mut Ui, total_duration: f32) {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 6.0;

            if ui.button("🔍 전체 보기").on_hover_text("곡 전체를 한눈에 볼 수 있도록 확대/축소를 리셋합니다").clicked() {
                self.state.reset_view_to_fit(total_duration);
            }

            if ui.button("🔍+ 확대").on_hover_text("현재 화면 중앙을 기준으로 줌 인합니다").clicked() {
                let center = self.state.view_center();
                self.state.zoom_at(center, 0.7, total_duration);
            }

            if ui.button("🔍- 축소").on_hover_text("현재 화면 중앙을 기준으로 줌 아웃합니다").clicked() {
                let center = self.state.view_center();
                self.state.zoom_at(center, 1.4, total_duration);
            }

            if let Some(sel) = &self.state.selection {
                if sel.end > sel.start {
                    if ui.button("🔍 선택 영역 확대").on_hover_text("선택한 구간에 맞추어 확대합니다").clicked() {
                        let s_t = self.buffer.sample_to_time(sel.start);
                        let e_t = self.buffer.sample_to_time(sel.end);
                        self.state.view_start_sec = s_t.max(0.0);
                        self.state.view_end_sec = e_t.min(total_duration);
                    }
                }
            }

            ui.separator();

            // Pan/Move Buttons with Hold-to-Scroll support (꾹 누르면 휠처럼 연속 이동)
            self.draw_pan_buttons(ui, total_duration);

            ui.separator();

            // BPM Grid Toggle Button
            let bpm_btn_text = if self.state.bpm_settings.enabled { "🎵 BPM 그리드: 켜짐" } else { "🎵 BPM 그리드: 꺼짐" };
            if ui.selectable_label(self.state.bpm_settings.enabled, bpm_btn_text).on_hover_text("BPM 마디/박자 선을 파형 위에 표시합니다").clicked() {
                self.state.bpm_settings.enabled = !self.state.bpm_settings.enabled;
            }

            ui.separator();

            ui.label("수직 진폭:");
            ui.add(
                egui::Slider::new(&mut self.state.vertical_zoom, 0.5..=5.0)
                    .show_value(true)
                    .suffix("x")
            );

            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let span = self.state.view_span();
                let span_str = if span < 1.0 {
                    format!("{:.1} ms 표시 중", span * 1000.0)
                } else {
                    format!("{:.2} 초 표시 중", span)
                };
                ui.label(egui::RichText::new(span_str).size(11.0).color(AuditionTheme::TEXT_MUTED));
            });
        });
    }

    /// `◀ 이동` / `이동 ▶` buttons: click = step pan, hold = continuous jog-wheel scroll.
    fn draw_pan_buttons(&mut self, ui: &mut Ui, total_duration: f32) {
        let view_span = self.state.view_span();
        let btn_left = ui.button("◀ 이동").on_hover_text("화면을 왼쪽으로 이동합니다 (꾹 누르고 있으면 휠처럼 연속 이동)");
        let btn_right = ui.button("이동 ▶").on_hover_text("화면을 오른쪽으로 이동합니다 (꾹 누르고 있으면 휠처럼 연속 이동)");

        let dt = ui.input(|i| i.stable_dt).clamp(0.001, 0.05);
        let scroll_speed = (view_span * 2.2).max(0.1);
        let continuous_delta = scroll_speed * dt;
        let click_step = (view_span * 0.3).max(0.05);

        for (btn, dir) in [(btn_left, -1.0f32), (btn_right, 1.0f32)] {
            if btn.clicked() {
                self.state.pan(dir * click_step, total_duration);
            } else if btn.is_pointer_button_down_on() {
                self.state.pan(dir * continuous_delta, total_duration);
                ui.ctx().request_repaint();
            }
        }
    }

    pub(super) fn draw_bpm_controls(&mut self, ui: &mut Ui, total_duration: f32) {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 6.0;

            ui.label(egui::RichText::new("BPM:").color(Color32::from_rgb(245, 158, 11)).strong());
            ui.add(egui::DragValue::new(&mut self.state.bpm_settings.bpm).speed(0.1).range(10.0..=999.0));

            ui.separator();

            ui.label("박자 분할:");
            egui::ComboBox::from_id_salt("beat_div_combo")
                .selected_text(format!("1/{} 박", self.state.bpm_settings.beat_division))
                .show_ui(ui, |ui| {
                    const DIVISIONS: &[(usize, &str)] = &[
                        (1, "1/1 (마디선만)"),
                        (2, "1/2 박"),
                        (4, "1/4 박 (기본)"),
                        (8, "1/8 박"),
                        (16, "1/16 박"),
                        (32, "1/32 박"),
                        (64, "1/64 박"),
                    ];
                    for &(div, label) in DIVISIONS {
                        ui.selectable_value(&mut self.state.bpm_settings.beat_division, div, label);
                    }
                });

            ui.separator();

            ui.label("오프셋(ms):");
            ui.add(egui::DragValue::new(&mut self.state.bpm_settings.offset_ms).speed(1.0).suffix(" ms"));

            if ui.button("📍 현재 위치를 0마디로 설정").on_hover_text("현재 재생헤드 위치를 BPM 그리드의 시작 오프셋으로 설정합니다").clicked() {
                let cur_time = self.current_time();
                self.state.bpm_settings.offset_ms = (cur_time * 1000.0) as f64;
            }

            ui.separator();

            // Snap Toggle
            ui.checkbox(&mut self.state.bpm_settings.snap_to_beat, "🧲 비트 자석 스냅");

            // Jump to Prev / Next Beat
            let cur_time = self.current_time() as f64;

            if ui.button("⏮ 이전 비트").on_hover_text("이전 BPM 비트 위치로 이동합니다").clicked() {
                let prev_t = self.state.bpm_settings.prev_tick_time(cur_time);
                self.jump_to_beat(prev_t, total_duration);
            }

            if ui.button("다음 비트 ⏭").on_hover_text("다음 BPM 비트 위치로 이동합니다").clicked() {
                let next_t = self.state.bpm_settings.next_tick_time(cur_time);
                self.jump_to_beat(next_t, total_duration);
            }
        });

        self.draw_tempo_tools(ui);
    }

    /// Second BPM row: auto estimation, tap tempo and one-beat offset nudges.
    fn draw_tempo_tools(&mut self, ui: &mut Ui) {
        // An edit that changed the length makes the analysed timings stale.
        if self.state.tempo.envelope.as_ref().is_some_and(|e| e.source_len != self.buffer.num_samples()) {
            self.state.tempo.envelope = None;
            self.state.tempo.estimate = None;
        }

        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 6.0;

            let selection = self.state.selection.clone().filter(|s| s.end > s.start);
            let analyze_label = if selection.is_some() { "🔎 BPM 자동 추정 (선택 구간)" } else { "🔎 BPM 자동 추정" };
            if ui
                .button(analyze_label)
                .on_hover_text("킥·스네어 어택을 분석해 BPM과 0마디 오프셋을 추정합니다. 반영하려면 '적용'을 누르세요.\n배속(87 ↔ 174 등)은 소리만으로 구분이 안 되므로, 먼저 탭(T)을 4번 이상 하면 그 BPM에 가까운 배속을 고르고, 탭이 없으면 105~210 BPM 범위로 맞춥니다.\n인트로가 길거나 BPM이 바뀌는 곡은 박자가 일정한 구간을 선택한 뒤 실행하세요.")
                .clicked()
            {
                self.run_tempo_estimate(selection.unwrap_or(0..self.buffer.num_samples()));
            }

            if let Some(est) = self.state.tempo.estimate.clone() {
                let raw = if est.bpm != est.raw_bpm { format!(" (원값 {:.3})", est.raw_bpm) } else { String::new() };
                ui.label(
                    egui::RichText::new(format!("추정: {} BPM{} · 오프셋 {:.1} ms", trim_bpm(est.bpm), raw, est.offset_sec * 1000.0))
                        .color(Color32::from_rgb(245, 158, 11)),
                );
                if ui.button("적용").on_hover_text("추정한 BPM과 오프셋을 그리드에 반영합니다").clicked() {
                    self.state.bpm_settings.bpm = est.bpm;
                    self.state.bpm_settings.offset_ms = est.offset_sec * 1000.0;
                }
                if ui.small_button("×2").on_hover_text("반 배속으로 잡혔을 때: BPM을 두 배로").clicked() {
                    self.rescale_estimate(2.0);
                }
                if ui.small_button("÷2").on_hover_text("두 배속으로 잡혔을 때: BPM을 절반으로").clicked() {
                    self.rescale_estimate(0.5);
                }
            } else if let Some(msg) = &self.state.tempo.message {
                ui.label(egui::RichText::new(msg).size(11.0).color(AuditionTheme::TEXT_MUTED));
            }

            ui.separator();

            if ui.button("👆 탭 (T)").on_hover_text("곡을 재생하면서 박자에 맞춰 누르세요 (2초 쉬면 새로 시작)").clicked() {
                self.state.tempo.taps.tap();
            }
            match self.state.tempo.taps.bpm() {
                Some(bpm) => {
                    ui.label(format!("탭 BPM: {:.2} ({}회)", bpm, self.state.tempo.taps.count()));
                    if ui.button("탭 적용").on_hover_text("탭 BPM을 소수점 둘째 자리로 반올림해 적용합니다 (오프셋은 그대로)").clicked() {
                        self.state.bpm_settings.bpm = ((bpm * 100.0).round() / 100.0).clamp(10.0, 999.0);
                    }
                }
                None => {
                    ui.label(
                        egui::RichText::new(format!("박자에 맞춰 {}번 이상 탭", crate::audio::tempo::TapTempo::MIN_TAPS))
                            .size(11.0)
                            .color(AuditionTheme::TEXT_MUTED),
                    );
                }
            }

            ui.separator();

            // 다운비트(마디 첫 박)가 한 박 어긋났을 때 오프셋을 한 박(4분음표)씩 옮긴다.
            let beat_ms = 60_000.0 / self.state.bpm_settings.bpm.max(1.0);
            if ui.button("오프셋 −1박").on_hover_text("0마디를 한 박 앞으로 옮깁니다").clicked() {
                self.state.bpm_settings.offset_ms -= beat_ms;
            }
            if ui.button("오프셋 +1박").on_hover_text("0마디를 한 박 뒤로 옮깁니다").clicked() {
                self.state.bpm_settings.offset_ms += beat_ms;
            }
        });
    }

    fn run_tempo_estimate(&mut self, range: std::ops::Range<usize>) {
        use crate::audio::tempo::{OnsetEnvelope, DEFAULT_MAX_BPM, DEFAULT_MIN_BPM, MIN_ANALYSIS_SEC};

        let tempo = &mut self.state.tempo;
        tempo.estimate = None;
        tempo.message = None;
        match OnsetEnvelope::analyze(self.buffer, range) {
            Some(env) => {
                tempo.estimate = env.estimate(DEFAULT_MIN_BPM, DEFAULT_MAX_BPM, tempo.taps.bpm());
                if tempo.estimate.is_none() {
                    tempo.message = Some("박자를 찾지 못했습니다.".to_string());
                }
                tempo.envelope = Some(env);
            }
            None => {
                tempo.envelope = None;
                tempo.message = Some(format!("분석하려면 {:.0}초 이상의 구간이 필요합니다.", MIN_ANALYSIS_SEC));
            }
        }
    }

    /// ×2 / ÷2 octave correction; recomputes the offset for the new beat period.
    fn rescale_estimate(&mut self, factor: f64) {
        let tempo = &mut self.state.tempo;
        let (Some(env), Some(est)) = (&tempo.envelope, &mut tempo.estimate) else {
            return;
        };
        let bpm = (est.bpm * factor).clamp(10.0, 999.0);
        est.raw_bpm = (est.raw_bpm * factor).clamp(10.0, 999.0);
        est.bpm = bpm;
        est.offset_sec = env.offset_for(bpm);
    }

    /// Seeks the playhead to `beat_time` and centers the viewport around it.
    fn jump_to_beat(&mut self, beat_time: f64, total_duration: f32) {
        let sample = self.buffer.time_to_sample(beat_time as f32);
        self.playback.seek(sample);

        // Center view around target beat
        let span = self.state.view_span();
        let new_start = (beat_time as f32 - span * 0.5).clamp(0.0, (total_duration - span).max(0.0));
        self.state.view_start_sec = new_start;
        self.state.view_end_sec = new_start + span;
    }
}

/// "174" for integer BPM, "151.5" / "151.25" otherwise.
fn trim_bpm(bpm: f64) -> String {
    let s = format!("{:.2}", bpm);
    s.trim_end_matches('0').trim_end_matches('.').to_string()
}
