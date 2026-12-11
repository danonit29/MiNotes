#![allow(unsafe_code)]

use std::collections::{HashMap, HashSet};
use std::ffi::{CStr, CString, c_char};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use minote_core::{
    ColorRgba, DocId, PagePoint, PageTransform, PenSample, PointerKind, ScreenPoint, ThemeMode,
    ToolKind,
};
use minote_engine::{
    LaserTrailPoint, LassoState, LibraryFilter, NoteDocument, Page, PageBackground, RulerState,
    ShapeKind, StrokeBuilder, ViewportEngine, width_for_point,
};
use minote_graphics::{
    CanvasRenderInput, OverlayCursor, StaticPageCache, render_canvas_cached_into, render_thumbnail,
};
use minote_pdf::{
    AutoPdfBackend, OutlineItem, PdfHandle, PdfRenderPool, PdfSource, RenderRequest, SearchHit,
};
#[cfg(target_os = "windows")]
use minote_platform::windows::Win32PenProvider;
use minote_platform::{PenEvent, PenInputProvider};
use minote_storage::{
    AppSettings, CachedTileKey, HistoryManager, LruTileCache, MiNoteWorkspace, ReadingPosition,
};

mod commands;
mod dto;
mod pen_input;
mod seed;
mod shape_ops;
mod snapshot;
mod worker;

use dto::{EngineCommand, HudSnapshotDto};
use seed::seed_sample_data_if_empty;
use shape_ops::ActiveLassoTransform;
use snapshot::{tool_to_str, unpremultiply_rgba_in_place};
use worker::{FrameRenderWorker, RenderJob};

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
    pub(crate) shape_fill_enabled: bool,
    pub(crate) shape_drag: Option<(usize, PagePoint, PagePoint)>,
    pub(crate) lasso_transform: Option<ActiveLassoTransform>,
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
