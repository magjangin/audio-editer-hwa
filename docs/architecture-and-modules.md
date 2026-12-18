[한국어](architecture-and-modules.md) · [English](../docs-en/architecture-and-modules.md) · [日本語](../docs-ja/architecture-and-modules.md) · [简体中文](../docs-zh-CN/architecture-and-modules.md)

# 아키텍처, 모듈 구조 및 시스템 연동

## 1. 프로젝트 아키텍처 & 런타임 스택
- **Package:** `audition_rs` (`v0.1.0`)
- **Language & Edition:** Rust (Edition 2021)
- **GUI & Graphics Framework:** `eframe` / `egui 0.29` (`wgpu` 하드웨어 가속 백엔드)
- **Typography & Localization:** Windows 시스템 맑은 고딕(`malgun.ttf`) 기반의 선명한 한국어 UI
- **Audio Output Engine:** `cpal 0.15` (저지연 크로스 플랫폼 오디오 스트리밍)
- **Audio Decoding / File I/O:**
  - `hound 3.5` (무손실 WAV 16/24/32-bit int 및 32-bit Float 고속 인코딩/디코딩)
  - `symphonia 0.5` (OGG Vorbis, MP3, FLAC, AAC 등 범용 오디오 디코더 내장)
- **Native File Dialog:** `rfd 0.15` (WAV, OGG, MP3, FLAC 필터 지원)

## 2. 핵심 모듈 구조
- `src/audio/buffer.rs`: 채널별 샘플 버퍼, 다단계 피크 밉맵, DSP 편집 연산, 묵음 삽입, 톤 제너레이터
- `src/audio/marker.rs`: 마커(Marker) 데이터 모델 및 색상 팔레트
- `src/audio/playback.rs`: CPAL 저지연 재생 엔진(선형 보간 리샘플링), 원자적 재생헤드/피크 미터 컨트롤러, 출력 지연 보정 `playhead_sample()`
- `src/audio/tempo.rs`: BPM·오프셋 자동 추정(`OnsetEnvelope`, `TempoEstimate`), 탭 템포(`TapTempo`)
- `src/audio/io.rs`: Hound(WAV) 및 Symphonia(OGG, MP3, FLAC 등, gapless) 디코딩, `WavFormat`(16/24/32-bit int·32-bit float) WAV 내보내기
- `src/ui/theme.rs`: Audition 다크 & 민트 테마 및 맑은 고딕 한글 폰트 적용
- `src/ui/waveform_view/`: 메인 파형 에디터 뷰 (책임별 하위 모듈로 분할)
  - `mod.rs`: `WaveformView` 구조체, 레이아웃 오케스트레이션(`show`), 공용 좌표 헬퍼(`time_to_x`, `pixel_to_sample`, `current_time`)
  - `state.rs`: `WaveformViewState`(뷰포트/줌/팬/선택 상태), `BpmSettings`(BPM 틱·스냅 계산), `OverviewDragMode`
  - `timecode.rs`: 타임코드 포맷 함수 (`format_precise_timestamp` 등, 소수점 4자리)
  - `toolbar.rs`: 줌 툴바, 롱프레스 연속 이동 버튼, BPM 컨트롤 바(오프셋, 스냅, 비트 점프)
  - `overview.rs`: 상단 미니맵 오버뷰 & 뷰포트 조그 휠(팬/리사이즈)
  - `input.rs`: 휠 줌/팬, 손 도구 패닝, 재생헤드 스크러빙(비트 스냅), 선택 영역 드래그, 가장자리 오토 스크롤
  - `ruler.rs`: 동적 룰러(텍스트 겹침 방지) & BPM 마디/비트 그리드
  - `waveform.rs`: 오실로스코프 파형 3단계 렌더링(샘플 곡선/피크 트레이스/엔벨로프) & dB 스케일
  - `overlays.rs`: 선택 영역, 마커, 재생헤드 핀 오버레이
- `src/ui/transport_bar.rs`: 한국어 트랜스포트 바 (소수점 4자리 타임코드 표시, 볼륨 슬라이더, 듀얼 VU 미터)
- `src/app/`: 최상위 앱 (책임별 하위 모듈로 분할)
  - `mod.rs`: `AuditionApp` 구조체, 초기화, `eframe::App::update` 패널 디스패치
  - `history.rs`: Undo/Redo 스냅샷 스택 (최대 30단계)
  - `file_ops.rs`: 오디오 열기 / WAV 저장 대화상자
  - `edit_ops.rs`: 잘라내기/복사/붙여넣기/삭제, 마커 추가, 묵음 삽입, DSP(게인·노멀라이즈·페이드·묵음화)
  - `shortcuts.rs`: 키보드 단축키 처리
  - `menu_bar.rs`: 통합 메뉴바(한국어)
  - `panels.rs`: 트랜스포트/상태 줄, 묵음 삽입 모달, 좌측 마커 사이드바(소수점 4자리), 중앙 파형 영역

## 3. 탐색기 "연결 프로그램" / 드래그 & 드롭
- **실행 인자 자동 로드:** 실행 인자 첫 번째(`argv[1]`)가 파일이면 시작 시 자동 로드 (`AuditionApp::new` → `open_path`).
- **드래그 & 드롭:** 창 위로 오디오 파일을 드래그 & 드롭하면 즉시 로드 (`update`에서 `dropped_files` 처리).
- **`register_open_with.ps1`:** `HKCU\Software\Classes`에 `Applications\audition_rs.exe` + `AuditionRS.Audio` ProgID를 등록해 `wav`/`ogg`/`mp3`/`flac`/`m4a`/`aac` 우클릭 "연결 프로그램" 목록에 표시 (관리자 권한 불필요, `-Unregister`로 해제).
