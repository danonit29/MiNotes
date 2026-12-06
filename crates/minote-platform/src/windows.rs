#![allow(unsafe_code)]

use std::sync::{Arc, Mutex};

use crossbeam_channel::{Receiver, Sender, unbounded};
use windows_sys::Win32::Foundation::{FreeLibrary, HWND, LPARAM, LRESULT, POINT, WPARAM};
use windows_sys::Win32::Graphics::Gdi::ScreenToClient;
use windows_sys::Win32::System::LibraryLoader::LoadLibraryW;
use windows_sys::Win32::UI::HiDpi::GetDpiForWindow;
use windows_sys::Win32::UI::Input::Pointer::{
    GetPointerPenInfoHistory, GetPointerType, POINTER_PEN_INFO,
};
use windows_sys::Win32::UI::Shell::{DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    PT_PEN, WM_NCDESTROY, WM_POINTERDOWN, WM_POINTERENTER, WM_POINTERLEAVE, WM_POINTERUP,
    WM_POINTERUPDATE,
};

use minote_core::{PenBackendMode, PenSample, PointerKind, ScreenPoint};

use crate::{PenEvent, PenInputProvider, PlatformCapabilities};

const PEN_FLAG_BARREL_BIT: u32 = 0x0001;
const PEN_FLAG_INVERTED_BIT: u32 = 0x0002;
const PEN_FLAG_ERASER_BIT: u32 = 0x0004;
const POINTER_FLAG_INCONTACT_BIT: u32 = 0x0000_0004;

#[derive(Clone, Copy)]
struct CanvasRect {
    x: f32,
    y: f32,
    w: f32,
    h: f32,
}

struct HookState {
    tx: Sender<PenEvent>,
    wake: Arc<dyn Fn() + Send + Sync>,
    mode: Mutex<PenBackendMode>,
    canvas_rect: Mutex<CanvasRect>,
    down_active: Mutex<bool>,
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

impl Win32PenProvider {
    pub fn attach_hwnd(hwnd_raw: isize, wake_cb: impl Fn() + Send + Sync + 'static) -> Self {
        let (tx, rx) = unbounded();
        let wintab_detected = detect_wintab_dll();
        let state = Arc::new(HookState {
            tx,
            wake: Arc::new(wake_cb),
            mode: Mutex::new(PenBackendMode::Auto),
            canvas_rect: Mutex::new(CanvasRect {
                x: 0.0,
                y: 0.0,
                w: 0.0,
                h: 0.0,
            }),
            down_active: Mutex::new(false),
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

    fn receiver(&self) -> &Receiver<PenEvent> {
        &self.rx
    }

    fn set_backend_mode(&self, mode: PenBackendMode) {
        if let Ok(mut guard) = self.state.mode.lock() {
            *guard = mode;
        }
    }

    fn set_canvas_bounds(&self, x: f32, y: f32, w: f32, h: f32) {
        if let Ok(mut guard) = self.state.canvas_rect.lock() {
            *guard = CanvasRect { x, y, w, h };
        }
    }
}

fn detect_wintab_dll() -> bool {
    let mut wide: Vec<u16> = "Wintab32.dll".encode_utf16().collect();
    wide.push(0);
    // SAFETY: Null-terminated UTF-16 DLL name passed to LoadLibraryW and immediately freed if loaded.
    let hmod = unsafe { LoadLibraryW(wide.as_ptr()) };
    if !hmod.is_null() {
        // SAFETY: Valid module handle returned by LoadLibraryW.
        unsafe { FreeLibrary(hmod) };
        true
    } else {
        false
    }
}

fn loword_u32(w: WPARAM) -> u32 {
    (w & 0xFFFF) as u32
}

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

    if msg == WM_NCDESTROY {
        // SAFETY: Reclaim HookState Arc once when the window is destroyed and detach subclass.
        unsafe {
            let _ = RemoveWindowSubclass(hwnd, Some(pen_subclass_proc), subclass_id);
            let _ = Arc::from_raw(ref_data as *const HookState);
            return DefSubclassProc(hwnd, msg, wparam, lparam);
        }
    }

    if matches!(
        msg,
        WM_POINTERDOWN | WM_POINTERUPDATE | WM_POINTERUP | WM_POINTERENTER | WM_POINTERLEAVE
    ) {
        // SAFETY: ref_data points to live HookState owned until WM_NCDESTROY.
        let state = unsafe { &*(ref_data as *const HookState) };
        let pointer_id = loword_u32(wparam);
        let mut ptype = 0_i32;
        // SAFETY: Valid pointer to stack i32 passed to GetPointerType.
        if unsafe { GetPointerType(pointer_id, &mut ptype) } != 0 && ptype == PT_PEN {
            if msg == WM_POINTERLEAVE {
                if let Ok(mut d) = state.down_active.lock() {
                    *d = false;
                }
                let _ = state.tx.send(PenEvent::Leave);
                (state.wake)();
                return 0;
            }

            let mut count = 16_u32;
            let mut history: [POINTER_PEN_INFO; 16] =
                // SAFETY: POINTER_PEN_INFO is a plain C-repr POD struct valid when zeroed.
                unsafe { std::mem::zeroed() };
            // SAFETY: `history` has capacity `count` (16).
            let ok = unsafe { GetPointerPenInfoHistory(pointer_id, &mut count, history.as_mut_ptr()) };
            if ok != 0 && count > 0 {
                // SAFETY: `hwnd` is valid in active window message handler.
                let dpi = unsafe { GetDpiForWindow(hwnd) }.max(96) as f32;
                let dpi_scale = dpi / 96.0;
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

                let mut captured_any = false;
                // Windows returns history newest-first; iterate oldest-first
                for i in (0..count as usize).rev() {
                    let info = &history[i];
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
                    captured_any = true;

                    let in_contact = (info.pointerInfo.pointerFlags & POINTER_FLAG_INCONTACT_BIT) != 0;
                    let sample = PenSample {
                        pos: ScreenPoint {
                            x: lx - rect.x,
                            y: ly - rect.y,
                        },
                        pressure: (info.pressure as f32 / 1024.0).clamp(0.0, 1.0),
                        tilt_x: (info.tiltX as f32 / 90.0).clamp(-1.0, 1.0),
                        tilt_y: (info.tiltY as f32 / 90.0).clamp(-1.0, 1.0),
                        hover: !in_contact,
                        barrel_pressed: (info.penFlags & PEN_FLAG_BARREL_BIT) != 0,
                        eraser_inverted: (info.penFlags & (PEN_FLAG_INVERTED_BIT | PEN_FLAG_ERASER_BIT))
                            != 0,
                        kind: PointerKind::Pen,
                        timestamp_us: info.pointerInfo.PerformanceCount,
                    };

                    let ev = match msg {
                        WM_POINTERDOWN => {
                            if let Ok(mut d) = state.down_active.lock() {
                                *d = true;
                            }
                            PenEvent::Down(sample)
                        }
                        WM_POINTERUP => {
                            if let Ok(mut d) = state.down_active.lock() {
                                *d = false;
                            }
                            PenEvent::Up(sample)
                        }
                        WM_POINTERUPDATE if in_contact => PenEvent::Move(sample),
                        _ => PenEvent::Hover(sample),
                    };
                    let _ = state.tx.send(ev);
                }

                if captured_any {
                    (state.wake)();
                    return 0;
                }
            }
        }
    }

    // SAFETY: Forward unhandled messages to next subclass handler.
    unsafe { DefSubclassProc(hwnd, msg, wparam, lparam) }
}
