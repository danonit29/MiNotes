//! C-ABI FFI exported functions invoked by the Flutter desktop bridge.
#![allow(unsafe_code)]

use std::collections::HashSet;
use std::ffi::{CStr, CString, c_char};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};

use minote_core::{ColorRgba, PenSample, PointerKind, ScreenPoint, ThemeMode};
use minote_engine::{NoteDocument, Page, PageBackground, width_for_point};
use minote_graphics::{
    CanvasRenderInput, render_canvas_cached_into, render_thumbnail_with_assets,
};
use minote_pdf::{PdfSource, RenderRequest};
#[cfg(target_os = "windows")]
use minote_platform::windows::Win32PenProvider;
#[cfg(target_os = "windows")]
use minote_platform::PenInputProvider;
use minote_platform::PenEvent;
use minote_storage::CachedTileKey;

use super::dto::{EngineCommand, HudSnapshotDto};
use super::snapshot::{shape_style_to_str, tool_to_str, unpremultiply_rgba_in_place};
use super::worker::{RenderAnchor, RenderJob};
use crate::MiNoteEngineHandle;

static ENGINE_POISONED: AtomicBool = AtomicBool::new(false);

pub(crate) fn is_engine_poisoned() -> bool {
    ENGINE_POISONED.load(Ordering::Acquire)
}

#[cfg(test)]
fn reset_engine_poisoned_for_test() {
    ENGINE_POISONED.store(false, Ordering::Release);
}

fn poisoned_json_ptr() -> *mut c_char {
    CString::new(r#"{"error":"ENGINE_POISONED"}"#)
        .map(CString::into_raw)
        .unwrap_or(std::ptr::null_mut())
}

fn panic_payload_message(payload: &(dyn std::any::Any + Send)) -> String {
    if let Some(s) = payload.downcast_ref::<&str>() {
        (*s).to_string()
    } else if let Some(s) = payload.downcast_ref::<String>() {
        s.clone()
    } else {
        "unknown panic payload".to_string()
    }
}

/// Best-effort atomic emergency dump marker after a mutating FFI panic.
/// Wrapped in `catch_unwind` so a secondary failure can never unwind across FFI.
fn try_emergency_dump_marker(handle: *mut MiNoteEngineHandle, reason: &str) {
    let _ = catch_unwind(AssertUnwindSafe(|| {
        if handle.is_null() {
            return;
        }
        // SAFETY: Caller only passes the live handle pointer just panicked on inside the same FFI call.
        let engine = unsafe { &*handle };
        let Some(doc_id) = engine.active_doc_id else {
            return;
        };
        let dir = engine.workspace.doc_dir(doc_id);
        let tmp = dir.join("emergency_poison.tmp");
        let dst = dir.join("emergency_poison.json");
        let payload = format!(
            "{{\"status\":\"ENGINE_POISONED\",\"doc_id\":\"{}\",\"reason\":{}}}",
            doc_id.as_str_hyphenated(),
            serde_json::to_string(reason).unwrap_or_else(|_| "\"panic\"".to_string()),
        );
        if std::fs::create_dir_all(&dir).is_ok()
            && std::fs::write(&tmp, payload).is_ok()
            && let Err(e) = std::fs::rename(&tmp, &dst)
        {
            log::error!("emergency dump rename failed: {e}");
        }
    }));
}

fn ffi_guard_readonly_impl<T, F>(fn_name: &str, fallback: T, f: F) -> T
where
    F: FnOnce() -> T,
{
    match catch_unwind(AssertUnwindSafe(f)) {
        Ok(val) => val,
        Err(payload) => {
            let msg = panic_payload_message(payload.as_ref());
            log::error!("FFI readonly panic in {fn_name}: {msg}");
            fallback
        }
    }
}

fn ffi_guard_mut_impl<T, F>(fn_name: &str, fallback: T, f: F) -> T
where
    F: FnOnce() -> T,
{
    ffi_guard_mut_with_dump(fn_name, fallback, |_| {}, f)
}

fn ffi_guard_mut_with_dump<T, F, D>(fn_name: &str, fallback: T, on_panic: D, f: F) -> T
where
    F: FnOnce() -> T,
    D: FnOnce(&str),
{
    if is_engine_poisoned() {
        log::warn!("FFI mut call {fn_name} rejected: ENGINE_POISONED");
        return fallback;
    }
    match catch_unwind(AssertUnwindSafe(f)) {
        Ok(val) => val,
        Err(payload) => {
            let msg = panic_payload_message(payload.as_ref());
            ENGINE_POISONED.store(true, Ordering::Release);
            log::error!("FFI mut panic in {fn_name}: {msg} (engine poisoned)");
            on_panic(&msg);
            fallback
        }
    }
}

macro_rules! ffi_guard_readonly {
    ($name:expr, $fallback:expr, $body:block) => {
        ffi_guard_readonly_impl($name, $fallback, || $body)
    };
}

macro_rules! ffi_guard_mut {
    ($name:expr, $fallback:expr, $body:block) => {
        ffi_guard_mut_impl($name, $fallback, || $body)
    };
}

/// # Safety
/// `data_dir_utf8` must be null or point to a valid null-terminated UTF-8 string.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn minote_engine_new(data_dir_utf8: *const c_char) -> *mut MiNoteEngineHandle {
    ffi_guard_readonly!("minote_engine_new", std::ptr::null_mut(), {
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
    })
}

/// # Safety
/// `handle` must be null or a pointer returned by `minote_engine_new` that has not yet been freed.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn minote_engine_free(handle: *mut MiNoteEngineHandle) {
    ffi_guard_readonly!("minote_engine_free", (), {
        if !handle.is_null() {
            // SAFETY: Handle was allocated by Box::into_raw in minote_engine_new.
            let engine = unsafe { Box::from_raw(handle) };
            if is_engine_poisoned() {
                log::warn!("minote_engine_free: skipping save_all_open because ENGINE_POISONED");
            } else {
                engine.save_all_open();
            }
        }
    })
}

/// # Safety
/// `ptr` must be null or a string pointer returned by `minote_dispatch_json`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn minote_free_string(ptr: *mut c_char) {
    ffi_guard_readonly!("minote_free_string", (), {
        if !ptr.is_null() {
            // SAFETY: String was created by CString::into_raw in minote_dispatch_json.
            let _ = unsafe { CString::from_raw(ptr) };
        }
    })
}

fn needs_library_snapshot(cmd: &EngineCommand) -> bool {
    matches!(
        cmd,
        EngineCommand::GetState
            | EngineCommand::SetLibraryFilter { .. }
            | EngineCommand::SetLibrarySearch { .. }
            | EngineCommand::OpenDocument { .. }
            | EngineCommand::SwitchTab { .. }
            | EngineCommand::CloseTab { .. }
            | EngineCommand::GoHome
            | EngineCommand::CreateNew { .. }
            | EngineCommand::CreateFolder { .. }
            | EngineCommand::SetFolderColor { .. }
            | EngineCommand::ToggleFolderFavorite { .. }
            | EngineCommand::RenameFolder { .. }
            | EngineCommand::DeleteFolder { .. }
            | EngineCommand::ToggleFavorite { .. }
            | EngineCommand::RenameDocument { .. }
            | EngineCommand::MoveToTrash { .. }
            | EngineCommand::RestoreFromTrash { .. }
            | EngineCommand::DeleteForever { .. }
            | EngineCommand::MoveDocuments { .. }
            | EngineCommand::DuplicateDocuments { .. }
            | EngineCommand::MergePdf
            | EngineCommand::MergePdfPaths { .. }
            | EngineCommand::SplitPdf
            | EngineCommand::SplitPdfToPath { .. }
            | EngineCommand::ImportFilePath { .. }
            | EngineCommand::ExportPdf { .. }
            | EngineCommand::ExportPdfToPath { .. }
            | EngineCommand::ExportMinote { .. }
            | EngineCommand::ExportMinoteToPath { .. }
            | EngineCommand::SaveAll
    )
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
    ffi_guard_mut_with_dump(
        "minote_dispatch_json",
        poisoned_json_ptr(),
        |msg| try_emergency_dump_marker(handle, msg),
        || {
            // SAFETY: Caller passes a live handle from minote_engine_new and a valid C string.
            let engine = unsafe { &mut *handle };
            let mut include_library = engine.active_doc_id.is_none();
            if !cmd_json.is_null() {
                // SAFETY: Null-terminated UTF-8 JSON command string.
                let raw = unsafe { CStr::from_ptr(cmd_json) }.to_string_lossy();
                if let Ok(cmd) = serde_json::from_str::<EngineCommand>(&raw) {
                    if is_engine_poisoned()
                        && matches!(cmd, EngineCommand::SaveAll | EngineCommand::SaveAllQuiet)
                    {
                        log::warn!("SaveAll/SaveAllQuiet blocked: ENGINE_POISONED");
                        return poisoned_json_ptr();
                    }
                    if matches!(
                        cmd,
                        EngineCommand::SaveAllQuiet | EngineCommand::UpdateTextDocBody { .. }
                    ) {
                        engine.execute(cmd);
                        return CString::new("{}")
                            .map(CString::into_raw)
                            .unwrap_or(std::ptr::null_mut());
                    }
                    if matches!(cmd, EngineCommand::SnapLiveStrokeToLine) {
                        engine.execute(cmd);
                        let out = match engine.stroke_builder.snapped_label {
                            Some(lbl) => format!("{{\"live_snap_label\":\"{lbl}\"}}"),
                            None => "{\"live_snap_label\":null}".to_string(),
                        };
                        return CString::new(out)
                            .map(CString::into_raw)
                            .unwrap_or(std::ptr::null_mut());
                    }
                    let needs_lib = needs_library_snapshot(&cmd);
                    engine.execute(cmd);
                    include_library = needs_lib || engine.active_doc_id.is_none();
                }
            }
            let out = engine.snapshot_json_scoped(include_library);
            CString::new(out)
                .map(CString::into_raw)
                .unwrap_or(std::ptr::null_mut())
        },
    )
}

/// # Safety
/// `handle` must be a valid live engine pointer returned by `minote_engine_new`.
/// Maps a caller-supplied pointer timestamp (e.g. Flutter `event.timeStamp`) onto the
/// shared monotonic microsecond clock while preserving exact inter-sample deltas during bursts.
pub(crate) fn resolve_pen_timestamp_us(
    anchor: &mut Option<(u64, u64)>,
    raw_ts_us: u64,
    now_us: u64,
) -> u64 {
    const MAX_CONTINUOUS_GAP_US: u64 = 5_000_000;
    const MAX_CLOCK_DRIFT_US: u64 = 250_000;

    if raw_ts_us == 0 {
        return match *anchor {
            Some((_, prev_mapped)) => now_us.max(prev_mapped),
            None => now_us,
        };
    }

    let mapped = match *anchor {
        Some((prev_raw, prev_mapped)) if raw_ts_us >= prev_raw => {
            let delta = raw_ts_us - prev_raw;
            if delta <= MAX_CONTINUOUS_GAP_US {
                let candidate = prev_mapped.saturating_add(delta);
                if candidate.abs_diff(now_us) <= MAX_CLOCK_DRIFT_US {
                    candidate.max(prev_mapped)
                } else {
                    now_us.max(prev_mapped)
                }
            } else {
                now_us.max(prev_mapped)
            }
        }
        Some((_, prev_mapped)) => now_us.max(prev_mapped),
        None => now_us,
    };

    *anchor = Some((raw_ts_us, mapped));
    mapped
}

#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct FfiPenSample {
    pub kind_code: i32,
    pub pointer_kind: i32,
    pub x: f32,
    pub y: f32,
    pub pressure: f32,
    pub tilt_x: f32,
    pub tilt_y: f32,
    pub hover: i32,
    pub barrel: i32,
    pub eraser: i32,
    pub timestamp_us: u64,
}

const MAX_PEN_BATCH_LEN: usize = 4096;

#[allow(clippy::too_many_arguments)]
fn apply_single_pen_input(
    engine: &mut MiNoteEngineHandle,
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
    now_us: u64,
) -> bool {
    let mut dirty_any = false;
    if pointer_kind == 1
        && let Some(hw) = &engine.hw_pen
    {
        if kind_code == 0 || kind_code == 3 {
            while hw.receiver().try_recv().is_ok() {}
        } else if kind_code == 1 || kind_code == 2 {
            let buffered: Vec<PenEvent> = hw.receiver().try_iter().collect();
            for ev in buffered {
                if let PenEvent::Move(sub) = ev
                    && engine.handle_pen(1, sub)
                {
                    dirty_any = true;
                }
            }
        }
    }
    let effective_ts = resolve_pen_timestamp_us(&mut engine.pen_ts_anchor, timestamp_us, now_us);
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
    engine.handle_pen(kind_code, sample) || dirty_any
}

/// # Safety
/// `handle` must be a valid live engine pointer and `pointer_kind` must be a valid pointer code.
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
    ffi_guard_mut!("minote_pen_input", 0, {
        if handle.is_null() {
            return 0;
        }
        // SAFETY: Caller passes a valid live handle.
        let engine = unsafe { &mut *handle };
        let now_us = minote_core::monotonic_us();
        i32::from(apply_single_pen_input(
            engine,
            kind_code,
            x,
            y,
            pressure,
            tilt_x,
            tilt_y,
            hover,
            barrel,
            eraser,
            pointer_kind,
            timestamp_us,
            now_us,
        ))
    })
}

/// # Safety
/// `handle` must be a valid live engine pointer and `samples` must point to at least `count` initialized `FfiPenSample` values.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn minote_pen_input_batch(
    handle: *mut MiNoteEngineHandle,
    samples: *const FfiPenSample,
    count: usize,
) -> i32 {
    ffi_guard_mut!("minote_pen_input_batch", 0, {
        if handle.is_null() || samples.is_null() || count == 0 {
            return 0;
        }
        let safe_count = count.min(MAX_PEN_BATCH_LEN);
        // SAFETY: Caller passes a valid live handle and a contiguous slice of `count` initialized samples.
        let engine = unsafe { &mut *handle };
        // SAFETY: Null and zero-length checked above; `safe_count <= count`.
        let slice = unsafe { std::slice::from_raw_parts(samples, safe_count) };
        let now_us = minote_core::monotonic_us();
        let mut dirty_any = false;
        for s in slice {
            if apply_single_pen_input(
                engine,
                s.kind_code,
                s.x,
                s.y,
                s.pressure,
                s.tilt_x,
                s.tilt_y,
                s.hover,
                s.barrel,
                s.eraser,
                s.pointer_kind,
                s.timestamp_us,
                now_us,
            ) {
                dirty_any = true;
            }
        }
        i32::from(dirty_any)
    })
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
    ffi_guard_mut!("minote_scroll", 0, {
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
        if ctrl == 2 {
            let factor = dy.clamp(0.5, 2.0);
            let target = s.viewport.zoom * factor;
            s.viewport
                .zoom_at_screen_point(&s.doc.pages, target, ScreenPoint { x, y });
            engine.last_zoom_at = Some(std::time::Instant::now());
            engine.active_zoom_gen = engine.pdf_pool.bump_zoom_generation();
        } else if ctrl != 0 {
            let factor = if dy < 0.0 { 1.12 } else { 0.89 };
            let target = s.viewport.zoom * factor;
            s.viewport
                .zoom_at_screen_point(&s.doc.pages, target, ScreenPoint { x, y });
            engine.last_zoom_at = Some(std::time::Instant::now());
            engine.active_zoom_gen = engine.pdf_pool.bump_zoom_generation();
        } else {
            s.viewport.scroll_by(&s.doc.pages, dx, dy);
        }
        engine.request_visible_pdf_tiles();
        engine.dirty_canvas = true;
        1
    })
}

/// # Safety
/// `handle` must be a valid live engine pointer returned by `minote_engine_new`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn minote_resize_canvas(handle: *mut MiNoteEngineHandle, w: f32, h: f32) -> i32 {
    ffi_guard_mut!("minote_resize_canvas", 0, {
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
    })
}

/// Returns lightweight HUD state JSON without querying SQLite library tables.
///
/// # Safety
/// `handle` must be a valid live engine pointer returned by `minote_engine_new`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn minote_get_hud_json(handle: *mut MiNoteEngineHandle) -> *mut c_char {
    ffi_guard_readonly!("minote_get_hud_json", std::ptr::null_mut(), {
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
            eraser_radius_pt: engine.eraser_radius_pt,
            eraser_deletes_tape: engine.eraser_deletes_tape,
            tape_height_pt: engine.tape_height_pt,
            tape_color_rgba: [
                engine.tape_color.r,
                engine.tape_color.g,
                engine.tape_color.b,
                engine.tape_color.a,
            ],
            tape_toggle_seq: engine.tape_toggle_seq,
            has_selection: engine.lasso.has_selection(),
            selected_tape_count: engine.lasso.selected_tapes.len(),
            selected_tape_all_revealed: engine.selected_tapes_all_revealed(),
            selected_tape_color_rgba: engine.selected_tape_color_rgba(),
            active_shape_style: shape_style_to_str(engine.active_shape_style).to_string(),
            straight_highlighter: engine.straight_highlighter,
            live_pen_pressure: engine.last_pen_pressure,
            live_pen_tilt_x: engine.last_pen_tilt_x,
            live_pen_tilt_y: engine.last_pen_tilt_y,
            live_pen_hover: engine.last_pen_hover,
            live_snap_label: engine.stroke_builder.snapped_label.map(str::to_string),
            editing_text_rect: engine.editing_text_screen_rect(),
        };
        let out = serde_json::to_string(&hud).unwrap_or_else(|_| "{}".to_string());
        CString::new(out)
            .map(CString::into_raw)
            .unwrap_or(std::ptr::null_mut())
    })
}

/// # Safety
/// `handle` must be a valid live engine pointer returned by `minote_engine_new`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn minote_poll_pdf(handle: *mut MiNoteEngineHandle) -> i32 {
    ffi_guard_mut!("minote_poll_pdf", 0, {
        if handle.is_null() {
            return 0;
        }
        // SAFETY: Caller passes a valid live handle.
        let engine = unsafe { &mut *handle };
        i32::from(engine.poll_pdf())
    })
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
    ffi_guard_mut!("minote_render_frame", std::ptr::null(), {
        if handle.is_null() {
            return std::ptr::null();
        }
        // SAFETY: Caller passes valid handle and output pointers.
        let engine = unsafe { &mut *handle };
        engine.dirty_canvas = false;
        let Some(doc_id) = engine.active_doc_id else {
            return std::ptr::null();
        };
        engine.hydrate_visible_pages(doc_id);
        let Some(session) = engine.sessions.get(&doc_id) else {
            return std::ptr::null();
        };

        let canvas_bg = if matches!(engine.settings.theme, ThemeMode::Light) {
            ColorRgba::rgb(242, 243, 246)
        } else {
            ColorRgba::rgb(20, 20, 22)
        };
        let doc_key = doc_id.as_str_hyphenated();
        let assets_dir = engine.workspace.doc_dir(doc_id).join("assets");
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
            page_pdf_epochs: Some(&engine.page_pdf_epochs),
            live_shape: engine.current_live_shape(),
            editing_text_id: engine.editing_text.as_ref().map(|e| e.1),
            assets_dir: Some(assets_dir.as_path()),
        };
        let (frame_w, frame_h) = render_canvas_cached_into(
            &mut input,
            &mut engine.page_cache,
            &mut engine.frame_buffer,
            true,
        );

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
    })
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
    ffi_guard_readonly!("minote_render_thumbnail", std::ptr::null(), {
        if handle.is_null() {
            return std::ptr::null();
        }
        // SAFETY: Caller passes valid handle and out_len pointer.
        let engine = unsafe { &mut *handle };
        let Some(doc_id) = engine.active_doc_id else {
            return std::ptr::null();
        };
        engine.hydrate_pages_by_indices(doc_id, &[page_index as usize]);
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
        let assets_dir = engine.workspace.doc_dir(doc_id).join("assets");
        let mut rgba = render_thumbnail_with_assets(
            page,
            &doc_key,
            &mut tc,
            preset,
            w,
            h,
            Some(assets_dir.as_path()),
        );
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
    })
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
    ffi_guard_readonly!("minote_get_live_stroke_points", std::ptr::null(), {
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
    })
}

/// Attaches the Win32 window handle so `GetPointerPenInfoHistory` captures 200-250Hz pen packets.
///
/// # Safety
/// `handle` must be a valid live engine pointer and `hwnd` must be a live top-level window handle.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn minote_attach_hwnd(handle: *mut MiNoteEngineHandle, hwnd: isize) {
    ffi_guard_mut!("minote_attach_hwnd", (), {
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
    })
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
    ffi_guard_mut!("minote_set_canvas_bounds", (), {
        if handle.is_null() {
            return;
        }
        // SAFETY: Caller passes valid handle pointer.
        let engine = unsafe { &mut *handle };
        if let Some(hw) = &engine.hw_pen {
            hw.set_canvas_bounds(x, y, w, h);
        }
    })
}

/// Drains buffered hardware pen packets (200-250Hz) into `StrokeBuilder`.
/// Bitmask return: `1` = live stroke active, `2` = live updated, `4` = stroke committed, `8` = canvas dirty.
///
/// # Safety
/// `handle` must be a valid live engine pointer.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn minote_poll_hw_pen(handle: *mut MiNoteEngineHandle) -> i32 {
    ffi_guard_mut!("minote_poll_hw_pen", 0, {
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
    })
}

/// Submits a lightweight visible-page snapshot to the background render worker (non-blocking).
/// Returns the monotonic render generation id (> 0), or 0 if skipped.
///
/// # Safety
/// `handle` must be a valid live engine pointer.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn minote_request_render_async(handle: *mut MiNoteEngineHandle) -> u64 {
    ffi_guard_mut!("minote_request_render_async", 0, {
        if handle.is_null() {
            return 0;
        }
        // SAFETY: Caller passes valid handle pointer.
        let engine = unsafe { &mut *handle };
        engine.dirty_canvas = false;
        let Some(doc_id) = engine.active_doc_id else {
            return 0;
        };
        engine.hydrate_visible_pages(doc_id);
        let Some(session) = engine.sessions.get(&doc_id) else {
            return 0;
        };

        let visible_list = session.viewport.visible_pages(&session.doc.pages);
        let anchor = visible_list
            .iter()
            .find(|p| p.page_index == session.viewport.current_page)
            .or_else(|| visible_list.first())
            .map(|p| RenderAnchor {
                page_index: p.page_index as u32,
                origin_x: p.xform.origin_x,
                origin_y: p.xform.origin_y,
                scale: p.xform.scale,
                overscan_x: 0.0,
                overscan_y: 0.0,
            });
        let visible_indices: HashSet<usize> = visible_list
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
            page_pdf_epochs: engine.page_pdf_epochs.clone(),
            anchor,
            live_shape: engine.current_live_shape(),
            editing_text_id: engine.editing_text.as_ref().map(|e| e.1),
            assets_dir: Some(engine.workspace.doc_dir(doc_id).join("assets")),
        };
        engine.render_worker.submit(job)
    })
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
    ffi_guard_readonly!("minote_poll_rendered_frame", std::ptr::null(), {
        if handle.is_null() {
            return std::ptr::null();
        }
        // SAFETY: Caller passes valid handle and output pointers.
        let engine = unsafe { &mut *handle };
        let Some((width, height, generation, anchor)) = engine
            .render_worker
            .take_ready_and_swap(&mut engine.frame_buffer)
        else {
            return std::ptr::null();
        };
        engine.last_rendered_anchor = anchor.map(|a| {
            (
                a.page_index,
                a.origin_x,
                a.origin_y,
                a.scale,
                a.overscan_x,
                a.overscan_y,
            )
        });
        // SAFETY: Output pointers checked/assumed valid from FFI caller.
        unsafe {
            if !out_w.is_null() {
                *out_w = width;
            }
            if !out_h.is_null() {
                *out_h = height;
            }
            if !out_len.is_null() {
                *out_len = engine.frame_buffer.len();
            }
            if !out_gen.is_null() {
                *out_gen = generation;
            }
        }
        engine.frame_buffer.as_ptr()
    })
}

/// Returns the anchor page screen transform captured when the latest polled frame was queued.
///
/// # Safety
/// `handle` must be valid, and non-null out pointers must point to writable memory.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn minote_get_rendered_frame_anchor(
    handle: *mut MiNoteEngineHandle,
    out_page: *mut u32,
    out_ox: *mut f32,
    out_oy: *mut f32,
    out_scale: *mut f32,
    out_overscan_x: *mut f32,
    out_overscan_y: *mut f32,
) -> i32 {
    ffi_guard_readonly!("minote_get_rendered_frame_anchor", 0, {
        if handle.is_null() {
            return 0;
        }
        // SAFETY: Caller passes valid handle.
        let engine = unsafe { &*handle };
        let Some((page, ox, oy, scale, ov_x, ov_y)) = engine.last_rendered_anchor else {
            return 0;
        };
        // SAFETY: Output pointers checked for null before writing.
        unsafe {
            if !out_page.is_null() {
                *out_page = page;
            }
            if !out_ox.is_null() {
                *out_ox = ox;
            }
            if !out_oy.is_null() {
                *out_oy = oy;
            }
            if !out_scale.is_null() {
                *out_scale = scale;
            }
            if !out_overscan_x.is_null() {
                *out_overscan_x = ov_x;
            }
            if !out_overscan_y.is_null() {
                *out_overscan_y = ov_y;
            }
        }
        1
    })
}

/// Returns the current logical screen transform `(origin_x, origin_y, scale)` of `page_index`.
///
/// # Safety
/// `handle` must be valid, and non-null out pointers must point to writable memory.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn minote_get_page_screen_xform(
    handle: *mut MiNoteEngineHandle,
    page_index: u32,
    out_ox: *mut f32,
    out_oy: *mut f32,
    out_scale: *mut f32,
) -> i32 {
    ffi_guard_readonly!("minote_get_page_screen_xform", 0, {
        if handle.is_null() {
            return 0;
        }
        // SAFETY: Caller passes valid handle.
        let engine = unsafe { &mut *handle };
        let Some(doc_id) = engine.active_doc_id else {
            return 0;
        };
        let Some(s) = engine.sessions.get_mut(&doc_id) else {
            return 0;
        };
        let placements = s.viewport.layout_pages(&s.doc.pages);
        let Some(found) = placements.iter().find(|p| p.page_index == page_index as usize) else {
            return 0;
        };
        // SAFETY: Output pointers checked for null before writing.
        unsafe {
            if !out_ox.is_null() {
                *out_ox = found.xform.origin_x;
            }
            if !out_oy.is_null() {
                *out_oy = found.xform.origin_y;
            }
            if !out_scale.is_null() {
                *out_scale = found.xform.scale;
            }
        }
        1
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ffi_guard_readonly_and_mut_poison_behavior() {
        const { assert!(cfg!(panic = "unwind"), "FFI guards require panic = unwind"); }

        reset_engine_poisoned_for_test();
        assert!(!is_engine_poisoned());

        let ro_val = ffi_guard_readonly!("test_ro", -1_i32, {
            panic!("readonly boom");
        });
        assert_eq!(ro_val, -1);
        assert!(
            !is_engine_poisoned(),
            "readonly panic must not poison the engine"
        );

        let mut called_after_poison = false;
        let mut_val = ffi_guard_mut!("test_mut", -2_i32, {
            panic!("mut boom");
        });
        assert_eq!(mut_val, -2);
        assert!(
            is_engine_poisoned(),
            "mut panic must poison the engine"
        );

        let blocked = ffi_guard_mut!("test_mut_after", -3_i32, {
            called_after_poison = true;
            42
        });
        assert_eq!(blocked, -3);
        assert!(!called_after_poison, "subsequent mut calls must be blocked");

        reset_engine_poisoned_for_test();
    }

    #[test]
    fn resolve_pen_timestamp_preserves_burst_deltas() {
        let mut anchor = None;
        let t0 = resolve_pen_timestamp_us(&mut anchor, 1_000, 100_000);
        let t1 = resolve_pen_timestamp_us(&mut anchor, 5_000, 100_000);
        let t2 = resolve_pen_timestamp_us(&mut anchor, 9_000, 100_000);
        let t3 = resolve_pen_timestamp_us(&mut anchor, 13_000, 100_000);
        assert_eq!([t0, t1, t2, t3], [100_000, 104_000, 108_000, 112_000]);
    }

    #[test]
    fn resolve_pen_timestamp_handles_zero_backwards_pause_and_drift() {
        let mut anchor = None;
        assert_eq!(resolve_pen_timestamp_us(&mut anchor, 0, 50_000), 50_000);
        assert_eq!(anchor, None);

        assert_eq!(resolve_pen_timestamp_us(&mut anchor, 10_000, 100_000), 100_000);
        // Zero raw timestamp keeps monotonicity without corrupting anchor.
        assert_eq!(resolve_pen_timestamp_us(&mut anchor, 0, 95_000), 100_000);
        // Backwards raw timestamp re-anchors without going backwards.
        assert_eq!(resolve_pen_timestamp_us(&mut anchor, 8_000, 120_000), 120_000);
        // Gap > 5s re-anchors to current monotonic clock.
        assert_eq!(
            resolve_pen_timestamp_us(&mut anchor, 6_010_000, 6_120_000),
            6_120_000
        );
        // Clock drift > 250ms re-anchors to current monotonic clock.
        assert_eq!(
            resolve_pen_timestamp_us(&mut anchor, 6_020_000, 6_500_000),
            6_500_000
        );
    }

    #[test]
    fn ffi_pen_input_batch_null_and_empty_are_safe() {
        reset_engine_poisoned_for_test();
        let sample = FfiPenSample {
            kind_code: 1,
            pointer_kind: 1,
            x: 10.0,
            y: 20.0,
            pressure: 0.5,
            tilt_x: 0.0,
            tilt_y: 0.0,
            hover: 0,
            barrel: 0,
            eraser: 0,
            timestamp_us: 1_000,
        };
        // SAFETY: Testing explicit null/empty guards in `minote_pen_input_batch`.
        unsafe {
            assert_eq!(minote_pen_input_batch(std::ptr::null_mut(), &sample, 1), 0);
            assert_eq!(
                minote_pen_input_batch(std::ptr::null_mut(), std::ptr::null(), 0),
                0
            );
        }
        assert_eq!(std::mem::size_of::<FfiPenSample>(), 48);
        assert_eq!(std::mem::align_of::<FfiPenSample>(), 8);
    }
}
