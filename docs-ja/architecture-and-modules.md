[한국어](../docs/architecture-and-modules.md) · [English](../docs-en/architecture-and-modules.md) · [日本語](architecture-and-modules.md) · [简体中文](../docs-zh-CN/architecture-and-modules.md)

> このドキュメントは韓国語版の翻訳です。

# アーキテクチャ・モジュール構成およびシステム連携

## 1. プロジェクトアーキテクチャ & ランタイムスタック
- **Package:** `audition_rs` (`v0.1.0`)
- **Language & Edition:** Rust (Edition 2021)
- **GUI & Graphics Framework:** `eframe` / `egui 0.29`（`wgpu` ハードウェアアクセラレーションバックエンド）
- **Typography & Localization:** Windows システムの Malgun Gothic（`malgun.ttf`）をベースにした鮮明な韓国語 UI
- **Audio Output Engine:** `cpal 0.15`（低遅延クロスプラットフォームオーディオストリーミング）
- **Audio Decoding / File I/O:**
  - `hound 3.5`（ロスレス WAV 16/24/32-bit int および 32-bit Float の高速エンコード／デコード）
  - `symphonia 0.5`（OGG Vorbis、MP3、FLAC、AAC などの汎用オーディオデコーダー内蔵）
- **Native File Dialog:** `rfd 0.15`（WAV、OGG、MP3、FLAC フィルター対応）

## 2. コアモジュール構成
- `src/audio/buffer.rs`: チャンネル別サンプルバッファ、多段階ピークミップマップ、DSP 編集演算、無音挿入、トーンジェネレーター
- `src/audio/marker.rs`: マーカー（Marker）データモデルおよびカラーパレット
- `src/audio/playback.rs`: CPAL 低遅延再生エンジン（線形補間リサンプリング）、アトミックな再生ヘッド／ピークメーターコントローラー、出力遅延補正付き `playhead_sample()`
- `src/audio/tempo.rs`: BPM・オフセット自動推定（`OnsetEnvelope`、`TempoEstimate`）、タップテンポ（`TapTempo`）
- `src/audio/io.rs`: Hound（WAV）および Symphonia（OGG、MP3、FLAC など、ギャップレス）デコード、`WavFormat`（16/24/32-bit int・32-bit float）WAV 書き出し
- `src/ui/theme.rs`: Audition ダーク＆ミントテーマおよび Malgun Gothic ハングルフォント設定
- `src/ui/waveform_view/`: メイン波形エディタビュー（責務別のサブモジュールに分割）
  - `mod.rs`: `WaveformView` 構造体、レイアウト制御（`show`）、共通座標ヘルパー（`time_to_x`、`pixel_to_sample`、`current_time`）
  - `state.rs`: `WaveformViewState`（ビューポート／ズーム／パン／選択状態）、`BpmSettings`（BPM ティック・スナップ計算）、`OverviewDragMode`
  - `timecode.rs`: タイムコードフォーマット関数（`format_precise_timestamp` など、小数点以下 4 桁）
  - `toolbar.rs`: ズームツールバー、長押し連続移動ボタン、BPM コントロールバー（オフセット、スナップ、拍ジャンプ）
  - `overview.rs`: 上部ミニマップオーバービュー & ビューポートジョグホイール（パン／リサイズ）
  - `input.rs`: ホイールズーム／パン、手のひらツールパン、再生ヘッドスクラブ（ビートスナップ対応）、選択範囲ドラッグ、端でのオートスクロール
  - `ruler.rs`: 動的ルーラー（テキスト重複防止）& BPM 小節／拍グリッド
  - `waveform.rs`: オシロスコープ波形 3 段階レンダリング（サンプル曲線／ピークトレース／エンベロープ）& dB スケール
  - `overlays.rs`: 選択範囲、マーカー、再生ヘッドピンオーバーレイ
- `src/ui/transport_bar.rs`: 韓国語トランスポートバー（小数点以下 4 桁タイムコード表示、ボリュームスライダー、デュアル VU メーター）
- `src/app/`: 最上位アプリ（責務別のサブモジュールに分割）
  - `mod.rs`: `AuditionApp` 構造体、初期化、`eframe::App::update` パネルディスパッチ
  - `history.rs`: Undo/Redo スナップショットスタック（最大 30 段階）
  - `file_ops.rs`: オーディオを開く／WAV 保存ダイアログ
  - `edit_ops.rs`: 切り取り／コピー／貼り付け／削除、マーカー追加、無音挿入、DSP（ゲイン・ノーマライズ・フェード・無音化）
  - `shortcuts.rs`: キーボードショートカット処理
  - `menu_bar.rs`: 統合メニューバー（韓国語）
  - `panels.rs`: トランスポート／ステータスバー、無音挿入モーダル、左マーカーサイドバー（小数点以下 4 桁）、中央波形エリア

## 3. エクスプローラー「プログラムから開く」 / ドラッグ＆ドロップ
- **起動引数による自動読み込み:** 最初の起動引数（`argv[1]`）がファイルであれば起動時に自動読み込みします（`AuditionApp::new` → `open_path`）。
- **ドラッグ＆ドロップ:** ウィンドウ上にオーディオファイルをドラッグ＆ドロップすると即座に読み込みます（`update` 内で `dropped_files` を処理）。
- **`register_open_with.ps1`:** `HKCU\Software\Classes` に `Applications\audition_rs.exe` + `AuditionRS.Audio` ProgID を登録し、`wav`/`ogg`/`mp3`/`flac`/`m4a`/`aac` の右クリック「プログラムから開く」一覧に表示します（管理者権限不要、`-Unregister` で登録解除）。
