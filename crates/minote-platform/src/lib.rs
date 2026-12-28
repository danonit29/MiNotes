#[cfg(not(target_os = "windows"))]
pub mod fallback;
#[cfg(target_os = "windows")]
pub mod windows;

use std::sync::OnceLock;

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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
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

static CACHED_CAPABILITIES: OnceLock<PlatformCapabilities> = OnceLock::new();

#[must_use]
pub fn detect_platform_capabilities() -> PlatformCapabilities {
    *CACHED_CAPABILITIES.get_or_init(|| {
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
    })
}

#[cfg(test)]
mod tests {
    use super::detect_platform_capabilities;

    #[test]
    fn detect_platform_capabilities_is_cached_and_stable() {
        let first = detect_platform_capabilities();
        let second = detect_platform_capabilities();
        assert_eq!(first, second);
    }
}
