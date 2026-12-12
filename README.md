# MiNotes

Ứng dụng ghi chú viết tay, vở điện tử, bảng trắng vô tận (*Infinite Whiteboard*), ghi chú văn bản và trình đọc/chú thích PDF hiệu năng cao trên Windows Desktop — xây dựng theo kiến trúc lai **Flutter Desktop UI + Shared Rust Core (Edition 2024)** qua cầu **C-ABI FFI (`minote_ffi.dll`)**, tối ưu cho bảng vẽ **XP-Pen** và thao tác chuột/phím.

---

## Mục lục

- [Tính năng nổi bật](#tính-năng-nổi-bật)
- [Kiến trúc hệ thống](#kiến-trúc-hệ-thống)
- [Cấu trúc thư mục](#cấu-trúc-thư-mục)
- [Công nghệ sử dụng](#công-nghệ-sử-dụng)
- [Yêu cầu môi trường](#yêu-cầu-môi-trường)
- [Hướng dẫn Build & Chạy](#hướng-dẫn-build--chạy)
- [Kiểm thử & Kiểm chuẩn chất lượng](#kiểm-thử--kiểm-chuẩn-chất-lượng)
- [Phím tắt & Thao tác nhanh](#phím-tắt--thao-tác-nhanh)
- [Cấu trúc dữ liệu Runtime (`MiNoteData/`)](#cấu-trúc-dữ-liệu-runtime-minotedata)
- [Giấy phép](#giấy-phép)

---

## Tính năng nổi bật

### 1. Bộ máy mực vẽ & Bảng vẽ XP-Pen độ trễ thấp
- **Thu nhận phần cứng tần số cao**: Hỗ trợ Windows Ink (`WM_POINTER*`, `GetPointerPenInfoHistory`) và nạp động `Wintab32.dll` cùng `PointerEvent` của Flutter (`stylus`, `invertedStylus`, lực nhấn, độ nghiêng).
- **Chống chạm nhầm lòng bàn tay (*Palm Rejection*)** & tùy chỉnh đường cong lực nhấn (*Pressure Curve*: gamma, độ nhạy, ngưỡng tối thiểu) kèm bảng thử bút ngay trong Settings.
- **Xử lý & làm mượt nét**: Kết hợp `OneEuroFilter`, `catmull_rom_resample`, `MotionPredictor` và `ink-stroke-modeler-rs`, vẽ dải ribbon biến thiên độ dày mượt mà không giật khung hình.
- **Công cụ đa dạng**: Bút máy (*Fountain Pen*), Bút bi, Bút chì hạt, Bút tô sáng (*Highlighter*), Bút laser (*Laser Trail*), Tẩy nét / Tẩy từng phần (*Partial Eraser* qua R-Tree), Thước kẻ (*Ruler Snap*), Băng che ghi nhớ (*Tape*), và nhận diện hình học thông minh (*SmartShape*: đường thẳng, chữ nhật, elip, tam giác, thoi, mũi tên).
- **Lasso & Biến đổi đối tượng**: Khoanh vùng chọn nét/hình để di chuyển, thu phóng, xoay và đổi màu.

### 2. Trình đọc & Chú thích PDF sắc nét
- **Render đa luồng thuần Rust** (`hayro 0.9.0` + `memmap2` + `LruTileCache` tile `512×512px`, cô lập `catch_unwind`), giữ nguyên chất lượng chữ và tách luồng nền không chặn UI.
- **Điều hướng chuyên sâu**: Mục lục (*Outline*), tìm kiếm toàn văn trong PDF (*TextCollector* + *SearchHit*), đánh dấu trang (*Bookmarks*), 3 chế độ bố cục (`ContinuousVertical`, `SinglePage`, `TwoPageSpread`), zoom neo theo con trỏ, nhảy trang `Back / Forward`.
- **Chế độ màu đọc sách (*Reading Colors*)**: `Original`, `Sepia`, `NightDark`, `HighContrastYellow` (độc lập hoàn toàn với Theme sáng/tối của giao diện).
- **Chỉnh sửa & Xuất PDF**: Xoay/xóa/gộp/tách trang (`lopdf`), và xuất PDF vector giữ nguyên nét bút thanh đậm cùng bút tô sáng trong suốt (`ExtGState`).

### 3. Thư viện & Giao diện trình duyệt hiện đại
- **Custom Borderless Win32 Chrome**: Cửa sổ không viền chuẩn Windows (`WM_NCCALCSIZE`, `WM_NCHITTEST`), chuyển đổi mượt giữa **Dark Mode** và **Light Mode**.
- **Hệ thống Tab kiểu trình duyệt**: Mở nhiều tài liệu song song, logo MiNotes tự ẩn ở trang chủ, mũi tên thông tin tab (`Last edit`, `Saved for offline`) và hỗ trợ **đổi tên trực tiếp (inline rename)** bằng double-click tiêu đề tab, chuột phải hoặc menu tab.
- **Sidebar kéo thả linh hoạt**: Có thể kéo thay đổi kích thước và tự động thu gọn về thanh icon khi kéo vào hết cỡ; lọc theo `Documents`, `Favorites`, `Trash`, cây thư mục (`TREE`) kèm xem nhanh danh sách file trong từng thư mục, đổi màu/gắn sao thư mục.
- **Thumbnail thông minh**:
  - `Whiteboard`, `QuickNote`, `Notebook`: tự động cập nhật ảnh xem trước theo đúng vị trí (pan/scroll) và mức zoom vừa viết khi quay về trang chủ hoặc chuyển/đóng tab.
  - `PdfDocument`, `ImageAnnotation`, `TextDocument`: giữ ảnh bìa Trang 1 ổn định để dễ nhận diện.

### 4. An toàn dữ liệu & Phục hồi sau sự cố (*Crash-Resilience*)
- **Ghi nguyên tử (*Atomic Write*)**: Ghi ra `.tmp` ➔ `sync_all()` ➔ kiểm tra kích thước ➔ đổi tên thay thế.
- **Nhật ký thao tác (*Operation Journal*)**: Mọi thao tác được ghi nối vào `operations.log` và tự động phát lại (`replay_if_present`) nếu ứng dụng thoát đột ngột; tự động lưu định kỳ mỗi 15 giây.
- **Định dạng lưu trữ tối ưu**: Dữ liệu nét bút lưu nhị phân `MNIK` có mã kiểm lỗi `CRC32`, metadata lưu trong SQLite `WAL + FTS5`, hỗ trợ đóng gói/nhập gói `.minote` nén `Zstd`.

---

## Kiến trúc hệ thống

MiNotes tách biệt hoàn toàn **tầng giao diện (Flutter)** và **tầng lõi nghiệp vụ (Rust)** theo đồ thị phụ thuộc một chiều từ `L0` đến `L6` (không phụ thuộc vòng):

```mermaid
flowchart TD
    UI["minote.desktop.flutter (L6)<br/>Flutter Windows Desktop UI & GPU Overlay"] --> FFI["minote-ffi (L5)<br/>C-ABI Bridge (minote_ffi.dll)"]
    FFI --> GFX["minote-graphics (L3)<br/>6-Layer Compositor & StaticPageCache"]
    FFI --> STOR["minote-storage (L3)<br/>SQLite WAL/FTS5, MNIK, Zstd, Undo/Redo"]
    FFI --> PLAT["minote-platform (L4)<br/>Win32 Pen Input (Windows Ink & WinTab)"]
    GFX --> ENG["minote-engine (L2)<br/>Document, Ink, Brush, Selection, Viewport"]
    STOR --> ENG
    ENG --> PDF["minote-pdf (L1)<br/>Hayro Backend, Lopdf Editor, Tile Pool"]
    PDF --> CORE["minote-core (L0)<br/>IDs, Coordinates, PenSample, Theme, Error"]
    PLAT --> CORE
```

| Tầng | Crate / Module | Trách nhiệm chính |
| :--- | :--- | :--- |
| `L0` | `crates/minote-core` | Kiểu dữ liệu nền tảng (`DocId`, `PageId`, `StrokeId`...), 5 hệ tọa độ + `PageTransform`, `PenSample`, `ThemeTokens`, `PageRevisions`, `MiNoteError`. |
| `L1` | `crates/minote-pdf` | Trait `PdfBackend`, `HayroPdfBackend` (`memmap2` + tile `512×512`), `PdfRenderPool`, `TextCollector`, `ReadingPreset`, `LopdfEditor` & xuất PDF vector. |
| `L2` | `crates/minote-engine` | `StrokeBuilder` (`OneEuroFilter`, `MotionPredictor`), `brush` ribbon contour, `SmartShape`, `StrokeSpatialIndex` (`rstar` R-Tree), `NoteDocument`, `ViewportEngine`. |
| `L3` | `crates/minote-storage` | `atomic_write_bytes`, `binary_ink` (`MNIK` + `CRC32`), `LruTileCache`, `LibraryDb` (SQLite WAL + FTS5), `OperationJournal`, `HistoryManager`, gói `.minote`. |
| `L3` | `crates/minote-graphics` | Bộ kết xuất 6 lớp `tiny-skia` (`Paper` ➔ `PDF` ➔ `Objects/Tape` ➔ `Committed Ink` ➔ `Live Ink/Laser` ➔ `Overlay/Lasso/Ruler`), `StaticPageCache`, `render_viewport_cover_thumbnail`. |
| `L4` | `crates/minote-platform` | `Win32PenProvider` (`SetWindowSubclass`, `GetPointerPenInfoHistory`, `Wintab32.dll`) và `FallbackPenProvider`. |
| `L5` | `crates/minote-ffi` | Xuất `minote_ffi.dll` (`cdylib`), điều phối command JSON, `FrameRenderWorker`, sinh cover thumbnail bất đồng bộ. |
| `L6` | `minote.desktop.flutter` | Ứng dụng Flutter Desktop (`MiNotes.exe`), custom Win32 borderless window, Library, Editor, Live GPU Overlay (`ui.Vertices`). |

---

## Cấu trúc thư mục

```text
MiNotes/
├── Cargo.toml                  # Rust workspace (7 crates, Edition 2024, unsafe_code = "deny")
├── Cargo.lock                  # Khóa phiên bản cây phụ thuộc Rust
├── build.bat                   # Script kiểm tra + build + smoke test toàn bộ dự án trên Windows
├── clippy.toml                 # Giới hạn độ phức tạp Clippy
├── rustfmt.toml                # Quy chuẩn định dạng mã Rust (max_width = 110)
├── workflow.md                 # Tài liệu quy chuẩn kỹ thuật & luồng xử lý nội bộ (SSOT)
├── shaders/                    # WGSL Shaders (ink, highlighter, paper, compositor)
├── crates/
│   ├── minote-core/
│   ├── minote-pdf/
│   ├── minote-engine/
│   ├── minote-storage/
│   ├── minote-graphics/
│   ├── minote-platform/
│   └── minote-ffi/
└── minote.desktop.flutter/
    ├── pubspec.yaml            # Flutter dependencies (material_ui, ffi, cupertino_icons)
    ├── windows/                # Win32 runner (borderless chrome & nhúng minote_ffi.dll)
    ├── lib/
    │   ├── main.dart           # Entry point, phím tắt toàn cục, AnimatedSwitcher Library <-> Editor
    │   ├── core/               # Design tokens, FFI bridge, Win32 controls, AppState & PenState
    │   └── ui/                 # Library, Editor, Dialogs, Window Chrome, Floating Pills
    └── test/widget_test.dart   # Widget tests cho Design Tokens, Chrome & Tab Strip
```

---

## Công nghệ sử dụng

- **Rust (Edition 2024)**: `hayro 0.9`, `lopdf 0.48`, `tiny-skia 0.12`, `kurbo 0.13`, `glam 0.29`, `rstar 0.12`, `ink-stroke-modeler-rs`, `rusqlite 0.32` (bundled + FTS5), `zstd 0.13`, `memmap2 0.9`, `crossbeam-channel`, `windows-sys 0.59`.
- **Flutter Desktop (`Dart ^3.14.0` / Flutter Windows)**: `material_ui ^1.1.0`, `ffi ^2.1.3`, `flutter_lints ^6.0.0`, C++ Win32 Runner biên dịch với `/W4 /WX`.

---

## Yêu cầu môi trường

Để build và chạy dự án trên **Windows 10/11 (x64)**:

1. **Rust toolchain** (`stable-x86_64-pc-windows-msvc`, hỗ trợ Edition 2024) + `cargo` & `clippy`.
2. **Flutter SDK** (hỗ trợ Dart `^3.14.0` và Windows Desktop target).
3. **Visual Studio 2022** (hoặc Build Tools) với workload **Desktop development with C++** (MSVC, Windows SDK, CMake).

---

## Hướng dẫn Build & Chạy

### Cách 1: Build nhanh toàn bộ bằng `build.bat` (Khuyên dùng)

Tại thư mục gốc `MiNotes\`:

```bat
build.bat
```

Script sẽ tự động thực hiện lần lượt 4 bước:
1. Chạy `cargo clippy`, `cargo test` và `cargo build --release -p minote-ffi`.
2. Chạy `flutter analyze` và `flutter test`.
3. Build bản Windows Release (`MiNotes.exe` kèm `minote_ffi.dll`).
4. Chạy smoke test tự động (`MiNotes.exe --smoke-exit-ms 2000`) để xác nhận ứng dụng khởi động giao diện thành công.

### Cách 2: Chạy thủ công từng bước (PowerShell)

```powershell
# 1. Build thư viện lõi Rust FFI (release)
cargo build --release -p minote-ffi

# 2. Chạy Flutter ở chế độ Debug hoặc build Release
Set-Location .\minote.desktop.flutter
flutter pub get
flutter run -d windows
# Hoặc build bản Release:
flutter build windows --release
```

Sản phẩm sau khi build Release nằm tại:
- `minote.desktop.flutter\build\windows\x64\runner\Release\MiNotes.exe`
- `minote.desktop.flutter\build\windows\x64\runner\Release\minote_ffi.dll`

---

## Kiểm thử & Kiểm chuẩn chất lượng

Dự án duy trì quy chuẩn **0 Error, 0 Warning** trên cả Rust và Flutter trước mỗi commit:

```powershell
# Kiểm tra Rust
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace

# Kiểm tra Flutter
Set-Location .\minote.desktop.flutter
flutter analyze
flutter test

# Tự kiểm thử khởi chạy Release (thoát sạch sau 2 giây với mã 0)
& ".\build\windows\x64\runner\Release\MiNotes.exe" --smoke-exit-ms 2000
```

---

## Phím tắt & Thao tác nhanh

| Phím tắt / Thao tác | Chức năng |
| :--- | :--- |
| `Ctrl + K` | Tìm kiếm tài liệu |
| `Ctrl + Z` | Hoàn tác (*Undo*) |
| `Ctrl + Y` hoặc `Ctrl + Shift + Z` | Làm lại (*Redo*) |
| `Ctrl + W` | Đóng tab hiện tại |
| `F11` | Bật / tắt toàn màn hình |
| `Delete` | Xóa đối tượng / vùng chọn đang chọn |
| **Double-click** tên tab / Chuột phải tab / Mũi tên `▾` trên tab | Xem thông tin chỉnh sửa (`Last edit`, `Saved for offline`) & đổi tên trực tiếp |
| **Kéo cạnh phải Sidebar** vào hết cỡ | Tự động thu gọn thanh điều hướng thành dạng thanh icon |

---

## Cấu trúc dữ liệu Runtime (`MiNoteData/`)

Khi khởi chạy, ứng dụng tự động tạo thư mục `MiNoteData/` (có thể cấu hình qua biến môi trường `MINOTE_DATA_DIR`, mặc định đặt tại thư mục làm việc hoặc cạnh `MiNotes.exe`) và khởi tạo sẵn dữ liệu mẫu nếu thư viện trống:

```text
MiNoteData/
├── library.db                   # SQLite WAL + FTS5 (thư mục, tài liệu, favorites, trash, vị trí đọc)
├── settings.toml                # Cấu hình giao diện, bút vẽ, backend PDF
├── documents/{doc-uuid}/
│   ├── manifest.json            # Metadata tài liệu & cấu trúc trang (Atomic write)
│   ├── cover_thumb_v2.png       # Ảnh bìa / thumbnail viewport cache
│   ├── pages/{page-uuid}.ink    # Dữ liệu nét bút nhị phân "MNIK" kèm CRC32
│   ├── assets/original.pdf      # Bản PDF gốc bất biến
│   └── history/operations.log   # Nhật ký phục hồi khi crash
├── cache/
├── recovery/
└── backups/
```

---

## Giấy phép

Phân phối theo giấy phép kép **MIT OR Apache-2.0** (xem `Cargo.toml`).
