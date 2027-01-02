//! Dynamic WinTab (`Wintab32.dll`) context loader and packet decoder.
//!
//! Zero external dependencies: resolves `WTInfoW`, `WTOpenW`, `WTClose`,
//! `WTPacketsGet`, `WTEnable`, and `WTOverlap` via `LoadLibraryExW` +
//! `GetProcAddress` using `LOAD_LIBRARY_SEARCH_SYSTEM32` (CWE-427 safe).

use std::ffi::c_void;

use windows_sys::Win32::Foundation::{FreeLibrary, HMODULE, HWND};
use windows_sys::Win32::System::LibraryLoader::{
    GetProcAddress, LOAD_LIBRARY_SEARCH_SYSTEM32, LoadLibraryExW,
};

pub const WT_PACKET: u32 = 0x7FF0;

const WTI_DEFSYSCTX: u32 = 4;
const WTI_DEVICES: u32 = 100;
const DVC_NPRESSURE: u32 = 15;

const CXO_SYSTEM: u32 = 0x0001;
const CXO_MESSAGES: u32 = 0x0004;

const PK_TIME: u32 = 0x0004;
const PK_BUTTONS: u32 = 0x0040;
const PK_X: u32 = 0x0080;
const PK_Y: u32 = 0x0100;
const PK_NORMAL_PRESSURE: u32 = 0x0400;
const PK_ORIENTATION: u32 = 0x1000;

const WINTAB_PKT_DATA: u32 =
    PK_TIME | PK_BUTTONS | PK_X | PK_Y | PK_NORMAL_PRESSURE | PK_ORIENTATION;

const MAX_DRAIN_BATCH: usize = 64;

type Hctx = *mut c_void;
type WtInfoWFn = unsafe extern "system" fn(w_category: u32, n_index: u32, lp_output: *mut c_void) -> u32;
type WtOpenWFn = unsafe extern "system" fn(h_wnd: HWND, lp_log_ctx: *mut LogContextW, f_enable: i32) -> Hctx;
type WtCloseFn = unsafe extern "system" fn(h_ctx: Hctx) -> i32;
type WtPacketsGetFn = unsafe extern "system" fn(h_ctx: Hctx, c_max_pkts: i32, lp_pkts: *mut c_void) -> i32;
type WtEnableFn = unsafe extern "system" fn(h_ctx: Hctx, f_enable: i32) -> i32;
type WtOverlapFn = unsafe extern "system" fn(h_ctx: Hctx, f_to_top: i32) -> i32;

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct Orientation {
    pub or_azimuth: i32,
    pub or_altitude: i32,
    pub or_twist: i32,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct Axis {
    ax_min: i32,
    ax_max: i32,
    ax_units: u32,
    ax_resolution: i32,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct LogContextW {
    lc_name: [u16; 40],
    lc_options: u32,
    lc_status: u32,
    lc_locks: u32,
    lc_msg_base: u32,
    lc_device: u32,
    lc_pkt_rate: u32,
    lc_pkt_data: u32,
    lc_pkt_mode: u32,
    lc_move_mask: u32,
    lc_btn_dn_mask: u32,
    lc_btn_up_mask: u32,
    lc_in_org_x: i32,
    lc_in_org_y: i32,
    lc_in_org_z: i32,
    lc_in_ext_x: i32,
    lc_in_ext_y: i32,
    lc_in_ext_z: i32,
    lc_out_org_x: i32,
    lc_out_org_y: i32,
    lc_out_org_z: i32,
    lc_out_ext_x: i32,
    lc_out_ext_y: i32,
    lc_out_ext_z: i32,
    lc_sens_x: i32,
    lc_sens_y: i32,
    lc_sens_z: i32,
    lc_sys_mode: i32,
    lc_sys_org_x: i32,
    lc_sys_org_y: i32,
    lc_sys_ext_x: i32,
    lc_sys_ext_y: i32,
    lc_sys_sens_x: i32,
    lc_sys_sens_y: i32,
}

impl Default for LogContextW {
    fn default() -> Self {
        // SAFETY: `LogContextW` is a plain C-repr POD struct valid when zero-initialized.
        #[allow(unsafe_code)]
        unsafe {
            std::mem::zeroed()
        }
    }
}

/// Packet layout MUST match the ascending bit order of `WINTAB_PKT_DATA`.
#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct WinTabPacket {
    pub pk_time: u32,
    pub pk_buttons: u32,
    pub pk_x: i32,
    pub pk_y: i32,
    pub pk_normal_pressure: u32,
    pub pk_orientation: Orientation,
}

// Compile-time ABI size guards against accidental struct drift.
const _: () = assert!(std::mem::size_of::<LogContextW>() == 212);
const _: () = assert!(std::mem::size_of::<Orientation>() == 12);
const _: () = assert!(std::mem::size_of::<Axis>() == 16);
const _: () = assert!(std::mem::size_of::<WinTabPacket>() == 32);

struct WinTabApi {
    hmod: HMODULE,
    wt_info: WtInfoWFn,
    wt_open: WtOpenWFn,
    wt_close: WtCloseFn,
    wt_packets_get: WtPacketsGetFn,
    wt_enable: Option<WtEnableFn>,
    wt_overlap: Option<WtOverlapFn>,
}

impl WinTabApi {
    #[allow(unsafe_code)]
    fn load() -> Option<Self> {
        let mut wide: Vec<u16> = "Wintab32.dll".encode_utf16().collect();
        wide.push(0);
        // SAFETY: Null-terminated UTF-16 DLL name passed with LOAD_LIBRARY_SEARCH_SYSTEM32
        // to avoid DLL search-order hijacking (CWE-427); hfile is null per Win32 docs.
        let hmod = unsafe {
            LoadLibraryExW(
                wide.as_ptr(),
                std::ptr::null_mut(),
                LOAD_LIBRARY_SEARCH_SYSTEM32,
            )
        };
        if hmod.is_null() {
            return None;
        }

        // Helper to resolve a required WinTab export.
        // SAFETY: `hmod` is a valid loaded module and `name` is null-terminated ASCII.
        let load_proc = |name: &[u8]| -> Option<unsafe extern "system" fn() -> isize> {
            unsafe { GetProcAddress(hmod, name.as_ptr()) }
        };

        let (Some(p_info), Some(p_open), Some(p_close), Some(p_get)) = (
            load_proc(b"WTInfoW\0"),
            load_proc(b"WTOpenW\0"),
            load_proc(b"WTClose\0"),
            load_proc(b"WTPacketsGet\0"),
        ) else {
            // SAFETY: Free module when required exports are missing.
            unsafe { FreeLibrary(hmod) };
            return None;
        };

        let p_enable = load_proc(b"WTEnable\0");
        let p_overlap = load_proc(b"WTOverlap\0");

        // SAFETY: All function pointer signatures match the official WinTab32 ABI (`extern "system"`).
        unsafe {
            Some(Self {
                hmod,
                wt_info: std::mem::transmute::<unsafe extern "system" fn() -> isize, WtInfoWFn>(p_info),
                wt_open: std::mem::transmute::<unsafe extern "system" fn() -> isize, WtOpenWFn>(p_open),
                wt_close: std::mem::transmute::<unsafe extern "system" fn() -> isize, WtCloseFn>(p_close),
                wt_packets_get: std::mem::transmute::<
                    unsafe extern "system" fn() -> isize,
                    WtPacketsGetFn,
                >(p_get),
                wt_enable: p_enable.map(|p| {
                    std::mem::transmute::<unsafe extern "system" fn() -> isize, WtEnableFn>(p)
                }),
                wt_overlap: p_overlap.map(|p| {
                    std::mem::transmute::<unsafe extern "system" fn() -> isize, WtOverlapFn>(p)
                }),
            })
        }
    }
}

pub struct WinTabContext {
    api: WinTabApi,
    hctx: Hctx,
    pressure_min: i32,
    pressure_max: i32,
}

// SAFETY: `WinTabContext` owns its `HMODULE` and `HCTX` exclusively behind a `Mutex`.
#[allow(unsafe_code)]
unsafe impl Send for WinTabContext {}

impl WinTabContext {
    #[allow(unsafe_code)]
    pub fn open(hwnd_raw: isize) -> Option<Self> {
        if hwnd_raw == 0 {
            return None;
        }
        let api = WinTabApi::load()?;
        let mut lc = LogContextW::default();

        // SAFETY: `lc` is a valid mutable `LogContextW` of exact size 212 bytes.
        let info_len = unsafe {
            (api.wt_info)(
                WTI_DEFSYSCTX,
                0,
                (&mut lc as *mut LogContextW).cast::<c_void>(),
            )
        };
        if info_len == 0 {
            // SAFETY: Free module on failed context query.
            unsafe { FreeLibrary(api.hmod) };
            return None;
        }

        let name: Vec<u16> = "MiNotes WinTab\0".encode_utf16().collect();
        let copy_len = name.len().min(lc.lc_name.len());
        lc.lc_name[..copy_len].copy_from_slice(&name[..copy_len]);
        lc.lc_options |= CXO_SYSTEM | CXO_MESSAGES;
        lc.lc_msg_base = WT_PACKET;
        lc.lc_pkt_data = WINTAB_PKT_DATA;
        lc.lc_pkt_mode = 0; // absolute coordinates & pressure
        lc.lc_move_mask = WINTAB_PKT_DATA;
        lc.lc_btn_dn_mask = lc.lc_btn_up_mask;

        // SAFETY: `hwnd_raw` is a valid window handle and `lc` is initialized by `WTInfoW`.
        let hctx = unsafe { (api.wt_open)(hwnd_raw as HWND, &mut lc, 1) };
        if hctx.is_null() {
            // SAFETY: Free module on failed WTOpenW.
            unsafe { FreeLibrary(api.hmod) };
            return None;
        }

        let mut axis = Axis::default();
        // SAFETY: `axis` is a valid mutable `Axis` struct for `DVC_NPRESSURE`.
        let axis_ok = unsafe {
            (api.wt_info)(
                WTI_DEVICES + lc.lc_device,
                DVC_NPRESSURE,
                (&mut axis as *mut Axis).cast::<c_void>(),
            )
        };
        let (pressure_min, pressure_max) = if axis_ok != 0 && axis.ax_max > axis.ax_min {
            (axis.ax_min, axis.ax_max)
        } else {
            (0, 1024)
        };

        Some(Self {
            api,
            hctx,
            pressure_min,
            pressure_max,
        })
    }

    #[allow(unsafe_code)]
    pub fn set_enabled(&self, enabled: bool) {
        if self.hctx.is_null() {
            return;
        }
        let flag = i32::from(enabled);
        if let Some(wt_enable) = self.api.wt_enable {
            // SAFETY: Valid active `HCTX`.
            unsafe { wt_enable(self.hctx, flag) };
        }
        if enabled && let Some(wt_overlap) = self.api.wt_overlap {
            // SAFETY: Bring active context to top when window gains focus.
            unsafe { wt_overlap(self.hctx, 1) };
        }
    }

    #[allow(unsafe_code)]
    pub fn drain_packets(&self, out: &mut Vec<WinTabPacket>) {
        if self.hctx.is_null() {
            return;
        }
        let mut buf = [WinTabPacket::default(); MAX_DRAIN_BATCH];
        loop {
            // SAFETY: `buf` has capacity `MAX_DRAIN_BATCH` matching `WinTabPacket` layout.
            let n = unsafe {
                (self.api.wt_packets_get)(
                    self.hctx,
                    MAX_DRAIN_BATCH as i32,
                    buf.as_mut_ptr().cast::<c_void>(),
                )
            };
            if n <= 0 {
                break;
            }
            let count = (n as usize).min(MAX_DRAIN_BATCH);
            out.extend_from_slice(&buf[..count]);
            if count < MAX_DRAIN_BATCH {
                break;
            }
        }
    }

    #[must_use]
    pub fn normalize_pressure(&self, raw: u32) -> f32 {
        normalize_pressure_range(raw as i32, self.pressure_min, self.pressure_max)
    }

    #[allow(unsafe_code)]
    pub fn close(&mut self) {
        if !self.hctx.is_null() {
            // SAFETY: Close context once while module is still loaded.
            unsafe { (self.api.wt_close)(self.hctx) };
            self.hctx = std::ptr::null_mut();
        }
        if !self.api.hmod.is_null() {
            // SAFETY: Free loaded module after `WTClose`.
            unsafe { FreeLibrary(self.api.hmod) };
            self.api.hmod = std::ptr::null_mut();
        }
    }
}

impl Drop for WinTabContext {
    fn drop(&mut self) {
        self.close();
    }
}

#[must_use]
pub(super) fn normalize_pressure_range(raw: i32, min: i32, max: i32) -> f32 {
    if max <= min {
        return (raw as f32 / 1024.0).clamp(0.0, 1.0);
    }
    ((raw - min) as f32 / (max - min) as f32).clamp(0.0, 1.0)
}

/// Converts WinTab orientation (azimuth & altitude in tenths of a degree)
/// into normalized `(tilt_x, tilt_y, inverted)` in `-1.0..=1.0`.
#[must_use]
pub(super) fn decode_orientation(or: Orientation) -> (f32, f32, bool) {
    let inverted = or.or_altitude < 0;
    let alt_deg = (or.or_altitude.abs() as f32) * 0.1;
    let tilt_mag = ((90.0 - alt_deg).clamp(0.0, 90.0)) / 90.0;
    let az_rad = ((or.or_azimuth as f32) * 0.1).to_radians();
    let tilt_x = (tilt_mag * az_rad.sin()).clamp(-1.0, 1.0);
    let tilt_y = (-tilt_mag * az_rad.cos()).clamp(-1.0, 1.0);
    (tilt_x, tilt_y, inverted)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wintab_abi_sizes_match_spec() {
        assert_eq!(std::mem::size_of::<LogContextW>(), 212);
        assert_eq!(std::mem::size_of::<Orientation>(), 12);
        assert_eq!(std::mem::size_of::<Axis>(), 16);
        assert_eq!(std::mem::size_of::<WinTabPacket>(), 32);
    }

    #[test]
    fn pressure_normalization_clamps_and_handles_invalid_range() {
        assert!((normalize_pressure_range(0, 0, 8191) - 0.0).abs() < 1e-5);
        assert!((normalize_pressure_range(8191, 0, 8191) - 1.0).abs() < 1e-5);
        assert!((normalize_pressure_range(9000, 0, 8191) - 1.0).abs() < 1e-5);
        assert!((normalize_pressure_range(512, 0, 0) - 0.5).abs() < 1e-5);
    }

    #[test]
    fn orientation_decodes_vertical_and_inverted_eraser() {
        let (tx, ty, inv) = decode_orientation(Orientation {
            or_azimuth: 0,
            or_altitude: 900,
            or_twist: 0,
        });
        assert!(tx.abs() < 1e-4 && ty.abs() < 1e-4 && !inv);

        let (_, _, inv_eraser) = decode_orientation(Orientation {
            or_azimuth: 900,
            or_altitude: -600,
            or_twist: 0,
        });
        assert!(inv_eraser);
    }
}
