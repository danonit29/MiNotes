use crossbeam_channel::{Receiver, unbounded};
use minote_core::PenBackendMode;

use crate::{PenEvent, PenInputProvider, PlatformCapabilities};

pub struct FallbackPenProvider {
    rx: Receiver<PenEvent>,
}

impl FallbackPenProvider {
    #[must_use]
    pub fn new() -> Self {
        let (_tx, rx) = unbounded();
        Self { rx }
    }
}

impl Default for FallbackPenProvider {
    fn default() -> Self {
        Self::new()
    }
}

impl PenInputProvider for FallbackPenProvider {
    fn capabilities(&self) -> PlatformCapabilities {
        PlatformCapabilities {
            windows_ink_available: false,
            wintab_driver_detected: false,
        }
    }

    fn drain_events(&self, out: &mut Vec<PenEvent>) {
        out.extend(self.rx.try_iter());
    }

    fn set_backend_mode(&self, _mode: PenBackendMode) {}

    fn set_canvas_bounds(&self, _x: f32, _y: f32, _w: f32, _h: f32) {}
}
