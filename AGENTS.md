# Audition-RS (`audition_rs` v0.1.3)

Adobe Audition 파형 편집기를 순수 Rust로 구현한 오디오 에디터.
- **스택:** Rust (Edition 2021), `eframe` / `egui 0.29` (`wgpu`), `cpal 0.15`, `hound 3.5`, `symphonia 0.5` (gapless), `rfd 0.15`, Windows 맑은 고딕(`malgun.ttf`) 한국어 UI.

## 상시 불변식 (Always-On Invariants)
1. **재생헤드 및 리샘플링 정확도 (`playback.rs`):** UI·마커·`📍 0마디 설정`은 `current_sample`이 아닌 지연 보정 위치 `PlaybackController::playhead_sample()`(`PlayClock`, `OutputCallbackInfo` 타임스탬프 기반)를 사용한다. 샘플레이트 불일치 시 `rate_ratio.round()` 금지 — `f64` 선형 보간 사용.
2. **타임코드 자리올림 (`timecode.rs`):** 0.1ms(100μs) 정밀도 타임코드는 먼저 `0.0001초` 단위 정수로 반올림한 뒤 시/분/초로 분해한다(`4.99996s` 자리올림 누락 방지).
3. **저장 시 원본 보호 (`file_ops.rs`, `io.rs`):** `Ctrl+S`는 `current_wav_format`이 `Some`일 때만 기존 비트심도(16/24/32-bit int, 32-bit float)로 덮어쓴다. 비-WAV·데모 트랙은 `Ctrl+Shift+S`(`원본이름.wav`, 16-bit)로 분기하며, 데모 트랙 생성 시 `current_filepath`를 비운다. `save_wav`는 Windows 예약 장치명·끝 점/공백·0 샘플레이트·채널 길이 불일치를 거부하고, 동일 디렉터리 고유 임시 파일(`PID.SEQ.tmp`)에 기록한 뒤 교체한다.
4. **MP3/OGG Gapless 디코딩 (`io.rs`):** Symphonia `FormatOptions { enable_gapless: true }`를 유지한다(비활성 시 LAME 192k 기준 +1105샘플 ≈ +25.06ms 밀림).
   - 여는 파일의 크기 상한 `MAX_TOTAL_SAMPLES`는 2Gi 샘플(48kHz 스테레오 약 6.2시간)이다. 512Mi이던 때는 93분을 넘는 녹음을 못 열었다(2026-12-26).
5. **입력 충돌 및 배속 분업 (`shortcuts.rs`, `tempo.rs`):** `ctx.wants_keyboard_input()`일 때는 `Ctrl+Shift+S` → `Ctrl+S` → `Ctrl+O` 순으로만 처리(`consume_key`는 Shift를 무시하므로 `Ctrl+Shift+S` 선검사 필수). BPM 자동 추정은 소리만으로 배속을 정하지 않으며, 탭 템포(4회+) 우선 또는 `105~210 BPM` 접기 원칙을 유지한다.

## 빌드, 테스트 및 시스템 등록 명령
```powershell
# 빌드 및 실행 / 릴리즈 빌드
cargo run
cargo build --release

# 단위 테스트 (타임코드 자리올림, 재생 리샘플링·재생헤드, WAV 포맷 왕복, BPM 추정·탭 템포)
cargo test

# 탐색기 우클릭 "연결 프로그램" 등록 / 해제 (HKCU, 관리자 권한 불필요)
.\register_open_with.ps1
.\register_open_with.ps1 -Unregister
```

## 상세 문서 라우팅 (`docs/`)
| 작업 영역 | 문서 | 포함 내용 |
|---|---|---|
| 아키텍처·모듈·OS 연동 | [docs/architecture-and-modules.md](docs/architecture-and-modules.md) | 기술 스택 버전, `src/audio/`·`src/ui/`·`src/app/` 모듈 구조, `argv[1]`·드래그&드롭·`register_open_with.ps1` |
| 재생·파일 I/O·BPM 추정 | [docs/audio-playback-and-tempo.md](docs/audio-playback-and-tempo.md) | `PlayClock` 지연 보정, gapless 실측, WAV 저장 보호, BPM·오프셋 5단계 파이프라인, 탭 템포, 배속 판정 Dead Ends |
| 파형 UI·타임코드·단축키 | [docs/ui-waveform-and-controls.md](docs/ui-waveform-and-controls.md) | `offset tool` 연계 BPM 그리드, 0.1ms 타임코드, 오실로스코프 3단계 렌더링, 스크러빙/조그 휠, 동적 룰러, 전체 단축키 |
