//! Thin C-ABI FFI bridge forwarding calls from Flutter Desktop & Android to `minote-app`.
#![allow(unsafe_code)]

use std::ffi::{CStr, CString, c_char};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};

use minote_app::{MiNoteApp, PenInputPacket};
use minote_platform::detect_platform_capabilities;
#[cfg(target_os = "windows")]
use minote_platform::windows::Win32PenProvider;

#[cfg(not(target_os = "android"))]
mod rfd_dialog;

pub type MiNoteEngineHandle = MiNoteApp;

static TUVOOO_ENGINE_POISONED: AtomicBool = AtomicBool::new(false);

fn is_engine_poisoned() -> bool {
    TUVOOO_ENGINE_POISONED.load(Ordering::Acquire)
}

#[cfg(test)]
fn reset_engine_poisoned_for_test() {
    TUVOOO_ENGINE_POISONED.store(false, Ordering::Release);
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

fn try_emergency_dump_marker(handle: *mut MiNoteEngineHandle, reason: &str) {
    let _ = catch_unwind(AssertUnwindSafe(|| {
        if handle.is_null() {
            return;
        }
        // SAFETY: Caller only passes the live handle pointer just panicked on inside the same FFI call.
        let app = unsafe { &*handle };
        app.emergency_dump_marker(reason);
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
            TUVOOO_ENGINE_POISONED.store(true, Ordering::Release);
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

impl From<FfiPenSample> for PenInputPacket {
    fn from(s: FfiPenSample) -> Self {
        Self {
            kind_code: s.kind_code,
            pointer_kind: s.pointer_kind,
            x: s.x,
            y: s.y,
            pressure: s.pressure,
            tilt_x: s.tilt_x,
            tilt_y: s.tilt_y,
            hover: s.hover != 0,
            barrel: s.barrel != 0,
            eraser: s.eraser != 0,
            timestamp_us: s.timestamp_us,
        }
    }
}

const MAX_PEN_BATCH_LEN: usize = 4096;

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

        match MiNoteApp::new(dir) {
            Ok(mut app) => {
                app.set_platform_capabilities(detect_platform_capabilities());
                #[cfg(not(target_os = "android"))]
                app.set_file_dialog(Box::new(rfd_dialog::RfdFileDialog));
                Box::into_raw(Box::new(app))
            }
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
            let app = unsafe { Box::from_raw(handle) };
            if is_engine_poisoned() {
                log::warn!("minote_engine_free: skipping save_all_open because ENGINE_POISONED");
            } else {
                app.save_all_open();
            }
        }
    })
}

/// # Safety
/// `ptr` must be null or a string pointer returned by `minote_dispatch_json` / `minote_get_hud_json`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn minote_free_string(ptr: *mut c_char) {
    ffi_guard_readonly!("minote_free_string", (), {
        if !ptr.is_null() {
            // SAFETY: String was created by CString::into_raw.
            let _ = unsafe { CString::from_raw(ptr) };
        }
    })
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
            let app = unsafe { &mut *handle };
            let raw_owned = if cmd_json.is_null() {
                None
            } else {
                // SAFETY: Null-terminated UTF-8 JSON command string.
                Some(unsafe { CStr::from_ptr(cmd_json) }.to_string_lossy().into_owned())
            };
            let out = app.dispatch_command_json(raw_owned.as_deref(), is_engine_poisoned());
            CString::new(out)
                .map(CString::into_raw)
                .unwrap_or(std::ptr::null_mut())
        },
    )
}

/// # Safety
/// `handle` must be a valid live engine pointer and `pointer_kind` must be a valid pointer code.
#[unsafe(no_mangle)]
#[allow(clippy::too_many_arguments)]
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
        let app = unsafe { &mut *handle };
        let packet = PenInputPacket {
            kind_code,
            pointer_kind,
            x,
            y,
            pressure,
            tilt_x,
            tilt_y,
            hover: hover != 0,
            barrel: barrel != 0,
            eraser: eraser != 0,
            timestamp_us,
        };
        i32::from(app.apply_pen_packet(packet))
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
        let app = unsafe { &mut *handle };
        // SAFETY: Null and zero-length checked above; `safe_count <= count`.
        let slice = unsafe { std::slice::from_raw_parts(samples, safe_count) };
        let packets: Vec<PenInputPacket> = slice.iter().copied().map(PenInputPacket::from).collect();
        i32::from(app.apply_pen_batch(&packets))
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
        let app = unsafe { &mut *handle };
        i32::from(app.scroll(dx, dy, ctrl, x, y))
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
        let app = unsafe { &mut *handle };
        i32::from(app.resize_canvas(w, h))
    })
}

/// # Safety
/// `handle` must be a valid live engine pointer returned by `minote_engine_new`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn minote_get_hud_json(handle: *mut MiNoteEngineHandle) -> *mut c_char {
    ffi_guard_readonly!("minote_get_hud_json", std::ptr::null_mut(), {
        if handle.is_null() {
            return std::ptr::null_mut();
        }
        // SAFETY: Caller passes a valid live handle.
        let app = unsafe { &*handle };
        CString::new(app.hud_json())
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
        let app = unsafe { &mut *handle };
        i32::from(app.poll_pdf_events())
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
        let app = unsafe { &mut *handle };
        let Some((frame_w, frame_h, bytes)) = app.render_frame_sync() else {
            return std::ptr::null();
        };
        // SAFETY: Output pointers checked for null before writing.
        unsafe {
            if !out_w.is_null() {
                *out_w = frame_w;
            }
            if !out_h.is_null() {
                *out_h = frame_h;
            }
            if !out_len.is_null() {
                *out_len = bytes.len();
            }
        }
        bytes.as_ptr()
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
        let app = unsafe { &mut *handle };
        let Some(bytes) = app.render_thumbnail_sync(page_index, w, h) else {
            return std::ptr::null();
        };
        // SAFETY: Output pointer checked for null before writing.
        unsafe {
            if !out_len.is_null() {
                *out_len = bytes.len();
            }
        }
        bytes.as_ptr()
    })
}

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
        let app = unsafe { &mut *handle };
        let pts = app.live_stroke_points();
        // SAFETY: Output pointer checked for null before writing.
        unsafe {
            if !out_len.is_null() {
                *out_len = pts.len();
            }
        }
        if pts.is_empty() {
            std::ptr::null()
        } else {
            pts.as_ptr()
        }
    })
}

/// Attaches the Win32 window handle once so `Win32PenProvider` captures 200-250Hz pen packets.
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
        let app = unsafe { &mut *handle };
        #[cfg(target_os = "windows")]
        if !app.has_pen_provider() {
            let provider = Win32PenProvider::attach_hwnd(hwnd, || {});
            app.attach_pen_provider(Box::new(provider));
        }
        #[cfg(not(target_os = "windows"))]
        let _ = app;
    })
}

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
        let app = unsafe { &*handle };
        app.set_canvas_bounds(x, y, w, h);
    })
}

/// # Safety
/// `handle` must be a valid live engine pointer.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn minote_poll_hw_pen(handle: *mut MiNoteEngineHandle) -> i32 {
    ffi_guard_mut!("minote_poll_hw_pen", 0, {
        if handle.is_null() {
            return 0;
        }
        // SAFETY: Caller passes valid handle pointer.
        let app = unsafe { &mut *handle };
        app.poll_hw_pen()
    })
}

/// # Safety
/// `handle` must be a valid live engine pointer.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn minote_request_render_async(handle: *mut MiNoteEngineHandle) -> u64 {
    ffi_guard_mut!("minote_request_render_async", 0, {
        if handle.is_null() {
            return 0;
        }
        // SAFETY: Caller passes valid handle pointer.
        let app = unsafe { &mut *handle };
        app.request_render_async()
    })
}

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
        let app = unsafe { &mut *handle };
        let Some((width, height, generation, bytes)) = app.poll_rendered_frame() else {
            return std::ptr::null();
        };
        // SAFETY: Output pointers checked for null before writing.
        unsafe {
            if !out_w.is_null() {
                *out_w = width;
            }
            if !out_h.is_null() {
                *out_h = height;
            }
            if !out_len.is_null() {
                *out_len = bytes.len();
            }
            if !out_gen.is_null() {
                *out_gen = generation;
            }
        }
        bytes.as_ptr()
    })
}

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
        let app = unsafe { &*handle };
        let Some((page, ox, oy, scale, ov_x, ov_y)) = app.rendered_frame_anchor() else {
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
        let app = unsafe { &mut *handle };
        let Some((ox, oy, scale)) = app.page_screen_xform(page_index) else {
            return 0;
        };
        // SAFETY: Output pointers checked for null before writing.
        unsafe {
            if !out_ox.is_null() {
                *out_ox = ox;
            }
            if !out_oy.is_null() {
                *out_oy = oy;
            }
            if !out_scale.is_null() {
                *out_scale = scale;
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
        assert!(is_engine_poisoned(), "mut panic must poison the engine");

        let blocked = ffi_guard_mut!("test_mut_after", -3_i32, {
            called_after_poison = true;
            42
        });
        assert_eq!(blocked, -3);
        assert!(!called_after_poison, "subsequent mut calls must be blocked");

        reset_engine_poisoned_for_test();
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
