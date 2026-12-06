#[cfg(not(target_os = "windows"))]
pub mod fallback;
#[cfg(target_os = "windows")]
pub mod windows;

use crossbeam_channel::Receiver;
use minote_core::{PenBackendMode, PenSample};

#[derive(Clone, Copy, Debug)]
pub enum PenEvent {
    Down(PenSample),
    Move(PenSample),
    Up(PenSample),
    Hover(PenSample),
    Leave,
}

#[derive(Clone, Debug)]
pub struct PlatformCapabilities {
    pub windows_ink_available: bool,
    pub wintab_driver_detected: bool,
}

pub trait PenInputProvider {
    fn capabilities(&self) -> PlatformCapabilities;
    fn receiver(&self) -> &Receiver<PenEvent>;
    fn set_backend_mode(&self, mode: PenBackendMode);
    fn set_canvas_bounds(&self, x: f32, y: f32, w: f32, h: f32);
}

#[must_use]
pub fn detect_platform_capabilities() -> PlatformCapabilities {
    #[cfg(target_os = "windows")]
    {
        windows::probe_capabilities()
    }
    #[cfg(not(target_os = "windows"))]
    {
        PlatformCapabilities {
            windows_ink_available: false,
            wintab_driver_detected: false,
        }
    }
}
