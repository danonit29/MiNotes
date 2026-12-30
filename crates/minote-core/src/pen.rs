use std::sync::OnceLock;
use std::time::Instant;

use serde::{Deserialize, Serialize};

use crate::ScreenPoint;

/// Shared monotonic microsecond clock for unifying Win32 pointer history and Flutter pointer timestamps.
#[must_use]
pub fn monotonic_us() -> u64 {
    static ORIGIN: OnceLock<Instant> = OnceLock::new();
    let origin = ORIGIN.get_or_init(Instant::now);
    origin.elapsed().as_micros() as u64
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum PointerKind {
    Pen,
    Touch,
    #[default]
    Mouse,
}

#[derive(Clone, Copy, Debug)]
pub enum PenEvent {
    Down(PenSample),
    Move(PenSample),
    Up(PenSample),
    Hover(PenSample),
    Leave,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PlatformCapabilities {
    pub windows_ink_available: bool,
    pub wintab_driver_detected: bool,
}

pub trait PenInputProvider: Send {
    fn capabilities(&self) -> PlatformCapabilities;
    fn drain_events(&self, out: &mut Vec<PenEvent>);
    fn set_backend_mode(&self, mode: PenBackendMode);
    fn set_canvas_bounds(&self, x: f32, y: f32, w: f32, h: f32);
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum PenBackendMode {
    #[default]
    Auto,
    WindowsInk,
    WinTab,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum PenButtonAction {
    #[default]
    TemporaryEraser,
    TemporaryLasso,
    ColorCycle,
    None,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct PenSample {
    pub pos: ScreenPoint,
    /// Normalized 0.0..=1.0
    pub pressure: f32,
    /// Normalized -1.0..=1.0
    pub tilt_x: f32,
    /// Normalized -1.0..=1.0
    pub tilt_y: f32,
    pub hover: bool,
    pub barrel_pressed: bool,
    pub eraser_inverted: bool,
    pub kind: PointerKind,
    pub timestamp_us: u64,
}

impl Default for PenSample {
    fn default() -> Self {
        Self {
            pos: ScreenPoint { x: 0.0, y: 0.0 },
            pressure: 0.5,
            tilt_x: 0.0,
            tilt_y: 0.0,
            hover: false,
            barrel_pressed: false,
            eraser_inverted: false,
            kind: PointerKind::Mouse,
            timestamp_us: 0,
        }
    }
}

/// Customizable pressure response curve: output = clamp((input^gamma) * gain, min_out, 1.0).
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct PressureCurve {
    /// Gamma < 1.0 = softer (easier thick strokes); > 1.0 = firmer.
    pub gamma: f32,
    pub min_output: f32,
    pub sensitivity: f32,
}

impl Default for PressureCurve {
    fn default() -> Self {
        Self {
            gamma: 1.0,
            min_output: 0.12,
            sensitivity: 1.0,
        }
    }
}

impl PressureCurve {
    #[must_use]
    pub fn evaluate(&self, raw_pressure: f32) -> f32 {
        let p = raw_pressure.clamp(0.0, 1.0);
        let curved = p.powf(self.gamma.clamp(0.25, 3.0)) * self.sensitivity.clamp(0.4, 2.0);
        (self.min_output + (1.0 - self.min_output) * curved).clamp(0.05, 1.0)
    }
}

fn default_true() -> bool {
    true
}

fn default_draw_and_hold_ms() -> u16 {
    500
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct PenConfig {
    pub backend: PenBackendMode,
    pub curve: PressureCurve,
    pub barrel_action: PenButtonAction,
    pub palm_rejection: bool,
    pub stroke_prediction: bool,
    pub smoothing_strength: f32,
    #[serde(default = "default_true")]
    pub draw_and_hold_enabled: bool,
    #[serde(default = "default_draw_and_hold_ms")]
    pub draw_and_hold_ms: u16,
    #[serde(default)]
    pub auto_fix_shapes_on_lift: bool,
}

impl Default for PenConfig {
    fn default() -> Self {
        Self {
            backend: PenBackendMode::Auto,
            curve: PressureCurve::default(),
            barrel_action: PenButtonAction::TemporaryEraser,
            palm_rejection: true,
            stroke_prediction: false,
            smoothing_strength: 0.55,
            draw_and_hold_enabled: true,
            draw_and_hold_ms: 500,
            auto_fix_shapes_on_lift: false,
        }
    }
}
