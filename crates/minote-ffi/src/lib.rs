#![allow(unsafe_code)]

use std::collections::{HashMap, HashSet};
use std::ffi::{CStr, CString, c_char};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

use minote_core::{
    ColorRgba, DocId, FolderId, ObjectId, PagePoint, PageTransform, PaperColor, PaperSize, PaperTemplate,
    PenBackendMode, PenSample, PointerKind, ScreenPoint, ThemeMode, ToolKind,
};
use minote_engine::{
    DocumentKind, FolderItem, LaserTrailPoint, LassoState, LibraryFilter, NoteDocument, Page, PageBackground,
    PageLayoutMode, RulerState, ShapeKind, ShapeObject, StrokeBuilder, TapeObject, TextObject,
    ViewportEngine, ZoomFit, build_stroke_segments, create_sample_calculus_notebook, erase_partial_stroke,
    recognize_smart_shape, width_for_point,
};
use minote_graphics::{
    CanvasRenderInput, OverlayCursor, StaticPageCache, render_canvas_cached_into, render_thumbnail,
};
use minote_pdf::{
    AutoPdfBackend, ExportCapsule, ExportPageOverlay, ExportShape, ExportShapeKind, ExportStroke,
    LopdfEditor, OutlineItem, PdfBackend, PdfHandle, PdfRenderPool, PdfSource, ReadingColors, ReadingPreset,
    RenderRequest, SearchHit, generate_sample_physics_pdf,
};
#[cfg(target_os = "windows")]
use minote_platform::windows::Win32PenProvider;
use minote_platform::{PenEvent, PenInputProvider, detect_platform_capabilities};
use minote_storage::{
    AppSettings, CachedTileKey, DocumentCommand, HistoryManager, LruTileCache, MiNoteWorkspace,
    ReadingPosition, TileEntry,
};

mod shape_ops;

use minote_core::pen::PenButtonAction;
use shape_ops::{
    ActiveLassoTransform, apply_lasso_transform, begin_lasso_transform, build_drag_shape,
    content_without_selection, eraser_hits_shape, shape_kind_from_str, shape_kind_to_str,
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

struct RenderJob {
    generation: u64,
    doc: NoteDocument,
    doc_key: String,
    viewport: ViewportEngine,
    laser_trail: Vec<LaserTrailPoint>,
    lasso: LassoState,
    ruler: RulerState,
    search_hits: Vec<SearchHit>,
    canvas_bg: ColorRgba,
    dpi_scale: f32,
    pdf_epoch: u64,
    live_shape: Option<(usize, ShapeObject)>,
}

struct RenderedFrameResult {
    generation: u64,
    width: u32,
    height: u32,
    rgba: Vec<u8>,
}

struct PendingRenderQueue {
    job: Option<RenderJob>,
    shutdown: bool,
}

struct FrameRenderWorker {
    pending: Arc<(Mutex<PendingRenderQueue>, Condvar)>,
    ready: Arc<Mutex<Option<RenderedFrameResult>>>,
    next_generation: u64,
    handle: Option<std::thread::JoinHandle<()>>,
}

impl FrameRenderWorker {
    fn new(tile_cache: Arc<Mutex<LruTileCache>>) -> Self {
        let pending = Arc::new((
            Mutex::new(PendingRenderQueue {
                job: None,
                shutdown: false,
            }),
            Condvar::new(),
        ));
        let ready = Arc::new(Mutex::new(None::<RenderedFrameResult>));
        let pending_bg = pending.clone();
        let ready_bg = ready.clone();

        let handle = std::thread::Builder::new()
            .name("minote-render-worker".to_string())
            .spawn(move || {
                let mut page_cache = StaticPageCache::new(16);
                let mut out_rgba = Vec::new();
                loop {
                    let job = {
                        let (lock, cvar) = &*pending_bg;
                        let mut guard = match lock.lock() {
                            Ok(g) => g,
                            Err(_) => break,
                        };
                        while guard.job.is_none() && !guard.shutdown {
                            guard = match cvar.wait(guard) {
                                Ok(g) => g,
                                Err(_) => return,
                            };
                        }
                        if guard.shutdown && guard.job.is_none() {
                            break;
                        }
                        guard.job.take()
                    };

                    let Some(job) = job else {
                        continue;
                    };
                    let Ok(mut cache_guard) = tile_cache.lock() else {
                        continue;
                    };
                    let mut input = CanvasRenderInput {
                        doc: &job.doc,
                        doc_key: &job.doc_key,
                        viewport: &job.viewport,
                        tile_cache: &mut cache_guard,
                        live_stroke: None,
                        laser_trail: &job.laser_trail,
                        lasso: &job.lasso,
                        ruler: &job.ruler,
                        search_hits: &job.search_hits,
                        cursor: None,
                        canvas_bg: job.canvas_bg,
                        dpi_scale: job.dpi_scale,
                        pdf_epoch: job.pdf_epoch,
                        live_shape: job.live_shape.clone(),
                    };
                    let (width, height) =
                        render_canvas_cached_into(&mut input, &mut page_cache, &mut out_rgba, true);
                    drop(cache_guard);

                    if let Ok(mut rg) = ready_bg.lock() {
                        let rgba = std::mem::take(&mut out_rgba);
                        if let Some(prev) = rg.take() {
                            out_rgba = prev.rgba;
                            out_rgba.clear();
                        }
                        *rg = Some(RenderedFrameResult {
                            generation: job.generation,
                            width,
                            height,
                            rgba,
                        });
                    }
                }
            })
            .ok();

        Self {
            pending,
            ready,
            next_generation: 1,
            handle,
        }
    }

    fn submit(&mut self, mut job: RenderJob) -> u64 {
        let generation = self.next_generation;
        self.next_generation = self.next_generation.saturating_add(1);
        job.generation = generation;
        let (lock, cvar) = &*self.pending;
        if let Ok(mut guard) = lock.lock() {
            guard.job = Some(job);
            cvar.notify_one();
        }
        generation
    }

    fn take_ready(&self) -> Option<RenderedFrameResult> {
        self.ready.lock().ok().and_then(|mut g| g.take())
    }
}

impl Drop for FrameRenderWorker {
    fn drop(&mut self) {
        let (lock, cvar) = &*self.pending;
        if let Ok(mut guard) = lock.lock() {
            guard.shutdown = true;
            cvar.notify_all();
        }
        if let Some(h) = self.handle.take() {
            let _ = h.join();
        }
    }
}

pub struct MiNoteEngineHandle {
    workspace: MiNoteWorkspace,
    settings: AppSettings,
    filter: LibraryFilter,
    search_query: String,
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
    tile_cache: Arc<Mutex<LruTileCache>>,
    page_cache: StaticPageCache,
    render_worker: FrameRenderWorker,
    hw_pen: Option<Box<dyn PenInputProvider + Send>>,
    pdf_epoch: u64,
    pdf_backend: AutoPdfBackend,
    pdf_pool: PdfRenderPool,
    pdf_wakeup: Arc<AtomicBool>,
    dirty_canvas: bool,
    last_drag_screen: Option<ScreenPoint>,
    last_canvas_w: f32,
    last_canvas_h: f32,
    dpi_scale: f32,
    frame_buffer: Vec<u8>,
    thumb_buffer: Vec<u8>,
    live_preview_buffer: Vec<f32>,
    status_message: String,
    last_pen_pressure: f32,
    last_pen_tilt_x: f32,
    last_pen_tilt_y: f32,
    last_pen_hover: bool,
    active_pen_xform: Option<(usize, PageTransform)>,
    barrel_was_down: bool,
    active_shape_kind: ShapeKind,
    shape_fill_enabled: bool,
    shape_drag: Option<(usize, PagePoint, PagePoint)>,
    lasso_transform: Option<ActiveLassoTransform>,
}

#[derive(Serialize)]
struct FolderDto {
    id: String,
    name: String,
    count: usize,
}

#[derive(Serialize)]
struct DocCardDto {
    id: String,
    title: String,
    subtitle: String,
    kind: String,
    is_pdf: bool,
    is_favorite: bool,
    is_trashed: bool,
    spine_r: u8,
    spine_g: u8,
    spine_b: u8,
    folder_id: Option<String>,
}

#[derive(Serialize)]
struct TabDto {
    id: String,
    title: String,
    is_pdf: bool,
    active: bool,
}

#[derive(Serialize)]
struct PageMetaDto {
    index: usize,
    label: String,
    is_pdf: bool,
    bookmarked: bool,
}

#[derive(Serialize)]
struct OutlineDto {
    title: String,
    page_index: i32,
    indent: usize,
}

#[derive(Serialize)]
struct SearchHitDto {
    page_index: u32,
    snippet: String,
}

#[derive(Serialize)]
struct StateSnapshotDto {
    theme_mode: String,
    is_dark: bool,
    library_filter: String,
    active_folder_id: String,
    search_query: String,
    folders: Vec<FolderDto>,
    documents: Vec<DocCardDto>,
    open_tabs: Vec<TabDto>,
    active_doc_id: Option<String>,
    active_doc_title: String,
    active_is_pdf: bool,
    active_is_text_doc: bool,
    text_doc_body: String,
    active_tool: String,
    active_color_index: usize,
    stroke_width_pt: f32,
    can_undo: bool,
    can_redo: bool,
    ruler_visible: bool,
    zoom_percent: i32,
    current_page: usize,
    page_count: usize,
    layout_mode: String,
    show_gaps: bool,
    reading_mode: String,
    pages_meta: Vec<PageMetaDto>,
    outline: Vec<OutlineDto>,
    search_hits: Vec<SearchHitDto>,
    pen_backend: String,
    pressure_gamma: f32,
    palm_rejection: bool,
    stroke_prediction: bool,
    smoothing_strength: f32,
    barrel_action: String,
    active_shape_kind: String,
    shape_fill_enabled: bool,
    windows_ink_available: bool,
    wintab_detected: bool,
    live_pen_pressure: f32,
    live_pen_tilt_x: f32,
    live_pen_tilt_y: f32,
    live_pen_hover: bool,
    status_message: String,
}

fn default_smoothing_strength() -> f32 {
    0.55
}

#[derive(Deserialize)]
#[serde(tag = "cmd", rename_all = "snake_case")]
enum EngineCommand {
    GetState,
    ToggleTheme,
    SetThemeMode {
        mode: String,
    },
    SetLibraryFilter {
        filter: String,
        folder_id: String,
    },
    SetLibrarySearch {
        query: String,
    },
    OpenDocument {
        id: String,
    },
    SwitchTab {
        id: String,
    },
    CloseTab {
        id: String,
    },
    GoHome,
    CreateNew {
        kind: String,
    },
    CreateFolder {
        name: String,
    },
    ToggleFavorite {
        id: String,
    },
    RenameDocument {
        id: String,
        title: String,
    },
    MoveToTrash {
        id: String,
    },
    RestoreFromTrash {
        id: String,
    },
    DeleteForever {
        id: String,
    },
    ExportPdf {
        id: String,
    },
    ExportMinote {
        id: String,
    },
    MergePdf,
    SplitPdf,
    SelectTool {
        tool: String,
    },
    SelectColor {
        index: usize,
    },
    SetStrokeWidth {
        width: f32,
    },
    SetDpiScale {
        dpi_scale: f32,
    },
    Undo,
    Redo,
    ZoomStep {
        factor: f32,
    },
    ZoomFitWidth,
    ZoomFitPage,
    ResetViewportOrigin,
    CycleLayout,
    ToggleGaps,
    CycleReadingMode,
    InsertBlankPage,
    RotateCurrentPage,
    GoToPage {
        index: usize,
    },
    ToggleBookmark {
        index: usize,
    },
    SearchPdf {
        query: String,
    },
    AddTextAt {
        x: f32,
        y: f32,
        text: String,
    },
    UpdateTextDocBody {
        body: String,
    },
    SetPenConfig {
        backend: String,
        gamma: f32,
        palm_rejection: bool,
        stroke_prediction: bool,
        #[serde(default = "default_smoothing_strength")]
        smoothing_strength: f32,
        #[serde(default)]
        barrel_action: Option<String>,
    },
    SelectShapeTool {
        kind: String,
    },
    ToggleShapeFill,
    DeleteSelection,
    InsertShape {
        kind: String,
    },
    SaveAll,
    SaveAllQuiet,
}

#[derive(Serialize)]
struct HudSnapshotDto {
    can_undo: bool,
    can_redo: bool,
    ruler_visible: bool,
    zoom_percent: i32,
    current_page: usize,
    page_count: usize,
    active_tool: String,
    active_color_index: usize,
    stroke_width_pt: f32,
    live_pen_pressure: f32,
    live_pen_tilt_x: f32,
    live_pen_tilt_y: f32,
    live_pen_hover: bool,
}

impl MiNoteEngineHandle {
    fn new(root: PathBuf) -> minote_core::Result<Self> {
        let workspace = MiNoteWorkspace::open(root)?;
        seed_sample_data_if_empty(&workspace)?;
        let settings = workspace.load_settings();
        let smoothing = settings.pen.smoothing_strength;
        let wakeup = Arc::new(AtomicBool::new(false));
        let wakeup_clone = wakeup.clone();
        let pdf_pool = PdfRenderPool::new(2, move || {
            wakeup_clone.store(true, Ordering::Release);
        });

        let tile_cache = Arc::new(Mutex::new(LruTileCache::new(256 * 1024 * 1024)));
        let render_worker = FrameRenderWorker::new(tile_cache.clone());

        Ok(Self {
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
            tile_cache,
            page_cache: StaticPageCache::new(16),
            render_worker,
            hw_pen: None,
            pdf_epoch: 0,
            pdf_backend: AutoPdfBackend::new(),
            pdf_pool,
            pdf_wakeup: wakeup,
            dirty_canvas: true,
            last_drag_screen: None,
            last_canvas_w: 1024.0,
            last_canvas_h: 720.0,
            dpi_scale: 1.0,
            frame_buffer: Vec::new(),
            thumb_buffer: Vec::new(),
            live_preview_buffer: Vec::new(),
            status_message: "Ready".to_string(),
            last_pen_pressure: 0.0,
            last_pen_tilt_x: 0.0,
            last_pen_tilt_y: 0.0,
            last_pen_hover: false,
            active_pen_xform: None,
            barrel_was_down: false,
            active_shape_kind: ShapeKind::Rectangle,
            shape_fill_enabled: false,
            shape_drag: None,
            lasso_transform: None,
        })
    }

    fn execute(&mut self, cmd: EngineCommand) {
        match cmd {
            EngineCommand::GetState => {}
            EngineCommand::ToggleTheme => {
                self.settings.theme = match self.settings.theme {
                    ThemeMode::Dark => ThemeMode::Light,
                    ThemeMode::Light | ThemeMode::System => ThemeMode::Dark,
                };
                let _ = self.workspace.save_settings(&self.settings);
                self.dirty_canvas = true;
            }
            EngineCommand::SetThemeMode { mode } => {
                self.settings.theme = match mode.as_str() {
                    "system" => ThemeMode::System,
                    "light" => ThemeMode::Light,
                    _ => ThemeMode::Dark,
                };
                let _ = self.workspace.save_settings(&self.settings);
                self.dirty_canvas = true;
            }
            EngineCommand::SetLibraryFilter { filter, folder_id } => {
                self.filter = match filter.as_str() {
                    "favorites" => LibraryFilter::Favorites,
                    "trash" => LibraryFilter::Trash,
                    "folder" => uuid::Uuid::parse_str(&folder_id)
                        .map(|u| LibraryFilter::Folder(FolderId::from_uuid(u)))
                        .unwrap_or(LibraryFilter::AllDocuments),
                    _ => LibraryFilter::AllDocuments,
                };
            }
            EngineCommand::SetLibrarySearch { query } => {
                self.search_query = query;
            }
            EngineCommand::OpenDocument { id } | EngineCommand::SwitchTab { id } => {
                self.reset_transient_selection();
                self.open_doc_by_str(&id);
            }
            EngineCommand::CloseTab { id } => {
                self.close_tab_by_str(&id);
            }
            EngineCommand::GoHome => {
                self.save_all_open();
                self.active_doc_id = None;
            }
            EngineCommand::CreateNew { kind } => {
                self.create_new_item(&kind);
            }
            EngineCommand::CreateFolder { name } => {
                let trimmed = name.trim();
                if !trimmed.is_empty() {
                    let item = FolderItem {
                        id: FolderId::new(),
                        name: trimmed.to_string(),
                        parent_id: None,
                        item_count: 0,
                    };
                    let _ = self.workspace.db.upsert_folder(&item);
                }
            }
            EngineCommand::ToggleFavorite { id } => {
                if let Ok(u) = uuid::Uuid::parse_str(&id) {
                    let cur = self
                        .workspace
                        .db
                        .list_documents(LibraryFilter::AllDocuments, "")
                        .ok()
                        .and_then(|list| list.into_iter().find(|d| d.id.0 == u))
                        .is_some_and(|d| d.is_favorite);
                    let _ = self.workspace.db.set_favorite(DocId::from_uuid(u), !cur);
                }
            }
            EngineCommand::RenameDocument { id, title } => {
                let trimmed = title.trim();
                if !trimmed.is_empty()
                    && let Ok(u) = uuid::Uuid::parse_str(&id)
                {
                    let doc_id = DocId::from_uuid(u);
                    let _ = self.workspace.db.rename_document(doc_id, trimmed);
                    if let Some(s) = self.sessions.get_mut(&doc_id) {
                        s.doc.title = trimmed.to_string();
                        let _ = self.workspace.save_document(&s.doc);
                    }
                }
            }
            EngineCommand::MoveToTrash { id } => {
                if let Ok(u) = uuid::Uuid::parse_str(&id) {
                    let _ = self.workspace.db.set_trashed(DocId::from_uuid(u), true);
                }
            }
            EngineCommand::RestoreFromTrash { id } => {
                if let Ok(u) = uuid::Uuid::parse_str(&id) {
                    let _ = self.workspace.db.set_trashed(DocId::from_uuid(u), false);
                }
            }
            EngineCommand::DeleteForever { id } => {
                if let Ok(u) = uuid::Uuid::parse_str(&id) {
                    let doc_id = DocId::from_uuid(u);
                    self.close_tab_by_str(&id);
                    let _ = self.workspace.db.delete_permanently(doc_id);
                }
            }
            EngineCommand::ExportPdf { id } => {
                self.export_pdf(&id);
            }
            EngineCommand::ExportMinote { id } => {
                self.export_minote(&id);
            }
            EngineCommand::MergePdf => {
                self.merge_pdfs();
            }
            EngineCommand::SplitPdf => {
                self.split_current_pdf();
            }
            EngineCommand::SelectTool { tool } => {
                if tool == "ruler" {
                    self.ruler.visible = !self.ruler.visible;
                } else {
                    if tool != "lasso" {
                        self.reset_transient_selection();
                    }
                    self.active_tool = match tool.as_str() {
                        "hand" => ToolKind::Hand,
                        "fountain" => ToolKind::FountainPen,
                        "ballpoint" => ToolKind::BallpointPen,
                        "pencil" => ToolKind::Pencil,
                        "brush" => ToolKind::BrushPen,
                        "highlighter" => ToolKind::Highlighter,
                        "whole_eraser" => ToolKind::WholeEraser,
                        "partial_eraser" => ToolKind::PartialEraser,
                        "lasso" => ToolKind::Lasso,
                        "shape" => ToolKind::Shape,
                        "smart_shape" => ToolKind::SmartShape,
                        "tape" => ToolKind::TapeTool,
                        "laser" => ToolKind::LaserPointer,
                        "text" => ToolKind::TextTool,
                        "image" => ToolKind::ImageTool,
                        _ => ToolKind::FountainPen,
                    };
                }
                self.dirty_canvas = true;
            }
            EngineCommand::SelectColor { index } => {
                if index < PALETTE.len() {
                    self.active_color_index = index;
                }
            }
            EngineCommand::SetStrokeWidth { width } => {
                self.stroke_width_pt = width.clamp(1.0, 18.0);
            }
            EngineCommand::SetDpiScale { dpi_scale } => {
                let next = dpi_scale.clamp(1.0, 3.0);
                if (self.dpi_scale - next).abs() > 0.01 {
                    self.dpi_scale = next;
                    self.request_visible_pdf_tiles();
                    self.dirty_canvas = true;
                }
            }
            EngineCommand::Undo => {
                self.reset_transient_selection();
                if let Some(id) = self.active_doc_id
                    && let Some(s) = self.sessions.get_mut(&id)
                    && s.history.undo(&mut s.doc)
                {
                    self.dirty_canvas = true;
                }
            }
            EngineCommand::Redo => {
                self.reset_transient_selection();
                if let Some(id) = self.active_doc_id
                    && let Some(s) = self.sessions.get_mut(&id)
                    && s.history.redo(&mut s.doc)
                {
                    self.dirty_canvas = true;
                }
            }
            EngineCommand::ZoomStep { factor } => {
                if let Some(id) = self.active_doc_id
                    && let Some(s) = self.sessions.get_mut(&id)
                {
                    let center = ScreenPoint {
                        x: s.viewport.viewport_w * 0.5,
                        y: s.viewport.viewport_h * 0.5,
                    };
                    let target = s.viewport.zoom * factor;
                    s.viewport.zoom_at_screen_point(&s.doc.pages, target, center);
                    self.request_visible_pdf_tiles();
                    self.dirty_canvas = true;
                }
            }
            EngineCommand::ZoomFitWidth => {
                if let Some(id) = self.active_doc_id
                    && let Some(s) = self.sessions.get_mut(&id)
                {
                    if s.viewport.layout == PageLayoutMode::Infinite {
                        if let Some(bounds) = s.doc.pages.first().and_then(|p| p.content_bounds()) {
                            s.viewport.fit_world_bounds(bounds);
                        } else {
                            s.viewport.reset_origin();
                        }
                    } else {
                        s.viewport.fit = ZoomFit::FitWidth;
                        s.viewport.recompute_fit_zoom(&s.doc.pages);
                    }
                    self.request_visible_pdf_tiles();
                    self.dirty_canvas = true;
                }
            }
            EngineCommand::ZoomFitPage => {
                if let Some(id) = self.active_doc_id
                    && let Some(s) = self.sessions.get_mut(&id)
                {
                    if s.viewport.layout == PageLayoutMode::Infinite {
                        if let Some(bounds) = s.doc.pages.first().and_then(|p| p.content_bounds()) {
                            s.viewport.fit_world_bounds(bounds);
                        } else {
                            s.viewport.reset_origin();
                        }
                    } else {
                        s.viewport.fit = ZoomFit::FitPage;
                        s.viewport.recompute_fit_zoom(&s.doc.pages);
                    }
                    self.request_visible_pdf_tiles();
                    self.dirty_canvas = true;
                }
            }
            EngineCommand::ResetViewportOrigin => {
                if let Some(id) = self.active_doc_id
                    && let Some(s) = self.sessions.get_mut(&id)
                {
                    s.viewport.reset_origin();
                    self.dirty_canvas = true;
                }
            }
            EngineCommand::CycleLayout => {
                if let Some(id) = self.active_doc_id
                    && let Some(s) = self.sessions.get_mut(&id)
                {
                    if s.doc.kind != DocumentKind::Whiteboard {
                        s.viewport.layout = match s.viewport.layout {
                            PageLayoutMode::ContinuousVertical => PageLayoutMode::SinglePage,
                            PageLayoutMode::SinglePage => PageLayoutMode::TwoPageSpread,
                            PageLayoutMode::TwoPageSpread => PageLayoutMode::ContinuousVertical,
                            PageLayoutMode::Infinite => PageLayoutMode::Infinite,
                        };
                    }
                    s.viewport.recompute_fit_zoom(&s.doc.pages);
                    self.request_visible_pdf_tiles();
                    self.dirty_canvas = true;
                }
            }
            EngineCommand::ToggleGaps => {
                if let Some(id) = self.active_doc_id
                    && let Some(s) = self.sessions.get_mut(&id)
                {
                    s.viewport.show_gaps = !s.viewport.show_gaps;
                    self.dirty_canvas = true;
                }
            }
            EngineCommand::CycleReadingMode => {
                if let Some(id) = self.active_doc_id
                    && let Some(s) = self.sessions.get_mut(&id)
                {
                    s.doc.reading_colors.preset = match s.doc.reading_colors.preset {
                        ReadingPreset::Original => ReadingPreset::Sepia,
                        ReadingPreset::Sepia => ReadingPreset::NightDark,
                        ReadingPreset::NightDark | ReadingPreset::HighContrastYellow => {
                            ReadingPreset::Original
                        }
                    };
                    if let Ok(mut tc) = self.tile_cache.lock() {
                        tc.invalidate_doc(&id.as_str_hyphenated());
                    }
                    self.request_visible_pdf_tiles();
                    self.dirty_canvas = true;
                }
            }
            EngineCommand::InsertBlankPage => {
                if let Some(id) = self.active_doc_id
                    && let Some(s) = self.sessions.get_mut(&id)
                {
                    let insert_at = s.viewport.current_page + 1;
                    let page =
                        Page::new_paper(PaperSize::A4Portrait, PaperTemplate::Grid, PaperColor::PureWhite);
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
                }
            }
            EngineCommand::RotateCurrentPage => {
                if let Some(id) = self.active_doc_id
                    && let Some(s) = self.sessions.get_mut(&id)
                {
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
                    }
                }
            }
            EngineCommand::GoToPage { index } => {
                if let Some(id) = self.active_doc_id
                    && let Some(s) = self.sessions.get_mut(&id)
                {
                    s.viewport.go_to_page(&s.doc.pages, index, true);
                    self.request_visible_pdf_tiles();
                    self.dirty_canvas = true;
                }
            }
            EngineCommand::ToggleBookmark { index } => {
                if let Some(id) = self.active_doc_id
                    && let Some(s) = self.sessions.get_mut(&id)
                    && let Some(p) = s.doc.pages.get_mut(index)
                {
                    p.bookmarked = !p.bookmarked;
                }
            }
            EngineCommand::SearchPdf { query } => {
                if let Some(id) = self.active_doc_id
                    && let Some(s) = self.sessions.get_mut(&id)
                    && let Some(handle) = s.pdf_handle
                {
                    s.search_hits = self.pdf_backend.search(handle, &query, false).unwrap_or_default();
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
                }
            }
            EngineCommand::AddTextAt { x, y, text } => {
                let trimmed = text.trim();
                if trimmed.is_empty() {
                    return;
                }
                if let Some(id) = self.active_doc_id
                    && let Some(s) = self.sessions.get_mut(&id)
                    && let Some((page_idx, page_pt)) =
                        s.viewport.hit_test_page(&s.doc.pages, ScreenPoint { x, y })
                {
                    let jp = self.workspace.journal_path(id);
                    s.history.execute(
                        DocumentCommand::AddText {
                            page_index: page_idx,
                            text: TextObject {
                                id: ObjectId::new(),
                                rect_pt: [page_pt.x, page_pt.y, page_pt.x + 260.0, page_pt.y + 80.0],
                                text: trimmed.to_string(),
                                color: PALETTE[self.active_color_index],
                                font_size_pt: 14.0,
                                bold: false,
                            },
                        },
                        &mut s.doc,
                        Some(&jp),
                    );
                    self.dirty_canvas = true;
                }
            }
            EngineCommand::UpdateTextDocBody { body } => {
                if let Some(id) = self.active_doc_id
                    && let Some(s) = self.sessions.get_mut(&id)
                {
                    s.doc.text_body = body;
                    s.doc.modified_at = chrono::Utc::now();
                }
            }
            EngineCommand::SetPenConfig {
                backend,
                gamma,
                palm_rejection,
                stroke_prediction,
                smoothing_strength,
                barrel_action,
            } => {
                if let Some(act) = barrel_action {
                    self.settings.pen.barrel_action = match act.as_str() {
                        "lasso" | "temporary_lasso" => PenButtonAction::TemporaryLasso,
                        "color_cycle" => PenButtonAction::ColorCycle,
                        "none" => PenButtonAction::None,
                        _ => PenButtonAction::TemporaryEraser,
                    };
                }
                self.settings.pen.backend = match backend.as_str() {
                    "windows_ink" => PenBackendMode::WindowsInk,
                    "wintab" => PenBackendMode::WinTab,
                    _ => PenBackendMode::Auto,
                };
                if let Some(hw) = &self.hw_pen {
                    hw.set_backend_mode(self.settings.pen.backend);
                }
                self.settings.pen.curve.gamma = gamma.clamp(0.3, 2.5);
                self.settings.pen.palm_rejection = palm_rejection;
                self.settings.pen.stroke_prediction = stroke_prediction;
                self.settings.pen.smoothing_strength = smoothing_strength.clamp(0.0, 1.0);
                let _ = self.workspace.save_settings(&self.settings);
            }
            EngineCommand::SaveAll | EngineCommand::SaveAllQuiet => {
                self.save_all_open();
            }
            EngineCommand::SelectShapeTool { kind } => {
                self.reset_transient_selection();
                self.active_shape_kind = shape_kind_from_str(&kind);
                self.active_tool = ToolKind::Shape;
                self.dirty_canvas = true;
            }
            EngineCommand::ToggleShapeFill => {
                self.shape_fill_enabled = !self.shape_fill_enabled;
                self.dirty_canvas = true;
            }
            EngineCommand::DeleteSelection => {
                self.delete_lasso_selection();
            }
            EngineCommand::InsertShape { kind } => {
                if let Some(id) = self.active_doc_id
                    && let Some(s) = self.sessions.get_mut(&id)
                {
                    let page_idx = s.viewport.current_page;
                    if let Some(page) = s.doc.pages.get(page_idx) {
                        let cx = page.width_pt * 0.5;
                        let cy = page.height_pt * 0.5;
                        let shape_kind = match kind.as_str() {
                            "grid" => minote_engine::ShapeKind::Grid,
                            _ => minote_engine::ShapeKind::CoordSystem2D,
                        };
                        let shape = minote_engine::ShapeObject {
                            id: ObjectId::new(),
                            kind: shape_kind,
                            rect_pt: [cx - 110.0, cy - 85.0, cx + 110.0, cy + 85.0],
                            color: PALETTE[self.active_color_index],
                            stroke_width_pt: self.stroke_width_pt.clamp(1.0, 4.0),
                            fill_color: None,
                        };
                        let jp = self.workspace.journal_path(id);
                        s.history.execute(
                            DocumentCommand::AddShape {
                                page_index: page_idx,
                                shape,
                            },
                            &mut s.doc,
                            Some(&jp),
                        );
                        self.dirty_canvas = true;
                    }
                }
            }
        }
    }

    fn open_doc_by_str(&mut self, id_str: &str) {
        let Ok(uuid) = uuid::Uuid::parse_str(id_str) else {
            return;
        };
        let doc_id = DocId::from_uuid(uuid);
        if !self.sessions.contains_key(&doc_id) {
            let Ok(doc) = self.workspace.load_document(doc_id) else {
                self.status_message = "Failed to load document".into();
                return;
            };
            let mut viewport = ViewportEngine::default();
            if doc.kind == DocumentKind::Whiteboard {
                viewport.layout = PageLayoutMode::Infinite;
                viewport.fit = ZoomFit::ActualSize;
                viewport.set_viewport_size(&doc.pages, self.last_canvas_w, self.last_canvas_h);
                if let Ok(Some(saved_pos)) = self.workspace.db.load_reading_position(doc_id) {
                    viewport.zoom = saved_pos.zoom.clamp(0.05, 10.0);
                    viewport.scroll_x = -viewport.viewport_w * 0.5;
                    viewport.scroll_y = saved_pos.scroll_y;
                } else {
                    viewport.reset_origin();
                }
            } else {
                if doc.pages.first().is_some_and(|p| p.width_pt > p.height_pt) {
                    viewport.fit = ZoomFit::FitPage;
                }
                viewport.set_viewport_size(&doc.pages, self.last_canvas_w, self.last_canvas_h);
                if let Ok(Some(saved_pos)) = self.workspace.db.load_reading_position(doc_id) {
                    viewport.go_to_page(&doc.pages, saved_pos.page_index, false);
                    viewport.zoom = saved_pos.zoom.clamp(0.2, 6.0);
                    viewport.scroll_y = saved_pos.scroll_y.max(0.0);
                }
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
        self.dirty_canvas = true;
        self.request_visible_pdf_tiles();
    }

    fn close_tab_by_str(&mut self, id_str: &str) {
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
        self.dirty_canvas = true;
    }

    fn create_new_item(&mut self, kind: &str) {
        let folder_id = match self.filter {
            LibraryFilter::Folder(fid) => Some(fid),
            _ => None,
        };
        match kind {
            "import" => {
                if let Some(path) = rfd::FileDialog::new()
                    .add_filter("PDF & MiNote", &["pdf", "minote"])
                    .pick_file()
                {
                    let ext = path
                        .extension()
                        .and_then(|s| s.to_str())
                        .unwrap_or("")
                        .to_ascii_lowercase();
                    if ext == "minote" {
                        if let Ok(doc) = self.workspace.import_minote_archive(&path, folder_id) {
                            let id = doc.id.as_str_hyphenated();
                            self.open_doc_by_str(&id);
                        }
                    } else if ext == "pdf" {
                        self.import_pdf_path(&path, folder_id);
                    }
                }
            }
            "notebook" => {
                let doc = NoteDocument::new_notebook(
                    "Untitled Notebook".into(),
                    PaperSize::A4Landscape,
                    PaperTemplate::Ruled,
                    PaperColor::PureWhite,
                    PALETTE[1],
                    folder_id,
                );
                let id = doc.id.as_str_hyphenated();
                if self.workspace.save_document(&doc).is_ok() {
                    self.open_doc_by_str(&id);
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
                let id = doc.id.as_str_hyphenated();
                if self.workspace.save_document(&doc).is_ok() {
                    self.open_doc_by_str(&id);
                }
            }
            "whiteboard" => {
                let doc = NoteDocument::new_whiteboard("Infinite Whiteboard".into(), folder_id);
                let id = doc.id.as_str_hyphenated();
                if self.workspace.save_document(&doc).is_ok() {
                    self.open_doc_by_str(&id);
                }
            }
            "text" => {
                let doc = NoteDocument::new_text_document("New Text Note".into(), folder_id);
                let id = doc.id.as_str_hyphenated();
                if self.workspace.save_document(&doc).is_ok() {
                    self.open_doc_by_str(&id);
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
                let id = doc.id.as_str_hyphenated();
                if self.workspace.save_document(&doc).is_ok() {
                    self.open_doc_by_str(&id);
                }
            }
            _ => {}
        }
    }

    fn import_pdf_path(&mut self, src: &std::path::Path, folder_id: Option<FolderId>) {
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
            self.open_doc_by_str(&doc_id.as_str_hyphenated());
        }
    }

    fn export_pdf(&mut self, id_str: &str) {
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
                for s in &p.strokes {
                    let points: Vec<_> = s.points.iter().map(|pt| pt.pos()).collect();
                    match s.tool {
                        ToolKind::Highlighter => strokes.push(ExportStroke {
                            points,
                            color: s.color,
                            width_pt: s.base_width_pt * 4.2,
                            is_highlighter: true,
                            capsules: Vec::new(),
                        }),
                        ToolKind::BallpointPen => strokes.push(ExportStroke {
                            points,
                            color: s.color,
                            width_pt: s.base_width_pt,
                            is_highlighter: false,
                            capsules: Vec::new(),
                        }),
                        _ => strokes.push(ExportStroke {
                            points,
                            color: s.color,
                            width_pt: s.base_width_pt,
                            is_highlighter: false,
                            capsules: build_stroke_segments(s)
                                .into_iter()
                                .map(|seg| ExportCapsule {
                                    p0: seg.p0,
                                    r0: seg.r0,
                                    p1: seg.p1,
                                    r1: seg.r1,
                                })
                                .collect(),
                        }),
                    }
                }
                let shapes = p
                    .shapes
                    .iter()
                    .map(|sh| ExportShape {
                        kind: match sh.kind {
                            ShapeKind::Line => ExportShapeKind::Line,
                            ShapeKind::Arrow => ExportShapeKind::Arrow,
                            ShapeKind::Rectangle => ExportShapeKind::Rectangle,
                            ShapeKind::Ellipse => ExportShapeKind::Ellipse,
                            ShapeKind::Triangle => ExportShapeKind::Triangle,
                            ShapeKind::Diamond => ExportShapeKind::Diamond,
                            ShapeKind::RoundedRectangle => ExportShapeKind::RoundedRectangle,
                            ShapeKind::ElbowArrow => ExportShapeKind::ElbowArrow,
                            ShapeKind::CurvedArrow => ExportShapeKind::CurvedArrow,
                            ShapeKind::CoordSystem2D => ExportShapeKind::CoordSystem2D,
                            ShapeKind::Grid => ExportShapeKind::Grid,
                        },
                        rect_pt: sh.rect_pt,
                        color: sh.color,
                        stroke_width_pt: sh.stroke_width_pt,
                        fill_color: sh.fill_color,
                    })
                    .collect();
                ExportPageOverlay {
                    page_index: i,
                    is_blank_inserted: matches!(p.background, PageBackground::Paper { .. }),
                    width_pt: p.width_pt,
                    height_pt: p.height_pt,
                    strokes,
                    highlights: Vec::new(),
                    shapes,
                }
            })
            .collect();

        match LopdfEditor::export_annotated_pdf(doc.pdf_asset_path.as_deref(), &overlays, &out_path) {
            Ok(()) => self.status_message = format!("Exported PDF: {}", out_path.display()),
            Err(e) => self.status_message = format!("Export failed: {e}"),
        }
    }

    fn export_minote(&mut self, id_str: &str) {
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
        let Some(out_path) = rfd::FileDialog::new()
            .set_file_name(format!("{}.minote", doc.title))
            .add_filter("MiNote Package", &["minote"])
            .save_file()
        else {
            return;
        };
        match self.workspace.export_minote_archive(&doc, &out_path) {
            Ok(()) => self.status_message = format!("Saved {}", out_path.display()),
            Err(e) => self.status_message = format!("Export error: {e}"),
        }
    }

    fn merge_pdfs(&mut self) {
        let Some(files) = rfd::FileDialog::new().add_filter("PDF", &["pdf"]).pick_files() else {
            return;
        };
        if files.len() < 2 {
            self.status_message = "Select at least 2 PDFs to merge".into();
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
                self.status_message = format!("Merged {} PDFs", files.len());
                self.import_pdf_path(&out, None);
            }
            Err(e) => self.status_message = format!("Merge failed: {e}"),
        }
    }

    fn split_current_pdf(&mut self) {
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
            Ok(()) => self.status_message = format!("Extracted page {page_num}"),
            Err(e) => self.status_message = format!("Split failed: {e}"),
        }
    }

    fn request_visible_pdf_tiles(&mut self) {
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
        let specs = session
            .viewport
            .required_pdf_tiles(&session.doc.pages, self.dpi_scale);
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
            let missing = self
                .tile_cache
                .lock()
                .map_or(true, |mut tc| tc.get(&key).is_none());
            if missing {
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

    fn poll_pdf(&mut self) -> bool {
        let mut changed = false;
        let _ = self.pdf_wakeup.swap(false, Ordering::AcqRel);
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
                if let Ok(mut tc) = self.tile_cache.lock() {
                    tc.insert(
                        key,
                        TileEntry {
                            width: res.width,
                            height: res.height,
                            rgba_premul: res.rgba_premul,
                        },
                    );
                }
                changed = true;
            }
        }
        if !self.laser_trail.is_empty() {
            let now_ms = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map_or(0, |d| d.as_millis() as u64);
            let before = self.laser_trail.len();
            self.laser_trail
                .retain(|p| now_ms.saturating_sub(p.created_ms) < 1200);
            if self.laser_trail.len() != before {
                changed = true;
            }
        }
        if changed {
            self.pdf_epoch = self.pdf_epoch.wrapping_add(1);
            self.dirty_canvas = true;
        }
        changed
    }

    fn reset_transient_selection(&mut self) {
        self.lasso.clear();
        self.lasso_transform = None;
        self.shape_drag = None;
    }

    fn current_live_shape(&self) -> Option<(usize, ShapeObject)> {
        let (page, p0, p1) = self.shape_drag?;
        if p0.distance_to(p1) < 6.0 {
            return None;
        }
        Some((
            page,
            build_drag_shape(
                self.active_shape_kind,
                p0,
                p1,
                PALETTE[self.active_color_index],
                self.stroke_width_pt,
                self.shape_fill_enabled,
            ),
        ))
    }

    /// Removes every lasso-selected stroke / shape / text as one undoable step.
    fn delete_lasso_selection(&mut self) {
        let Some(page_idx) = self.lasso.page_index else {
            return;
        };
        if !self.lasso.has_selection() {
            return;
        }
        let Some(doc_id) = self.active_doc_id else {
            return;
        };
        let jp = self.workspace.journal_path(doc_id);
        let Some(s) = self.sessions.get_mut(&doc_id) else {
            return;
        };
        let Some(page) = s.doc.pages.get(page_idx) else {
            return;
        };
        let (after_strokes, after_shapes, after_texts) = content_without_selection(&self.lasso, page);
        let cmd = DocumentCommand::ReplacePageContent {
            page_index: page_idx,
            before_strokes: page.strokes.clone(),
            after_strokes,
            before_shapes: page.shapes.clone(),
            after_shapes,
            before_texts: page.texts.clone(),
            after_texts,
        };
        s.history.execute(cmd, &mut s.doc, Some(&jp));
        s.doc.modified_at = chrono::Utc::now();
        self.lasso.clear();
        self.dirty_canvas = true;
    }

    /// Commits a finished lasso move / resize drag into history as a single undo step.
    fn commit_lasso_transform(&mut self) {
        let Some(tf) = self.lasso_transform.take() else {
            return;
        };
        if !tf.changed {
            return;
        }
        let Some(doc_id) = self.active_doc_id else {
            return;
        };
        let jp = self.workspace.journal_path(doc_id);
        let Some(s) = self.sessions.get_mut(&doc_id) else {
            return;
        };
        let Some(page) = s.doc.pages.get_mut(tf.page_index) else {
            return;
        };
        let after_strokes = std::mem::replace(&mut page.strokes, tf.before_strokes.clone());
        let after_shapes = std::mem::replace(&mut page.shapes, tf.before_shapes.clone());
        let after_texts = std::mem::replace(&mut page.texts, tf.before_texts.clone());
        s.history.execute(
            DocumentCommand::ReplacePageContent {
                page_index: tf.page_index,
                before_strokes: tf.before_strokes,
                after_strokes,
                before_shapes: tf.before_shapes,
                after_shapes,
                before_texts: tf.before_texts,
                after_texts,
            },
            &mut s.doc,
            Some(&jp),
        );
        s.doc.modified_at = chrono::Utc::now();
        self.dirty_canvas = true;
    }

    fn handle_pen(&mut self, kind_code: i32, sample: PenSample) -> bool {
        self.last_pen_pressure = sample.pressure;
        self.last_pen_tilt_x = sample.tilt_x;
        self.last_pen_tilt_y = sample.tilt_y;
        self.last_pen_hover = sample.hover;

        // 3 = hover, 4 = leave: rendered as zero-cost GPU overlay in Flutter, no CPU canvas redraw.
        if kind_code == 3 || kind_code == 4 {
            return false;
        }

        let Some(doc_id) = self.active_doc_id else {
            return false;
        };
        let Some(session) = self.sessions.get_mut(&doc_id) else {
            return false;
        };

        if self.settings.pen.palm_rejection
            && sample.kind == PointerKind::Touch
            && self.stroke_builder.active.is_some()
        {
            return false;
        }

        let barrel_action = self.settings.pen.barrel_action;
        if !sample.barrel_pressed || kind_code == 2 {
            self.barrel_was_down = false;
        }
        if sample.barrel_pressed && !sample.eraser_inverted && barrel_action == PenButtonAction::ColorCycle {
            if kind_code != 2 && !self.barrel_was_down {
                self.barrel_was_down = true;
                if self.stroke_builder.active.is_some() {
                    self.finish_stroke();
                }
                self.active_color_index = (self.active_color_index + 1) % PALETTE.len();
                self.status_message = "Switched ink color".to_string();
            }
            return false;
        }

        let effective_tool = if kind_code == 2 && (self.lasso.drawing || self.lasso_transform.is_some()) {
            ToolKind::Lasso
        } else if sample.eraser_inverted {
            ToolKind::PartialEraser
        } else if sample.barrel_pressed {
            match barrel_action {
                PenButtonAction::TemporaryEraser => ToolKind::PartialEraser,
                PenButtonAction::TemporaryLasso => ToolKind::Lasso,
                PenButtonAction::ColorCycle | PenButtonAction::None => self.active_tool,
            }
        } else {
            self.active_tool
        };

        self.cursor = None;

        if effective_tool == ToolKind::Hand {
            match kind_code {
                0 => self.last_drag_screen = Some(sample.pos),
                1 => {
                    if let Some(prev) = self.last_drag_screen {
                        session.viewport.scroll_by(
                            &session.doc.pages,
                            prev.x - sample.pos.x,
                            prev.y - sample.pos.y,
                        );
                        self.last_drag_screen = Some(sample.pos);
                        self.request_visible_pdf_tiles();
                    }
                }
                _ => self.last_drag_screen = None,
            }
            self.dirty_canvas = true;
            return true;
        }

        // O(1) coordinate mapping during active stroke drag (PointerMove)
        let mapped = if kind_code == 1
            && let Some((cached_idx, xf)) = self.active_pen_xform
        {
            Some((cached_idx, xf.screen_to_page(sample.pos)))
        } else if let Some((idx, pt, xf)) = session
            .viewport
            .hit_test_page_with_xform(&session.doc.pages, sample.pos)
        {
            if kind_code == 0 {
                self.active_pen_xform = Some((idx, xf));
            }
            Some((idx, pt))
        } else {
            None
        };

        if kind_code == 2 {
            self.active_pen_xform = None;
        }

        let Some((page_idx, mut page_pt)) = mapped else {
            if kind_code == 2 {
                self.shape_drag = None;
                self.commit_lasso_transform();
                self.finish_stroke();
                self.dirty_canvas = true;
                return true;
            }
            return false;
        };

        if self.ruler.visible && effective_tool.is_drawing_ink() {
            page_pt = self.ruler.snap_point(page_pt, 16.0);
        }

        let jp = self.workspace.journal_path(doc_id);
        let mut needs_redraw = false;
        match effective_tool {
            ToolKind::TapeTool => {
                if kind_code == 0 {
                    if let Some(page) = session.doc.pages.get(page_idx)
                        && let Some(hit) = page.tapes.iter().find(|t| {
                            page_pt.x >= t.rect_pt[0]
                                && page_pt.x <= t.rect_pt[2]
                                && page_pt.y >= t.rect_pt[1]
                                && page_pt.y <= t.rect_pt[3]
                        })
                    {
                        session.history.execute(
                            DocumentCommand::ToggleTape {
                                page_index: page_idx,
                                tape_id: hit.id,
                                new_revealed: !hit.revealed,
                            },
                            &mut session.doc,
                            Some(&jp),
                        );
                    } else {
                        session.history.execute(
                            DocumentCommand::AddTape {
                                page_index: page_idx,
                                tape: TapeObject {
                                    id: ObjectId::new(),
                                    rect_pt: [
                                        page_pt.x - 75.0,
                                        page_pt.y - 16.0,
                                        page_pt.x + 75.0,
                                        page_pt.y + 16.0,
                                    ],
                                    color: PALETTE[self.active_color_index],
                                    revealed: false,
                                },
                            },
                            &mut session.doc,
                            Some(&jp),
                        );
                    }
                    needs_redraw = true;
                }
            }
            ToolKind::LaserPointer => {
                if kind_code == 0 || kind_code == 1 {
                    let now_ms = SystemTime::now()
                        .duration_since(UNIX_EPOCH)
                        .map_or(0, |d| d.as_millis() as u64);
                    self.laser_trail.push(LaserTrailPoint {
                        page_index: page_idx,
                        pos: page_pt,
                        created_ms: now_ms,
                    });
                    needs_redraw = true;
                } else if kind_code == 2 {
                    self.laser_trail.clear();
                    needs_redraw = true;
                }
            }
            ToolKind::PartialEraser | ToolKind::WholeEraser => {
                if (kind_code == 0 || kind_code == 1)
                    && let Some(page) = session.doc.pages.get(page_idx)
                {
                    let radius = 12.0;
                    let candidates = page.spatial_index.query_rect(
                        page_pt.x - radius,
                        page_pt.y - radius,
                        page_pt.x + radius,
                        page_pt.y + radius,
                    );
                    let hit_shape_ids: Vec<ObjectId> = page
                        .shapes
                        .iter()
                        .filter(|sh| eraser_hits_shape(page_pt, sh, radius))
                        .map(|sh| sh.id)
                        .collect();
                    if !candidates.is_empty() || !hit_shape_ids.is_empty() {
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
                        if !hit_shape_ids.is_empty() {
                            let before_shapes = page.shapes.clone();
                            let after_shapes = before_shapes
                                .iter()
                                .filter(|s| !hit_shape_ids.contains(&s.id))
                                .cloned()
                                .collect();
                            let texts = page.texts.clone();
                            session.history.execute(
                                DocumentCommand::ReplacePageContent {
                                    page_index: page_idx,
                                    before_strokes: before,
                                    after_strokes: after,
                                    before_shapes,
                                    after_shapes,
                                    before_texts: texts.clone(),
                                    after_texts: texts,
                                },
                                &mut session.doc,
                                Some(&jp),
                            );
                            if self
                                .lasso
                                .selected_shapes
                                .iter()
                                .any(|id| hit_shape_ids.contains(id))
                            {
                                self.lasso.clear();
                            }
                            needs_redraw = true;
                        } else if changed {
                            session.history.execute(
                                DocumentCommand::ReplacePageStrokes {
                                    page_index: page_idx,
                                    before,
                                    after,
                                },
                                &mut session.doc,
                                Some(&jp),
                            );
                            needs_redraw = true;
                        }
                    }
                }
            }
            ToolKind::Shape => match kind_code {
                0 => {
                    self.shape_drag = Some((page_idx, page_pt, page_pt));
                    needs_redraw = true;
                }
                1 => {
                    if let Some((drag_page, _, cur)) = self.shape_drag.as_mut()
                        && *drag_page == page_idx
                    {
                        *cur = page_pt;
                        needs_redraw = true;
                    }
                }
                2 => {
                    if let Some((drag_page, p0, p1)) = self.shape_drag.take() {
                        let end = if drag_page == page_idx { page_pt } else { p1 };
                        let shape = build_drag_shape(
                            self.active_shape_kind,
                            p0,
                            end,
                            PALETTE[self.active_color_index],
                            self.stroke_width_pt,
                            self.shape_fill_enabled,
                        );
                        session.history.execute(
                            DocumentCommand::AddShape {
                                page_index: drag_page,
                                shape,
                            },
                            &mut session.doc,
                            Some(&jp),
                        );
                        session.doc.modified_at = chrono::Utc::now();
                        needs_redraw = true;
                    }
                }
                _ => {}
            },
            ToolKind::Lasso => match kind_code {
                0 => {
                    let started = session
                        .doc
                        .pages
                        .get(page_idx)
                        .and_then(|page| begin_lasso_transform(&self.lasso, page, page_idx, page_pt));
                    if let Some(tf) = started {
                        self.lasso_transform = Some(tf);
                    } else {
                        self.lasso.clear();
                        self.lasso.drawing = true;
                        self.lasso.polygon.push(page_pt);
                    }
                    needs_redraw = true;
                }
                1 => {
                    if let Some(tf) = self.lasso_transform.as_mut() {
                        let tf_page = tf.page_index;
                        if let Some(page) = session.doc.pages.get_mut(tf_page) {
                            apply_lasso_transform(tf, &mut self.lasso, page, page_pt);
                            session.doc.revisions.bump(tf_page);
                        }
                        needs_redraw = true;
                    } else if self.lasso.drawing {
                        self.lasso.polygon.push(page_pt);
                        needs_redraw = true;
                    }
                }
                2 => {
                    if self.lasso_transform.is_some() {
                        self.commit_lasso_transform();
                        needs_redraw = true;
                    } else if self.lasso.drawing {
                        self.lasso.drawing = false;
                        if let Some(page) = session.doc.pages.get(page_idx) {
                            self.lasso.select_on_page(
                                page_idx,
                                &page.strokes,
                                &page.spatial_index,
                                &page.shapes,
                                &page.texts,
                            );
                        }
                        needs_redraw = true;
                    }
                }
                _ => {}
            },
            _ => {
                let color = PALETTE[self.active_color_index];
                match kind_code {
                    0 => {
                        if self.stroke_builder.active.is_some() {
                            self.finish_stroke();
                        }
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
                    1 => self.stroke_builder.push(page_pt, &sample, &self.settings.pen),
                    2 => {
                        self.finish_stroke();
                        needs_redraw = true;
                    }
                    _ => {}
                }
            }
        }
        if needs_redraw {
            self.dirty_canvas = true;
        }
        needs_redraw
    }

    fn finish_stroke(&mut self) {
        let Some((page_idx, stroke)) = self.stroke_builder.finish() else {
            return;
        };
        let Some(doc_id) = self.active_doc_id else {
            return;
        };
        let Some(session) = self.sessions.get_mut(&doc_id) else {
            return;
        };
        let jp = self.workspace.journal_path(doc_id);
        if matches!(stroke.tool, ToolKind::Shape | ToolKind::SmartShape)
            && let Some(shape) = recognize_smart_shape(&stroke)
        {
            session.history.execute(
                DocumentCommand::AddShape {
                    page_index: page_idx,
                    shape,
                },
                &mut session.doc,
                Some(&jp),
            );
        } else {
            session.history.execute(
                DocumentCommand::AddStroke {
                    page_index: page_idx,
                    stroke,
                },
                &mut session.doc,
                Some(&jp),
            );
        }
        session.doc.modified_at = chrono::Utc::now();
        self.dirty_canvas = true;
    }

    fn save_all_open(&self) {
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

    fn snapshot_json(&self) -> String {
        let mut folders: Vec<FolderDto> = self
            .workspace
            .db
            .list_folders()
            .unwrap_or_default()
            .into_iter()
            .map(|f| FolderDto {
                id: f.id.as_str_hyphenated(),
                name: f.name,
                count: f.item_count,
            })
            .collect();
        folders.sort_by_key(|f| match f.name.as_str() {
            "Mathematics" => (0, f.name.clone()),
            "Physics" => (1, f.name.clone()),
            "Personal" => (2, f.name.clone()),
            _ => (3, f.name.clone()),
        });

        let now = chrono::Utc::now();
        let documents = self
            .workspace
            .db
            .list_documents(self.filter, &self.search_query)
            .unwrap_or_default()
            .into_iter()
            .map(|d| {
                let is_pdf = d.kind == DocumentKind::PdfDocument;
                let kind = match d.kind {
                    DocumentKind::Notebook => "notebook",
                    DocumentKind::PdfDocument => "pdf",
                    DocumentKind::Whiteboard => "whiteboard",
                    DocumentKind::TextDocument => "text",
                    DocumentKind::QuickNote => "quick_note",
                    DocumentKind::ImageAnnotation => "image",
                };
                let age = now.signed_duration_since(d.updated_at);
                let rel = if age.num_days() >= 1 {
                    format!("{} d ago", age.num_days())
                } else if age.num_hours() >= 1 {
                    format!("{} h ago", age.num_hours())
                } else if age.num_minutes() >= 1 {
                    format!("{} m ago", age.num_minutes())
                } else {
                    "just now".to_string()
                };
                let unit = if d.page_count == 1 { "page" } else { "pages" };
                DocCardDto {
                    id: d.id.as_str_hyphenated(),
                    title: d.title,
                    subtitle: format!("{} {} • {}", d.page_count, unit, rel),
                    kind: kind.to_string(),
                    is_pdf,
                    is_favorite: d.is_favorite,
                    is_trashed: d.is_trashed,
                    spine_r: d.cover_color.r,
                    spine_g: d.cover_color.g,
                    spine_b: d.cover_color.b,
                    folder_id: d.folder_id.map(|f| f.as_str_hyphenated()),
                }
            })
            .collect();

        let open_tabs = self
            .tab_order
            .iter()
            .filter_map(|id| {
                let s = self.sessions.get(id)?;
                Some(TabDto {
                    id: id.as_str_hyphenated(),
                    title: s.doc.title.clone(),
                    is_pdf: s.doc.kind == DocumentKind::PdfDocument,
                    active: Some(*id) == self.active_doc_id,
                })
            })
            .collect();

        let (
            active_doc_title,
            active_is_pdf,
            active_is_text_doc,
            text_doc_body,
            can_undo,
            can_redo,
            zoom_percent,
            current_page,
            page_count,
            layout_mode,
            show_gaps,
            reading_mode,
            pages_meta,
            outline,
            search_hits,
        ) = if let Some(s) = self.active_doc_id.and_then(|id| self.sessions.get(&id)) {
            let layout = match s.viewport.layout {
                PageLayoutMode::ContinuousVertical => "continuous",
                PageLayoutMode::SinglePage => "single",
                PageLayoutMode::TwoPageSpread => "two",
                PageLayoutMode::Infinite => "infinite",
            };
            let reading = match s.doc.reading_colors.preset {
                ReadingPreset::Original => "original",
                ReadingPreset::Sepia => "sepia",
                ReadingPreset::NightDark | ReadingPreset::HighContrastYellow => "night",
            };
            let pages_meta = s
                .doc
                .pages
                .iter()
                .enumerate()
                .map(|(i, p)| PageMetaDto {
                    index: i,
                    label: format!("{}", i + 1),
                    is_pdf: matches!(p.background, PageBackground::PdfPage { .. }),
                    bookmarked: p.bookmarked,
                })
                .collect();
            let outline = flatten_outline(&s.outline, 0);
            let search_hits = s
                .search_hits
                .iter()
                .map(|h| SearchHitDto {
                    page_index: h.page,
                    snippet: h.snippet.clone(),
                })
                .collect();
            (
                s.doc.title.clone(),
                s.doc.kind == DocumentKind::PdfDocument,
                s.doc.kind == DocumentKind::TextDocument,
                s.doc.text_body.clone(),
                s.history.can_undo(),
                s.history.can_redo(),
                (s.viewport.zoom * 100.0).round() as i32,
                s.viewport.current_page,
                s.doc.pages.len(),
                layout.to_string(),
                s.viewport.show_gaps,
                reading.to_string(),
                pages_meta,
                outline,
                search_hits,
            )
        } else {
            (
                String::new(),
                false,
                false,
                String::new(),
                false,
                false,
                100,
                0,
                1,
                "continuous".to_string(),
                true,
                "original".to_string(),
                Vec::new(),
                Vec::new(),
                Vec::new(),
            )
        };

        let caps = detect_platform_capabilities();
        let (filter_name, folder_str) = match self.filter {
            LibraryFilter::AllDocuments => ("all".to_string(), String::new()),
            LibraryFilter::Favorites => ("favorites".to_string(), String::new()),
            LibraryFilter::Trash => ("trash".to_string(), String::new()),
            LibraryFilter::Folder(fid) => ("folder".to_string(), fid.as_str_hyphenated()),
        };

        let dto = StateSnapshotDto {
            theme_mode: match self.settings.theme {
                ThemeMode::System => "system",
                ThemeMode::Dark => "dark",
                ThemeMode::Light => "light",
            }
            .to_string(),
            is_dark: !matches!(self.settings.theme, ThemeMode::Light),
            library_filter: filter_name,
            active_folder_id: folder_str,
            search_query: self.search_query.clone(),
            folders,
            documents,
            open_tabs,
            active_doc_id: self.active_doc_id.map(|id| id.as_str_hyphenated()),
            active_doc_title,
            active_is_pdf,
            active_is_text_doc,
            text_doc_body,
            active_tool: tool_to_str(self.active_tool).to_string(),
            active_color_index: self.active_color_index,
            stroke_width_pt: self.stroke_width_pt,
            can_undo,
            can_redo,
            ruler_visible: self.ruler.visible,
            zoom_percent,
            current_page,
            page_count,
            layout_mode,
            show_gaps,
            reading_mode,
            pages_meta,
            outline,
            search_hits,
            pen_backend: match self.settings.pen.backend {
                PenBackendMode::Auto => "auto",
                PenBackendMode::WindowsInk => "windows_ink",
                PenBackendMode::WinTab => "wintab",
            }
            .to_string(),
            pressure_gamma: self.settings.pen.curve.gamma,
            palm_rejection: self.settings.pen.palm_rejection,
            stroke_prediction: self.settings.pen.stroke_prediction,
            smoothing_strength: self.settings.pen.smoothing_strength,
            barrel_action: match self.settings.pen.barrel_action {
                PenButtonAction::TemporaryEraser => "eraser",
                PenButtonAction::TemporaryLasso => "lasso",
                PenButtonAction::ColorCycle => "color_cycle",
                PenButtonAction::None => "none",
            }
            .to_string(),
            active_shape_kind: shape_kind_to_str(self.active_shape_kind).to_string(),
            shape_fill_enabled: self.shape_fill_enabled,
            windows_ink_available: caps.windows_ink_available,
            wintab_detected: caps.wintab_driver_detected,
            live_pen_pressure: self.last_pen_pressure,
            live_pen_tilt_x: self.last_pen_tilt_x,
            live_pen_tilt_y: self.last_pen_tilt_y,
            live_pen_hover: self.last_pen_hover,
            status_message: self.status_message.clone(),
        };

        serde_json::to_string(&dto).unwrap_or_else(|_| "{}".to_string())
    }
}

fn tool_to_str(t: ToolKind) -> &'static str {
    match t {
        ToolKind::Hand => "hand",
        ToolKind::FountainPen => "fountain",
        ToolKind::BallpointPen => "ballpoint",
        ToolKind::Pencil => "pencil",
        ToolKind::BrushPen => "brush",
        ToolKind::Highlighter => "highlighter",
        ToolKind::WholeEraser => "whole_eraser",
        ToolKind::PartialEraser => "partial_eraser",
        ToolKind::Lasso => "lasso",
        ToolKind::Shape => "shape",
        ToolKind::SmartShape => "smart_shape",
        ToolKind::LaserPointer => "laser",
        ToolKind::Ruler => "ruler",
        ToolKind::TextTool => "text",
        ToolKind::ImageTool => "image",
        ToolKind::TapeTool => "tape",
    }
}

fn flatten_outline(items: &[OutlineItem], indent: usize) -> Vec<OutlineDto> {
    let mut out = Vec::new();
    for it in items {
        out.push(OutlineDto {
            title: it.title.clone(),
            page_index: it.page_index.map_or(-1, |p| p as i32),
            indent,
        });
        out.extend(flatten_outline(&it.children, indent + 1));
    }
    out
}

fn seed_sample_data_if_empty(ws: &MiNoteWorkspace) -> minote_core::Result<()> {
    let existing = ws.db.list_documents(LibraryFilter::AllDocuments, "")?;
    let trash = ws.db.list_documents(LibraryFilter::Trash, "")?;
    let folders = ws.db.list_folders()?;
    if !existing.is_empty() || !trash.is_empty() || !folders.is_empty() {
        return Ok(());
    }

    let math = FolderItem {
        id: FolderId::new(),
        name: "Mathematics".into(),
        parent_id: None,
        item_count: 0,
    };
    let physics = FolderItem {
        id: FolderId::new(),
        name: "Physics".into(),
        parent_id: None,
        item_count: 0,
    };
    let personal = FolderItem {
        id: FolderId::new(),
        name: "Personal".into(),
        parent_id: None,
        item_count: 0,
    };
    ws.db.upsert_folder(&math)?;
    ws.db.upsert_folder(&physics)?;
    ws.db.upsert_folder(&personal)?;

    let now = chrono::Utc::now();

    let mut calc = create_sample_calculus_notebook(Some(math.id));
    calc.modified_at = now - chrono::Duration::hours(2);
    ws.save_document(&calc)?;

    let mut em = NoteDocument::new_notebook(
        "Electromagnetism".into(),
        PaperSize::A4Landscape,
        PaperTemplate::Ruled,
        PaperColor::PureWhite,
        ColorRgba::rgb(139, 92, 246),
        Some(physics.id),
    );
    em.modified_at = now - chrono::Duration::hours(5);
    ws.save_document(&em)?;

    let pdf_doc_id = DocId::new();
    let pdf_asset = ws.doc_dir(pdf_doc_id).join("assets").join("original.pdf");
    if generate_sample_physics_pdf(&pdf_asset).is_ok() {
        let mut backend = AutoPdfBackend::new();
        if let Ok(handle) = backend.open(PdfSource::Path(pdf_asset.clone())) {
            let count = backend.page_count(handle).unwrap_or(1);
            let mut pages = Vec::with_capacity(count as usize);
            for i in 0..count {
                let info = backend.page_info(handle, i).ok();
                let w = info.as_ref().map_or(595.0, |x| x.width_pt);
                let h = info.as_ref().map_or(842.0, |x| x.height_pt);
                pages.push(Page::new_pdf(i, w, h));
            }
            backend.close(handle);
            let pdf_time = now - chrono::Duration::days(1);
            let mut pdf_doc = NoteDocument {
                id: pdf_doc_id,
                title: "University Physics.pdf".into(),
                kind: DocumentKind::PdfDocument,
                folder_id: Some(physics.id),
                cover_color: ColorRgba::rgb(38, 92, 156),
                pages,
                pdf_asset_path: Some(pdf_asset),
                reading_colors: ReadingColors::default(),
                text_body: "Kinematics Newton Laws Gauss Electrostatics".into(),
                created_at: pdf_time,
                modified_at: pdf_time,
                revisions: Default::default(),
            };
            if let Some(first) = pdf_doc.pages.first_mut() {
                first.bookmarked = true;
            }
            ws.save_document(&pdf_doc)?;
        }
    }

    let mut la = NoteDocument::new_notebook(
        "Linear Algebra".into(),
        PaperSize::A4Landscape,
        PaperTemplate::DotGrid,
        PaperColor::PureWhite,
        ColorRgba::rgb(74, 185, 112),
        Some(math.id),
    );
    la.modified_at = now - chrono::Duration::days(2);
    ws.save_document(&la)?;

    let mut de = NoteDocument::new_notebook(
        "Differential Equations".into(),
        PaperSize::A4Landscape,
        PaperTemplate::Grid,
        PaperColor::PureWhite,
        ColorRgba::rgb(168, 132, 232),
        Some(personal.id),
    );
    de.modified_at = now - chrono::Duration::days(3);
    ws.save_document(&de)?;

    Ok(())
}

/// Converts premultiplied RGBA8 pixels to straight RGBA8 expected by `ui.decodeImageFromPixels`.
fn unpremultiply_rgba_in_place(buf: &mut [u8]) {
    for px in buf.as_chunks_mut::<4>().0 {
        let a = px[3];
        if a > 0 && a < 255 {
            let inv = 255.0 / f32::from(a);
            px[0] = (f32::from(px[0]) * inv).round().clamp(0.0, 255.0) as u8;
            px[1] = (f32::from(px[1]) * inv).round().clamp(0.0, 255.0) as u8;
            px[2] = (f32::from(px[2]) * inv).round().clamp(0.0, 255.0) as u8;
        }
    }
}

/// # Safety
/// `data_dir_utf8` must be null or point to a valid null-terminated UTF-8 string.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn minote_engine_new(data_dir_utf8: *const c_char) -> *mut MiNoteEngineHandle {
    let dir = if data_dir_utf8.is_null() {
        PathBuf::from("MiNoteData")
    } else {
        // SAFETY: Caller passes a valid null-terminated UTF-8 path string or null.
        let s = unsafe { CStr::from_ptr(data_dir_utf8) }.to_string_lossy();
        PathBuf::from(s.as_ref())
    };

    match MiNoteEngineHandle::new(dir) {
        Ok(engine) => Box::into_raw(Box::new(engine)),
        Err(e) => {
            log::error!("minote_engine_new failed: {e}");
            std::ptr::null_mut()
        }
    }
}

/// # Safety
/// `handle` must be null or a pointer returned by `minote_engine_new` that has not yet been freed.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn minote_engine_free(handle: *mut MiNoteEngineHandle) {
    if !handle.is_null() {
        // SAFETY: Handle was allocated by Box::into_raw in minote_engine_new.
        let engine = unsafe { Box::from_raw(handle) };
        engine.save_all_open();
    }
}

/// # Safety
/// `ptr` must be null or a string pointer returned by `minote_dispatch_json`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn minote_free_string(ptr: *mut c_char) {
    if !ptr.is_null() {
        // SAFETY: String was created by CString::into_raw in minote_dispatch_json.
        let _ = unsafe { CString::from_raw(ptr) };
    }
}

/// # Safety
/// `handle` must be a valid live engine pointer and `cmd_json` must be null or a valid UTF-8 C string.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn minote_dispatch_json(
    handle: *mut MiNoteEngineHandle,
    cmd_json: *const c_char,
) -> *mut c_char {
    if handle.is_null() {
        return std::ptr::null_mut();
    }
    // SAFETY: Caller passes a live handle from minote_engine_new and a valid C string.
    let engine = unsafe { &mut *handle };
    if !cmd_json.is_null() {
        // SAFETY: Null-terminated UTF-8 JSON command string.
        let raw = unsafe { CStr::from_ptr(cmd_json) }.to_string_lossy();
        let mut skip_snapshot = false;
        if let Ok(cmd) = serde_json::from_str::<EngineCommand>(&raw) {
            if matches!(cmd, EngineCommand::SaveAllQuiet) {
                skip_snapshot = true;
            }
            engine.execute(cmd);
        }
        if skip_snapshot {
            return CString::new("{}")
                .map(CString::into_raw)
                .unwrap_or(std::ptr::null_mut());
        }
    }
    let out = engine.snapshot_json();
    CString::new(out)
        .map(CString::into_raw)
        .unwrap_or(std::ptr::null_mut())
}

/// # Safety
/// `handle` must be a valid live engine pointer returned by `minote_engine_new`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn minote_pen_input(
    handle: *mut MiNoteEngineHandle,
    kind_code: i32,
    x: f32,
    y: f32,
    pressure: f32,
    tilt_x: f32,
    tilt_y: f32,
    hover: i32,
    barrel: i32,
    eraser: i32,
    pointer_kind: i32,
    timestamp_us: u64,
) -> i32 {
    if handle.is_null() {
        return 0;
    }
    // SAFETY: Caller passes a valid live handle.
    let engine = unsafe { &mut *handle };
    let mut dirty_any = false;
    let effective_ts = if pointer_kind == 1 {
        if let Some(hw) = &engine.hw_pen {
            let buffered: Vec<PenEvent> = hw.receiver().try_iter().collect();
            if kind_code == 1 || kind_code == 2 {
                for ev in buffered {
                    if let PenEvent::Move(sub) = ev
                        && engine.handle_pen(1, sub)
                    {
                        dirty_any = true;
                    }
                }
            }
        }
        minote_core::monotonic_us()
    } else {
        timestamp_us
    };
    let sample = PenSample {
        pos: ScreenPoint { x, y },
        pressure: pressure.clamp(0.0, 1.0),
        tilt_x: tilt_x.clamp(-1.0, 1.0),
        tilt_y: tilt_y.clamp(-1.0, 1.0),
        hover: hover != 0,
        barrel_pressed: barrel != 0,
        eraser_inverted: eraser != 0,
        kind: match pointer_kind {
            1 => PointerKind::Pen,
            2 => PointerKind::Touch,
            _ => PointerKind::Mouse,
        },
        timestamp_us: effective_ts,
    };
    i32::from(engine.handle_pen(kind_code, sample) || dirty_any)
}

/// # Safety
/// `handle` must be a valid live engine pointer returned by `minote_engine_new`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn minote_scroll(
    handle: *mut MiNoteEngineHandle,
    dx: f32,
    dy: f32,
    ctrl: i32,
    x: f32,
    y: f32,
) -> i32 {
    if handle.is_null() {
        return 0;
    }
    // SAFETY: Caller passes a valid live handle.
    let engine = unsafe { &mut *handle };
    let Some(doc_id) = engine.active_doc_id else {
        return 0;
    };
    let Some(s) = engine.sessions.get_mut(&doc_id) else {
        return 0;
    };
    if ctrl != 0 {
        let factor = if dy < 0.0 { 1.12 } else { 0.89 };
        let target = s.viewport.zoom * factor;
        s.viewport
            .zoom_at_screen_point(&s.doc.pages, target, ScreenPoint { x, y });
    } else {
        s.viewport.scroll_by(&s.doc.pages, dx, dy);
    }
    engine.request_visible_pdf_tiles();
    engine.dirty_canvas = true;
    1
}

/// # Safety
/// `handle` must be a valid live engine pointer returned by `minote_engine_new`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn minote_resize_canvas(handle: *mut MiNoteEngineHandle, w: f32, h: f32) -> i32 {
    if handle.is_null() {
        return 0;
    }
    // SAFETY: Caller passes a valid live handle.
    let engine = unsafe { &mut *handle };
    let nw = w.max(64.0);
    let nh = h.max(64.0);
    if (engine.last_canvas_w - nw).abs() < 0.5 && (engine.last_canvas_h - nh).abs() < 0.5 {
        return 0;
    }
    engine.last_canvas_w = nw;
    engine.last_canvas_h = nh;
    if let Some(id) = engine.active_doc_id
        && let Some(s) = engine.sessions.get_mut(&id)
    {
        s.viewport
            .set_viewport_size(&s.doc.pages, engine.last_canvas_w, engine.last_canvas_h);
        engine.request_visible_pdf_tiles();
        engine.dirty_canvas = true;
        return 1;
    }
    0
}

/// Returns lightweight HUD state JSON without querying SQLite library tables.
///
/// # Safety
/// `handle` must be a valid live engine pointer returned by `minote_engine_new`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn minote_get_hud_json(handle: *mut MiNoteEngineHandle) -> *mut c_char {
    if handle.is_null() {
        return std::ptr::null_mut();
    }
    // SAFETY: Caller passes a valid live handle.
    let engine = unsafe { &*handle };
    let (can_undo, can_redo, zoom_percent, current_page, page_count) =
        if let Some(s) = engine.active_doc_id.and_then(|id| engine.sessions.get(&id)) {
            (
                s.history.can_undo(),
                s.history.can_redo(),
                (s.viewport.zoom * 100.0).round() as i32,
                s.viewport.current_page,
                s.doc.pages.len(),
            )
        } else {
            (false, false, 100, 0, 1)
        };
    let hud = HudSnapshotDto {
        can_undo,
        can_redo,
        ruler_visible: engine.ruler.visible,
        zoom_percent,
        current_page,
        page_count,
        active_tool: tool_to_str(engine.active_tool).to_string(),
        active_color_index: engine.active_color_index,
        stroke_width_pt: engine.stroke_width_pt,
        live_pen_pressure: engine.last_pen_pressure,
        live_pen_tilt_x: engine.last_pen_tilt_x,
        live_pen_tilt_y: engine.last_pen_tilt_y,
        live_pen_hover: engine.last_pen_hover,
    };
    let out = serde_json::to_string(&hud).unwrap_or_else(|_| "{}".to_string());
    CString::new(out)
        .map(CString::into_raw)
        .unwrap_or(std::ptr::null_mut())
}

/// # Safety
/// `handle` must be a valid live engine pointer returned by `minote_engine_new`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn minote_poll_pdf(handle: *mut MiNoteEngineHandle) -> i32 {
    if handle.is_null() {
        return 0;
    }
    // SAFETY: Caller passes a valid live handle.
    let engine = unsafe { &mut *handle };
    i32::from(engine.poll_pdf())
}

/// # Safety
/// `handle` must be a valid live engine pointer and `out_w`, `out_h`, `out_len` must be valid or null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn minote_render_frame(
    handle: *mut MiNoteEngineHandle,
    out_w: *mut u32,
    out_h: *mut u32,
    out_len: *mut usize,
) -> *const u8 {
    if handle.is_null() {
        return std::ptr::null();
    }
    // SAFETY: Caller passes valid handle and output pointers.
    let engine = unsafe { &mut *handle };
    engine.dirty_canvas = false;
    let Some(doc_id) = engine.active_doc_id else {
        return std::ptr::null();
    };
    let Some(session) = engine.sessions.get(&doc_id) else {
        return std::ptr::null();
    };

    let canvas_bg = if matches!(engine.settings.theme, ThemeMode::Light) {
        ColorRgba::rgb(242, 243, 246)
    } else {
        ColorRgba::rgb(20, 20, 22)
    };
    let doc_key = doc_id.as_str_hyphenated();
    let Ok(mut tc) = engine.tile_cache.lock() else {
        return std::ptr::null();
    };
    let mut input = CanvasRenderInput {
        doc: &session.doc,
        doc_key: &doc_key,
        viewport: &session.viewport,
        tile_cache: &mut tc,
        live_stroke: None,
        laser_trail: &engine.laser_trail,
        lasso: &engine.lasso,
        ruler: &engine.ruler,
        search_hits: &session.search_hits,
        cursor: None,
        canvas_bg,
        dpi_scale: engine.dpi_scale,
        pdf_epoch: engine.pdf_epoch,
        live_shape: engine.current_live_shape(),
    };
    let (frame_w, frame_h) =
        render_canvas_cached_into(&mut input, &mut engine.page_cache, &mut engine.frame_buffer, true);

    // SAFETY: Output pointers checked/assumed valid from FFI caller.
    unsafe {
        if !out_w.is_null() {
            *out_w = frame_w;
        }
        if !out_h.is_null() {
            *out_h = frame_h;
        }
        if !out_len.is_null() {
            *out_len = engine.frame_buffer.len();
        }
    }
    engine.frame_buffer.as_ptr()
}

/// # Safety
/// `handle` must be a valid live engine pointer and `out_len` must be valid or null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn minote_render_thumbnail(
    handle: *mut MiNoteEngineHandle,
    page_index: u32,
    w: u32,
    h: u32,
    out_len: *mut usize,
) -> *const u8 {
    if handle.is_null() {
        return std::ptr::null();
    }
    // SAFETY: Caller passes valid handle and out_len pointer.
    let engine = unsafe { &mut *handle };
    let Some(doc_id) = engine.active_doc_id else {
        return std::ptr::null();
    };
    let Some(session) = engine.sessions.get(&doc_id) else {
        return std::ptr::null();
    };
    let Some(page) = session.doc.pages.get(page_index as usize) else {
        return std::ptr::null();
    };
    let doc_key = doc_id.as_str_hyphenated();
    let preset = session.doc.reading_colors.preset as u8;
    let Ok(mut tc) = engine.tile_cache.lock() else {
        return std::ptr::null();
    };
    if let PageBackground::PdfPage { pdf_page_index, .. } = page.background {
        let has_any_backdrop = [60u32, 100, 150].iter().any(|&q| {
            tc.get(&CachedTileKey {
                doc_key: doc_key.clone(),
                page_index: pdf_page_index,
                scale_quantized: q,
                tile: None,
                reading_preset: preset,
                revision_tag: 0,
            })
            .is_some()
        });
        if !has_any_backdrop && let Some(pdf_path) = &session.doc.pdf_asset_path {
            engine.pdf_pool.submit(
                doc_key.clone(),
                PdfSource::Path(pdf_path.clone()),
                RenderRequest {
                    page: pdf_page_index,
                    scale: 0.6,
                    tile: None,
                    reading_colors: session.doc.reading_colors,
                    revision_tag: 0,
                    preview: true,
                },
            );
        }
    }
    let mut rgba = render_thumbnail(page, &doc_key, &mut tc, preset, w, h);
    drop(tc);
    unpremultiply_rgba_in_place(&mut rgba);
    engine.thumb_buffer = rgba;
    // SAFETY: Caller passes valid out_len pointer.
    unsafe {
        if !out_len.is_null() {
            *out_len = engine.thumb_buffer.len();
        }
    }
    engine.thumb_buffer.as_ptr()
}

/// Returns packed `[screen_x, screen_y, width_px, ...]` triples for the currently active
/// modeled live stroke (including the predicted tip, if enabled).
///
/// # Safety
/// `handle` must be a valid live engine pointer and `out_len` must be valid or null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn minote_get_live_stroke_points(
    handle: *mut MiNoteEngineHandle,
    out_len: *mut usize,
) -> *const f32 {
    if handle.is_null() {
        if !out_len.is_null() {
            // SAFETY: Caller passes valid or null pointer.
            unsafe { *out_len = 0 };
        }
        return std::ptr::null();
    }
    // SAFETY: Caller passes valid handle pointer.
    let engine = unsafe { &mut *handle };
    engine.live_preview_buffer.clear();

    if let (Some(live), Some((active_page_idx, xf))) =
        (&engine.stroke_builder.active, engine.active_pen_xform)
        && live.page_index == active_page_idx
    {
        let total = live.raw_points.len() + usize::from(live.predicted_tip.is_some());
        engine.live_preview_buffer.reserve(total * 3);
        for (i, pt) in live.raw_points.iter().enumerate() {
            let sp = xf.page_to_screen(pt.pos());
            let prev = if i > 0 {
                Some(&live.raw_points[i - 1])
            } else {
                None
            };
            let w_px = width_for_point(live.tool, live.base_width_pt, pt, prev) * xf.scale;
            engine.live_preview_buffer.push(sp.x);
            engine.live_preview_buffer.push(sp.y);
            engine.live_preview_buffer.push(w_px.max(0.5));
        }
        if let Some(pred) = &live.predicted_tip {
            let sp = xf.page_to_screen(pred.pos());
            let prev = live.raw_points.last();
            let w_px = width_for_point(live.tool, live.base_width_pt, pred, prev) * xf.scale;
            engine.live_preview_buffer.push(sp.x);
            engine.live_preview_buffer.push(sp.y);
            engine.live_preview_buffer.push(w_px.max(0.5));
        }
    }

    // SAFETY: Caller passes valid or null out_len pointer.
    unsafe {
        if !out_len.is_null() {
            *out_len = engine.live_preview_buffer.len();
        }
    }
    if engine.live_preview_buffer.is_empty() {
        std::ptr::null()
    } else {
        engine.live_preview_buffer.as_ptr()
    }
}

/// Attaches the Win32 window handle so `GetPointerPenInfoHistory` captures 200-250Hz pen packets.
///
/// # Safety
/// `handle` must be a valid live engine pointer and `hwnd` must be a live top-level window handle.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn minote_attach_hwnd(handle: *mut MiNoteEngineHandle, hwnd: isize) {
    if handle.is_null() || hwnd == 0 {
        return;
    }
    // SAFETY: Caller passes valid handle pointer.
    let engine = unsafe { &mut *handle };
    #[cfg(target_os = "windows")]
    if engine.hw_pen.is_none() {
        let provider = Win32PenProvider::attach_hwnd(hwnd, || {});
        provider.set_backend_mode(engine.settings.pen.backend);
        engine.hw_pen = Some(Box::new(provider));
    }
    #[cfg(not(target_os = "windows"))]
    let _ = engine;
}

/// Updates the canvas viewport bounds (in logical client coordinates) for hardware pen routing.
///
/// # Safety
/// `handle` must be a valid live engine pointer.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn minote_set_canvas_bounds(
    handle: *mut MiNoteEngineHandle,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
) {
    if handle.is_null() {
        return;
    }
    // SAFETY: Caller passes valid handle pointer.
    let engine = unsafe { &mut *handle };
    if let Some(hw) = &engine.hw_pen {
        hw.set_canvas_bounds(x, y, w, h);
    }
}

/// Drains buffered hardware pen packets (200-250Hz) into `StrokeBuilder`.
/// Bitmask return: `1` = live stroke active, `2` = live updated, `4` = stroke committed, `8` = canvas dirty.
///
/// # Safety
/// `handle` must be a valid live engine pointer.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn minote_poll_hw_pen(handle: *mut MiNoteEngineHandle) -> i32 {
    if handle.is_null() {
        return 0;
    }
    // SAFETY: Caller passes valid handle pointer.
    let engine = unsafe { &mut *handle };
    let events: Vec<PenEvent> = match &engine.hw_pen {
        Some(hw) => hw.receiver().try_iter().collect(),
        None => return 0,
    };
    if events.is_empty() {
        return i32::from(engine.stroke_builder.active.is_some());
    }

    let mut live_updated = false;
    let mut stroke_committed = false;
    let mut canvas_dirty = false;

    for ev in events {
        match ev {
            PenEvent::Down(sample) => {
                if engine.handle_pen(0, sample) {
                    canvas_dirty = true;
                }
                if engine.stroke_builder.active.is_some() {
                    live_updated = true;
                }
            }
            PenEvent::Move(sample) => {
                if engine.handle_pen(1, sample) {
                    canvas_dirty = true;
                }
                if engine.stroke_builder.active.is_some() {
                    live_updated = true;
                }
            }
            PenEvent::Up(sample) => {
                let had_live = engine.stroke_builder.active.is_some();
                if engine.handle_pen(2, sample) {
                    canvas_dirty = true;
                }
                if had_live {
                    stroke_committed = true;
                    canvas_dirty = true;
                }
            }
            PenEvent::Hover(_) | PenEvent::Leave => {}
        }
    }

    let mut mask = 0_i32;
    if engine.stroke_builder.active.is_some() {
        mask |= 1;
    }
    if live_updated {
        mask |= 2;
    }
    if stroke_committed {
        mask |= 4;
    }
    if canvas_dirty {
        mask |= 8;
    }
    mask
}

/// Submits a lightweight visible-page snapshot to the background render worker (non-blocking).
/// Returns the monotonic render generation id (> 0), or 0 if skipped.
///
/// # Safety
/// `handle` must be a valid live engine pointer.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn minote_request_render_async(handle: *mut MiNoteEngineHandle) -> u64 {
    if handle.is_null() {
        return 0;
    }
    // SAFETY: Caller passes valid handle pointer.
    let engine = unsafe { &mut *handle };
    engine.dirty_canvas = false;
    let Some(doc_id) = engine.active_doc_id else {
        return 0;
    };
    let Some(session) = engine.sessions.get(&doc_id) else {
        return 0;
    };

    let visible_indices: HashSet<usize> = session
        .viewport
        .visible_pages(&session.doc.pages)
        .into_iter()
        .map(|p| p.page_index)
        .collect();
    let mut light_doc = NoteDocument {
        id: session.doc.id,
        title: String::new(),
        kind: session.doc.kind,
        folder_id: session.doc.folder_id,
        cover_color: session.doc.cover_color,
        pages: Vec::with_capacity(session.doc.pages.len()),
        pdf_asset_path: None,
        reading_colors: session.doc.reading_colors,
        text_body: String::new(),
        created_at: session.doc.created_at,
        modified_at: session.doc.modified_at,
        revisions: session.doc.revisions.clone(),
    };
    for (idx, p) in session.doc.pages.iter().enumerate() {
        if visible_indices.contains(&idx) {
            light_doc.pages.push(p.clone());
        } else {
            light_doc.pages.push(Page {
                id: p.id,
                width_pt: p.width_pt,
                height_pt: p.height_pt,
                background: p.background.clone(),
                strokes: Vec::new(),
                shapes: Vec::new(),
                texts: Vec::new(),
                images: Vec::new(),
                tapes: Vec::new(),
                bookmarked: p.bookmarked,
                spatial_index: minote_engine::StrokeSpatialIndex::default(),
            });
        }
    }

    let canvas_bg = if matches!(engine.settings.theme, ThemeMode::Light) {
        ColorRgba::rgb(242, 243, 246)
    } else {
        ColorRgba::rgb(20, 20, 22)
    };
    let job = RenderJob {
        generation: 0,
        doc: light_doc,
        doc_key: doc_id.as_str_hyphenated(),
        viewport: session.viewport.clone(),
        laser_trail: engine.laser_trail.clone(),
        lasso: engine.lasso.clone(),
        ruler: engine.ruler.clone(),
        search_hits: session.search_hits.clone(),
        canvas_bg,
        dpi_scale: engine.dpi_scale,
        pdf_epoch: engine.pdf_epoch,
        live_shape: engine.current_live_shape(),
    };
    engine.render_worker.submit(job)
}

/// Polls the latest completed background frame without blocking UI.
///
/// # Safety
/// `handle` must be a valid live engine pointer and `out_w`, `out_h`, `out_len`, `out_gen` must be valid or null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn minote_poll_rendered_frame(
    handle: *mut MiNoteEngineHandle,
    out_w: *mut u32,
    out_h: *mut u32,
    out_len: *mut usize,
    out_gen: *mut u64,
) -> *const u8 {
    if handle.is_null() {
        return std::ptr::null();
    }
    // SAFETY: Caller passes valid handle and output pointers.
    let engine = unsafe { &mut *handle };
    let Some(res) = engine.render_worker.take_ready() else {
        return std::ptr::null();
    };
    engine.frame_buffer = res.rgba;
    // SAFETY: Output pointers checked/assumed valid from FFI caller.
    unsafe {
        if !out_w.is_null() {
            *out_w = res.width;
        }
        if !out_h.is_null() {
            *out_h = res.height;
        }
        if !out_len.is_null() {
            *out_len = engine.frame_buffer.len();
        }
        if !out_gen.is_null() {
            *out_gen = res.generation;
        }
    }
    engine.frame_buffer.as_ptr()
}
