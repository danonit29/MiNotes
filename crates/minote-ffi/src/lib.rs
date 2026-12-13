#![allow(unsafe_code)]

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use minote_core::{
    ColorRgba, DocId, PagePoint, PageTransform, ScreenPoint, ToolKind,
};
use minote_engine::{
    LaserTrailPoint, LassoState, LibraryFilter, NoteDocument, RulerState, ShapeKind,
    ShapeStrokeStyle, StrokeBuilder, ViewportEngine,
};
use minote_graphics::{OverlayCursor, StaticPageCache};
use minote_pdf::{AutoPdfBackend, OutlineItem, PdfHandle, PdfRenderPool, SearchHit};
use minote_platform::PenInputProvider;
use minote_storage::{AppSettings, HistoryManager, LruTileCache, MiNoteWorkspace, ReadingPosition};

mod bridge;
mod commands;
mod input;
mod seed;

use bridge::worker::FrameRenderWorker;
use input::shape_ops::ActiveLassoTransform;
use seed::seed_sample_data_if_empty;
pub(crate) const PALETTE: [ColorRgba; 6] = [
    ColorRgba::rgb(22, 22, 24),
    ColorRgba::rgb(211, 50, 64),
    ColorRgba::rgb(37, 99, 235),
    ColorRgba::rgb(22, 163, 74),
    ColorRgba::rgb(250, 204, 21),
    ColorRgba::rgb(147, 51, 234),
];

pub(crate) struct OpenDocSession {
    pub doc: NoteDocument,
    pub history: HistoryManager,
    pub viewport: ViewportEngine,
    pub pdf_handle: Option<PdfHandle>,
    pub outline: Vec<OutlineItem>,
    pub search_hits: Vec<SearchHit>,
}

pub struct MiNoteEngineHandle {
    pub(crate) workspace: MiNoteWorkspace,
    pub(crate) settings: AppSettings,
    pub(crate) filter: LibraryFilter,
    pub(crate) search_query: String,
    pub(crate) sessions: HashMap<DocId, OpenDocSession>,
    pub(crate) tab_order: Vec<DocId>,
    pub(crate) active_doc_id: Option<DocId>,
    pub(crate) active_tool: ToolKind,
    pub(crate) active_color_index: usize,
    pub(crate) stroke_width_pt: f32,
    pub(crate) stroke_builder: StrokeBuilder,
    pub(crate) lasso: LassoState,
    pub(crate) ruler: RulerState,
    pub(crate) laser_trail: Vec<LaserTrailPoint>,
    pub(crate) cursor: Option<OverlayCursor>,
    pub(crate) tile_cache: Arc<Mutex<LruTileCache>>,
    pub(crate) page_cache: StaticPageCache,
    pub(crate) render_worker: FrameRenderWorker,
    pub(crate) hw_pen: Option<Box<dyn PenInputProvider + Send>>,
    pub(crate) pdf_epoch: u64,
    pub(crate) pdf_backend: AutoPdfBackend,
    pub(crate) pdf_pool: PdfRenderPool,
    pub(crate) pdf_wakeup: Arc<AtomicBool>,
    pub(crate) dirty_canvas: bool,
    pub(crate) last_drag_screen: Option<ScreenPoint>,
    pub(crate) last_canvas_w: f32,
    pub(crate) last_canvas_h: f32,
    pub(crate) dpi_scale: f32,
    pub(crate) frame_buffer: Vec<u8>,
    pub(crate) thumb_buffer: Vec<u8>,
    pub(crate) live_preview_buffer: Vec<f32>,
    pub(crate) status_message: String,
    pub(crate) last_pen_pressure: f32,
    pub(crate) last_pen_tilt_x: f32,
    pub(crate) last_pen_tilt_y: f32,
    pub(crate) last_pen_hover: bool,
    pub(crate) active_pen_xform: Option<(usize, PageTransform)>,
    pub(crate) barrel_was_down: bool,
    pub(crate) active_shape_kind: ShapeKind,
    pub(crate) active_shape_style: ShapeStrokeStyle,
    pub(crate) shape_fill_enabled: bool,
    pub(crate) eraser_radius_pt: f32,
    pub(crate) straight_highlighter: bool,
    pub(crate) laser_seq: u64,
    pub(crate) shape_drag: Option<(usize, PagePoint, PagePoint)>,
    pub(crate) lasso_transform: Option<ActiveLassoTransform>,
    pub(crate) editing_text: Option<(usize, minote_core::ObjectId, [f32; 4])>,
}

impl MiNoteEngineHandle {
    pub(crate) fn new(root: PathBuf) -> minote_core::Result<Self> {
        let workspace = MiNoteWorkspace::open(root)?;
        seed_sample_data_if_empty(&workspace)?;
        let settings = workspace.load_settings();
        let smoothing = settings.pen.smoothing_strength;
        let wakeup = Arc::new(AtomicBool::new(false));
        let wakeup_clone = wakeup.clone();
        let pdf_pool = PdfRenderPool::new(2, move || {
            wakeup_clone.store(true, Ordering::Release);
        });

        let tile_cache = Arc::new(Mutex::new(LruTileCache::new(128 * 1024 * 1024)));
        let render_worker = FrameRenderWorker::new(tile_cache.clone());
        bridge::cover_thumb::spawn_missing_cover_thumbs(
            workspace.root_dir.clone(),
            tile_cache.clone(),
            wakeup.clone(),
        );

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
            page_cache: StaticPageCache::with_limits(2, 24 * 1024 * 1024),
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
            active_shape_style: ShapeStrokeStyle::Solid,
            shape_fill_enabled: false,
            eraser_radius_pt: 13.0,
            straight_highlighter: true,
            laser_seq: 0,
            shape_drag: None,
            lasso_transform: None,
            editing_text: None,
        })
    }

    pub(crate) fn save_all_open(&self) {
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

    pub(crate) fn update_cover_thumb(&mut self, doc_id: DocId) {
        let Some(s) = self.sessions.get(&doc_id) else {
            return;
        };
        let canvas_bg = if matches!(self.settings.theme, minote_core::ThemeMode::Light) {
            minote_core::ColorRgba::rgb(242, 243, 246)
        } else {
            minote_core::ColorRgba::rgb(20, 20, 22)
        };
        let viewport_ctx = matches!(
            s.doc.kind,
            minote_engine::DocumentKind::Whiteboard
                | minote_engine::DocumentKind::QuickNote
                | minote_engine::DocumentKind::Notebook
        )
        .then(|| (s.viewport.clone(), canvas_bg));
        bridge::cover_thumb::spawn_cover_thumbnail_update(
            &self.workspace,
            &s.doc,
            &self.tile_cache,
            &mut self.pdf_backend,
            s.pdf_handle,
            viewport_ctx,
            &self.pdf_wakeup,
        );
    }
}
