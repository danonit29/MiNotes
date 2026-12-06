# Quy Chuẩn Kỹ Thuật & Luồng Xử Lý Dự Án MiNotes (`J:\MiNotes`)

Tài liệu này là **Nguồn Sự Thật Duy Nhất (SSOT)** bắt buộc đọc trước mọi thay đổi mã nguồn trong dự án **MiNotes**.

## 1. Kiến Trúc Phân Tầng (7 Domain Crates + Desktop Slint App)

1. `minote-core`: Kiểu dữ liệu nền tảng (`DocId`, `PageId`, `StrokeId`, `ColorRgba`), 5 hệ tọa độ (`Device -> Screen -> Viewport -> Document -> Page`), `ThemeTokens` (Dark/Light), `PenSample`, `ToolKind`, `PageRevisions`. Không phụ thuộc UI/OS.
2. `minote-pdf`: `trait PdfBackend`, `HayroPdfBackend` (Primary Pure Rust kế thừa kiến trúc `J:\MiPDF` với `memmap2`, `RenderPool`, `Tile 512x512`, `catch_unwind`), `LopdfEditor` (Outline, Rotate, Delete, Reorder, Insert Blank Page, Merge, Split, Vector Export), `ReadingColors`, `PageText` & Search.
3. `minote-engine`: `PagedDocument` (hợp nhất Notebook & PDF), `WhiteboardDocument`, `TextDocument`, `LibraryManager`, `ViewportEngine` (Zoom tại trỏ, Continuous/Single/Two-Page, Gapless, Virtualized Pages, Back/Forward), `InkEngine` (One Euro Filter, Pressure Curve, Catmull-Rom Spline, Motion Prediction), `BrushEngine` (Fountain, Ballpoint, Pencil, Brush, Highlighter, Laser), `SelectionEngine` (`rstar` R-Tree, Whole/Partial Eraser, Lasso Transform, Smart Shape, Ruler, Tape).
4. `minote-storage`: SQLite 10 bảng + FTS5 (`WAL` mode), Atomic Write (`.tmp` -> `crc32fast` -> rename), `BinaryInk` format có version, `OperationJournal` (Undo/Redo + Crash Recovery), `LruTileCache`, đóng gói/giải nén `.minote` (`zstd`).
5. `minote-graphics`: Bộ kết xuất 6 lớp tách biệt (`Paper Background` -> `PDF Content` -> `Objects/Text/Tape` -> `Committed Ink` -> `Live Ink + Predictive` -> `Selection/Ruler/Hover`), `CanvasCompositor` (Premultiplied RGBA8 `tiny-skia`) và thư mục `shaders/*.wgsl` cho GPU pipeline.
6. `minote-platform`: `trait PenInputProvider`. Windows dùng `WM_POINTER` (`GetPointerPenInfoHistory`) + `WinTab` loader (`Wintab32.dll` load động); macOS/Linux triển khai fallback sạch tuân thủ cùng trait.
7. `apps/desktop` (`MiNote.exe`): Ứng dụng thuần **Slint 1.19.1** kết hợp TitleBar + Multi-TabBar, Library View, Unified Editor Shell, Settings Dialog (Theme, XP-Pen Test Pad & Pressure Curve, PDF Backend).

## 2. Design Tokens Chuẩn (Light Mode & Dark Mode dùng chung 1 bộ Component)

| Token | Dark Mode | Light Mode |
| :--- | :--- | :--- |
| `app_bg` | `#141416` | `#FAFAFC` |
| `sidebar` | `#1C1C1F` | `#F2F2F5` |
| `surface` | `#242427` | `#FFFFFF` |
| `accent` | `#D33240` | `#C92332` |
| `text_primary` | `#F5F5F5` | `#161618` |
| `text_secondary` | `#A1A1AA` | `#71717A` |
| `border` | `#343438` | `#E4E4E7` |
| `hover` | `#2C2C30` | `#EDEDF0` |
| `selection` | `#54252B` | `#F9DFE2` |

> **Quy tắc bất biến**: Màu giấy viết và trang PDF gốc **độc lập với Theme giao diện** (Dark Mode không tự đảo ngược màu sách PDF trừ khi người dùng chủ động bật `ReadingColors`).

## 3. Hệ Tọa Độ & Nguyên Tắc Hiệu Năng

- Mọi nét bút, hình học, text, tape lưu theo **Page Coordinates** (`1 pt = 1/72 inch`):
  $$P_{\text{screen}} = M_{\text{viewport}} \times M_{\text{page}} \times P_{\text{page}}$$
- Luồng xử lý bút (`Interactive Ink Path`) **không bao giờ chờ** PDF worker hay SQLite I/O.
- Không render lại PDF khi người dùng viết nét bút; mọi công việc nền kiểm tra `PageRevisions` để hủy kết quả cũ.
- Ghi tệp quan trọng (`manifest.json`, `.ink`, `.minote`) **bắt buộc dùng Atomic Write** qua tệp tạm `.tmp` trước khi rename.
- Mọi view hiển thị dữ liệu tuân thủ **4-State UI Contract**: `Loading`, `Empty`, `Success`, `Error` (có nút thử lại).

## 4. Kỷ Luật Build, Kiểm Thử & Git

- `cargo check --workspace` và `cargo clippy --workspace --all-targets -- -D warnings` bắt buộc đạt **0 Error, 0 Warning**.
- `cargo test --workspace` bắt buộc Pass 100%.
- Trước khi kết thúc phiên code phải build `cargo build --release -p minote-desktop` và tự kiểm thử khởi chạy `MiNote.exe` vào giao diện ổn định không crash.
- **Chỉ commit local** (không tự ý `git push`), không dùng `git add .` — chỉ stage đích danh các tệp mã nguồn.
