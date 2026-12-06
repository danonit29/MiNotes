use std::cell::RefCell;
use std::collections::HashMap;
use std::path::PathBuf;
use std::rc::Rc;
use std::time::{SystemTime, UNIX_EPOCH};

use slint::{Color, Image, ModelRc, Rgba8Pixel, SharedPixelBuffer, VecModel};

use minote_core::{
    ColorRgba, DocId, ObjectId, PagePoint, PaperColor, PaperSize, PaperTemplate, PenBackendMode,
    PenSample, PointerKind, ScreenPoint, ThemeMode, ToolKind,
};
use minote_engine::{
    DocumentKind, FolderItem, LassoState, LaserTrailPoint, LibraryFilter, NoteDocument, Page,
    PageBackground, PageLayoutMode, RulerState, StrokeBuilder,
    TapeObject, TextObject, ViewportEngine, ZoomFit, erase_partial_stroke, recognize_smart_shape,
};
use minote_graphics::{CanvasRenderInput, OverlayCursor, render_canvas, render_thumbnail};
use minote_pdf::{
    AutoPdfBackend, ExportAnnotationRect, ExportPageOverlay, ExportStroke, LopdfEditor,
    OutlineItem, PdfBackend, PdfHandle, PdfRenderPool, PdfSource, ReadingColors, ReadingPreset,
    RenderRequest, SearchHit,
};
use minote_platform::{PenEvent, PenInputProvider};
use minote_storage::{
    AppSettings, CachedTileKey, DocumentCommand, HistoryManager, LruTileCache, MiNoteWorkspace,
    ReadingPosition, TileEntry,
};

use crate::{
    AppWindow, DocumentCardData, FolderItemData, OpenTabData, OutlineRowData, PageThumbData,
    SearchHitRowData,
};

const PALETTE: [ColorRgba; 6] = [
    ColorRgba::rgb(22, 22, 24),
    ColorRgba::rgb(211, 50, 64),
    ColorRgba::rgb(37, 99, 235),
    ColorRgba::rgb(22, 163, 74),
    ColorRgba::rgb(250, 204, 21),
    ColorRgba::rgb(147, 51, 234),
];

struct OpenDocSession {
    doc: NoteDocument,
    history: HistoryManager,
    viewport: ViewportEngine,
    pdf_handle: Option<PdfHandle>,
    outline: Vec<OutlineItem>,
    search_hits: Vec<SearchHit>,
}

pub struct AppController {
    pub workspace: MiNoteWorkspace,
    pub settings: AppSettings,
    pub filter: LibraryFilter,
    pub search_query: String,
    sessions: HashMap<DocId, OpenDocSession>,
    tab_order: Vec<DocId>,
    active_doc_id: Option<DocId>,
    active_tool: ToolKind,
    active_color_index: usize,
    stroke_width_pt: f32,
    stroke_builder: StrokeBuilder,
    lasso: LassoState,
    ruler: RulerState,
    laser_trail: Vec<LaserTrailPoint>,
    cursor: Option<OverlayCursor>,
    pending_text_page: Option<(usize, PagePoint)>,
    tile_cache: LruTileCache,
    pdf_backend: AutoPdfBackend,
    pub pdf_pool: PdfRenderPool,
    pub pen_provider: Option<Box<dyn PenInputProvider>>,
    dirty_canvas: bool,
    last_drag_screen: Option<ScreenPoint>,
    last_canvas_w: f32,
    last_canvas_h: f32,
}

impl AppController {
    pub fn new(workspace: MiNoteWorkspace, wake_cb: impl Fn() + Send + Sync + 'static) -> Self {
        let settings = workspace.load_settings();
        let smoothing = settings.pen.smoothing_strength;
        let pdf_pool = PdfRenderPool::new(2, wake_cb);
        Self {
            workspace,
            settings,
            filter: LibraryFilter::AllDocuments,
            search_query: String::new(),
            sessions: HashMap::new(),
            tab_order: Vec::new(),
            active_doc_id: None,
            active_tool: ToolKind::FountainPen,
            active_color_index: 1,
            stroke_width_pt: 3.0,
            stroke_builder: StrokeBuilder::new(smoothing),
            lasso: LassoState::default(),
            ruler: RulerState::default(),
            laser_trail: Vec::new(),
            cursor: None,
            pending_text_page: None,
            tile_cache: LruTileCache::new(256 * 1024 * 1024),
            pdf_backend: AutoPdfBackend::new(),
            pdf_pool,
            pen_provider: None,
            dirty_canvas: true,
            last_drag_screen: None,
            last_canvas_w: 960.0,
            last_canvas_h: 640.0,
        }
    }

    pub fn sync_all_to_ui(&mut self, ui: &AppWindow) {
        self.apply_theme_to_ui(ui);
        self.sync_settings_to_ui(ui);
        self.refresh_library_ui(ui);
        self.sync_tabs_to_ui(ui);
        self.sync_active_editor_to_ui(ui);
    }

    pub fn apply_theme_to_ui(&self, ui: &AppWindow) {
        let is_dark = match self.settings.theme {
            ThemeMode::Dark => true,
            ThemeMode::Light => false,
            ThemeMode::System => true,
        };
        ui.set_is_dark(is_dark);
        let idx = match self.settings.theme {
            ThemeMode::System => 0,
            ThemeMode::Dark => 1,
            ThemeMode::Light => 2,
        };
        ui.set_theme_mode_index(idx);
    }

    pub fn sync_settings_to_ui(&self, ui: &AppWindow) {
        let b_idx = match self.settings.pen.backend {
            PenBackendMode::Auto => 0,
            PenBackendMode::WindowsInk => 1,
            PenBackendMode::WinTab => 2,
        };
        ui.set_pen_backend_index(b_idx);
        ui.set_pressure_gamma(self.settings.pen.curve.gamma);
        ui.set_palm_rejection(self.settings.pen.palm_rejection);
        ui.set_stroke_prediction(self.settings.pen.stroke_prediction);
        if let Some(p) = &self.pen_provider {
            let caps = p.capabilities();
            ui.set_windows_ink_available(caps.windows_ink_available);
            ui.set_wintab_detected(caps.wintab_driver_detected);
        }
    }

    pub fn refresh_library_ui(&self, ui: &AppWindow) {
        match (
            self.workspace.db.list_folders(),
            self.workspace.db.list_documents(self.filter, &self.search_query),
        ) {
            (Ok(folders), Ok(docs)) => {
                let folder_rows: Vec<FolderItemData> = folders
                    .into_iter()
                    .map(|f| FolderItemData {
                        id: f.id.as_str_hyphenated().into(),
                        name: f.name.into(),
                        count: f.item_count as i32,
                    })
                    .collect();
                ui.set_folders(ModelRc::new(VecModel::from(folder_rows)));

                let doc_rows: Vec<DocumentCardData> = docs
                    .into_iter()
                    .map(|d| {
                        let is_pdf = d.kind == DocumentKind::PdfDocument;
                        let kind_label = match d.kind {
                            DocumentKind::Notebook => "NOTE",
                            DocumentKind::PdfDocument => "PDF",
                            DocumentKind::Whiteboard => "BOARD",
                            DocumentKind::TextDocument => "TEXT",
                            DocumentKind::QuickNote => "QUICK",
                            DocumentKind::ImageAnnotation => "IMG",
                        };
                        DocumentCardData {
                            id: d.id.as_str_hyphenated().into(),
                            title: d.title.into(),
                            subtitle: format!("{} pages", d.page_count).into(),
                            kind: kind_label.into(),
                            is_pdf,
                            is_favorite: d.is_favorite,
                            is_trashed: d.is_trashed,
                            spine_color: Color::from_rgb_u8(
                                d.cover_color.r,
                                d.cover_color.g,
                                d.cover_color.b,
                            ),
                        }
                    })
                    .collect();

                if doc_rows.is_empty() {
                    ui.set_library_status("empty".into());
                } else {
                    ui.set_library_status("success".into());
                }
                ui.set_documents(ModelRc::new(VecModel::from(doc_rows)));
            }
            (Err(e), _) | (_, Err(e)) => {
                ui.set_library_status("error".into());
                ui.set_library_error(e.to_string().into());
            }
        }
    }

    pub fn open_document_by_str(&mut self, ui: &AppWindow, id_str: &str) {
        let Ok(uuid) = uuid::Uuid::parse_str(id_str) else {
            return;
        };
        let doc_id = DocId::from_uuid(uuid);
        if !self.sessions.contains_key(&doc_id) {
            let Ok(doc) = self.workspace.load_document(doc_id) else {
                ui.set_status_message("Failed to load document".into());
                return;
            };
            let mut viewport = ViewportEngine::default();
            viewport.set_viewport_size(&doc.pages, self.last_canvas_w, self.last_canvas_h);
            if let Ok(Some(saved_pos)) = self.workspace.db.load_reading_position(doc_id) {
                viewport.go_to_page(&doc.pages, saved_pos.page_index, false);
                viewport.zoom = saved_pos.zoom.clamp(0.2, 6.0);
                viewport.scroll_y = saved_pos.scroll_y.max(0.0);
            }

            let mut pdf_handle = None;
            let mut outline = Vec::new();
            if let Some(pdf_path) = &doc.pdf_asset_path
                && let Ok(h) = self.pdf_backend.open(PdfSource::Path(pdf_path.clone()))
            {
                outline = self.pdf_backend.outline(h).unwrap_or_default();
                pdf_handle = Some(h);
            }

            self.sessions.insert(
                doc_id,
                OpenDocSession {
                    doc,
                    history: HistoryManager::default(),
                    viewport,
                    pdf_handle,
                    outline,
                    search_hits: Vec::new(),
                },
            );
            self.tab_order.push(doc_id);
        }
        self.active_doc_id = Some(doc_id);
        ui.set_in_editor(true);
        self.dirty_canvas = true;
        self.sync_tabs_to_ui(ui);
        self.sync_active_editor_to_ui(ui);
        self.request_visible_pdf_tiles();
        self.render_canvas_to_ui(ui);
    }

    pub fn sync_tabs_to_ui(&self, ui: &AppWindow) {
        let tabs: Vec<OpenTabData> = self
            .tab_order
            .iter()
            .filter_map(|id| {
                let s = self.sessions.get(id)?;
                Some(OpenTabData {
                    id: id.as_str_hyphenated().into(),
                    title: s.doc.title.clone().into(),
                    is_pdf: s.doc.kind == DocumentKind::PdfDocument,
                    active: Some(*id) == self.active_doc_id,
                })
            })
            .collect();
        ui.set_open_tabs(ModelRc::new(VecModel::from(tabs)));
    }

    pub fn sync_active_editor_to_ui(&mut self, ui: &AppWindow) {
        let Some(doc_id) = self.active_doc_id else {
            return;
        };
        let Some(session) = self.sessions.get(&doc_id) else {
            return;
        };

        ui.set_active_doc_id(doc_id.as_str_hyphenated().into());
        ui.set_active_doc_title(session.doc.title.clone().into());
        ui.set_active_is_pdf(session.doc.kind == DocumentKind::PdfDocument);
        ui.set_active_is_text_doc(session.doc.kind == DocumentKind::TextDocument);
        ui.set_text_doc_body(session.doc.text_body.clone().into());
        ui.set_can_undo(session.history.can_undo());
        ui.set_can_redo(session.history.can_redo());
        ui.set_zoom_label(format!("{}%", (session.viewport.zoom * 100.0).round() as i32).into());
        ui.set_current_page_index(session.viewport.current_page as i32);
        ui.set_page_count(session.doc.pages.len() as i32);
        ui.set_page_counter(
            format!("{} / {}", session.viewport.current_page + 1, session.doc.pages.len()).into(),
        );
        ui.set_layout_mode(
            match session.viewport.layout {
                PageLayoutMode::ContinuousVertical => "continuous",
                PageLayoutMode::SinglePage => "single",
                PageLayoutMode::TwoPageSpread => "two",
            }
            .into(),
        );
        ui.set_show_page_gaps(session.viewport.show_gaps);
        ui.set_reading_mode(
            match session.doc.reading_colors.preset {
                ReadingPreset::Original => "original",
                ReadingPreset::Sepia => "sepia",
                ReadingPreset::NightDark | ReadingPreset::HighContrastYellow => "night",
            }
            .into(),
        );

        let outline_rows = flatten_outline(&session.outline, 0);
        ui.set_pdf_outline(ModelRc::new(VecModel::from(outline_rows)));

        let hit_rows: Vec<SearchHitRowData> = session
            .search_hits
            .iter()
            .map(|h| SearchHitRowData {
                page_index: h.page as i32,
                snippet: h.snippet.clone().into(),
            })
            .collect();
        ui.set_pdf_search_hits(ModelRc::new(VecModel::from(hit_rows)));

        let doc_key = doc_id.as_str_hyphenated();
        let preset = session.doc.reading_colors.preset as u8;
        let mut thumbs = Vec::with_capacity(session.doc.pages.len());
        for (i, pg) in session.doc.pages.iter().enumerate() {
            let rgba = render_thumbnail(pg, &doc_key, &mut self.tile_cache, preset, 112, 140);
            let img = rgba_premul_to_slint_image(112, 140, &rgba);
            thumbs.push(PageThumbData {
                index: i as i32,
                label: format!("Page {}", i + 1).into(),
                is_pdf: matches!(pg.background, PageBackground::PdfPage { .. }),
                bookmarked: pg.bookmarked,
                thumb: img,
            });
        }
        ui.set_page_thumbs(ModelRc::new(VecModel::from(thumbs)));
    }

    pub fn close_tab_by_str(&mut self, ui: &AppWindow, id_str: &str) {
        let Ok(uuid) = uuid::Uuid::parse_str(id_str) else {
            return;
        };
        let doc_id = DocId::from_uuid(uuid);
        if let Some(session) = self.sessions.remove(&doc_id) {
            let _ = self.workspace.save_document(&session.doc);
            let _ = self.workspace.db.save_reading_position(
                doc_id,
                ReadingPosition {
                    page_index: session.viewport.current_page,
                    zoom: session.viewport.zoom,
                    scroll_y: session.viewport.scroll_y,
                },
            );
            if let Some(h) = session.pdf_handle {
                self.pdf_backend.close(h);
            }
        }
        self.tab_order.retain(|x| *x != doc_id);
        if self.active_doc_id == Some(doc_id) {
            self.active_doc_id = self.tab_order.last().copied();
        }
        if self.active_doc_id.is_none() {
            ui.set_in_editor(false);
            self.refresh_library_ui(ui);
        } else {
            self.dirty_canvas = true;
            self.sync_tabs_to_ui(ui);
            self.sync_active_editor_to_ui(ui);
            self.render_canvas_to_ui(ui);
        }
    }

    pub fn create_new_item(&mut self, ui: &AppWindow, kind: &str) {
        let folder_id = match self.filter {
            LibraryFilter::Folder(fid) => Some(fid),
            _ => None,
        };
        match kind {
            "folder" => {
                ui.set_show_new_folder_dialog(true);
            }
            "import" => {
                self.import_file_dialog(ui);
            }
            "notebook" => {
                let doc = NoteDocument::new_notebook(
                    "Untitled Notebook".into(),
                    PaperSize::A4Portrait,
                    PaperTemplate::Grid,
                    PaperColor::PureWhite,
                    PALETTE[1],
                    folder_id,
                );
                let id = doc.id;
                if self.workspace.save_document(&doc).is_ok() {
                    self.refresh_library_ui(ui);
                    self.open_document_by_str(ui, &id.as_str_hyphenated());
                }
            }
            "quick_note" => {
                let doc = NoteDocument::new_notebook(
                    format!("Quick Note {}", chrono::Local::now().format("%H:%M")),
                    PaperSize::A4Landscape,
                    PaperTemplate::Ruled,
                    PaperColor::WarmCream,
                    PALETTE[4],
                    folder_id,
                );
                let id = doc.id;
                if self.workspace.save_document(&doc).is_ok() {
                    self.refresh_library_ui(ui);
                    self.open_document_by_str(ui, &id.as_str_hyphenated());
                }
            }
            "whiteboard" => {
                let doc = NoteDocument::new_whiteboard("Infinite Whiteboard".into(), folder_id);
                let id = doc.id;
                if self.workspace.save_document(&doc).is_ok() {
                    self.refresh_library_ui(ui);
                    self.open_document_by_str(ui, &id.as_str_hyphenated());
                }
            }
            "text" => {
                let doc = NoteDocument::new_text_document("New Text Note".into(), folder_id);
                let id = doc.id;
                if self.workspace.save_document(&doc).is_ok() {
                    self.refresh_library_ui(ui);
                    self.open_document_by_str(ui, &id.as_str_hyphenated());
                }
            }
            "image" => {
                let doc = NoteDocument::new_notebook(
                    "Image Annotation".into(),
                    PaperSize::A4Landscape,
                    PaperTemplate::Blank,
                    PaperColor::PureWhite,
                    PALETTE[2],
                    folder_id,
                );
                let id = doc.id;
                if self.workspace.save_document(&doc).is_ok() {
                    self.refresh_library_ui(ui);
                    self.open_document_by_str(ui, &id.as_str_hyphenated());
                }
            }
            _ => {}
        }
    }

    pub fn import_file_dialog(&mut self, ui: &AppWindow) {
        let Some(path) = rfd::FileDialog::new()
            .add_filter("PDF & MiNote", &["pdf", "minote"])
            .pick_file()
        else {
            return;
        };
        let folder_id = match self.filter {
            LibraryFilter::Folder(fid) => Some(fid),
            _ => None,
        };
        let ext = path
            .extension()
            .and_then(|s| s.to_str())
            .unwrap_or("")
            .to_ascii_lowercase();

        if ext == "minote" {
            if let Ok(doc) = self.workspace.import_minote_archive(&path, folder_id) {
                let id = doc.id;
                self.refresh_library_ui(ui);
                self.open_document_by_str(ui, &id.as_str_hyphenated());
            }
        } else if ext == "pdf" {
            self.import_pdf_path(ui, &path, folder_id);
        }
    }

    fn import_pdf_path(&mut self, ui: &AppWindow, src: &PathBuf, folder_id: Option<minote_core::FolderId>) {
        let doc_id = DocId::new();
        let dst = self.workspace.doc_dir(doc_id).join("assets").join("original.pdf");
        if let Some(p) = dst.parent() {
            let _ = std::fs::create_dir_all(p);
        }
        if std::fs::copy(src, &dst).is_err() {
            return;
        }
        let Ok(handle) = self.pdf_backend.open(PdfSource::Path(dst.clone())) else {
            return;
        };
        let count = self.pdf_backend.page_count(handle).unwrap_or(1);
        let mut pages = Vec::with_capacity(count as usize);
        for i in 0..count {
            let info = self.pdf_backend.page_info(handle, i).ok();
            let w = info.as_ref().map_or(595.0, |x| x.width_pt);
            let h = info.as_ref().map_or(842.0, |x| x.height_pt);
            pages.push(Page::new_pdf(i, w, h));
        }
        self.pdf_backend.close(handle);

        let title = src
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("Imported.pdf")
            .to_string();
        let now = chrono::Utc::now();
        let doc = NoteDocument {
            id: doc_id,
            title,
            kind: DocumentKind::PdfDocument,
            folder_id,
            cover_color: ColorRgba::rgb(38, 92, 156),
            pages,
            pdf_asset_path: Some(dst),
            reading_colors: ReadingColors::default(),
            text_body: String::new(),
            created_at: now,
            modified_at: now,
            revisions: Default::default(),
        };
        if self.workspace.save_document(&doc).is_ok() {
            self.refresh_library_ui(ui);
            self.open_document_by_str(ui, &doc_id.as_str_hyphenated());
        }
    }

    pub fn handle_pen_or_pointer(&mut self, ui: &AppWindow, kind: &str, sample: PenSample) {
        let Some(doc_id) = self.active_doc_id else {
            return;
        };
        let Some(session) = self.sessions.get_mut(&doc_id) else {
            return;
        };

        // Update XP-Pen telemetry readout if Settings modal is open
        if ui.get_show_settings() {
            let eval = self.settings.pen.curve.evaluate(sample.pressure);
            ui.set_live_pen_readout(
                format!(
                    "Pressure: {:.0}% (Curved: {:.0}%) | Tilt: ({:.2}, {:.2}) | Hover: {}",
                    sample.pressure * 100.0,
                    eval * 100.0,
                    sample.tilt_x,
                    sample.tilt_y,
                    if sample.hover { "Yes" } else { "No" }
                )
                .into(),
            );
        }

        // Palm rejection: ignore Touch input while Pen is actively hovered/drawing
        if self.settings.pen.palm_rejection
            && sample.kind == PointerKind::Touch
            && self.stroke_builder.active.is_some()
        {
            return;
        }

        let effective_tool = if sample.eraser_inverted || sample.barrel_pressed {
            ToolKind::PartialEraser
        } else {
            self.active_tool
        };

        self.cursor = Some(OverlayCursor {
            pos: sample.pos,
            tool: effective_tool,
            radius_px: if matches!(effective_tool, ToolKind::WholeEraser | ToolKind::PartialEraser) {
                12.0
            } else {
                (self.stroke_width_pt * session.viewport.zoom * 0.7).max(3.0)
            },
            visible: kind != "leave",
        });
        self.dirty_canvas = true;

        if kind == "hover" || kind == "leave" {
            return;
        }

        if effective_tool == ToolKind::Hand {
            match kind {
                "down" => self.last_drag_screen = Some(sample.pos),
                "move" => {
                    if let Some(prev) = self.last_drag_screen {
                        let dx = prev.x - sample.pos.x;
                        let dy = prev.y - sample.pos.y;
                        session.viewport.scroll_by(&session.doc.pages, dx, dy);
                        self.last_drag_screen = Some(sample.pos);
                        self.request_visible_pdf_tiles();
                    }
                }
                "up" => self.last_drag_screen = None,
                _ => {}
            }
            return;
        }

        let Some((page_idx, mut page_pt)) =
            session.viewport.hit_test_page(&session.doc.pages, sample.pos)
        else {
            if kind == "up" {
                self.finish_active_stroke(ui);
            }
            return;
        };

        if self.ruler.visible && effective_tool.is_drawing_ink() {
            page_pt = self.ruler.snap_point(page_pt, 16.0);
        }

        let journal_path = self.workspace.journal_path(doc_id);
        match effective_tool {
            ToolKind::TextTool => {
                if kind == "down" {
                    self.pending_text_page = Some((page_idx, page_pt));
                    ui.set_text_overlay_x(sample.pos.x);
                    ui.set_text_overlay_y(sample.pos.y);
                    ui.set_text_overlay_value("".into());
                    ui.set_text_overlay_open(true);
                }
            }
            ToolKind::TapeTool => {
                if kind == "down" {
                    // Toggle existing tape or create a new tape strip
                    if let Some(page) = session.doc.pages.get(page_idx)
                        && let Some(hit) = page.tapes.iter().find(|t| {
                            page_pt.x >= t.rect_pt[0]
                                && page_pt.x <= t.rect_pt[2]
                                && page_pt.y >= t.rect_pt[1]
                                && page_pt.y <= t.rect_pt[3]
                        })
                    {
                        let cmd = DocumentCommand::ToggleTape {
                            page_index: page_idx,
                            tape_id: hit.id,
                            new_revealed: !hit.revealed,
                        };
                        session.history.execute(cmd, &mut session.doc, Some(&journal_path));
                    } else {
                        let cmd = DocumentCommand::AddTape {
                            page_index: page_idx,
                            tape: TapeObject {
                                id: ObjectId::new(),
                                rect_pt: [page_pt.x - 75.0, page_pt.y - 16.0, page_pt.x + 75.0, page_pt.y + 16.0],
                                color: PALETTE[self.active_color_index],
                                revealed: false,
                            },
                        };
                        session.history.execute(cmd, &mut session.doc, Some(&journal_path));
                    }
                    self.sync_active_editor_to_ui(ui);
                }
            }
            ToolKind::LaserPointer => {
                if kind == "down" || kind == "move" {
                    let now_ms = SystemTime::now()
                        .duration_since(UNIX_EPOCH)
                        .map_or(0, |d| d.as_millis() as u64);
                    self.laser_trail.push(LaserTrailPoint {
                        page_index: page_idx,
                        pos: page_pt,
                        created_ms: now_ms,
                    });
                } else if kind == "up" {
                    self.laser_trail.clear();
                }
            }
            ToolKind::PartialEraser | ToolKind::WholeEraser => {
                if (kind == "down" || kind == "move")
                    && let Some(page) = session.doc.pages.get(page_idx)
                {
                    let radius = 12.0;
                    let candidates = page.spatial_index.query_rect(
                        page_pt.x - radius,
                        page_pt.y - radius,
                        page_pt.x + radius,
                        page_pt.y + radius,
                    );
                    if !candidates.is_empty() {
                        let before = page.strokes.clone();
                        let mut after = Vec::with_capacity(before.len());
                        let mut changed = false;
                        for s in &before {
                            if candidates.contains(&s.id) {
                                if effective_tool == ToolKind::WholeEraser {
                                    if s.points.iter().any(|pt| pt.pos().distance_to(page_pt) <= radius) {
                                        changed = true;
                                        continue;
                                    }
                                    after.push(s.clone());
                                } else {
                                    let (hit, parts) = erase_partial_stroke(s, page_pt, radius);
                                    changed |= hit;
                                    after.extend(parts);
                                }
                            } else {
                                after.push(s.clone());
                            }
                        }
                        if changed {
                            let cmd = DocumentCommand::ReplacePageStrokes {
                                page_index: page_idx,
                                before,
                                after,
                            };
                            session.history.execute(cmd, &mut session.doc, Some(&journal_path));
                            ui.set_can_undo(session.history.can_undo());
                            ui.set_can_redo(session.history.can_redo());
                        }
                    }
                }
            }
            ToolKind::Lasso => match kind {
                "down" => {
                    self.lasso.drawing = true;
                    self.lasso.polygon.clear();
                    self.lasso.polygon.push(page_pt);
                }
                "move" if self.lasso.drawing => {
                    self.lasso.polygon.push(page_pt);
                }
                "up" if self.lasso.drawing => {
                    self.lasso.drawing = false;
                    if let Some(page) = session.doc.pages.get(page_idx) {
                        let (sel, bounds) = self.lasso.hit_test(&page.strokes, &page.spatial_index);
                        self.lasso.selected_strokes = sel;
                        self.lasso.selected_bounds = bounds;
                    }
                }
                _ => {}
            },
            _ => {
                // Ink / Shape drawing tools
                let color = PALETTE[self.active_color_index];
                match kind {
                    "down" => {
                        self.stroke_builder.begin(
                            page_idx,
                            page_pt,
                            &sample,
                            effective_tool,
                            color,
                            self.stroke_width_pt,
                            &self.settings.pen,
                        );
                    }
                    "move" => {
                        self.stroke_builder.push(page_pt, &sample, &self.settings.pen);
                    }
                    "up" => {
                        self.finish_active_stroke(ui);
                    }
                    _ => {}
                }
            }
        }
    }

    fn finish_active_stroke(&mut self, ui: &AppWindow) {
        let Some((page_idx, stroke)) = self.stroke_builder.finish() else {
            return;
        };
        let Some(doc_id) = self.active_doc_id else {
            return;
        };
        let Some(session) = self.sessions.get_mut(&doc_id) else {
            return;
        };
        let journal_path = self.workspace.journal_path(doc_id);

        if matches!(stroke.tool, ToolKind::Shape | ToolKind::SmartShape)
            && let Some(shape) = recognize_smart_shape(&stroke)
        {
            session.history.execute(
                DocumentCommand::AddShape {
                    page_index: page_idx,
                    shape,
                },
                &mut session.doc,
                Some(&journal_path),
            );
        } else {
            session.history.execute(
                DocumentCommand::AddStroke {
                    page_index: page_idx,
                    stroke,
                },
                &mut session.doc,
                Some(&journal_path),
            );
        }
        session.doc.modified_at = chrono::Utc::now();
        ui.set_can_undo(session.history.can_undo());
        ui.set_can_redo(session.history.can_redo());
        self.dirty_canvas = true;
    }

    pub fn commit_text_overlay(&mut self, ui: &AppWindow, text: &str) {
        ui.set_text_overlay_open(false);
        let trimmed = text.trim();
        let Some((page_idx, page_pt)) = self.pending_text_page.take() else {
            return;
        };
        if trimmed.is_empty() {
            return;
        }
        let Some(doc_id) = self.active_doc_id else {
            return;
        };
        let Some(session) = self.sessions.get_mut(&doc_id) else {
            return;
        };
        let journal_path = self.workspace.journal_path(doc_id);
        let cmd = DocumentCommand::AddText {
            page_index: page_idx,
            text: TextObject {
                id: ObjectId::new(),
                rect_pt: [page_pt.x, page_pt.y, page_pt.x + 260.0, page_pt.y + 80.0],
                text: trimmed.to_string(),
                color: PALETTE[self.active_color_index],
                font_size_pt: 14.0,
                bold: false,
            },
        };
        session.history.execute(cmd, &mut session.doc, Some(&journal_path));
        self.dirty_canvas = true;
        self.sync_active_editor_to_ui(ui);
    }

    pub fn handle_scroll(&mut self, ui: &AppWindow, dx: f32, dy: f32, ctrl: bool, x: f32, y: f32) {
        let Some(doc_id) = self.active_doc_id else {
            return;
        };
        let Some(session) = self.sessions.get_mut(&doc_id) else {
            return;
        };
        if ctrl {
            let factor = if dy > 0.0 { 1.12 } else { 0.89 };
            let target = session.viewport.zoom * factor;
            session
                .viewport
                .zoom_at_screen_point(&session.doc.pages, target, ScreenPoint { x, y });
            ui.set_zoom_label(format!("{}%", (session.viewport.zoom * 100.0).round() as i32).into());
        } else {
            session.viewport.scroll_by(&session.doc.pages, -dx, -dy);
            ui.set_current_page_index(session.viewport.current_page as i32);
            ui.set_page_counter(
                format!("{} / {}", session.viewport.current_page + 1, session.doc.pages.len()).into(),
            );
        }
        self.request_visible_pdf_tiles();
        self.dirty_canvas = true;
    }

    pub fn request_visible_pdf_tiles(&mut self) {
        let Some(doc_id) = self.active_doc_id else {
            return;
        };
        let Some(session) = self.sessions.get(&doc_id) else {
            return;
        };
        let Some(pdf_path) = &session.doc.pdf_asset_path else {
            return;
        };
        let doc_key = doc_id.as_str_hyphenated();
        let preset = session.doc.reading_colors.preset as u8;
        let specs = session.viewport.required_pdf_tiles(&session.doc.pages, 1.0);
        for spec in specs {
            let quant = (spec.scale * 100.0).round() as u32;
            let key = CachedTileKey {
                doc_key: doc_key.clone(),
                page_index: spec.pdf_page_index,
                scale_quantized: quant,
                tile: spec.tile,
                reading_preset: preset,
                revision_tag: 0,
            };
            if self.tile_cache.get(&key).is_none() {
                self.pdf_pool.submit(
                    doc_key.clone(),
                    PdfSource::Path(pdf_path.clone()),
                    RenderRequest {
                        page: spec.pdf_page_index,
                        scale: spec.scale,
                        tile: spec.tile,
                        reading_colors: session.doc.reading_colors,
                        revision_tag: 0,
                        preview: spec.tile.is_none(),
                    },
                );
            }
        }
    }

    pub fn poll_background_events(&mut self, ui: &AppWindow) {
        // 1. Drain completed PDF tile renders
        let mut received_tile = false;
        while let Some(job) = self.pdf_pool.try_recv() {
            if let Ok(res) = job.result {
                let quant = (res.scale * 100.0).round() as u32;
                let preset = self
                    .active_doc_id
                    .and_then(|id| self.sessions.get(&id))
                    .map_or(0, |s| s.doc.reading_colors.preset as u8);
                let key = CachedTileKey {
                    doc_key: job.doc_key,
                    page_index: res.page,
                    scale_quantized: quant,
                    tile: res.tile,
                    reading_preset: preset,
                    revision_tag: 0,
                };
                self.tile_cache.insert(
                    key,
                    TileEntry {
                        width: res.width,
                        height: res.height,
                        rgba_premul: res.rgba_premul,
                    },
                );
                received_tile = true;
            }
        }
        if received_tile {
            self.dirty_canvas = true;
        }

        // 2. Drain XP-Pen Win32 pointer events
        let mut pen_events = Vec::new();
        if let Some(provider) = &self.pen_provider {
            while let Ok(ev) = provider.receiver().try_recv() {
                pen_events.push(ev);
            }
        }
        for ev in pen_events {
            match ev {
                PenEvent::Down(s) => self.handle_pen_or_pointer(ui, "down", s),
                PenEvent::Move(s) => self.handle_pen_or_pointer(ui, "move", s),
                PenEvent::Up(s) => self.handle_pen_or_pointer(ui, "up", s),
                PenEvent::Hover(s) => self.handle_pen_or_pointer(ui, "hover", s),
                PenEvent::Leave => self.handle_pen_or_pointer(ui, "leave", PenSample::default()),
            }
        }

        // 3. Prune expired laser trail points (> 1.2s)
        if !self.laser_trail.is_empty() {
            let now_ms = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map_or(0, |d| d.as_millis() as u64);
            let before = self.laser_trail.len();
            self.laser_trail
                .retain(|p| now_ms.saturating_sub(p.created_ms) < 1200);
            if self.laser_trail.len() != before {
                self.dirty_canvas = true;
            }
        }

        if self.dirty_canvas && ui.get_in_editor() && !ui.get_active_is_text_doc() {
            self.render_canvas_to_ui(ui);
        }
    }

    pub fn render_canvas_to_ui(&mut self, ui: &AppWindow) {
        self.dirty_canvas = false;
        let Some(doc_id) = self.active_doc_id else {
            return;
        };
        let Some(session) = self.sessions.get(&doc_id) else {
            return;
        };
        let canvas_bg = if ui.get_is_dark() {
            ColorRgba::rgb(20, 20, 22)
        } else {
            ColorRgba::rgb(242, 243, 246)
        };
        let doc_key = doc_id.as_str_hyphenated();
        let mut input = CanvasRenderInput {
            doc: &session.doc,
            doc_key: &doc_key,
            viewport: &session.viewport,
            tile_cache: &mut self.tile_cache,
            live_stroke: self.stroke_builder.active.as_ref(),
            laser_trail: &self.laser_trail,
            lasso: &self.lasso,
            ruler: &self.ruler,
            search_hits: &session.search_hits,
            cursor: self.cursor.as_ref(),
            canvas_bg,
            dpi_scale: 1.0,
        };
        let frame = render_canvas(&mut input);
        let img = rgba_premul_to_slint_image(frame.width, frame.height, &frame.rgba_premul);
        ui.set_canvas_frame(img);
    }

    pub fn export_doc_pdf(&mut self, ui: &AppWindow, id_str: &str) {
        let Ok(uuid) = uuid::Uuid::parse_str(id_str) else {
            return;
        };
        let doc_id = DocId::from_uuid(uuid);
        let doc = if let Some(s) = self.sessions.get(&doc_id) {
            s.doc.clone()
        } else if let Ok(loaded) = self.workspace.load_document(doc_id) {
            loaded
        } else {
            return;
        };

        let default_name = format!("{}.annotated.pdf", doc.title.trim_end_matches(".pdf"));
        let Some(out_path) = rfd::FileDialog::new()
            .set_file_name(&default_name)
            .add_filter("PDF", &["pdf"])
            .save_file()
        else {
            return;
        };

        let overlays: Vec<ExportPageOverlay> = doc
            .pages
            .iter()
            .enumerate()
            .map(|(i, p)| {
                let mut strokes = Vec::new();
                let mut highlights = Vec::new();
                for s in &p.strokes {
                    if s.tool == ToolKind::Highlighter {
                        highlights.push(ExportAnnotationRect {
                            rect_pt: s.bbox,
                            color: s.color,
                            text: None,
                        });
                    } else {
                        strokes.push(ExportStroke {
                            points: s.points.iter().map(|pt| pt.pos()).collect(),
                            color: s.color,
                            width_pt: s.base_width_pt,
                            is_highlighter: false,
                        });
                    }
                }
                ExportPageOverlay {
                    page_index: i,
                    is_blank_inserted: matches!(p.background, PageBackground::Paper { .. }),
                    width_pt: p.width_pt,
                    height_pt: p.height_pt,
                    strokes,
                    highlights,
                }
            })
            .collect();

        match LopdfEditor::export_annotated_pdf(doc.pdf_asset_path.as_deref(), &overlays, &out_path) {
            Ok(()) => ui.set_status_message(format!("Exported PDF: {}", out_path.display()).into()),
            Err(e) => ui.set_status_message(format!("Export failed: {e}").into()),
        }
    }

    pub fn export_doc_minote(&mut self, ui: &AppWindow, id_str: &str) {
        let Ok(uuid) = uuid::Uuid::parse_str(id_str) else {
            return;
        };
        let doc_id = DocId::from_uuid(uuid);
        let doc = if let Some(s) = self.sessions.get(&doc_id) {
            s.doc.clone()
        } else if let Ok(loaded) = self.workspace.load_document(doc_id) {
            loaded
        } else {
            return;
        };
        let default_name = format!("{}.minote", doc.title);
        let Some(out_path) = rfd::FileDialog::new()
            .set_file_name(&default_name)
            .add_filter("MiNote Package", &["minote"])
            .save_file()
        else {
            return;
        };
        match self.workspace.export_minote_archive(&doc, &out_path) {
            Ok(()) => ui.set_status_message(format!("Saved {}", out_path.display()).into()),
            Err(e) => ui.set_status_message(format!("Export error: {e}").into()),
        }
    }

    pub fn save_all_open(&self) {
        for (id, s) in &self.sessions {
            let _ = self.workspace.save_document(&s.doc);
            let _ = self.workspace.db.save_reading_position(
                *id,
                ReadingPosition {
                    page_index: s.viewport.current_page,
                    zoom: s.viewport.zoom,
                    scroll_y: s.viewport.scroll_y,
                },
            );
        }
        let _ = self.workspace.save_settings(&self.settings);
    }

    // --- Editor Action Helpers ---
    pub fn select_tool(&mut self, ui: &AppWindow, tool: &str) {
        if tool == "ruler" {
            self.ruler.visible = !self.ruler.visible;
            ui.set_ruler_visible(self.ruler.visible);
            self.dirty_canvas = true;
            return;
        }
        self.active_tool = match tool {
            "hand" => ToolKind::Hand,
            "fountain" => ToolKind::FountainPen,
            "ballpoint" => ToolKind::BallpointPen,
            "pencil" => ToolKind::Pencil,
            "brush" => ToolKind::BrushPen,
            "highlighter" => ToolKind::Highlighter,
            "partial_eraser" => ToolKind::PartialEraser,
            "lasso" => ToolKind::Lasso,
            "smart_shape" => ToolKind::SmartShape,
            "tape" => ToolKind::TapeTool,
            "laser" => ToolKind::LaserPointer,
            "text" => ToolKind::TextTool,
            _ => ToolKind::FountainPen,
        };
        ui.set_active_tool(tool.into());
        self.dirty_canvas = true;
    }

    pub fn undo(&mut self, ui: &AppWindow) {
        if let Some(id) = self.active_doc_id
            && let Some(s) = self.sessions.get_mut(&id)
            && s.history.undo(&mut s.doc)
        {
            self.dirty_canvas = true;
            self.sync_active_editor_to_ui(ui);
        }
    }

    pub fn redo(&mut self, ui: &AppWindow) {
        if let Some(id) = self.active_doc_id
            && let Some(s) = self.sessions.get_mut(&id)
            && s.history.redo(&mut s.doc)
        {
            self.dirty_canvas = true;
            self.sync_active_editor_to_ui(ui);
        }
    }

    pub fn zoom_step(&mut self, ui: &AppWindow, factor: f32) {
        if let Some(id) = self.active_doc_id
            && let Some(s) = self.sessions.get_mut(&id)
        {
            let center = ScreenPoint {
                x: s.viewport.viewport_w * 0.5,
                y: s.viewport.viewport_h * 0.5,
            };
            let target = s.viewport.zoom * factor;
            s.viewport.zoom_at_screen_point(&s.doc.pages, target, center);
            ui.set_zoom_label(format!("{}%", (s.viewport.zoom * 100.0).round() as i32).into());
            self.request_visible_pdf_tiles();
            self.dirty_canvas = true;
        }
    }

    pub fn zoom_fit_width(&mut self, ui: &AppWindow) {
        if let Some(id) = self.active_doc_id
            && let Some(s) = self.sessions.get_mut(&id)
        {
            s.viewport.fit = ZoomFit::FitWidth;
            s.viewport.recompute_fit_zoom(&s.doc.pages);
            ui.set_zoom_label(format!("{}%", (s.viewport.zoom * 100.0).round() as i32).into());
            self.request_visible_pdf_tiles();
            self.dirty_canvas = true;
        }
    }

    pub fn cycle_layout(&mut self, ui: &AppWindow) {
        if let Some(id) = self.active_doc_id
            && let Some(s) = self.sessions.get_mut(&id)
        {
            s.viewport.layout = match s.viewport.layout {
                PageLayoutMode::ContinuousVertical => PageLayoutMode::SinglePage,
                PageLayoutMode::SinglePage => PageLayoutMode::TwoPageSpread,
                PageLayoutMode::TwoPageSpread => PageLayoutMode::ContinuousVertical,
            };
            s.viewport.recompute_fit_zoom(&s.doc.pages);
            self.request_visible_pdf_tiles();
            self.dirty_canvas = true;
            self.sync_active_editor_to_ui(ui);
        }
    }

    pub fn toggle_gaps(&mut self, ui: &AppWindow) {
        if let Some(id) = self.active_doc_id
            && let Some(s) = self.sessions.get_mut(&id)
        {
            s.viewport.show_gaps = !s.viewport.show_gaps;
            self.dirty_canvas = true;
            self.sync_active_editor_to_ui(ui);
        }
    }

    pub fn cycle_reading_mode(&mut self, ui: &AppWindow) {
        let Some(id) = self.active_doc_id else {
            return;
        };
        if let Some(s) = self.sessions.get_mut(&id) {
            s.doc.reading_colors.preset = match s.doc.reading_colors.preset {
                ReadingPreset::Original => ReadingPreset::Sepia,
                ReadingPreset::Sepia => ReadingPreset::NightDark,
                ReadingPreset::NightDark | ReadingPreset::HighContrastYellow => {
                    ReadingPreset::Original
                }
            };
            self.tile_cache.invalidate_doc(&id.as_str_hyphenated());
            self.request_visible_pdf_tiles();
            self.dirty_canvas = true;
            self.sync_active_editor_to_ui(ui);
        }
    }

    pub fn insert_blank_page(&mut self, ui: &AppWindow) {
        let Some(id) = self.active_doc_id else {
            return;
        };
        if let Some(s) = self.sessions.get_mut(&id) {
            let insert_at = s.viewport.current_page + 1;
            let page = Page::new_paper(
                PaperSize::A4Portrait,
                PaperTemplate::Grid,
                PaperColor::PureWhite,
            );
            let jp = self.workspace.journal_path(id);
            s.history.execute(
                DocumentCommand::InsertPage {
                    page_index: insert_at,
                    page,
                },
                &mut s.doc,
                Some(&jp),
            );
            s.viewport.go_to_page(&s.doc.pages, insert_at, true);
            self.dirty_canvas = true;
            self.sync_active_editor_to_ui(ui);
        }
    }

    pub fn rotate_current_page(&mut self, ui: &AppWindow) {
        let Some(id) = self.active_doc_id else {
            return;
        };
        if let Some(s) = self.sessions.get_mut(&id) {
            let idx = s.viewport.current_page;
            if let Some(p) = s.doc.pages.get(idx)
                && let PageBackground::PdfPage { rotation_deg, .. } = p.background
            {
                let new_deg = (rotation_deg + 90) % 360;
                let jp = self.workspace.journal_path(id);
                s.history.execute(
                    DocumentCommand::RotatePdfPage {
                        page_index: idx,
                        old_deg: rotation_deg,
                        new_deg,
                    },
                    &mut s.doc,
                    Some(&jp),
                );
                self.dirty_canvas = true;
                self.sync_active_editor_to_ui(ui);
            }
        }
    }

    pub fn go_to_page(&mut self, ui: &AppWindow, idx: usize) {
        if let Some(id) = self.active_doc_id
            && let Some(s) = self.sessions.get_mut(&id)
        {
            s.viewport.go_to_page(&s.doc.pages, idx, true);
            self.request_visible_pdf_tiles();
            self.dirty_canvas = true;
            self.sync_active_editor_to_ui(ui);
        }
    }

    pub fn search_pdf(&mut self, ui: &AppWindow, query: &str) {
        let Some(id) = self.active_doc_id else {
            return;
        };
        let Some(s) = self.sessions.get_mut(&id) else {
            return;
        };
        let Some(handle) = s.pdf_handle else {
            return;
        };
        s.search_hits = self
            .pdf_backend
            .search(handle, query, false)
            .unwrap_or_default();
        if let Some(first) = s.search_hits.first()
            && let Some(page_idx) = s.doc.pages.iter().position(|p| {
                matches!(
                    p.background,
                    PageBackground::PdfPage { pdf_page_index, .. } if pdf_page_index == first.page
                )
            })
        {
            s.viewport.go_to_page(&s.doc.pages, page_idx, true);
            self.request_visible_pdf_tiles();
        }
        self.dirty_canvas = true;
        self.sync_active_editor_to_ui(ui);
    }

    pub fn resize_canvas(&mut self, ui: &AppWindow, w: f32, h: f32) {
        self.last_canvas_w = w.max(64.0);
        self.last_canvas_h = h.max(64.0);
        if let Some(p) = &self.pen_provider {
            let sidebar_offset = if ui.get_editor_sidebar_open() && !ui.get_focus_mode() {
                240.0
            } else {
                0.0
            };
            let top_offset = if ui.get_focus_mode() { 0.0 } else { 84.0 };
            p.set_canvas_bounds(sidebar_offset, top_offset, self.last_canvas_w, self.last_canvas_h);
        }
        if let Some(id) = self.active_doc_id
            && let Some(s) = self.sessions.get_mut(&id)
        {
            s.viewport
                .set_viewport_size(&s.doc.pages, self.last_canvas_w, self.last_canvas_h);
            self.request_visible_pdf_tiles();
            self.dirty_canvas = true;
        }
    }

    pub fn merge_pdf_action(&mut self, ui: &AppWindow) {
        let Some(files) = rfd::FileDialog::new()
            .add_filter("PDF", &["pdf"])
            .pick_files()
        else {
            return;
        };
        if files.len() < 2 {
            ui.set_status_message("Select at least 2 PDFs to merge".into());
            return;
        }
        let Some(out) = rfd::FileDialog::new()
            .set_file_name("merged.pdf")
            .add_filter("PDF", &["pdf"])
            .save_file()
        else {
            return;
        };
        let refs: Vec<&std::path::Path> = files.iter().map(|p| p.as_path()).collect();
        match LopdfEditor::merge_pdfs(&refs, &out) {
            Ok(()) => {
                ui.set_status_message(format!("Merged {} PDFs -> {}", files.len(), out.display()).into());
                self.import_pdf_path(ui, &out, None);
            }
            Err(e) => ui.set_status_message(format!("Merge failed: {e}").into()),
        }
    }

    pub fn split_pdf_action(&mut self, ui: &AppWindow) {
        let Some(id) = self.active_doc_id else {
            return;
        };
        let Some(s) = self.sessions.get(&id) else {
            return;
        };
        let Some(src) = &s.doc.pdf_asset_path else {
            return;
        };
        let page_num = (s.viewport.current_page as u32) + 1;
        let Some(out) = rfd::FileDialog::new()
            .set_file_name(format!("split_page_{page_num}.pdf"))
            .add_filter("PDF", &["pdf"])
            .save_file()
        else {
            return;
        };
        match LopdfEditor::split_pdf(src, &[page_num], &out) {
            Ok(()) => ui.set_status_message(format!("Extracted page {page_num} -> {}", out.display()).into()),
            Err(e) => ui.set_status_message(format!("Split failed: {e}").into()),
        }
    }

    pub fn create_folder(&mut self, ui: &AppWindow, name: &str) {
        let trimmed = name.trim();
        if trimmed.is_empty() {
            return;
        }
        let item = FolderItem {
            id: Default::default(),
            name: trimmed.to_string(),
            parent_id: None,
            item_count: 0,
        };
        if self.workspace.db.upsert_folder(&item).is_ok() {
            self.refresh_library_ui(ui);
        }
    }

    pub fn toggle_bookmark(&mut self, ui: &AppWindow, page_idx: usize) {
        if let Some(id) = self.active_doc_id
            && let Some(s) = self.sessions.get_mut(&id)
            && let Some(p) = s.doc.pages.get_mut(page_idx)
        {
            p.bookmarked = !p.bookmarked;
            self.sync_active_editor_to_ui(ui);
        }
    }

    pub fn update_text_doc_body(&mut self, body: &str) {
        if let Some(id) = self.active_doc_id
            && let Some(s) = self.sessions.get_mut(&id)
        {
            s.doc.text_body = body.to_string();
            s.doc.modified_at = chrono::Utc::now();
        }
    }

    pub fn set_library_filter(&mut self, ui: &AppWindow, filter_kind: &str, folder_id_str: &str) {
        self.filter = match filter_kind {
            "favorites" => {
                ui.set_library_title("Favorites".into());
                LibraryFilter::Favorites
            }
            "trash" => {
                ui.set_library_title("Trash".into());
                LibraryFilter::Trash
            }
            "folder" => {
                if let Ok(u) = uuid::Uuid::parse_str(folder_id_str) {
                    ui.set_library_title("Folder".into());
                    LibraryFilter::Folder(minote_core::FolderId::from_uuid(u))
                } else {
                    ui.set_library_title("Documents".into());
                    LibraryFilter::AllDocuments
                }
            }
            _ => {
                ui.set_library_title("Documents".into());
                LibraryFilter::AllDocuments
            }
        };
        ui.set_library_filter(filter_kind.into());
        ui.set_active_folder_id(folder_id_str.into());
        self.refresh_library_ui(ui);
    }

    pub fn set_color_index(&mut self, ui: &AppWindow, idx: usize) {
        if idx < PALETTE.len() {
            self.active_color_index = idx;
            ui.set_active_color_index(idx as i32);
        }
    }

    pub fn set_stroke_width(&mut self, ui: &AppWindow, w: f32) {
        self.stroke_width_pt = w.clamp(1.0, 18.0);
        ui.set_stroke_width_px(self.stroke_width_pt);
    }
}

pub type SharedApp = Rc<RefCell<AppController>>;

fn flatten_outline(items: &[OutlineItem], indent: i32) -> Vec<OutlineRowData> {
    let mut out = Vec::new();
    for it in items {
        out.push(OutlineRowData {
            title: it.title.clone().into(),
            page_index: it.page_index.map_or(-1, |p| p as i32),
            indent,
        });
        out.extend(flatten_outline(&it.children, indent + 1));
    }
    out
}

fn rgba_premul_to_slint_image(w: u32, h: u32, rgba: &[u8]) -> Image {
    let mut buf = SharedPixelBuffer::<Rgba8Pixel>::new(w, h);
    let dst = buf.make_mut_bytes();
    let copy_len = dst.len().min(rgba.len());
    dst[..copy_len].copy_from_slice(&rgba[..copy_len]);
    Image::from_rgba8_premultiplied(buf)
}
