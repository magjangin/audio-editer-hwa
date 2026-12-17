[한국어](README.md) · [English](README.en.md) · [日本語](README.ja.md) · [简体中文](README.zh-CN.md)

> この文書は韓国語 README の翻訳です。

<div align="center">

# 🎧 Audition-RS

**Adobe Audition スタイルの波形（Waveform）オーディオエディタ — 純粋な Rust で実装**

リズムゲームの譜面制作 / オフセット作業のための **BPM ビートグリッド** と **0.1ms 超高精度タイムコード** を内蔵

![Rust](https://img.shields.io/badge/Rust-2021-orange?logo=rust)
![egui](https://img.shields.io/badge/GUI-egui%200.29%20(wgpu)-blue)
![Platform](https://img.shields.io/badge/Platform-Windows-0078D6?logo=windows)

[**⬇ 単体実行 exe のダウンロード（Releases）**](https://github.com/magjangin/audio-editer-hwa/releases/latest)

</div>

---

## ✨ 主な機能

### 🌊 波形編集
- **オシロスコープ波形レンダリング** — Audition のように連続した曲線で描くため、高倍率ズームでも振動周期・トランジェントがくっきり
- 多段階ピークミップマップで、長い曲でもなめらかにズーム/スクロール
- 切り取り · コピー · 貼り付け · 削除、**Undo/Redo（30 段階）**
- ゲイン、ノーマライズ、フェードイン/アウト、無音化、**無音の挿入**
- マーカーの追加 / サイドバーのマーカー一覧

### 🎵 リズムゲーム用 BPM ビートグリッド
- 小節の長さ `240 / BPM`（BMS のティック計算式）に基づく小節線（オレンジ）・拍線（水色、1/4 ～ 1/64）
- **📍 現在位置を 0 小節に設定** — ワンクリックでオフセット同期
- **⏮ 前の拍 / 次の拍 ⏭** へのジャンプ & 自動センタリング
- **🧲 ビートマグネットスナップ** — 再生ヘッドが最も近い拍に吸着
- **🔎 BPM 自動推定** — キック・スネアのアタックを解析して BPM と 0 小節のオフセットを提案（倍・半分のテンポは `×2`/`÷2` で補正）
- **👆 タップテンポ（T）** — 拍に合わせて叩いて BPM を測定。自動推定で倍率を判断する基準としても使用
- **オフセット −1 拍 / +1 拍** — ダウンビートを 1 拍ずつ移動

### ⏱ 超高精度タイムコード
- タイムコード・選択範囲・ルーラー・マーカーのすべてを **小数点以下 4 桁（0.0001 秒）** で表示
- ズーム倍率に応じてラベルが重ならない動的ルーラー

### 🖱 操作性
- ルーラーの赤い再生ヘッドのピンをつかんで **スクラブ**、端でオートスクロール
- 上部ミニマップのビューポートを **ジョグホイール** のようにドラッグ
- `◀ 이동` / `이동 ▶`（移動）を長押しすると連続スクロール

### 📂 ファイル
- 開く: **WAV, OGG, MP3, FLAC, M4A/AAC**（symphonia / hound）
- 保存: WAV
- **エクスプローラーの「プログラムから開く」**、exe へのドラッグ、**ウィンドウへのドラッグ & ドロップ** で直接開けます

---

## 🚀 インストール & 実行

### 方法 1 — 単体 exe（おすすめ）
1. [Releases](https://github.com/magjangin/audio-editer-hwa/releases/latest) から `audition_rs.exe` をダウンロード
2. 好きなフォルダに置いて実行 — **インストール・ランタイム（VC++ 再頒布可能パッケージ）不要**

> Windows 10/11 x64。韓国語 UI はシステムフォント `맑은 고딕`（Malgun Gothic）を使用します。

### 方法 2 — ソースからビルド
```powershell
git clone https://github.com/magjangin/audio-editer-hwa.git
cd audio-editer-hwa
cargo build --release
# → target\release\audition_rs.exe
```

### 右クリックの「プログラムから開く」に登録（任意）
exe と同じ場所を基準に実行:
```powershell
powershell -ExecutionPolicy Bypass -File .\register_open_with.ps1 -ExePath .\audition_rs.exe
# 登録解除
powershell -ExecutionPolicy Bypass -File .\register_open_with.ps1 -Unregister
```
現在のユーザー（HKCU）にのみ登録されるため、管理者権限は不要です。

---

## ⌨ ショートカットキー

| キー | 動作 |
|---|---|
| `Space` | 再生 / 一時停止 |
| `Home` | 先頭へ |
| `M` | 現在位置にマーカーを追加 |
| `Ctrl + A` | すべて選択 |
| `Ctrl + Z` / `Ctrl + Y` | 元に戻す / やり直し |
| `Ctrl + X` / `C` / `V` | 切り取り / コピー / 貼り付け |
| `Delete` / `Backspace` | 選択範囲を削除 |
| `Ctrl + O` / `Ctrl + S` | 開く / WAV で保存（MP3・OGG などの元ファイルは上書きせず、別名で保存） |
| `Ctrl + Shift + S` | 名前を付けて保存 |
| マウスホイール | カーソルを中心にズーム |
| `Shift + ホイール` | 水平スクロール |
| `Alt + ホイール` | 振幅の拡大/縮小 |
| 中ボタン / 右クリックドラッグ | 手のひらツールでパン |

---

## 🛠 技術スタック

| 領域 | ライブラリ |
|---|---|
| GUI | `eframe` / `egui 0.29`（wgpu） |
| オーディオ出力 | `cpal 0.15` |
| デコード | `hound 3.5`（WAV）、`symphonia 0.5`（OGG/MP3/FLAC/AAC） |
| ファイルダイアログ | `rfd 0.15` |

```
src/
├─ audio/        バッファ・ミップマップ・DSP、マーカー、CPAL 再生エンジン、ファイル I/O
├─ ui/
│  ├─ waveform_view/  ツールバー・ミニマップ・入力・ルーラー・波形・オーバーレイ
│  ├─ transport_bar.rs
│  └─ theme.rs
└─ app/          アプリの状態、Undo/Redo、ファイル/編集コマンド、ショートカット、メニュー、パネル
```

---

<div align="center">

Made by **화영왕 (Hwa-young-wang)** · Muse Dash Archive & Custom Project

</div>
