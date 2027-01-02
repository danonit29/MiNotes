mod wintab;

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use crossbeam_channel::{Receiver, Sender, unbounded};
use windows_sys::Win32::Foundation::{FreeLibrary, HWND, LPARAM, LRESULT, POINT, WPARAM};
use windows_sys::Win32::Graphics::Gdi::ScreenToClient;
use windows_sys::Win32::System::LibraryLoader::{LOAD_LIBRARY_SEARCH_SYSTEM32, LoadLibraryExW};
use windows_sys::Win32::UI::HiDpi::GetDpiForWindow;
use windows_sys::Win32::UI::Input::Pointer::{
    GetPointerPenInfoHistory, GetPointerType, POINTER_PEN_INFO,
};
use windows_sys::Win32::UI::Shell::{DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    PT_PEN, WM_ACTIVATE, WM_DESTROY, WM_KILLFOCUS, WM_NCDESTROY, WM_POINTERDOWN, WM_POINTERUP,
    WM_POINTERUPDATE, WM_SETFOCUS,
};

use minote_core::{PenBackendMode, PenSample, PointerKind, ScreenPoint, monotonic_us};

use self::wintab::{WT_PACKET, WinTabContext, decode_orientation};
use crate::{PenEvent, PenInputProvider, PlatformCapabilities};

const PEN_FLAG_BARREL_BIT: u32 = 0x0001;
const PEN_FLAG_INVERTED_BIT: u32 = 0x0002;
const PEN_FLAG_ERASER_BIT: u32 = 0x0004;
const POINTER_FLAG_INCONTACT_BIT: u32 = 0x0000_0004;
const WINTAB_BTN_BARREL_BIT: u32 = 0x0002;

#[derive(Clone, Copy)]
struct CanvasRect {
    x: f32,
    y: f32,
    w: f32,
    h: f32,
}

struct HookState {
    hwnd: isize,
    tx: Sender<PenEvent>,
    wake: Arc<dyn Fn() + Send + Sync>,
    mode: Mutex<PenBackendMode>,
    wintab_active: AtomicBool,
    wintab: Mutex<Option<WinTabContext>>,
    canvas_rect: Mutex<CanvasRect>,
    down_active: Mutex<bool>,
    last_batch_us: Mutex<u64>,
}

impl HookState {
    fn deactivate_wintab(&self) {
        self.wintab_active.store(false, Ordering::Release);
        let ctx = self.wintab.lock().ok().and_then(|mut g| g.take());
        drop(ctx);
        if let Ok(mut d) = self.down_active.lock() {
            *d = false;
        }
        if let Ok(mut g) = self.last_batch_us.lock() {
            *g = 0;
        }
    }

    fn apply_backend_mode(&self, mode: PenBackendMode) {
        if let Ok(mut guard) = self.mode.lock() {
            *guard = mode;
        }
        match mode {
            PenBackendMode::WinTab => {
                let already_open = self.wintab.lock().map(|g| g.is_some()).unwrap_or(false);
                if already_open {
                    self.wintab_active.store(true, Ordering::Release);
                    if let Ok(g) = self.wintab.lock()
                        && let Some(ctx) = g.as_ref()
                    {
                        ctx.set_enabled(true);
                    }
                    return;
                }
                match WinTabContext::open(self.hwnd) {
                    Some(ctx) => {
                        if let Ok(mut g) = self.wintab.lock() {
                            *g = Some(ctx);
                        }
                        self.wintab_active.store(true, Ordering::Release);
                        if let Ok(g) = self.wintab.lock()
                            && let Some(ctx) = g.as_ref()
                        {
                            ctx.set_enabled(true);
                        }
                        log::info!("WinTab WT_PACKET context opened successfully");
                    }
                    None => {
                        self.wintab_active.store(false, Ordering::Release);
                        log::warn!("WinTab WTOpenW unavailable; falling back to Windows Ink");
                    }
                }
            }
            PenBackendMode::WindowsInk | PenBackendMode::Auto => {
                self.deactivate_wintab();
            }
        }
    }
}

pub fn probe_capabilities() -> PlatformCapabilities {
    PlatformCapabilities {
        windows_ink_available: true,
        wintab_driver_detected: detect_wintab_dll(),
    }
}

pub struct Win32PenProvider {
    rx: Receiver<PenEvent>,
    state: Arc<HookState>,
    wintab_detected: bool,
}

impl Drop for Win32PenProvider {
    fn drop(&mut self) {
        self.state.deactivate_wintab();
    }
}

impl Win32PenProvider {
    #[allow(unsafe_code)]
    pub fn attach_hwnd(hwnd_raw: isize, wake_cb: impl Fn() + Send + Sync + 'static) -> Self {
        let (tx, rx) = unbounded();
        let wintab_detected = crate::detect_platform_capabilities().wintab_driver_detected;
        let state = Arc::new(HookState {
            hwnd: hwnd_raw,
            tx,
            wake: Arc::new(wake_cb),
            mode: Mutex::new(PenBackendMode::Auto),
            wintab_active: AtomicBool::new(false),
            wintab: Mutex::new(None),
            canvas_rect: Mutex::new(CanvasRect {
                x: 0.0,
                y: 0.0,
                w: 0.0,
                h: 0.0,
            }),
            down_active: Mutex::new(false),
            last_batch_us: Mutex::new(0),
        });

        if hwnd_raw != 0 {
            let hwnd = hwnd_raw as HWND;
            let raw_ptr = Arc::into_raw(state.clone()) as usize;
            // SAFETY: `hwnd` is a valid top-level window handle passed from the host runner;
            // `raw_ptr` is an Arc<HookState> leaked for the subclass lifetime and reclaimed on WM_NCDESTROY.
            let ok = unsafe { SetWindowSubclass(hwnd, Some(pen_subclass_proc), 0x4D49_4E54, raw_ptr) };
            if ok == 0 {
                // SAFETY: Reclaim Arc if subclass installation failed.
                let _ = unsafe { Arc::from_raw(raw_ptr as *const HookState) };
                log::warn!("Failed to install Win32 WM_POINTER subclass hook");
            }
        }

        Self {
            rx,
            state,
            wintab_detected,
        }
    }
}

impl PenInputProvider for Win32PenProvider {
    fn capabilities(&self) -> PlatformCapabilities {
        PlatformCapabilities {
            windows_ink_available: true,
            wintab_driver_detected: self.wintab_detected,
        }
    }

    fn drain_events(&self, out: &mut Vec<PenEvent>) {
        out.extend(self.rx.try_iter());
    }

    fn set_backend_mode(&self, mode: PenBackendMode) {
        self.state.apply_backend_mode(mode);
    }

    fn set_canvas_bounds(&self, x: f32, y: f32, w: f32, h: f32) {
        if let Ok(mut guard) = self.state.canvas_rect.lock() {
            *guard = CanvasRect { x, y, w, h };
        }
    }
}

#[allow(unsafe_code)]
fn detect_wintab_dll() -> bool {
    let mut wide: Vec<u16> = "Wintab32.dll".encode_utf16().collect();
    wide.push(0);
    // SAFETY: Null-terminated UTF-16 DLL name passed to LoadLibraryExW with
    // LOAD_LIBRARY_SEARCH_SYSTEM32 (0x0000_0800) to avoid DLL search-order hijacking (CWE-427);
    // hfile must be null per Win32 docs. Returned handle is immediately freed if non-null.
    let hmod = unsafe {
        LoadLibraryExW(
            wide.as_ptr(),
            std::ptr::null_mut(),
            LOAD_LIBRARY_SEARCH_SYSTEM32,
        )
    };
    if !hmod.is_null() {
        // SAFETY: Valid module handle returned by LoadLibraryExW.
        unsafe { FreeLibrary(hmod) };
        true
    } else {
        false
    }
}

fn loword_u32(w: WPARAM) -> u32 {
    (w & 0xFFFF) as u32
}

#[allow(unsafe_code)]
fn handle_wintab_packet(hwnd: HWND, state: &HookState) {
    let mut packets = Vec::new();
    let pressure_fn = if let Ok(g) = state.wintab.lock() {
        let Some(ctx) = g.as_ref() else {
            return;
        };
        ctx.drain_packets(&mut packets);
        packets
            .iter()
            .map(|p| ctx.normalize_pressure(p.pk_normal_pressure))
            .collect::<Vec<f32>>()
    } else {
        return;
    };
    if packets.is_empty() {
        return;
    }

    let rect = state
        .canvas_rect
        .lock()
        .map(|r| *r)
        .unwrap_or(CanvasRect {
            x: 0.0,
            y: 0.0,
            w: 0.0,
            h: 0.0,
        });
    if rect.w <= 1.0 || rect.h <= 1.0 {
        return;
    }

    // SAFETY: `hwnd` is valid in active window message handler.
    let dpi = unsafe { GetDpiForWindow(hwnd) }.max(96) as f32;
    let dpi_scale = dpi / 96.0;
    let now_us = monotonic_us();
    let mut pushed_any = false;

    let total = packets.len();
    for (idx, (pkt, pressure)) in packets.into_iter().zip(pressure_fn).enumerate() {
        let mut pt = POINT {
            x: pkt.pk_x,
            y: pkt.pk_y,
        };
        // SAFETY: `pt` is a valid stack POINT and `hwnd` is a valid window handle.
        unsafe { ScreenToClient(hwnd, &mut pt) };
        let lx = pt.x as f32 / dpi_scale;
        let ly = pt.y as f32 / dpi_scale;
        let in_canvas =
            lx >= rect.x && ly >= rect.y && lx <= rect.x + rect.w && ly <= rect.y + rect.h;
        let was_down = state.down_active.lock().map(|d| *d).unwrap_or(false);
        let in_contact = pressure > 0.002;
        if !in_canvas && !was_down {
            continue;
        }

        let (tilt_x, tilt_y, eraser_inverted) = decode_orientation(pkt.pk_orientation);
        let sample = PenSample {
            pos: ScreenPoint {
                x: lx - rect.x,
                y: ly - rect.y,
            },
            pressure,
            tilt_x,
            tilt_y,
            hover: !in_contact,
            barrel_pressed: (pkt.pk_buttons & WINTAB_BTN_BARREL_BIT) != 0,
            eraser_inverted,
            kind: PointerKind::Pen,
            timestamp_us: now_us.saturating_sub((total.saturating_sub(1 + idx) as u64) * 100),
        };

        let event = match (was_down, in_contact) {
            (false, true) => {
                if let Ok(mut d) = state.down_active.lock() {
                    *d = true;
                }
                PenEvent::Down(sample)
            }
            (true, true) => PenEvent::Move(sample),
            (true, false) => {
                if let Ok(mut d) = state.down_active.lock() {
                    *d = false;
                }
                PenEvent::Up(sample)
            }
            (false, false) => PenEvent::Hover(sample),
        };
        let _ = state.tx.send(event);
        pushed_any = true;
    }

    if pushed_any {
        (state.wake)();
    }
}

#[allow(unsafe_code)]
unsafe extern "system" fn pen_subclass_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    subclass_id: usize,
    ref_data: usize,
) -> LRESULT {
    if ref_data == 0 {
        // SAFETY: Standard fallback to next subclass handler when ref_data is null.
        return unsafe { DefSubclassProc(hwnd, msg, wparam, lparam) };
    }

    if msg == WM_DESTROY {
        // SAFETY: Close WinTab HCTX while HWND is still valid.
        let state = unsafe { &*(ref_data as *const HookState) };
        state.deactivate_wintab();
        // SAFETY: Forward WM_DESTROY to next subclass handler.
        return unsafe { DefSubclassProc(hwnd, msg, wparam, lparam) };
    }

    if msg == WM_NCDESTROY {
        // SAFETY: Reclaim HookState Arc once when the window is destroyed and detach subclass.
        unsafe {
            let _ = RemoveWindowSubclass(hwnd, Some(pen_subclass_proc), subclass_id);
            let _ = Arc::from_raw(ref_data as *const HookState);
            return DefSubclassProc(hwnd, msg, wparam, lparam);
        }
    }

    if msg == WM_KILLFOCUS || (msg == WM_ACTIVATE && loword_u32(wparam) == 0) {
        // SAFETY: ref_data points to live HookState owned until WM_NCDESTROY.
        let state = unsafe { &*(ref_data as *const HookState) };
        if let Ok(mut d) = state.down_active.lock() {
            *d = false;
        }
        if let Ok(mut g) = state.last_batch_us.lock() {
            *g = 0;
        }
        if state.wintab_active.load(Ordering::Acquire)
            && let Ok(g) = state.wintab.lock()
            && let Some(ctx) = g.as_ref()
        {
            ctx.set_enabled(false);
        }
        // SAFETY: Forward activation/focus notifications to Flutter.
        return unsafe { DefSubclassProc(hwnd, msg, wparam, lparam) };
    }

    if msg == WM_SETFOCUS || (msg == WM_ACTIVATE && loword_u32(wparam) != 0) {
        // SAFETY: ref_data points to live HookState owned until WM_NCDESTROY.
        let state = unsafe { &*(ref_data as *const HookState) };
        if state.wintab_active.load(Ordering::Acquire)
            && let Ok(g) = state.wintab.lock()
            && let Some(ctx) = g.as_ref()
        {
            ctx.set_enabled(true);
        }
        // SAFETY: Forward activation/focus notifications to Flutter.
        return unsafe { DefSubclassProc(hwnd, msg, wparam, lparam) };
    }

    if msg == WT_PACKET {
        // SAFETY: ref_data points to live HookState owned until WM_NCDESTROY.
        let state = unsafe { &*(ref_data as *const HookState) };
        if state.wintab_active.load(Ordering::Acquire) {
            handle_wintab_packet(hwnd, state);
            return 0;
        }
        // SAFETY: Forward unhandled WT_PACKET.
        return unsafe { DefSubclassProc(hwnd, msg, wparam, lparam) };
    }

    if matches!(msg, WM_POINTERDOWN | WM_POINTERUPDATE | WM_POINTERUP) {
        // SAFETY: ref_data points to live HookState owned until WM_NCDESTROY.
        let state = unsafe { &*(ref_data as *const HookState) };
        // Prevent double events when WinTab WT_PACKET context is active.
        if state.wintab_active.load(Ordering::Acquire) {
            // SAFETY: Forward pointer messages to Flutter without duplicating into state.tx.
            return unsafe { DefSubclassProc(hwnd, msg, wparam, lparam) };
        }
        let pointer_id = loword_u32(wparam);
        let mut ptype = 0_i32;
        // SAFETY: Valid pointer to stack i32 passed to GetPointerType.
        if unsafe { GetPointerType(pointer_id, &mut ptype) } != 0 && ptype == PT_PEN {
            let rect = state
                .canvas_rect
                .lock()
                .map(|r| *r)
                .unwrap_or(CanvasRect {
                    x: 0.0,
                    y: 0.0,
                    w: 0.0,
                    h: 0.0,
                });
            if rect.w > 1.0 && rect.h > 1.0 {
                if msg == WM_POINTERDOWN {
                    if let Ok(mut d) = state.down_active.lock() {
                        *d = true;
                    }
                    if let Ok(mut g) = state.last_batch_us.lock() {
                        *g = monotonic_us();
                    }
                } else if msg == WM_POINTERUP {
                    if let Ok(mut d) = state.down_active.lock() {
                        *d = false;
                    }
                } else if msg == WM_POINTERUPDATE {
                    let mut count = 16_u32;
                    let mut history: [POINTER_PEN_INFO; 16] =
                        // SAFETY: POINTER_PEN_INFO is a plain C-repr POD struct valid when zeroed.
                        unsafe { std::mem::zeroed() };
                    // SAFETY: `history` has capacity `count` (16).
                    let ok = unsafe {
                        GetPointerPenInfoHistory(pointer_id, &mut count, history.as_mut_ptr())
                    };
                    if ok != 0 && count > 1 {
                        // SAFETY: `hwnd` is valid in active window message handler.
                        let dpi = unsafe { GetDpiForWindow(hwnd) }.max(96) as f32;
                        let dpi_scale = dpi / 96.0;
                        let now_us = monotonic_us();
                        let prev_us = state.last_batch_us.lock().map(|g| *g).unwrap_or(0);
                        let prev_end_us = prev_us.min(now_us);
                        let cnt = count as usize;
                        let newest_pc = history[0].pointerInfo.PerformanceCount;
                        let oldest_pc = history[cnt - 1].pointerInfo.PerformanceCount;
                        let span_pc = newest_pc.saturating_sub(oldest_pc);
                        let use_batch_span = prev_end_us > 0
                            && now_us > prev_end_us
                            && (now_us - prev_end_us) <= 50_000
                            && span_pc > 0;

                        // Windows returns history newest-first; index 0 goes to Flutter immediately.
                        // Buffer only the coalesced intermediate points `1..cnt` oldest-first.
                        let mut pushed_any = false;
                        for i in (1..cnt).rev() {
                            let info = &history[i];
                            let in_contact =
                                (info.pointerInfo.pointerFlags & POINTER_FLAG_INCONTACT_BIT) != 0;
                            if !in_contact {
                                continue;
                            }
                            let mut pt = POINT {
                                x: info.pointerInfo.ptPixelLocation.x,
                                y: info.pointerInfo.ptPixelLocation.y,
                            };
                            // SAFETY: `pt` is valid stack POINT and `hwnd` is valid window handle.
                            unsafe { ScreenToClient(hwnd, &mut pt) };
                            let lx = pt.x as f32 / dpi_scale;
                            let ly = pt.y as f32 / dpi_scale;

                            let was_down = state.down_active.lock().map(|d| *d).unwrap_or(false);
                            let in_canvas = lx >= rect.x
                                && ly >= rect.y
                                && lx <= rect.x + rect.w
                                && ly <= rect.y + rect.h;
                            if !in_canvas && !was_down {
                                continue;
                            }

                            let ts_us = if use_batch_span {
                                let rel = info
                                    .pointerInfo
                                    .PerformanceCount
                                    .saturating_sub(oldest_pc);
                                prev_end_us + (now_us - prev_end_us).saturating_mul(rel) / span_pc
                            } else {
                                now_us.saturating_sub((i as u64) * 4167)
                            }
                            .min(now_us.saturating_sub(100));

                            let sample = PenSample {
                                pos: ScreenPoint {
                                    x: lx - rect.x,
                                    y: ly - rect.y,
                                },
                                pressure: (info.pressure as f32 / 1024.0).clamp(0.0, 1.0),
                                tilt_x: (info.tiltX as f32 / 90.0).clamp(-1.0, 1.0),
                                tilt_y: (info.tiltY as f32 / 90.0).clamp(-1.0, 1.0),
                                hover: false,
                                barrel_pressed: (info.penFlags & PEN_FLAG_BARREL_BIT) != 0,
                                eraser_inverted: (info.penFlags
                                    & (PEN_FLAG_INVERTED_BIT | PEN_FLAG_ERASER_BIT))
                                    != 0,
                                kind: PointerKind::Pen,
                                timestamp_us: ts_us,
                            };
                            let _ = state.tx.send(PenEvent::Move(sample));
                            pushed_any = true;
                        }

                        if pushed_any && let Ok(mut g) = state.last_batch_us.lock() {
                            *g = now_us;
                        }
                        if pushed_any {
                            (state.wake)();
                        }
                    }
                }
            }
        }
    }

    // SAFETY: Always forward pointer messages to Flutter for zero-latency handling.
    unsafe { DefSubclassProc(hwnd, msg, wparam, lparam) }
}
