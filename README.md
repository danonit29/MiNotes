<p align="center">
  <img src="assets/branding/minotes_logo_rounded_512.png" alt="MiNotes Logo" width="108" />
</p>

<h1 align="center">MiNotes</h1>

<p align="center">
  High-performance handwriting note-taking, digital notebook, infinite whiteboard, rich text note, and crisp <strong>Pure-Rust PDF reader/annotator</strong> for <strong>Windows Desktop</strong> and <strong>Android</strong>.<br />
  Powered by a <strong>Shared Rust Core (Edition 2024)</strong> connected to independent <strong>Flutter UI shells</strong> via a thin <strong>C-ABI FFI bridge</strong>.
</p>

<p align="center">
  <img src="https://img.shields.io/badge/Rust-Edition%202024-orange?logo=rust" alt="Rust Edition 2024" />
  <img src="https://img.shields.io/badge/Flutter-Windows%20%26%20Android-02569B?logo=flutter" alt="Flutter" />
  <img src="https://img.shields.io/badge/PDF-Pure%20Rust%20(No%20PDFium)-D33240" alt="Pure-Rust PDF" />
  <img src="https://img.shields.io/badge/Platform-Win%20x64%20%7C%20Android%20arm64--v8a-343438" alt="Platforms" />
  <img src="https://img.shields.io/badge/License-MIT%20%2F%20Apache--2.0-green" alt="License" />
</p>

---

## Screenshots

### Library Workspace (Dark Mode)
![MiNotes Library Dark Mode](assets/screenshots/library-dark.png)

### Crisp PDF Annotation & Aspect-Ratio Pages Sidebar
> Sample `University Physics.pdf` opened in the Editor with the auto-scrolled `Pages` sidebar showing real page aspect-ratio thumbnails, floating ink toolbar, and crisp `2×` supersampled Pure-Rust text rendering.

![MiNotes PDF Editor and Pages Sidebar](assets/screenshots/editor-pdf-sidebar.png)

---

## Table of Contents

- [Key Features](#key-features)
- [System Architecture](#system-architecture)
- [Repository Structure](#repository-structure)
- [Tech Stack](#tech-stack)
- [Prerequisites](#prerequisites)
- [Build & Run](#build--run)
- [Testing & Quality Checks](#testing--quality-checks)
- [Shortcuts & Quick Actions](#shortcuts--quick-actions)
- [Runtime Data Layout (`MiNoteData/`)](#runtime-data-layout-minotedata)
- [License](#license)

---

## Key Features

### 1. Low-Latency Cross-Platform Ink Engine
- **Windows Stylus Pipeline**: High-rate Windows Ink (`WM_POINTER*`, `GetPointerPenInfoHistory`) alongside Flutter `PointerEvent` (`stylus`, `invertedStylus`, pressure, tilt), tuned for **XP-Pen** drawing tablets. `Wintab32.dll` presence is probed for diagnostics only.
- **Android Stylus Pipeline**: `unbuffered stylus dispatch` (`requestUnbufferedDispatch` on API 30+, per-gesture on API 24–29), synchronous `MotionEvent` historical replay (up to 16 samples/event), and batched FFI ingestion (`minote_pen_input_batch`).
- **Timestamp Preservation & Palm Rejection**: Preserves original `timestamp_us` deltas across FFI, with dual-layer palm rejection (Dart window + Rust `last_stylus_event_us` 300 ms).
- **Smooth Stroke Modeling**: `SlidingWindowModeler` (Google Ink port), `OneEuroFilter`, `catmull_rom_resample`, and configurable pressure curves (`gamma`, sensitivity, minimum output) with an interactive Pen Test Pad in Settings.
- **Tools**: Fountain Pen, Ballpoint, Pencil, Highlighter, Laser Trail, Stroke / Partial Eraser (`rstar` R-Tree), Ruler Snap, Study Tape, Smart Shapes (Line, Rectangle, Ellipse, Triangle, Diamond, Arrow), and freeform Lasso transform.

### 2. Crisp Pure-Rust PDF Reader & Vector Annotation
- **Zero PDFium Policy**: Powered purely by Rust (`hayro 0.9.0` + `memmap2` + `LruTileCache` with `512×512px` tiles and `catch_unwind` isolation). PDFium (`pdfium-render`, `pdfium.dll`, `libpdfium.so`) is strictly never bundled or used.
- **Sharp Rendering Quality**: `2×` supersampling with sRGB box downscale, rotated tile grid alignment, exact pixel-size cache keys, and worker-side `RenderCache` reuse to keep text crisp without blocking the UI thread.
- **Reading Color Presets**: `Original`, `Sepia`, `NightDark` (with proper dark-mode inversion handling), and `HighContrastYellow` — independent from the UI Dark/Light theme.
- **Navigation & Editing**: PDF Outline, full-text search (`TextCollector` & `SearchHit`), Bookmarks, 3 layout modes (`ContinuousVertical`, `SinglePage`, `TwoPageSpread`), cursor-anchored zoom, `Back / Forward` history, Rotate/Delete/Merge/Split (`lopdf`), and Vector PDF export preserving variable-width ink capsules and transparent `ExtGState` highlights.

### 3. Smart Pages Sidebar & Memory-Safe Thumbnails (50–1000+ Pages)
- **Real Page Aspect Ratios**: `pages_meta` exposes `width_pt`, `height_pt`, and `rotation_deg` so portrait, landscape, and mixed-size PDFs render accurately with zero letterbox/pillarbox margins or layout jump.
- **Auto-Scroll Sync**: Scrolling the main canvas automatically scrolls the `Pages` / `Bookmarks` sidebar smoothly to keep the active page in view, using prefix-sum offsets + `itemExtentBuilder` for $O(1)$ scrolling even with variable-height pages.
- **Viewport-Windowed LRU Loader**: Removes hardcoded page limits and prioritizes `currentPage` → visible range → `±8` prefetch buffer with a strict GPU texture cap (**Desktop: `84`**, **Android: `48`**), automatically evicting and disposing distant `ui.Image` entries.
- **Low-RAM Tight Thumbnails**: Rust computes exact tight `(tw, th)` dimensions without baked gray padding, scales PDF backdrops dynamically (saving ~5–10× RAM in `LruTileCache` vs fixed scaling), and retries cleanly once async PDF workers finish.

### 4. Modern Library & Crash-Resilient Persistence
- **Custom Borderless Win32 Chrome**: Native Windows titlebar (`WM_NCCALCSIZE`, `WM_NCHITTEST`) with smooth Dark and Light themes.
- **Browser-Style Tabs & Resizable Sidebar**: Multi-document tabs with inline renaming, drag-to-resize/snap-collapse folder tree, and Android-native responsive layouts (`< 720dp` phone + tablet, `ACTION_VIEW` intents, `MediaStore.Downloads` export).
- **Smart Cover Thumbnails**: Notebooks and Whiteboards capture your last viewport position & zoom; PDFs, Image Annotations, and Text Documents keep Page 1 as a stable cover.
- **Atomic Persistence & Recovery**: `.tmp` ➔ `sync_all()` ➔ rename atomic writes, binary `.ink` format (`MNIK` + `CRC32`), SQLite `WAL + FTS5`, `operations.log` crash recovery replay, 15s auto-save, and `.minote` Zstd archives.

---

## System Architecture

MiNotes enforces a strict unidirectional dependency graph across **8 Rust crates** (`L0` ➔ `L6`, zero circular dependencies, `unsafe_code = "deny"` at workspace level):

### Dependency Graph (`L0` ➔ `L6`)

```mermaid
flowchart TD
    UI_D["minote.desktop.flutter (L6)<br/>MiNotes.exe (Windows)"] --> FFI
    UI_A["minote.android.flutter (L6)<br/>APK (arm64-v8a)"] --> FFI
    FFI["minote-ffi (L5)<br/>Thin C-ABI Bridge + RfdFileDialog"] --> APP["minote-app (L4)<br/>Headless Core (commands, input, worker, pdf_builder)"]
    FFI --> PLAT["minote-platform (L4)<br/>Win32PenProvider / FallbackPenProvider"]
    APP --> GFX["minote-graphics (L3)<br/>6-Layer Compositor, StaticPageCache, LruTileCache"]
    APP --> STOR["minote-storage (L3)<br/>SQLite WAL/FTS5, MNIK, Zstd, Undo/Redo"]
    APP --> ENG["minote-engine (L2)<br/>Document, Ink, Brush, Selection, Viewport"]
    APP --> PDF["minote-pdf (L1)<br/>Hayro 0.9, Lopdf 0.48, Pool, ReadingParams, PDF Export"]
    GFX --> ENG
    GFX --> PDF
    STOR --> ENG
    ENG --> CORE["minote-core (L0)<br/>IDs, Coords, Tile, ReadingColors, PenEvent, PenInputProvider"]
    PDF --> CORE
    PLAT --> CORE
```

### Runtime Data Flow (Pen, PDF Tiles & Thumbnails)

```mermaid
flowchart LR
    PEN["Stylus / Mouse<br/>(Win32 WM_POINTER* / Android Unbuffered + History)"] --> BRIDGE["minote_pen_input / batch<br/>(preserve timestamp_us delta)"]
    BRIDGE --> INP["minote-app::input<br/>(palm rejection 300ms, eraser, lasso, shape)"]
    INP --> ENG["minote-engine<br/>(SlidingWindow, OneEuro, R-Tree, History)"]
    ENG --> WRK["FrameRenderWorker<br/>(minote-graphics + LruTileCache)"]
    WRK --> UI["Flutter GPU Live Overlay<br/>+ Straight RGBA8 Frame"]
    EXP["minote-app::export::pdf_builder"] --> LOPDF["minote-pdf::LopdfEditor<br/>(vector PDF + XObjects)"]
```

| Layer | Crate / Module | Responsibility |
| :--- | :--- | :--- |
| `L0` | `crates/minote-core` | Pure domain types (`DocId`, `PageId`, `StrokeId`...), 5 coordinate spaces + `PageTransform` + `Tile`, `ReadingPreset`/`ReadingColors` data, `PenSample`, `PenEvent`, `PenInputProvider`, `ThemeTokens`, `PageRevisions`, `MiNoteError`. |
| `L1` | `crates/minote-pdf` | `PdfBackend`, `HayroPdfBackend` (`memmap2`, `512×512` tiles, `2×` supersampling), `PdfRenderPool`, `TextCollector`, `ReadingParams`, `LopdfEditor`, golden benchmark suite & vector PDF export. |
| `L2` | `crates/minote-engine` | `StrokeBuilder` (`SlidingWindowModeler`, `OneEuroFilter`), `brush` ribbon contour, `SmartShape`, `StrokeSpatialIndex` (`rstar` R-Tree), `NoteDocument`, `ViewportEngine`. |
| `L3` | `crates/minote-storage` | `atomic_write_bytes`, `binary_ink` (`MNIK` + `CRC32`), `LibraryDb` (SQLite WAL + FTS5), `OperationJournal`, `HistoryManager`, `.minote` Zstd archive. |
| `L3` | `crates/minote-graphics` | 6-layer `tiny-skia` compositor, `parley` + `fontique` + `skrifa` rich text, `resvg`/`usvg` SVG, `StaticPageCache`, `LruTileCache`, tight aspect-ratio thumbnail rendering. |
| `L4` | `crates/minote-platform` | `Win32PenProvider` (`SetWindowSubclass`, `GetPointerPenInfoHistory`, `Wintab32.dll` probe) and `FallbackPenProvider`. |
| `L4` | `crates/minote-app` | Headless `MiNoteApp` (zero `unsafe`, zero `rfd`): `commands/`, `input/`, `runtime.rs`, `dialog.rs`, `export/pdf_builder.rs`, `bridge/` (`dto`, `snapshot`, `worker`, `cover_thumb`). |
| `L5` | `crates/minote-ffi` | Thin `cdylib` C-ABI bridge (`minote_ffi.dll` / `libminote_ffi.so`), 20 `extern "C"` functions including `minote_pen_input_batch`, `ffi_guard_*`, `RfdFileDialog` (non-Android). |
| `L6` | `minote.desktop.flutter` & `minote.android.flutter` | Separate Flutter shells for Windows (`MiNotes.exe`) and Android (`arm64-v8a` APK, API 24+). |

---

## Repository Structure

```text
MiNotes/
├── Cargo.toml                  # Rust workspace (8 crates, Edition 2024, unsafe_code = "deny")
├── Cargo.lock                  # Locked Rust dependency tree
├── build.bat                   # End-to-end Windows verification, build, and smoke-test script
├── build_android.bat           # End-to-end Android verification & release APK build script
├── clippy.toml                 # Clippy complexity thresholds
├── rustfmt.toml                # Rust formatting rules (max_width = 110)
├── workflow.md                 # Internal technical specification & runtime workflows (SSOT)
├── assets/
│   ├── branding/               # Official app logos & platform icons
│   └── screenshots/            # README screenshots
├── shaders/                    # WGSL shaders (ink, highlighter, paper, compositor)
├── crates/                     # 8-crate Shared Rust Core (L0 -> L5)
├── minote.desktop.flutter/     # Windows Desktop Flutter shell (MiNotes.exe + minote_ffi.dll)
└── minote.android.flutter/     # Android Flutter shell (arm64-v8a, API 24+, libminote_ffi.so)
```

---

## Tech Stack

- **Rust (Edition 2024)**: `hayro 0.9`, `lopdf 0.48`, `tiny-skia 0.12`, `parley 0.14`, `fontique 0.14`, `skrifa 0.50`, `resvg 0.51`, `kurbo 0.13`, `glam 0.29`, `rstar 0.12`, `rusqlite 0.32` (bundled + FTS5), `zstd 0.13`, `memmap2 0.9`, `crossbeam-channel`, `windows-sys 0.59`.
- **Flutter (`3.50+` / Dart `^3.14.0`)**: `material_ui ^1.1.0`, `ffi ^2.1.3`, `flutter_lints ^6.0.0`, Win32 C++ runner (`/W4 /WX`), Android Kotlin Gradle DSL (`arm64-v8a`, `API 24+`).

---

## Prerequisites

### Windows Desktop (x64)
1. **Rust toolchain** (`stable-x86_64-pc-windows-msvc`, Edition 2024) with `cargo` and `clippy`.
2. **Flutter SDK** supporting Dart `^3.14.0` and Windows Desktop.
3. **Visual Studio 2022** (or Build Tools) with the **Desktop development with C++** workload (MSVC, Windows SDK, CMake).

### Android (`arm64-v8a`, API 24+)
1. **Rust Android target** (`rustup target add aarch64-linux-android`) and `cargo-ndk`.
2. **Android SDK & NDK** (`28.2.13676358`).
3. Release signing keystore configured via `minote.android.flutter/android/key.properties` (gitignored).

---

## Build & Run

### Windows — One-Step Build (`build.bat`)

```bat
build.bat
```

Runs `cargo clippy`, `cargo test`, `cargo build --release -p minote-ffi`, `flutter analyze`, `flutter test`, `flutter build windows --release`, and a startup smoke test (`MiNotes.exe --smoke-exit-ms 2000`).

Release artifacts:
- `minote.desktop.flutter\build\windows\x64\runner\Release\MiNotes.exe`
- `minote.desktop.flutter\build\windows\x64\runner\Release\minote_ffi.dll`

### Windows — Manual Step-by-Step (PowerShell)

```powershell
# 1. Build the Rust FFI shared library
cargo build --release -p minote-ffi

# 2. Run in Debug mode or build Release
Set-Location .\minote.desktop.flutter
flutter pub get
flutter run -d windows
# Or:
flutter build windows --release
```

### Android — One-Step Build (`build_android.bat`)

```bat
build_android.bat
```

Builds `libminote_ffi.so` via `cargo ndk -t arm64-v8a --platform 24`, runs `flutter analyze` and `flutter test`, and produces `app-release.apk`.

---

## Testing & Quality Checks

The project enforces **0 Errors, 0 Warnings** across Rust, Windows Flutter, and Android Flutter:

```powershell
# Rust checks & golden benchmarks
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace

# Desktop Flutter checks
Set-Location .\minote.desktop.flutter
flutter analyze
flutter test

# Desktop smoke test (clean exit with code 0 after 2 seconds)
& ".\build\windows\x64\runner\Release\MiNotes.exe" --smoke-exit-ms 2000

# Android Flutter checks
Set-Location ..\minote.android.flutter
flutter analyze
flutter test
```

---

## Shortcuts & Quick Actions

| Shortcut / Gesture | Action |
| :--- | :--- |
| `Ctrl + K` | Search documents |
| `Ctrl + Z` | Undo |
| `Ctrl + Y` or `Ctrl + Shift + Z` | Redo |
| `Ctrl + W` | Close active tab |
| `F11` | Toggle fullscreen |
| `Delete` | Delete selected strokes / objects |
| **Double-click** active tab title / Right-click tab / `▾` arrow | View edit info & rename document inline |
| **Drag right edge of Sidebar** all the way in | Automatically snap-collapse sidebar into an icon rail |

---

## Runtime Data Layout (`MiNoteData/`)

On launch, MiNotes initializes `MiNoteData/` (configurable via `MINOTE_DATA_DIR`, defaulting to the working directory or next to `MiNotes.exe`) and seeds sample notebooks and a sample PDF if the library is empty:

```text
MiNoteData/
├── library.db                   # SQLite WAL + FTS5 (folders, documents, favorites, trash, reading positions)
├── settings.toml                # User settings (theme, pen config, PDF backend)
├── documents/{doc-uuid}/
│   ├── manifest.json            # Document metadata & page list (atomic write)
│   ├── cover_thumb_v2.png       # Cover / viewport thumbnail cache
│   ├── pages/{page-uuid}.ink    # Binary ink strokes ("MNIK" + CRC32)
│   ├── assets/original.pdf      # Immutable original PDF asset
│   └── history/operations.log   # Crash-recovery operation journal
├── cache/
├── recovery/
└── backups/
```

---

## License

Dual-licensed under **MIT OR Apache-2.0** (see `Cargo.toml`).
