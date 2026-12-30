# MiNotes

A high-performance handwriting note-taking, digital notebook, infinite whiteboard, text note, and PDF reader/annotator desktop application for Windows — built on a hybrid **Flutter Desktop UI + Shared Rust Core (Edition 2024)** architecture via a **C-ABI FFI bridge (`minote_ffi.dll`)**, tuned for **XP-Pen** drawing tablets as well as mouse and keyboard workflows.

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

### 1. Low-Latency Ink Engine & XP-Pen Stylus Pipeline
- **High-rate hardware pen input**: Supports Windows Ink (`WM_POINTER*`, `GetPointerPenInfoHistory`) alongside Flutter `PointerEvent` (`stylus`, `invertedStylus`, pressure, tilt). WinTab driver presence (`Wintab32.dll`) is probed in `System32` for diagnostics only; native WinTab packet ingestion is not yet supported.
- **Palm Rejection & Pressure Curves**: Configurable pressure curve (`gamma`, sensitivity, minimum output) with an interactive Pen Test Pad in Settings.
- **Smooth Stroke Modeling**: Combines `OneEuroFilter`, `catmull_rom_resample`, `MotionPredictor`, and `ink-stroke-modeler-rs` to render variable-width ribbon contours smoothly at 60–144 FPS.
- **Tools**: Fountain Pen, Ballpoint, Pencil, Highlighter, Laser Trail, Stroke / Partial Eraser (powered by `rstar` R-Tree), Ruler Snap, Study Tape, and Smart Shapes (Line, Rectangle, Ellipse, Triangle, Diamond, Arrow).
- **Lasso & Object Transform**: Freeform selection to move, scale, rotate, and recolor strokes and shapes.

### 2. Crisp PDF Reader & Vector Annotation
- **Pure-Rust multithreaded rendering** (`hayro 0.9.0` + `memmap2` + `LruTileCache` with `512×512px` tiles and `catch_unwind` isolation) to keep text sharp without blocking the UI thread.
- **Navigation**: PDF Outline, full-text search (`TextCollector` & `SearchHit`), Bookmarks, 3 layout modes (`ContinuousVertical`, `SinglePage`, `TwoPageSpread`), cursor-anchored zoom, and `Back / Forward` page history.
- **Reading Color Presets**: `Original`, `Sepia`, `NightDark`, `HighContrastYellow` (decoupled from the UI Dark/Light theme).
- **PDF Editing & Export**: Rotate, delete, merge, and split pages (`lopdf`), and export annotated documents as vector PDFs preserving variable-width ink capsules and transparent `ExtGState` highlights.

### 3. Modern Library & Browser-Style Tab Workspace
- **Custom Borderless Win32 Chrome**: Native Windows borderless window (`WM_NCCALCSIZE`, `WM_NCHITTEST`) with smooth Dark and Light themes.
- **Browser-Style Tabs**: Multi-document tabs, contextual MiNotes brand mark (visible in Editor, hidden on Home), tab info dropdown (`Last edit`, `Saved for offline`), and **inline document renaming** via double-clicking the active tab title, right-click menu, or tab dropdown arrow.
- **Resizable & Snap-Collapse Sidebar**: Drag the sidebar edge to resize, or drag all the way in to automatically snap-collapse into an icon rail; filter by `Documents`, `Favorites`, `Trash`, browse the folder `TREE` (with inline folder file preview, custom folder colors, and favorites).
- **Smart Cover Thumbnails**:
  - `Whiteboard`, `QuickNote`, and `Notebook`: automatically capture the user's current viewport position (pan/scroll) and zoom level when returning Home or switching/closing tabs.
  - `PdfDocument`, `ImageAnnotation`, and `TextDocument`: keep Page 1 as a stable cover for instant visual recognition.

### 4. Crash-Resilience & Atomic Persistence
- **Atomic Writes**: Writes to `.tmp` ➔ `sync_all()` ➔ size check ➔ atomic rename.
- **Operation Journal**: Appends operations to `operations.log` and automatically replays uncommitted edits (`replay_if_present`) on reopen after an unexpected exit; auto-saves every 15 seconds.
- **Compact Storage**: Binary `.ink` format (`MNIK` header + `CRC32` checksum), SQLite `WAL + FTS5` library database, and `.minote` archive export/import compressed with `Zstd`.

---

## System Architecture

MiNotes strictly separates the **Flutter UI shells** (`minote.desktop.flutter`, `minote.android.flutter`) from the **Shared Rust Core** across **8 crates** following a unidirectional dependency graph (`L0` ➔ `L6`, zero circular dependencies, zero redundant coupling):

### Dependency Graph (`L0` ➔ `L6`)

```mermaid
flowchart TD
    UI_D["minote.desktop.flutter (L6)<br/>MiNotes.exe"] --> FFI
    UI_A["minote.android.flutter (L6)<br/>APK (arm64-v8a)"] --> FFI
    FFI["minote-ffi (L5)<br/>Thin C-ABI Bridge + RfdFileDialog"] --> APP["minote-app (L4)<br/>Headless App (commands, input, worker, pdf_builder)"]
    FFI --> PLAT["minote-platform (L4)<br/>Win32PenProvider / FallbackPenProvider"]
    APP --> GFX["minote-graphics (L3)<br/>6-Layer Compositor, StaticPageCache, LruTileCache"]
    APP --> STOR["minote-storage (L3)<br/>SQLite WAL/FTS5, MNIK, Zstd, Undo/Redo"]
    APP --> ENG["minote-engine (L2)<br/>Document, Ink, Brush, Selection, Viewport"]
    APP --> PDF["minote-pdf (L1)<br/>Hayro, Lopdf, Pool, ReadingParams, PDF Export"]
    GFX --> ENG
    GFX --> PDF
    STOR --> ENG
    ENG --> CORE["minote-core (L0)<br/>IDs, Coords, Tile, ReadingColors, PenEvent, PenInputProvider"]
    PDF --> CORE
    PLAT --> CORE
```

### Runtime Data Flow (Pen, PDF Tiles & Export)

```mermaid
flowchart LR
    PEN["Stylus / Mouse<br/>(Win32 WM_POINTER* / Android Unbuffered + History)"] --> BRIDGE["minote_pen_input / batch<br/>(preserve timestamp_us delta)"]
    BRIDGE --> INP["minote-app::input<br/>(palm rejection 300ms, eraser, lasso, shape)"]
    INP --> ENG["minote-engine<br/>(OneEuro, SlidingWindow, R-Tree, History)"]
    ENG --> WRK["FrameRenderWorker<br/>(minote-graphics + LruTileCache)"]
    WRK --> UI["Flutter GPU Live Overlay<br/>+ Straight RGBA8 Frame"]
    EXP["minote-app::export::pdf_builder"] --> LOPDF["minote-pdf::LopdfEditor<br/>(vector PDF + XObjects)"]
```

| Layer | Crate / Module | Responsibility |
| :--- | :--- | :--- |
| `L0` | `crates/minote-core` | Pure domain types (`DocId`, `PageId`, `StrokeId`...), 5 coordinate spaces + `PageTransform` + `Tile`, `ReadingPreset`/`ReadingColors` (data only), `PenSample`, `PenEvent`, `PenInputProvider`, `PlatformCapabilities`, `ThemeTokens`, `PageRevisions`, `MiNoteError`. |
| `L1` | `crates/minote-pdf` | `PdfBackend` trait, `HayroPdfBackend` (`memmap2` + `512×512` tiles), `PdfRenderPool`, `TextCollector`, `ReadingParams` & pixel recolor, `LopdfEditor` & vector PDF export. |
| `L2` | `crates/minote-engine` | `StrokeBuilder` (`OneEuroFilter`, `MotionPredictor`), `brush` ribbon contour, `SmartShape`, `StrokeSpatialIndex` (`rstar` R-Tree), `NoteDocument`, `ViewportEngine`. No dependency on `minote-pdf`. |
| `L3` | `crates/minote-storage` | `atomic_write_bytes`, `binary_ink` (`MNIK` + `CRC32`), `LibraryDb` (SQLite WAL + FTS5), `OperationJournal`, `HistoryManager`, `.minote` archive. No dependency on `minote-pdf`. |
| `L3` | `crates/minote-graphics` | 6-layer `tiny-skia` compositor (`Paper` ➔ `PDF` ➔ `Objects/Tape` ➔ `Committed Ink` ➔ `Live Ink/Laser` ➔ `Overlay/Lasso/Ruler`), `StaticPageCache`, `LruTileCache` (`tile_cache.rs`). No dependency on `minote-storage`. |
| `L4` | `crates/minote-platform` | `Win32PenProvider` (`SetWindowSubclass`, `GetPointerPenInfoHistory`, `Wintab32.dll` probe) and `FallbackPenProvider`, implementing `minote_core::PenInputProvider` via `drain_events`. |
| `L4` | `crates/minote-app` | Headless `MiNoteApp` (zero `unsafe`, zero `rfd`): `commands/`, `input/` (palm rejection 300ms), `runtime.rs`, `dialog.rs` (`FileDialogPort`), `export/pdf_builder.rs`, `bridge/` (`dto`, `snapshot`, `worker`, `cover_thumb`), and integration tests without C-ABI. |
| `L5` | `crates/minote-ffi` | Thin `cdylib` C-ABI bridge (`minote_ffi.dll` / `libminote_ffi.so`), 20 `extern "C"` functions (including `minote_pen_input_batch`), `ffi_guard_*`, `ENGINE_POISONED`, `RfdFileDialog` (non-Android). |
| `L6` | `minote.desktop.flutter` & `minote.android.flutter` | Separate Flutter shells: Desktop (`MiNotes.exe`, custom Win32 borderless window, GPU overlay) and Android (`arm64-v8a` APK, unbuffered stylus dispatch + historical `MotionEvent` replay). |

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
├── shaders/                    # WGSL shaders (ink, highlighter, paper, compositor)
├── crates/
│   ├── minote-core/
│   ├── minote-pdf/
│   ├── minote-engine/
│   ├── minote-storage/
│   ├── minote-graphics/
│   ├── minote-platform/
│   ├── minote-app/
│   └── minote-ffi/
├── minote.desktop.flutter/
│   ├── pubspec.yaml            # Flutter dependencies (material_ui, ffi, cupertino_icons)
│   ├── windows/                # Win32 runner (borderless chrome & bundles minote_ffi.dll)
│   ├── lib/
│   │   ├── main.dart           # App entry point, global shortcuts, AnimatedSwitcher Library <-> Editor
│   │   ├── core/               # Design tokens, FFI bridge, Win32 controls, AppState & PenState
│   │   └── ui/                 # Library, Editor, Dialogs, Window Chrome, Floating Pills
│   └── test/widget_test.dart   # Widget tests for Design Tokens, Chrome & Tab Strip
└── minote.android.flutter/     # Independent Android Flutter app (arm64-v8a, API 24+, libminote_ffi.so)
```

---

## Tech Stack

- **Rust (Edition 2024)**: `hayro 0.9`, `lopdf 0.48`, `tiny-skia 0.12`, `kurbo 0.13`, `glam 0.29`, `rstar 0.12`, `ink-stroke-modeler-rs`, `rusqlite 0.32` (bundled + FTS5), `zstd 0.13`, `memmap2 0.9`, `crossbeam-channel`, `windows-sys 0.59`.
- **Flutter Desktop (`Dart ^3.14.0` / Flutter Windows)**: `material_ui ^1.1.0`, `ffi ^2.1.3`, `flutter_lints ^6.0.0`, C++ Win32 Runner compiled with `/W4 /WX`.

---

## Prerequisites

To build and run MiNotes on **Windows 10/11 (x64)**:

1. **Rust toolchain** (`stable-x86_64-pc-windows-msvc`, Edition 2024) with `cargo` and `clippy`.
2. **Flutter SDK** (supporting Dart `^3.14.0` and Windows Desktop).
3. **Visual Studio 2022** (or Build Tools) with the **Desktop development with C++** workload (MSVC, Windows SDK, CMake).

---

## Build & Run

### Option 1: Full Build via `build.bat` (Recommended)

From the repository root (`MiNotes\`):

```bat
build.bat
```

This runs all 4 stages sequentially:
1. `cargo clippy`, `cargo test`, and `cargo build --release -p minote-ffi`.
2. `flutter analyze` and `flutter test`.
3. `flutter build windows --release` (produces `MiNotes.exe` with `minote_ffi.dll`).
4. Launch smoke test (`MiNotes.exe --smoke-exit-ms 2000`) to verify UI startup without crashing.

### Option 2: Manual Step-by-Step (PowerShell)

```powershell
# 1. Build the Rust FFI shared library (release)
cargo build --release -p minote-ffi

# 2. Run Flutter in Debug mode or build Release
Set-Location .\minote.desktop.flutter
flutter pub get
flutter run -d windows
# Or build Release:
flutter build windows --release
```

Release artifacts are located at:
- `minote.desktop.flutter\build\windows\x64\runner\Release\MiNotes.exe`
- `minote.desktop.flutter\build\windows\x64\runner\Release\minote_ffi.dll`

---

## Testing & Quality Checks

The project enforces **0 Errors, 0 Warnings** across both Rust and Flutter:

```powershell
# Rust checks
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace

# Flutter checks
Set-Location .\minote.desktop.flutter
flutter analyze
flutter test

# Release startup smoke test (clean exit with code 0 after 2 seconds)
& ".\build\windows\x64\runner\Release\MiNotes.exe" --smoke-exit-ms 2000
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
| **Double-click** active tab title / Right-click tab / `▾` arrow on tab | View edit info (`Last edit`, `Saved for offline`) & rename document inline |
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
