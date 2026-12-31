# Workflow & Quy Chuẩn Kỹ Thuật Dự Án MiNotes (`J:\MiNotes`)

Tài liệu này là **Nguồn Sự Thật Duy Nhất (SSOT)** mô tả đầy đủ kiến trúc, cấu trúc từng file/module thực tế, các luồng xử lý cốt lõi và quy trình build/kiểm thử/git bắt buộc của dự án **MiNotes**. Mọi thay đổi mã nguồn đều phải đọc và tuân thủ tài liệu này trước khi thực hiện.

---

## 1. Tổng Quan Dự Án & Tech Stack Thực Tế

- **Mục tiêu**: Ứng dụng ghi chú viết tay, vở điện tử, bảng trắng vô tận, ghi chú văn bản và trình đọc/chú thích PDF hiệu năng cao trên Desktop & Android (dùng chung Shared Rust Core Edition 2024 qua C-ABI FFI; tách biệt hoàn toàn 2 app shell `minote.desktop.flutter/` và `minote.android.flutter/`), tối ưu cho bảng vẽ **XP-Pen**, bút **Stylus/S-Pen** và thao tác chuột/phím/cảm ứng.
- **Kiến trúc lai hiệu năng cao**: **Flutter Windows Desktop** (`minote.desktop.flutter`) và **Flutter Android** (`minote.android.flutter`, `arm64-v8a`, `API 24+`) kết nối độc lập với **Shared Rust Core** (Edition 2024) qua cầu **C-ABI FFI (`minote_ffi.dll` / `libminote_ffi.so`)** dùng `dart:ffi`. Không dùng Electron/WebView.
- **Thành phần công nghệ chính**:
  - **Desktop UI**: **Flutter** (`3.50.1` / Dart `3.14.0`, `material_ui: ^1.1.0`, `ffi: ^2.1.3`) với custom borderless Win32 Chrome (`WM_NCCALCSIZE`, `WM_NCHITTEST`) tại `minote.desktop.flutter/`.
  - **Rust FFI Bridge**: `crates/minote-ffi` (`cdylib` + `rlib`, xuất `minote_ffi.dll`, JSON command dispatch + binary pixel buffer straight RGBA8).
  - **PDF Engine**: `hayro` `0.9.0` (render đa luồng, `catch_unwind`, `PageText` và `ReadingColors`), `lopdf` `0.48.0` (Outline, Merge, Split, Rotate, Export Vector PDF + ảnh `/XObject`), `fontique` `0.14.0` (fallback font đa nền tảng), `memmap2` `0.9`, `kurbo` `0.13`. **QUY TẮC CẤM TUYỆT ĐỐI: KHÔNG bao giờ tích hợp, phụ thuộc hay bundle PDFium (`pdfium-render`, `pdfium.dll`, `libpdfium.so`) vào MiNotes.** *(Biến thể enum `PdfBackendKind::Pdfium` còn sót ở `9536f50` chỉ fallback sang `hayro`, hoàn toàn không ảnh hưởng runtime hay binary.)*
  - **Ink, Geometry & Spatial Index**: `glam` `0.29`, `rstar` `0.12` (R-Tree cho Lasso & Eraser), `OneEuroFilter`, `catmull_rom_resample`, `MotionPredictor`, `SmartShape`.
  - **2D Compositor, Text & Vector SVG**: `tiny-skia` `0.12.0` (6-layer compositor xuất Premultiplied RGBA8, giải premultiply sang straight RGBA8 cho `ui.decodeImageFromPixels`), `parley` `0.14.0` + `fontique` `0.14.0` + `skrifa` `0.50.0` (OpenType shaping & tìm font hệ thống đa nền tảng), `resvg` `0.51.0` + `usvg` `0.51.0` (render SVG/SVGZ sắc nét theo zoom), bộ shader WGSL tại `shaders/*.wgsl`.
  - **Pen Input (Windows)**: `windows-sys` `0.59` (`WM_POINTER*`, `GetPointerPenInfoHistory`, `ScreenToClient`, `GetDpiForWindow`, nạp động `Wintab32.dll`) kết hợp Flutter `PointerEvent` (`stylus`, `invertedStylus`, `pressure`, `tilt`, `orientation`).
  - **Storage & Cache**: `rusqlite` `0.32` (`bundled`, SQLite WAL + FTS5), `zstd` `0.13`, `crc32fast` `1.4`, `serde` / `serde_json` / `toml`.

---

## 2. Cấu Trúc Thư Mục & File Chi Tiết Của Dự Án (`J:\MiNotes`)

```text
J:\MiNotes\
├── workflow.md                                 # Tài liệu quy chuẩn kỹ thuật, cấu trúc & luồng xử lý (file này)
├── Cargo.toml                                  # Workspace (8 crates, resolver = "3", edition = "2024", lints & workspace deps)
├── Cargo.lock                                  # Khóa phiên bản toàn bộ cây phụ thuộc Rust
├── rustfmt.toml                                # Quy chuẩn định dạng mã Rust (edition = "2024", max_width = 110)
├── clippy.toml                                 # Giới hạn độ phức tạp Clippy (too-many-arguments = 9, cognitive = 30)
├── .gitignore                                  # Loại trừ /target/, /MiNoteData/, minote.desktop.flutter/build/, .dart_tool/, ephemeral/, *.tmp, *.bak, *.log
│
├── shaders/                                    # WGSL Shaders cho pipeline tăng tốc phần cứng tương lai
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
│   │       ├── coordinates.rs                  # 5 hệ tọa độ + PageTransform + Tile (PT_TO_PX_AT_100 = 96/72) + test roundtrip xoay 0/90/180/270°
│   │       ├── pen.rs                          # PointerKind, PenBackendMode, PenSample, PenEvent, PlatformCapabilities, PenInputProvider, PressureCurve, PenConfig, monotonic_us
│   │       ├── reading.rs                      # ReadingPreset & ReadingColors (dữ liệu cấu hình đọc tài liệu thuần)
│   │       ├── tools.rs                        # ToolKind (16 chế độ), PaperTemplate (6 mẫu), PaperColor, PaperSize
│   │       ├── theme.rs                        # ThemeMode (System/Dark/Light) & ThemeTokens chuẩn Dark/Light
│   │       ├── revision.rs                     # PageRevisions (base + per-page bump) chống race worker lỗi thời
│   │       └── error.rs                        # MiNoteError & Result<T> dùng thiserror
│   │
│   ├── minote-pdf/                             # [L1] PDF Engine
│   │   ├── Cargo.toml
│   │   └── src/
│   │       ├── lib.rs                          # Re-export backend, editor, pool, reading, text_extract
│   │       ├── backend.rs                      # Trait PdfBackend, PdfSource, PdfCapabilities, PdfPageInfo, OutlineItem, RenderRequest/Result (re-export Tile từ minote-core)
│   │       ├── reading.rs                      # ReadingParams, reading_params() & apply_reading_colors_to_premul_rgba() (re-export ReadingPreset/ReadingColors từ minote-core)
│   │       ├── hayro_backend.rs                # HayroPdfBackend (memmap2 + Hayro 0.9 + Tile 512x512 + catch_unwind) & AutoPdfBackend
│   │       ├── pool.rs                         # PdfRenderPool (background workers qua crossbeam-channel, bump_generation)
│   │       ├── text_extract.rs                 # TextCollector impl hayro_interpret::Device -> PageText, TextGlyph, SearchHit & find()
│   │       ├── edit/
│   │       │   ├── mod.rs                      # LopdfEditor (Outline, Rotate, Delete, Merge, Split)
│   │       │   └── sample_pdf.rs               # generate_sample_physics_pdf() tạo PDF mẫu kèm Outline thật
│   │       └── export/
│   │           ├── mod.rs                      # Export trait / re-export định dạng xuất
│   │           └── pdf_export.rs               # Export Vector PDF: capsule thanh đậm, ExtGState Highlighter, hình học, Image XObject + SMask
│   │
│   ├── minote-engine/                          # [L2] Lõi nghiệp vụ thống nhất (Document, Ink, Brush, Selection, Viewport)
│   │   ├── Cargo.toml
│   │   └── src/
│   │       ├── lib.rs
│   │       ├── ink/
│   │       │   ├── mod.rs                      # Re-export public types, sliding window, smoothing & StrokeBuilder
│   │       │   ├── types.rs                    # StrokePoint, Stroke, LiveStrokeState, LaserTrailPoint
│   │       │   ├── sliding_window.rs           # SlidingWindowModeler & prediction_fade_opacity() (Google Ink port)
│   │       │   ├── smoothing.rs                # OneEuroFilter & catmull_rom_resample()
│   │       │   └── builder.rs                  # StrokeBuilder (SlidingWindowModeler / OneEuro + Draw-and-Hold)
│   │       ├── brush/
│   │       │   ├── mod.rs                      # Re-export public brush & extruder APIs
│   │       │   ├── behaviors.rs                # BrushTipSpec, compute_stroke_radii(), width_for_point(), TaperProfile
│   │       │   └── extruder.rs                 # build_stroke_contour(), chisel highlighter, self-intersection clamp & AA mesh
│   │       ├── smart_shape.rs                  # recognize_smart_shape() nhận diện Line, Rectangle, Ellipse, Triangle
│   │       ├── selection/                      # StrokeSpatialIndex (rstar R-Tree), LassoState (stroke/shape/text/image), erase_partial_stroke(), translate/scale_rotate/recolor
│   │       ├── document.rs                     # DocumentKind (6 loại), PageBackground (Paper | PdfPage), NoteDocument, Page, ImageObject, TapeObject, create_sample_calculus_notebook()
│   │       ├── viewport.rs                     # ViewportEngine (Continuous/Single/TwoPage, Gapless, FitWidth/FitPage/Actual, reading_anchor, Back/Forward, required_pdf_tiles)
│   │       └── library.rs                      # LibraryFilter, FolderItem, DocumentSummary
│   │
│   ├── minote-storage/                         # [L3] Lưu trữ bền vững, Undo Journal & .minote Zstd
│   │   ├── Cargo.toml
│   │   └── src/
│   │       ├── lib.rs
│   │       ├── atomic.rs                       # atomic_write_bytes() (.tmp_<uuid>.tmp -> sync_all -> check size -> rename)
│   │       ├── binary_ink.rs                   # encode_page_ink / decode_page_ink (Header "MNIK" v1 + CRC32)
│   │       ├── database.rs                     # LibraryDb (SQLite WAL + 10 bảng gồm search_index FTS5)
│   │       ├── history.rs                      # DocumentCommand, OperationJournal (replay khi crash), HistoryManager (Undo/Redo 256 bước)
│   │       └── workspace/
│   │           ├── mod.rs                      # MiNoteWorkspace, save/load document, manifest & DB summary
│   │           ├── settings.rs                 # AppSettings & load/save settings.toml
│   │           ├── save_worker.rs              # BackgroundDocSaveJob, hàng đợi ghi nền & coalescing
│   │           ├── archive.rs                  # Export/Import .minote (Zstd) & chống path traversal
│   │           └── tests.rs                    # Kiểm thử roundtrip, background save & lazy load
│   │
│   ├── minote-graphics/                        # [L3] Bộ kết xuất 6 lớp tách biệt
│   │   ├── Cargo.toml
│   │   └── src/
│   │       ├── lib.rs
│   │       ├── text_draw.rs                    # Render Rich Text đa nền tảng bằng parley + fontique + skrifa (fallback bitmap 5x7)
│   │       ├── cache.rs                        # StaticPageCache & compute_base_content_hash(), stroke_sig()
│   │       ├── tile_cache.rs                   # LruTileCache, CachedTileKey & TileEntry (RAM cache cho PDF backdrop/tile 512x512)
│   │       ├── paper.rs                        # draw_paper_pattern() & draw_infinite_paper_pattern()
│   │       ├── draw/
│   │       │   ├── mod.rs                      # Re-export image_draw, overlay_draw, shape_draw, stroke_draw
│   │       │   ├── image_draw.rs               # Cache LRU + render SVG/SVGZ (resvg/usvg) & PNG/JPEG/WebP + probe/rasterize PDF
│   │       │   ├── overlay_draw.rs             # Laser trail, Lasso polygon, Selection box, Cursor & Ruler
│   │       │   ├── shape_draw.rs               # Vẽ Image/Shape/Text/Tape trên Page
│   │       │   └── stroke_draw.rs              # Vẽ nét mực, Pencil hạt, Highlighter trên Canvas
│   │       └── compositor/
│   │           ├── mod.rs                      # render_canvas() ghép 6 lớp & StaticPageCache + overscan
│   │           ├── pdf_backdrop.rs             # Backdrop PDF, tile 512x512 & tô sáng kết quả tìm kiếm
│   │           ├── export_raster.rs            # render_page_for_export() & unpremultiply_rgba_in_place()
│   │           ├── thumbnail.rs                # render_thumbnail*(), render_cover_thumbnail*(), viewport cover
│   │           └── tests.rs                    # Kiểm thử cache trang tĩnh, overscan, epoch & crop export
│   │
│   ├── minote-platform/                        # [L4] Trừu tượng phần cứng bảng vẽ & OS (re-export PenEvent/PenInputProvider từ minote-core)
│   │   ├── Cargo.toml
│   │   └── src/
│   │       ├── lib.rs                          # detect_platform_capabilities() & re-export PenEvent, PenInputProvider, PlatformCapabilities
│   │       ├── windows.rs                      # Win32PenProvider: SetWindowSubclass bắt WM_POINTER* history + dò Wintab32.dll (crossbeam nội bộ, drain_events)
│   │       └── fallback.rs                     # FallbackPenProvider cho Android / macOS / Linux
│   │
│   ├── minote-app/                             # [L4] Lõi ứng dụng headless (zero unsafe, zero rfd, zero extern "C")
│   │   ├── Cargo.toml
│   │   ├── src/
│   │   │   ├── lib.rs                          # MiNoteApp (alias MiNoteEngineHandle), OpenDocSession & quản lý vòng đời
│   │   │   ├── runtime.rs                      # PenInputPacket, resolve_pen_timestamp_us, apply_pen_batch, poll_hw_pen, render sync/async, HUD/dispatch
│   │   │   ├── dialog.rs                       # Trait FileDialogPort & NoopFileDialog (tách hộp thoại OS khỏi nghiệp vụ)
│   │   │   ├── seed.rs                         # seed_sample_data_if_empty() dữ liệu mẫu khởi tạo lần đầu
│   │   │   ├── export/
│   │   │   │   ├── mod.rs
│   │   │   │   └── pdf_builder.rs              # build_pdf_export_plan(), compute_whiteboard_export_crop(), paginate_text_document_overlays()
│   │   │   ├── bridge/
│   │   │   │   ├── mod.rs
│   │   │   │   ├── cover_thumb.rs              # Sinh ảnh bìa cover_thumb_v2.png nền
│   │   │   │   ├── dto.rs                      # StateSnapshotDto, HudSnapshotDto, EngineCommand
│   │   │   │   ├── snapshot.rs                 # snapshot_json_scoped() & unpremultiply_rgba_in_place()
│   │   │   │   └── worker.rs                   # FrameRenderWorker luồng render khung hình nền
│   │   │   ├── input/
│   │   │   │   ├── mod.rs
│   │   │   │   ├── pen_input.rs                # handle_pen() + palm rejection 300ms (last_stylus_event_us), Shape drag, Ink & Image
│   │   │   │   ├── eraser_ops.rs               # Xử lý tẩy từng phần/toàn nét & tẩy shape
│   │   │   │   ├── lasso_ops.rs                # Xử lý chọn vùng Lasso, hover xoay, transform & xóa
│   │   │   │   └── shape_ops.rs                # Helper thuần: kéo-vẽ hình, Lasso move/resize/delete, eraser_hits_shape
│   │   │   └── commands/
│   │   │       ├── mod.rs                      # execute() router điều phối EngineCommand
│   │   │       ├── doc_ops.rs                  # Mở/đóng tab, tạo mới tài liệu, nhập PDF
│   │   │       ├── folder_ops.rs               # CRUD thư mục, favorite, trash & rename
│   │   │       ├── viewport_ops.rs             # Zoom, layout, trang, bookmark, PDF search & quick insert
│   │   │       ├── pdf_poll_ops.rs             # Lên lịch/poll PDF tile nền & fade laser trail
│   │   │       ├── text_ops.rs                 # CRUD/paste/duplicate inline text box
│   │   │       └── export_ops/
│   │   │           ├── mod.rs                  # sanitize_export_stem(), export_minote(), merge/split PDF & tests
│   │   │           ├── pdf.rs                  # Export Vector PDF (ủy quyền sang export::pdf_builder)
│   │   │           └── image.rs                # Export PNG/JPEG đa trang, crop whiteboard & mã hóa ảnh
│   │   └── tests/
│   │       └── app_workflow.rs                 # Integration tests headless (không qua C-ABI)
│   │
│   └── minote-ffi/                             # [L5] Cầu nối C-ABI siêu mỏng (`minote_ffi.dll` / `libminote_ffi.so`)
│       ├── Cargo.toml                          # crate-type = ["cdylib", "rlib"]; chỉ phụ thuộc minote-core, minote-app, minote-platform (+ rfd non-Android)
│       └── src/
│           ├── lib.rs                          # 20 hàm extern "C" (gồm minote_pen_input_batch), ffi_guard_*, ENGINE_POISONED & gắn PenInputProvider 1 lần
│           └── rfd_dialog.rs                   # RfdFileDialog triển khai FileDialogPort (non-Android)
│
├── minote.desktop.flutter/                     # [L6-Win] Ứng dụng Flutter Desktop (xuất ra MiNote.exe + nhúng minote_ffi.dll)
        ├── ...                                 # (Giữ nguyên hoàn toàn, tách biệt khỏi bản Android)

└── minote.android.flutter/                     # [L6-Android] Ứng dụng Flutter Android độc lập (API 24+, arm64-v8a, libminote_ffi.so)
        ├── pubspec.yaml                        # material_ui, ffi, path_provider, file_picker, share_plus, cupertino_icons
        ├── android/                            # Gradle Kotlin DSL, release signing qua key.properties (gitignored), jniLibs/arm64-v8a/
        ├── lib/
        │   ├── main.dart                       # Khởi tạo async MiNoteData sandbox, edge-to-edge SystemChrome, PopScope, SafeArea
        │   ├── core/
        │   │   ├── bridge/
        │   │   │   ├── minote_ffi.dart         # Wrapper dart:ffi nạp DynamicLibrary.open('libminote_ffi.so')
        │   │   │   └── android_platform.dart   # SAF file picker, materializer content://, Share Sheet, haptics & System UI
        │   │   ├── theme/design_tokens.dart    # Đồng bộ token Dark/Light
        │   │   └── state/                      # State tách biệt: fingerDrawEnabled, path-based import/export, DPR cap 2.0
        │   └── ui/                             # Responsive phone (< 720dp) + tablet, không dùng Win32WindowControls; cử chỉ 1 ngón pan / 2 ngón pinch-zoom
        └── test/widget_test.dart               # Kiểm thử Design Tokens & Android chrome
        ├── pubspec.yaml                        # material_ui: ^1.1.0, ffi: ^2.1.3, cupertino_icons: ^1.0.8
        ├── pubspec.lock
        ├── analysis_options.yaml
        ├── windows/
        │   ├── CMakeLists.txt                  # BINARY_NAME = "MiNotes", install(FILES minote_ffi.dll) cạnh MiNotes.exe
        │   └── runner/
        │       ├── main.cpp                    # Cửa sổ Win32 tiêu đề "MiNotes", kích thước 1360x860
        │       └── win32_window.cpp            # Borderless custom titlebar: WM_NCCALCSIZE + WM_NCHITTEST (6px resize border)
        ├── lib/
        │   ├── main.dart                       # MiNoteApp: MaterialApp, phím tắt (Ctrl+K/Z/Y/W, F11), AnimatedSwitcher Library <-> Editor, --smoke-exit-ms
        │   ├── core/
        │   │   ├── theme/design_tokens.dart    # MiNoteTokens (dark / light) + kInkPalette
        │   │   ├── bridge/
        │   │   │   ├── minote_ffi.dart         # Wrapper dart:ffi gọi 19 hàm C-ABI từ minote_ffi.dll
        │   │   │   └── win32_window.dart       # Win32WindowControls (startDrag, minimize, toggleMaximize, close)
        │   │   └── state/
        │   │       ├── app_state.dart          # MiNoteController (shell, library, snapshot dispatch & lifecycle)
        │   │       ├── pen_state.dart          # LivePreviewStroke & điều phối sự kiện bút/chuột/zoom (part)
        │   │       ├── render_sync_state.dart  # VSync ticker, GPU pan/zoom preview, resize & async frame polling (part)
        │   │       ├── text_box_state.dart     # Inline text box, TextDocument debounce/undo & atomic frame swap (part)
        │   │       ├── thumbnail_state.dart    # Thumbnail batch scheduler & decode/dispose pageThumbs (part)
        │   │       ├── ux_metrics.dart         # Bộ đo KPI độ trễ tương tác P50/P95 (part)
        │   │       └── pdf_models.dart         # DTO models (FolderModel, DocCardModel, TabModel, PageMetaModel, OutlineModel, SearchHitModel)
        │   └── ui/
        │       ├── widgets/
        │       │   ├── window_chrome.dart      # MiNoteBrandMark, WindowControlsBar, ThemePillToggle, AnimatedIconBtn
        │       │   ├── text_box_overlay.dart   # Khung tương tác Text Box (kéo/resize/xoay/IME) & part root
        │       │   ├── text_box/
        │       │   │   ├── rich_span_controller.dart # _RichSpanTextController, span math, bullet & height measure
        │       │   │   └── text_box_style_pill.dart  # Thanh pill nổi, 5 sub-popovers & nút phụ Text Box
        │       │   └── shapes_floating_pill.dart # Thanh pill hình học nổi ngang (Fill, Elbow/Curved, Rect/Ellipse/Triangle/Diamond/RoundedRect)
        │       ├── dialogs/settings_dialog.dart# Modal Settings: Theme, Pen Backend (Windows Ink/WinTab), Pressure Curve & Test Pad
        │       ├── screens/
        │       │   ├── library_screen.dart     # Màn hình Library (layout, sidebar resizer, 4-state grid & filters)
        │       │   ├── library/
        │       │   │   ├── library_sidebar_widgets.dart # Sidebar nav, folder rows & + New menu 7 mục
        │       │   │   ├── library_cards.dart  # _DocumentGridCard (cover stack, badges & actions)
        │       │   │   ├── library_cover_painters.dart # Bìa vở gáy màu & bìa PDF núi tuyết (_AlpineCoverPainter)
        │       │   │   ├── library_folder_cards.dart # Folder grid cards, preview & painters
        │       │   │   ├── library_selection_bar.dart # Thanh chọn nhiều Liquid Glass & _LiquidBarButton
        │       │   │   └── library_dialogs.dart # Dialogs Move, New Folder, Rename Folder & Rename Document
        │       │   ├── editor_screen.dart      # Màn hình Editor (TabBar, shell layout, Drawer, Flyouts & Toast)
        │       │   └── editor/
        │       │       ├── editor_main_toolbar.dart # Main Toolbar responsive (left/center/right, breakpoint 1120px)
        │       │       ├── editor_canvas_viewport.dart # Canvas viewport, pointer/scroll router, TextDoc view & contextual pill
        │       │       ├── editor_painters.dart # _CanvasScenePainter & _LiveOverlayPainter (GPU ui.Vertices)
        │       │       ├── editor_drawer.dart  # Left Drawer (Pages, Bookmarks, Outline, PDF Search)
        │       │       ├── editor_toolbar_items.dart # Nút công cụ tùy chỉnh & pill dropdown trên toolbar
        │       │       └── editor_flyouts.dart # Popovers Pen/Width/Color/More & Export flyout
        └── test/
            └── widget_test.dart                # Kiểm thử Design Tokens & Window Chrome widgets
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

### 3.1. Đồ thị phụ thuộc bắt buộc (8 Crates, `L0 → L6`, Không Circular Dependency)
- `minote-core` ➔ *(độc lập hoàn toàn; chứa `Tile`, `ReadingPreset`/`ReadingColors` data, `PenEvent`, `PlatformCapabilities`, `PenInputProvider`)*
- `minote-pdf` ➔ `minote-core`
- `minote-engine` ➔ `minote-core` *(không phụ thuộc `minote-pdf` hay `kurbo`)*
- `minote-storage` ➔ `minote-core`, `minote-engine` *(không phụ thuộc `minote-pdf`)*
- `minote-graphics` ➔ `minote-core`, `minote-engine`, `minote-pdf` *(không phụ thuộc `minote-storage`; sở hữu `LruTileCache`)*
- `minote-platform` ➔ `minote-core`
- `minote-app` ➔ `minote-core`, `minote-pdf`, `minote-engine`, `minote-storage`, `minote-graphics` *(headless: không `minote-platform`, không `rfd`, không `unsafe`)*
- `minote-ffi` ➔ `minote-core`, `minote-app`, `minote-platform` *(+ `rfd` trên non-Android; chỉ C-ABI & gắn provider)*
- `minote.desktop.flutter` & `minote.android.flutter` (`L6`) ➔ giao tiếp hoàn toàn qua C-ABI (`minote_ffi.dll` / `libminote_ffi.so`).

### 3.2. Quy tắc `unsafe_code` & Lints
- Rust Workspace đặt `[workspace.lints.rust] unsafe_code = "deny"`.
- `crates/minote-app` tuyệt đối **không có** `#[allow(unsafe_code)]`.
- Chỉ được phép đặt `#[allow(unsafe_code)]` kèm chú thích `// SAFETY:` giải thích rõ bất biến bộ nhớ tại các vị trí FFI/OS bắt buộc:
  1. `crates/minote-pdf/src/hayro_backend.rs`: gọi `Mmap::map(&file)` trên tệp `original.pdf` chỉ đọc bất biến.
  2. `crates/minote-platform/src/windows.rs`: Win32 `SetWindowSubclass`, `GetPointerType`, `GetPointerPenInfoHistory`, `LoadLibraryW`, `ScreenToClient`, `GetDpiForWindow`.
  3. `crates/minote-ffi/src/lib.rs`: các hàm `extern "C"` đọc chuỗi C (`CStr::from_ptr`), con trỏ mảng `FfiPenSample`, hủy con trỏ hộp (`Box::from_raw`), giải phóng `CString::from_raw`.
- Flutter (`minote.desktop.flutter`): tuân thủ `flutter_lints: ^6.0.0`, dùng `package:material_ui/material_ui.dart` theo chuẩn Flutter 3.50+, đảm bảo `flutter analyze` đạt **0 issues found**.
- C++ Windows Runner (`minote.desktop.flutter/windows/runner/`): biên dịch với `/W4 /WX` (**0 Warning**).

### 3.3. Quy Tắc Tách Module, Tổ Chức Folder & Mở Rộng Mã Nguồn

1. **Nguyên tắc Đơn Trách Nhiệm (Cohesion-First — KHÔNG ép ngưỡng số dòng cứng)**:
   - **KHÔNG lấy số dòng (LOC) làm luật cứng để cắt file một cách máy móc.** Một file dài (~1.000 dòng hoặc hơn) nhưng đảm nhiệm **đúng 1 trách nhiệm duy nhất, mạch logic liền khối** (ví dụ: một thuật toán hình học, một bộ máy trạng thái thuần, hay một bộ test đầy đủ) thì **giữ nguyên**, tuyệt đối không chẻ đôi gây đứt mạch đọc.
   - **KHÔNG tách nhỏ** các file đang gọn (`brush.rs`, `viewport.rs`, `ruler.rs`, `library.rs`) thành nhiều file 30–50 dòng gây phân mảnh (over-engineering).
   - **CHỈ tách file** khi thỏa mãn ít nhất 1 trong 2 điều kiện thực chất:
     - File đang gộp **từ 2–3 trách nhiệm độc lập** có lý do thay đổi khác nhau (ví dụ trộn UI layout với painter GPU, hoặc trộn quản lý Tab/Doc với Export PDF và Zoom/Tool dispatch).
     - Bổ sung một nhánh tính năng mới độc lập (ví dụ thêm `svg_export.rs` bên cạnh `pdf_export.rs`) mà việc nhồi vào file cũ làm lẫn lộn ranh giới.

2. **Quy tắc Gom Folder Con theo Tính Năng (Feature-Folder Grouping)**:
   - Khi tách một file lớn hoặc mở rộng tính năng mới thành **từ 2 file trở lên cùng một nhóm chức năng**, **bắt buộc đưa vào thư mục con đặt tên theo tính năng đó** (ví dụ: `draw/` cho `stroke_draw.rs`, `shape_draw.rs`, `overlay_draw.rs`; `selection/` cho `lasso.rs`, `eraser.rs`, `spatial_index.rs`; `bridge/`, `input/`, `commands/` trong `minote-ffi`; `edit/`, `export/` trong `minote-pdf`; hoặc `editor/`, `library/` trong Flutter `screens/`).
   - **Tránh tạo folder 1 file (anti-over-nesting):** Nếu phần tách ra chỉ là **1 file đơn lẻ** (ví dụ `ruler.rs`, `sample_doc.rs`) thì đặt phẳng tại thư mục hiện tại với tên file phản ánh rõ tính năng; chỉ gom vào thư mục con khi có file thứ 2 cùng nhóm hoặc số file cùng cấp vượt **`6–7` file**.
   - Một thư mục (`src/`, `screens/`, `widgets/`) chỉ nên giữ khoảng **3–6 file phẳng**.
   - **Mở rộng tính năng mới:** Khi thêm tính năng độc lập, **cho phép và khuyến khích tạo file con hoặc thư mục con mới** (ví dụ `audio/`, `ocr/` nếu ≥ 2 file; hoặc thêm file phẳng vào nhóm phù hợp nếu chỉ 1 file) thay vì nhồi vào file cũ; không chẻ vụn thành nhiều file 20–30 dòng và phải đặt đúng tầng crate trong đồ thị phụ thuộc (`L0 ➔ L6`).

3. **Nguyên tắc Tách Sạch (Giữ nguyên API & Đồ thị phụ thuộc)**:
   - Tuyệt đối không tạo vòng lặp phụ thuộc giữa 7 crates (`L0` ➔ `L6`).
   - Với **Rust**: gom thành module con (`src/<nhom>/mod.rs`) và `pub use` lại qua `lib.rs` để không phá vỡ crate gọi tới.
   - Với **Flutter**: tách widget/painter theo màn hình (`ui/screens/<screen>/...`) bằng `part` hoặc widget công khai độc lập; tách DTO models và luồng bút khỏi controller chính khi cần.

4. **Kiểm chuẩn sau khi tái cấu trúc**:
   - Mọi đợt refactor tách file/folder phải giữ nguyên hành vi hiện có (không gộp chung với sửa tính năng mới) và vượt qua đầy đủ Mục 6 (`0 Error, 0 Warning`, `SMOKE_EXIT=0`).

---

## 4. Design Tokens & Quy Chuẩn Giao Diện (`minote.desktop.flutter/lib/`)

### 4.1. Bảng màu chuẩn (1 bộ UI component dùng chung cho cả Light và Dark)
| Token | Dark Mode | Light Mode | Sử dụng |
| :--- | :--- | :--- | :--- |
| `appBg` | `#141416` | `#FAFAFC` | Nền chính Library & vùng đệm Canvas |
| `sidebar` | `#1C1C1F` | `#F2F2F5` | Thanh điều hướng trái, Top Tab Bar, Main Toolbar |
| `surface` | `#242427` | `#FFFFFF` | Card tài liệu, Modal Settings, Dropdown Menu |
| `accent` | `#D33240` | `#C92332` | Nút `+ New`, tab đang chọn, nhãn `PDF`, viền trang active |
| `textPrimary` | `#F5F5F5` | `#161618` | Tiêu đề, chữ chính |
| `textSecondary` | `#A1A1AA` | `#71717A` | Phụ đề số trang, thông số phụ |
| `border` | `#343438` | `#E4E4E7` | Đường phân cách, viền card |
| `hover` | `#2C2C30` | `#EDEDF0` | Trạng thái di chuột nút/mục |
| `selection` | `#54252B` | `#F9DFE2` | Nền item đang chọn |

> **Quy tắc bất biến**: Màu giấy viết (`PaperColor`) và nội dung trang PDF gốc **độc lập với Theme giao diện**; chuyển sang Dark Mode không làm thay đổi màu trang giấy hay đảo màu PDF trừ khi người dùng chủ động bật `ReadingColors`.

### 4.2. Hợp đồng giao diện & Animation mượt (60–144 FPS)
- Màn hình Library (`libraryStatus`) xử lý đủ 4 trạng thái: `loading`, `empty`, `success`, `error` (kèm nút Retry).
- Toàn bộ chuyển đổi Theme, thu gọn Sidebar (`AnimatedContainer`), đổi màn hình Library ⇄ Editor (`AnimatedSwitcher` fade + micro-scale 220ms), đóng/mở Tab, popup `+ New` / Tool Popover và hover Card đều dùng `Curves.easeOutCubic` đồng bộ, không giật khung hình khi cuộn PDF hay viết nét.

---

## 5. Các Luồng Xử Lý Chi Tiết (Runtime Workflows)

### 5.1. Luồng 1 — Khởi Động, Seed Dữ Liệu & Crash Recovery
1. Flutter `MiNoteController` nạp `minote_ffi.dll` qua `MiNoteFfi.open(dataDir)` và gọi `minote_engine_new`:
   - Xác định thư mục `MiNoteData` (`MINOTE_DATA_DIR` ➔ `./MiNoteData` cạnh repo ➔ cạnh `MiNote.exe`).
   - Mở `MiNoteWorkspace`, migrate 10 bảng SQLite (`WAL` + `FTS5`).
   - Nếu thư viện trống, tự tạo 3 thư mục (`Mathematics`, `Physics`, `Personal`), 5 tài liệu mẫu (`Calculus Notes`, `Electromagnetism`, `University Physics.pdf` 3 chương kèm Outline thật, `Linear Algebra`, `Differential Equations`).
2. Khi mở bất kỳ tài liệu nào (`open_document`), nếu phát hiện `history/operations.log` chưa checkpoint, `OperationJournal::replay_if_present()` tự động phát lại toàn bộ thao tác trước khi render.

### 5.2. Luồng 2 — Thu Nhận Bút XP-Pen & Live Ink Preview (`< 15 ms`)
```text
XP-Pen Stylus / Chuột (Flutter Listener PointerDown/Move/Up/Hover)
   ├── Ngay tức thì (0ms UI): MiNoteController vẽ LivePreviewStroke bằng CustomPainter trên Flutter Canvas
   │
   ▼  minote_pen_input(kind, x, y, pressure, tilt_x, tilt_y, ptr_kind, barrel, eraser)
PenSample -> Palm Rejection + PageTransform.screen_to_page() -> PagePoint
   ├── Ruler snap (nếu bật Thước kẻ)
   ├── OneEuroFilter (làm mượt chống rung, giữ góc nhọn)
   ├── PressureCurve::evaluate() (gamma + min_output + sensitivity)
   ├── MotionPredictor (ngoại suy đầu mũi bút)
   │
   ▼  Nhấc bút (Up)
catmull_rom_resample() -> Stroke / SmartShape -> HistoryManager::execute()
   ├── Cập nhật StrokeSpatialIndex (rstar R-Tree)
   ├── Ghi nối Atomic vào history/operations.log
   └── render_frame() -> straight RGBA8 -> ui.decodeImageFromPixels() thay thế RawImage
```

### 5.3. Luồng 3 — Trình Đọc PDF & Viewport Ảo Hóa (`minote-pdf` + `ViewportEngine`)
1. `HayroPdfBackend::open()` ánh xạ file qua `memmap2`, đọc `page_info`, `Outlines` (`LopdfEditor`) và `TextCollector` (`SearchHit`).
2. `ViewportEngine`: 3 bố cục (`ContinuousVertical`, `SinglePage`, `TwoPageSpread`) + `show_gaps`, zoom neo cứng theo con trỏ, nhảy trang `Back / Forward`, chỉ tính `visible_pages()` nằm trong khung nhìn.
3. `PdfRenderPool` + `LruTileCache`: timer 16ms của Flutter gọi `minote_poll_pdf()`; khi có tile `512×512px` hoặc backdrop mới xong trên nền, Flutter kích hoạt `requestCanvasRender()` mà không chặn UI thread.

### 5.4. Luồng 4 — Kết Xuất 6 Lớp (`minote-graphics::render_canvas`)
`minote_render_frame` gọi `render_canvas()` lên `tiny_skia::Pixmap` (Premultiplied RGBA8) 6 lớp (`Paper Background` ➔ `PDF Content` ➔ `Objects & Tape` ➔ `Committed Ink` ➔ `Live Ink & Laser` ➔ `Overlay / Lasso / Ruler / Cursor`), sau đó `unpremultiply_rgba_in_place` sang straight RGBA8 để Flutter decode hiển thị sắc nét.

### 5.5. Luồng 5 — Lưu Trữ, Xuất PDF & Đóng Gói `.minote`
- **Auto-save (15s/lần) & Đóng Tab**: Lưu từng trang `.ink` (`MNIK` + CRC32) và `manifest.json` qua `atomic_write_bytes()`, cập nhật `library.db`, rồi xóa sạch `operations.log`.
- **Export PDF Vector (`LopdfEditor::export_annotated_pdf`)** & **Export/Import `.minote` (`zstd` level 3)**.

---

## 6. Quy Trình Kiểm Chuẩn Build, Tự Kiểm Thử UI & Kỷ Luật Git

Mọi đợt chỉnh sửa code **bắt buộc** đi qua đầy đủ các bước sau trước khi kết thúc:

1. **Kiểm tra Rust (`0 Error, 0 Warning`, Pass 100%)**:
   ```powershell
   cargo clippy --workspace --all-targets -- -D warnings
   cargo test --workspace
   cargo build --release -p minote-ffi
   ```
2. **Kiểm tra Flutter (`0 issues`, Pass 100%)**:
   ```powershell
   Push-Location J:\MiNotes\minote.desktop.flutter
   flutter analyze
   flutter test
   flutter build windows --release
   Pop-Location
   ```
3. **Tự kiểm thử khởi chạy `MiNotes.exe`**:
   ```powershell
   $p = Start-Process -FilePath "J:\MiNotes\minote.desktop.flutter\build\windows\x64\runner\Release\MiNotes.exe" -ArgumentList "--smoke-exit-ms","2000" -WorkingDirectory "J:\MiNotes" -PassThru -Wait
   Write-Output "SMOKE_EXIT=$($p.ExitCode)"
   ```
   - Yêu cầu: tồn tại đồng thời `MiNote.exe` và `minote_ffi.dll` trong `J:\MiNotes\minote.desktop.flutter\build\windows\x64\runner\Release\`, thoát sạch `SMOKE_EXIT=0`, khởi tạo `MiNoteData/` và hiển thị UI không crash.
4. **Kỷ luật Git (Local Only)**:
   - **CẤM** dùng `git add .` hoặc `git add -A`. Chỉ stage đích danh các tệp nguồn (`workflow.md`, `.gitignore`, `Cargo.toml`, `Cargo.lock`, `crates/...`, `minote.desktop.flutter/...`, `minote.android.flutter/...`, `build_android.bat`).
   - **CHỈ commit local** theo chuẩn Conventional Commits. **TUYỆT ĐỐI KHÔNG `git push`** trừ khi người dùng yêu cầu rõ ràng.

### 6.1. Quy Trình Build Android (`build_android.bat`)
- Cô lập `rfd` bằng `[target.'cfg(not(target_os = "android"))'.dependencies]` trong `crates/minote-ffi/Cargo.toml`; mọi luồng import/export/insert ảnh trên Android đi qua JSON command nhận path (`ImportFilePath`, `InsertImagePath`, `ExportPdfToPath`, `ExportMinoteToPath`, `ExportImageToPath`, `MergePdfPaths`, `SplitPdfToPath`).
- Ngân sách `LruTileCache` mặc định trên Android: `64 MB` (`128 MB` trên Desktop), raster DPR giới hạn `<= 2.0`, zoom liên tục qua `minote_scroll(..., ctrl = 2)`.
- Native Android (`MainActivity.kt`, kênh `com.minotes.android/native`): nhận **Intent `ACTION_VIEW`** mở thẳng `.pdf` / `.minote` (`content://` & `file://`), lưu file xuất thẳng vào **`Downloads/MiNotes/`** qua `MediaStore.Downloads`, bật/tắt **Keep Screen Awake** (`FLAG_KEEP_SCREEN_ON`), **unbuffered stylus dispatch** (`requestUnbufferedDispatch(InputDevice.SOURCE_STYLUS)` trên API 30+, per-gesture trên API 24–29) và **replay `MotionEvent` historical đồng bộ** (tối đa 16 mẫu/event, bảo đảm monotonic timestamp).
- Rust FFI hỗ trợ cả `minote_pen_input` (neo delta `timestamp_us` qua `resolve_pen_timestamp_us`) lẫn `minote_pen_input_batch` (`FfiPenSample`, 48 bytes / align 8); palm rejection 2 lớp (Dart window + Rust `last_stylus_event_us` 300 ms).
- Cấu hình UI Android (`finger_draw_enabled`, `orientation_locked`, `keep_screen_on`, `pill_offset_x/y`) lưu nguyên tử tại `{dataDir}/android_ui.json`.
- Chạy `J:\MiNotes\build_android.bat`: `cargo ndk -t arm64-v8a --platform 24` → `flutter analyze` (`0 issues`) → `flutter test` → `flutter build apk --release --target-platform android-arm64` (`NDK 28.2.13676358`, ký bằng `android/key.properties` ngoài git).
- **Quy tắc kiểm thử bắt buộc cả 2 nền tảng (Windows + Android):** Sau mọi thay đổi mã nguồn ảnh hưởng Shared Rust Core hoặc cả 2 app shell, **bắt buộc** chạy đầy đủ:
  1. **Windows:** `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`, `flutter analyze`, `flutter test`, `flutter build windows --release`, và smoke test `MiNotes.exe --smoke-exit-ms 2000` (`SMOKE_EXIT=0`).
  2. **Android:** `build_android.bat` (build `libminote_ffi.so`, `flutter analyze`, `flutter test`, `app-release.apk`). Nếu phát hiện thiết bị/emulator đang kết nối qua `adb devices`, bắt buộc `adb install -r` bản APK vừa build, khởi chạy `am start -W` và kiểm tra tiến trình còn sống + `logcat` không có lỗi/crash.
