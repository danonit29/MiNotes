#[cfg(not(target_os = "windows"))]
pub mod fallback;
#[cfg(target_os = "windows")]
pub mod windows;

use crossbeam_channel::Receiver;
use minote_core::{PenBackendMode, PenSample};
use raw_window_handle::WindowHandle;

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

pub fn attach_pen_hook(
    handle: WindowHandle<'_>,
    wake_cb: impl Fn() + Send + Sync + 'static,
) -> Box<dyn PenInputProvider> {
    #[cfg(target_os = "windows")]
    {
        Box::new(windows::Win32PenProvider::attach(handle, wake_cb))
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = (handle, wake_cb);
        Box::new(fallback::FallbackPenProvider::new())
    }
}
