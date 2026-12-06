# Workflow & Quy Chuẩn Kỹ Thuật Dự Án MiNotes (`J:\MiNotes`)

Tài liệu này là **Nguồn Sự Thật Duy Nhất (SSOT)** mô tả đầy đủ kiến trúc, cấu trúc từng file/module thực tế, các luồng xử lý cốt lõi và quy trình build/kiểm thử/git bắt buộc của dự án **MiNotes**. Mọi thay đổi mã nguồn đều phải đọc và tuân thủ tài liệu này trước khi thực hiện.

---

## 1. Tổng Quan Dự Án & Tech Stack Thực Tế

- **Mục tiêu**: Ứng dụng ghi chú viết tay, vở điện tử, bảng trắng vô tận và trình đọc/chú thích PDF hiệu năng cao trên Desktop (mở rộng Android sau), tối ưu cho bảng vẽ **XP-Pen**.
- **Ngôn ngữ & Toolchain**: Pure Rust (**Edition 2024**), không dùng Electron/WebView.
- **Thành phần công nghệ chính**:
  - **Desktop UI**: `slint` `1.19.1` + `slint-build` + `raw-window-handle` `0.6` (Component gốc `AppWindow` trong `apps/desktop/ui/main.slint`).
  - **PDF Engine**: `hayro` `0.9.0` (kế thừa kiến trúc render đa luồng, `catch_unwind`, `PageText` và `ReadingColors` từ `J:\MiPDF`), `lopdf` `0.48.0` (Outline, Merge, Split, Rotate, Export Vector PDF), `memmap2` `0.9` (mở PDF dung lượng lớn không nạp toàn bộ vào RAM), `kurbo` `0.13`.
  - **Ink, Geometry & Spatial Index**: `glam` `0.29` (ma trận tọa độ), `rstar` `0.12` (R-Tree cho Lasso & Eraser).
  - **2D Compositor & Shaders**: `tiny-skia` `0.12.0` (Premultiplied RGBA8 6-layer compositor) + bộ shader WGSL tại `shaders/*.wgsl`.
  - **Pen Input (Windows)**: `windows-sys` `0.59` (`WM_POINTER*`, `GetPointerPenInfoHistory`, `ScreenToClient`, `GetDpiForWindow`, nạp động `Wintab32.dll`).
  - **Storage & Cache**: `rusqlite` `0.32` (`bundled`, SQLite WAL + FTS5), `zstd` `0.13`, `crc32fast` `1.4`, `serde` / `serde_json` / `toml`.
  - **Concurrency & Dialog**: `crossbeam-channel` `0.5`, `rfd` `0.15`.

---

## 2. Cấu Trúc Thư Mục & File Chi Tiết Của Dự Án (`J:\MiNotes`)

```text
J:\MiNotes\
├── workflow.md                                 # Tài liệu quy chuẩn kỹ thuật, cấu trúc & luồng xử lý (file này)
├── Cargo.toml                                  # Workspace (resolver = "3", edition = "2024", lints & workspace deps)
├── Cargo.lock                                  # Khóa phiên bản toàn bộ cây phụ thuộc
├── rustfmt.toml                                # Quy chuẩn định dạng mã Rust (edition = "2024", max_width = 110)
├── clippy.toml                                 # Giới hạn độ phức tạp Clippy (too-many-arguments = 9, cognitive = 30)
├── .gitignore                                  # Loại trừ /target/, /MiNoteData/, *.tmp, *.bak, *.log
│
├── shaders/                                    # WGSL Shaders cho pipeline tăng tốc phần cứng
│   ├── ink.wgsl                                # Vertex/Fragment shader nét bút biến thiên độ dày & anti-aliasing
│   ├── highlighter.wgsl                        # Fragment shader bút tô sáng trong suốt
│   ├── paper.wgsl                              # Shader nền giấy thủ tục (Ruled, Grid...)
│   └── compositor.wgsl                         # Shader ghép lớp texture tổng hợp
│
├── crates/
│   ├── minote-core/                            # [L0] Kiểu dữ liệu nền tảng, KHÔNG phụ thuộc UI hay OS
│   │   ├── Cargo.toml
│   │   └── src/
│   │       ├── lib.rs                          # Re-export toàn bộ public types
│   │       ├── ids.rs                          # Macro define_id!: DocId, PageId, LayerId, StrokeId, ObjectId, FolderId
│   │       ├── color.rs                        # ColorRgba (TRANSPARENT, BLACK, WHITE, CRIMSON, BLUE, GREEN, YELLOW, PURPLE)
│   │       ├── coordinates.rs                  # 5 hệ tọa độ + PageTransform (PT_TO_PX_AT_100 = 96/72) + test roundtrip xoay 0/90/180/270°
│   │       ├── pen.rs                          # PointerKind, PenBackendMode (Auto/WindowsInk/WinTab), PenSample, PressureCurve, PenConfig
│   │       ├── tools.rs                        # ToolKind (16 chế độ), PaperTemplate (6 mẫu), PaperColor, PaperSize
│   │       ├── theme.rs                        # ThemeMode (System/Dark/Light) & ThemeTokens chuẩn Dark/Light
│   │       ├── revision.rs                     # PageRevisions (base + per-page bump) chống race worker lỗi thời
│   │       └── error.rs                        # MiNoteError & Result<T> dùng thiserror
│   │
│   ├── minote-pdf/                             # [L1] PDF Engine kế thừa tinh hoa J:\MiPDF
│   │   ├── Cargo.toml
│   │   └── src/
│   │       ├── lib.rs                          # Re-export backend, editor, pool, reading, text_extract
│   │       ├── backend.rs                      # Trait PdfBackend, PdfSource, PdfCapabilities, PdfPageInfo, OutlineItem, Tile, RenderRequest/Result
│   │       ├── reading.rs                      # ReadingPreset (Original, Sepia, NightDark, HighContrastYellow) áp lên Premul RGBA8
│   │       ├── hayro_backend.rs                # HayroPdfBackend (memmap2 + Hayro 0.9 + Tile 512x512 + catch_unwind) & AutoPdfBackend
│   │       ├── pool.rs                         # PdfRenderPool (1..4 background workers qua crossbeam-channel, bump_generation)
│   │       ├── text_extract.rs                 # TextCollector impl hayro_interpret::Device -> PageText, TextGlyph, SearchHit & find()
│   │       └── edit_lopdf.rs                   # LopdfEditor (Outline, Rotate, Delete, Merge, Split, Export Vector Ink PDF) + generate_sample_physics_pdf()
│   │
│   ├── minote-engine/                          # [L2] Lõi nghiệp vụ thống nhất (Document, Ink, Brush, Selection, Viewport)
│   │   ├── Cargo.toml
│   │   └── src/
│   │       ├── lib.rs
│   │       ├── ink.rs                          # StrokePoint, Stroke, OneEuroFilter, catmull_rom_resample, StrokeBuilder + MotionPredictor
│   │       ├── brush.rs                        # width_for_point() & build_stroke_contour() (ribbon biến thiên độ dày)
│   │       ├── smart_shape.rs                  # recognize_smart_shape() nhận diện Line, Rectangle, Ellipse, Triangle
│   │       ├── selection.rs                    # StrokeSpatialIndex (rstar R-Tree), LassoState, erase_partial_stroke(), translate/scale_rotate/recolor, RulerState
│   │       ├── document.rs                     # DocumentKind (6 loại), PageBackground (Paper | PdfPage), NoteDocument, Page, TapeObject, create_sample_calculus_notebook()
│   │       ├── viewport.rs                     # ViewportEngine (Continuous/Single/TwoPage, Gapless, FitWidth/FitPage/Actual, reading_anchor, Back/Forward, required_pdf_tiles)
│   │       └── library.rs                      # LibraryFilter, FolderItem, DocumentSummary
│   │
│   ├── minote-storage/                         # [L3] Lưu trữ bền vững, Cache RAM, Undo Journal & .minote Zstd
│   │   ├── Cargo.toml
│   │   └── src/
│   │       ├── lib.rs
│   │       ├── atomic.rs                       # atomic_write_bytes() (.tmp_<uuid>.tmp -> sync_all -> check size -> rename)
│   │       ├── binary_ink.rs                   # encode_page_ink / decode_page_ink (Header "MNIK" v1 + CRC32)
│   │       ├── cache.rs                        # LruTileCache giới hạn ngân sách RAM (256 MB mặc định)
│   │       ├── database.rs                     # LibraryDb (SQLite WAL + 10 bảng gồm search_index FTS5)
│   │       ├── history.rs                      # DocumentCommand, OperationJournal (replay khi crash), HistoryManager (Undo/Redo 256 bước)
│   │       └── workspace.rs                    # MiNoteWorkspace, AppSettings (settings.toml), save/load document, export/import .minote (Zstd)
│   │
│   ├── minote-graphics/                        # [L3] Bộ kết xuất 6 lớp tách biệt
│   │   ├── Cargo.toml
│   │   └── src/
│   │       ├── lib.rs
│   │       ├── text_draw.rs                    # draw_text_block() font bitmap 5x7 khử dấu tiếng Việt dựng sẵn cho Canvas
│   │       └── compositor.rs                   # render_canvas() 6 lớp + render_thumbnail() xuất Premultiplied RGBA8
│   │
│   ├── minote-platform/                        # [L4] Trừu tượng phần cứng bảng vẽ & OS
│   │   ├── Cargo.toml
│   │   └── src/
│   │       ├── lib.rs                          # Trait PenInputProvider, PenEvent, PlatformCapabilities, attach_pen_hook()
│   │       ├── windows.rs                      # Win32PenProvider: SetWindowSubclass bắt WM_POINTER* history + dò Wintab32.dll
│   │       └── fallback.rs                     # FallbackPenProvider cho macOS / Linux
│   │
└── apps/
    └── desktop/                                # [L5] Ứng dụng Desktop thuần Slint (xuất ra MiNote.exe)
        ├── Cargo.toml                          # [[bin]] name = "MiNote"
        ├── build.rs                            # slint_build::compile("ui/main.slint")
        ├── ui/
        │   ├── theme.slint                     # Global Theme (Dark/Light tokens) + 6 Slint data structs
        │   └── main.slint                      # AppWindow: Top TabBar, Library View, Unified Editor Shell, New Menu, Settings Modal
        └── src/
            ├── main.rs                         # Điểm vào, gắn Win32PenProvider qua RawWindowHandle, Timer 12ms & autosave 15s, --smoke-exit-ms
            ├── bootstrap.rs                    # resolve_data_root(), init_workspace_with_samples() (3 folder + Calculus Notes + University Physics.pdf + Linear Algebra)
            └── app_controller.rs               # AppController: điều phối Library, Tabs, Ink, PDF Pool/Search/Outline, Export PDF/.minote, Render Slint Image
```

### Cấu trúc thư mục dữ liệu Runtime (`MiNoteData/`, bị loại trừ bởi `.gitignore`)
```text
MiNoteData/
├── library.db                                  # SQLite WAL (10 bảng: schema_migrations, folders, documents, favorites, recent_documents, trash, document_metadata, reading_positions, assets, search_index FTS5)
├── settings.toml                               # Cấu hình người dùng (ThemeMode, PenConfig, pdf_backend)
├── documents/{doc-uuid}/
│   ├── manifest.json                           # Metadata tài liệu & danh sách trang (ghi Atomic)
│   ├── pages/{page-uuid}.ink                   # Dữ liệu nét bút nhị phân có CRC32
│   ├── assets/original.pdf                     # File PDF gốc giữ nguyên bất biến
│   └── history/operations.log                  # Nhật ký thao tác phục hồi khi crash (tự xóa sau checkpoint sạch)
├── cache/
├── recovery/
└── backups/
```

---

## 3. Phân Tầng Phụ Thuộc & Quy Chuẩn An Toàn Mã Nguồn

### 3.1. Đồ thị phụ thuộc bắt buộc (Không Circular Dependency)
- `minote-core` ➔ *(độc lập hoàn toàn, chỉ dùng `glam`, `serde`, `thiserror`, `uuid`)*
- `minote-pdf` ➔ `minote-core`
- `minote-engine` ➔ `minote-core`, `minote-pdf`
- `minote-storage` ➔ `minote-core`, `minote-engine`, `minote-pdf`
- `minote-graphics` ➔ `minote-core`, `minote-engine`, `minote-pdf`, `minote-storage`
- `minote-platform` ➔ `minote-core`
- `apps/desktop` ➔ toàn bộ 6 crates trên + `slint`

### 3.2. Quy tắc `unsafe_code` & Lints
- Workspace đặt `[workspace.lints.rust] unsafe_code = "deny"`.
- Chỉ được phép đặt `#[allow(unsafe_code)]` kèm chú thích `// SAFETY:` giải thích rõ bất biến bộ nhớ tại 2 vị trí cấp thấp:
  1. `crates/minote-pdf/src/hayro_backend.rs`: gọi `Mmap::map(&file)` trên tệp `original.pdf` chỉ đọc bất biến.
  2. `crates/minote-platform/src/windows.rs`: Win32 `SetWindowSubclass`, `GetPointerType`, `GetPointerPenInfoHistory`, `LoadLibraryW`, `ScreenToClient`, `GetDpiForWindow`.
- Trong `apps/desktop/src/main.rs`, `slint::include_modules!()` được bọc trong `mod slint_ui { #![allow(clippy::todo)] ... }` để không bị chặn bởi `clippy::todo = "warn"` trên mã sinh tự động của Slint mà vẫn giữ kiểm tra nghiêm ngặt cho toàn bộ code viết tay.

---

## 4. Design Tokens & Quy Chuẩn Giao Diện (`apps/desktop/ui/`)

### 4.1. Bảng màu chuẩn (1 bộ UI component dùng chung cho cả Light và Dark)
| Token | Dark Mode | Light Mode | Sử dụng |
| :--- | :--- | :--- | :--- |
| `app-bg` | `#141416` | `#FAFAFC` | Nền chính Library & Canvas |
| `sidebar` | `#1C1C1F` | `#F2F2F5` | Thanh điều hướng trái, Top Tab Bar, Main Toolbar |
| `surface` | `#242427` | `#FFFFFF` | Card tài liệu, Modal Settings, Dropdown Menu |
| `accent` | `#D33240` | `#C92332` | Nút `+ New`, tab đang chọn, nhãn `PDF`, viền trang active |
| `text-primary` | `#F5F5F5` | `#161618` | Tiêu đề, chữ chính |
| `text-secondary` | `#A1A1AA` | `#71717A` | Phụ đề số trang, thông số phụ |
| `border` | `#343438` | `#E4E4E7` | Đường phân cách, viền card |
| `hover` | `#2C2C30` | `#EDEDF0` | Trạng thái di chuột nút/mục |
| `selection` | `#54252B` | `#F9DFE2` | Nền item đang chọn |

> **Quy tắc bất biến**: Màu giấy viết (`PaperColor`) và nội dung trang PDF gốc **độc lập với Theme giao diện**; chuyển sang Dark Mode không làm thay đổi màu trang giấy hay đảo màu PDF trừ khi người dùng chủ động bật `ReadingColors`.

### 4.2. Hợp đồng giao diện 4 trạng thái (4-State UI Contract)
Màn hình Library (`library-status`) luôn xử lý đủ 4 trạng thái: `loading`, `empty`, `success`, `error` (kèm nút `Retry`).

---

## 5. Các Luồng Xử Lý Chi Tiết (Runtime Workflows)

### 5.1. Luồng 1 — Khởi Động, Seed Dữ Liệu & Crash Recovery
1. `main.rs` gọi `bootstrap::init_workspace_with_samples()`:
   - Xác định thư mục `MiNoteData` (`MINOTE_DATA_DIR` ➔ `./MiNoteData` cạnh `Cargo.toml` ➔ cạnh `MiNote.exe`).
   - Mở `MiNoteWorkspace`, tạo cây thư mục và migrate 10 bảng SQLite (`WAL` + `FTS5`).
   - Nếu thư viện trống, tự tạo 3 thư mục (`Mathematics`, `Physics`, `Personal`), vở `Calculus Notes` (nét vector hàm $y = x^3 - 3x$ + Tape ôn tập), sách `University Physics.pdf` (3 chương kèm cây `Outlines` thật) và `Linear Algebra`.
2. Gắn `Win32PenProvider` vào `HWND` của `AppWindow` qua `RawWindowHandle`.
3. Khi mở bất kỳ tài liệu nào (`load_document`), nếu phát hiện `history/operations.log` chưa được checkpoint, `OperationJournal::replay_if_present()` tự động phát lại toàn bộ thao tác chưa lưu trước khi hiển thị lên Canvas.

### 5.2. Luồng 2 — Thu Nhận Bút XP-Pen & Xử Lý Nét Chữ (`< 15 ms`)
```text
XP-Pen Stylus (WM_POINTER* / WinTab) hoặc Chuột (Slint TouchArea)
   │
   ▼  Win32PenProvider (200–1000Hz history) -> crossbeam_channel -> Timer 12ms
PenSample { pos, pressure, tilt_x, tilt_y, hover, barrel_pressed, eraser_inverted }
   │
   ▼  Palm Rejection (bỏ qua Touch khi Pen đang hoạt động) + PageTransform.screen_to_page()
PagePoint (1 pt = 1/72 inch, bất biến theo zoom & DPI)
   │
   ├── Ruler snap (nếu bật Thước kẻ)
   ├── OneEuroFilter (làm mượt chống rung, giữ góc nhọn)
   ├── PressureCurve::evaluate() (gamma + min_output + sensitivity)
   ├── MotionPredictor (ngoại suy 1 điểm đầu mũi bút cho Live Ink tạm)
   │
   ▼  Nhấc bút (PenEvent::Up)
catmull_rom_resample() -> Stroke / SmartShape -> HistoryManager::execute()
   ├── Cập nhật StrokeSpatialIndex (rstar R-Tree)
   ├── Ghi nối Atomic vào history/operations.log
   └── Đánh dấu dirty_canvas = true để render lại Frame kế tiếp
```

### 5.3. Luồng 3 — Trình Đọc PDF & Viewport Ảo Hóa (`minote-pdf` + `ViewportEngine`)
1. **Mở & Trích xuất thông tin**: `HayroPdfBackend::open()` ánh xạ file qua `memmap2` (0 copy toàn bộ file vào RAM), đọc kích thước từng trang (`page_info`), cây mục lục (`LopdfEditor::read_outline_from_bytes`) và trích xuất chữ (`TextCollector`) phục vụ `SearchHit`.
2. **Ảo hóa & Tính vùng hiển thị (`ViewportEngine`)**:
   - Hỗ trợ 3 bố cục: `ContinuousVertical`, `SinglePage`, `TwoPageSpread` + bật/tắt `show_gaps`.
   - Zoom neo cứng tại tọa độ con trỏ (`zoom_at_screen_point`), giữ nguyên tỷ lệ dòng đang đọc khi resize (`reading_anchor_fraction`), lưu lịch sử nhảy trang `Back / Forward` tối đa 200 bước.
   - `visible_pages()` chỉ trả về các trang đang lọt trong khung nhìn (mở sách 1.000+ trang không cấp phát UI cho trang khuất).
3. **Render nền 2 tầng không chặn UI (`PdfRenderPool` + `LruTileCache`)**:
   - Yêu cầu trước ảnh nền **Backdrop** (cạnh dài tối đa `2048px`); khi zoom sâu vượt `TILE_THRESHOLD_PX = 4096px`, tự động chia nhỏ và chỉ gửi các ô **Tile `512 × 512 px`** đang nhìn thấy cho 2 worker nền (`hayro::render_into`), bọc trong `catch_unwind`.
   - Kết quả hoàn tất điền vào `LruTileCache` (trần RAM `256 MB`) và gọi `window().request_redraw()`.

### 5.4. Luồng 4 — Kết Xuất 6 Lớp (`minote-graphics::render_canvas`)
Mỗi lần `dirty_canvas == true`, `CanvasRenderInput` kết xuất tuần tự 6 lớp lên `tiny_skia::Pixmap` (Premultiplied RGBA8) rồi đẩy trực tiếp vào `slint::Image::from_rgba8_premultiplied`:
1. **Layer 1 — Paper Background**: Vẽ màu giấy (`PaperColor`) + họa tiết (`Blank`, `Ruled`, `Grid`, `DotGrid`, `Cornell`, `Music`).
2. **Layer 2 — PDF Content**: Vẽ Backdrop/Tile từ `LruTileCache` + tô sáng kết quả tìm kiếm `search_hits`.
3. **Layer 3 — Objects**: Vẽ `ShapeObject`, `TextObject` (qua `draw_text_block`), và `TapeObject` (che hoặc mở lộ đáp án khi click).
4. **Layer 4 — Committed Ink**: Vẽ đa giác biến thiên độ dày (`build_stroke_contour`) cho `FountainPen`/`BrushPen`/`Pencil`; riêng `Highlighter` dùng `BlendMode::Multiply` để không che mất chữ PDF.
5. **Layer 5 — Live Ink & Laser**: Vẽ nét đang viết + điểm `predicted_tip` + tia `LaserTrailPoint` tự tan sau `1.2s`.
6. **Layer 6 — Overlay & Tools**: Vẽ vùng khoanh `Lasso`, khung chọn, cây `Ruler` và con trỏ `OverlayCursor` (Hover / Eraser).

### 5.5. Luồng 5 — Lưu Trữ, Xuất PDF & Đóng Gói `.minote`
- **Auto-save (15s/lần) & Đóng Tab**: Lưu từng trang `.ink` (`MNIK` + CRC32) và `manifest.json` qua `atomic_write_bytes()`, cập nhật bảng `documents`, `search_index` (`FTS5`) và `reading_positions` trong `library.db`, sau đó xóa sạch `operations.log`.
- **Export PDF Vector (`LopdfEditor::export_annotated_pdf`)**: Nhúng trực tiếp lệnh vector PDF (`rg`, `re`, `m`, `l`, `S`) lên bản sao PDF mà không làm mất độ nét vector gốc.
- **Export/Import `.minote`**: Đóng gói toàn bộ `manifest.json` + các trang `.ink` + `original.pdf` thành một tệp nén **Zstandard (`zstd` level 3)** dùng chung giữa Desktop và Android.

---

## 6. Quy Trình Kiểm Chuẩn Build, Tự Kiểm Thử UI & Kỷ Luật Git

Mọi đợt chỉnh sửa code **bắt buộc** đi qua đầy đủ 4 bước sau trước khi kết thúc:

1. **Kiểm tra biên dịch & cảnh báo (`0 Error, 0 Warning`)**:
   ```powershell
   cargo check --workspace 2>&1; Write-Output "CHECK_EXIT=$LASTEXITCODE"
   cargo clippy --workspace --all-targets -- -D warnings 2>&1; Write-Output "CLIPPY_EXIT=$LASTEXITCODE"
   ```
2. **Chạy toàn bộ kiểm thử đơn vị & tích hợp (`Pass 100%`)**:
   ```powershell
   cargo test --workspace 2>&1; Write-Output "TEST_EXIT=$LASTEXITCODE"
   ```
3. **Build bản Release & Tự kiểm thử khởi chạy UI**:
   ```powershell
   cargo build --release -p minote-desktop 2>&1; Write-Output "BUILD_EXIT=$LASTEXITCODE"
   $p = Start-Process -FilePath "J:\MiNotes\target\release\MiNote.exe" -ArgumentList "--smoke-exit-ms","2000" -WorkingDirectory "J:\MiNotes" -PassThru -Wait
   Write-Output "SMOKE_EXIT=$($p.ExitCode)"
   ```
   - Yêu cầu: `MiNote.exe` sinh ra tại `J:\MiNotes\target\release\MiNote.exe`, thoát sạch `SMOKE_EXIT=0`, khởi tạo được cửa sổ Slint và `MiNoteData/` không crash.
4. **Kỷ luật Git (Local Only)**:
   - **CẤM** dùng `git add .` hoặc `git add -A`. Chỉ stage đích danh các tệp nguồn (`workflow.md`, `.gitignore`, `Cargo.toml`, `Cargo.lock`, `rustfmt.toml`, `clippy.toml`, `shaders`, `crates`, `apps`).
   - **CHỈ commit local** theo chuẩn Conventional Commits (`docs(...)`, `feat(...)`, `fix(...)`). **TUYỆT ĐỐI KHÔNG `git push`** trừ khi người dùng yêu cầu rõ ràng.
