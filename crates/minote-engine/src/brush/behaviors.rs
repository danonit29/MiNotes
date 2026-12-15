//! Behavioral brush curves and tip geometry ported from Google Ink (`ink/brush/stock_brushes.cc`).

use minote_core::ToolKind;

use crate::ink::{Stroke, StrokePoint};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum BrushTipSpec {
    Round,
    Chisel { aspect: f32, angle_rad: f32 },
}

impl BrushTipSpec {
    #[must_use]
    pub fn for_tool(tool: ToolKind) -> Self {
        match tool {
            ToolKind::Highlighter => Self::Chisel {
                aspect: 0.28,
                angle_rad: 150.0_f32.to_radians(),
            },
            _ => Self::Round,
        }
    }

    #[must_use]
    pub fn resolved_angle(self, pt: &StrokePoint) -> f32 {
        match self {
            Self::Round => 0.0,
            Self::Chisel { angle_rad, .. } => {
                if pt.tilt_x.hypot(pt.tilt_y) > 0.2 {
                    pt.tilt_y.atan2(pt.tilt_x)
                } else {
                    angle_rad
                }
            }
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct TaperProfile {
    pub start_len: f32,
    pub end_len: f32,
    pub total_len: f32,
    pub min_factor: f32,
}

impl TaperProfile {
    #[must_use]
    pub fn for_stroke(tool: ToolKind, base_width_pt: f32, total_len: f32) -> Self {
        let base = base_width_pt.max(0.5);
        let (start_len, end_len, min_factor) = match tool {
            ToolKind::FountainPen => (
                (base * 0.9).min(total_len * 0.15),
                (base * 3.0).min(total_len * 0.28),
                0.42_f32,
            ),
            ToolKind::BrushPen => (
                (base * 1.2).min(total_len * 0.22),
                (base * 3.0).min(total_len * 0.32),
                0.22_f32,
            ),
            _ => (0.0_f32, 0.0_f32, 1.0_f32),
        };
        Self {
            start_len,
            end_len,
            total_len,
            min_factor,
        }
    }

    #[must_use]
    pub fn factor_at(self, running_len: f32, apply_end: bool) -> f32 {
        let ts = if self.start_len > 1e-4 && running_len < self.start_len {
            let t = (running_len / self.start_len).clamp(0.0, 1.0);
            let smooth = t * (2.0 - t);
            self.min_factor + (1.0 - self.min_factor) * smooth
        } else {
            1.0
        };
        let te = if apply_end && self.end_len > 1e-4 && (self.total_len - running_len) < self.end_len {
            let t = ((self.total_len - running_len) / self.end_len).clamp(0.0, 1.0) - 1.0;
            let smooth = t * t * t + 1.0;
            let ink_taper = 0.75 + 0.25 * smooth;
            (self.min_factor + (1.0 - self.min_factor) * smooth).min(ink_taper)
        } else {
            1.0
        };
        ts.min(te)
    }
}

fn downward_direction_multiplier(tool: ToolKind, pt: &StrokePoint, prev: Option<&StrokePoint>) -> f32 {
    let max_boost = match tool {
        ToolKind::FountainPen => 0.12,
        ToolKind::BrushPen => 0.17,
        _ => return 1.0,
    };
    let Some(p) = prev else {
        return 1.0;
    };
    let dx = pt.x - p.x;
    let dy = pt.y - p.y;
    let d = dx.hypot(dy);
    if d <= 1e-4 {
        return 1.0;
    }
    let dir_y = dy / d;
    let t = ((dir_y - 0.45) / (0.65 - 0.45)).clamp(0.0, 1.0);
    1.0 + max_boost * t
}

#[must_use]
pub fn width_for_point(
    tool: ToolKind,
    base_width_pt: f32,
    pt: &StrokePoint,
    prev: Option<&StrokePoint>,
) -> f32 {
    let base = base_width_pt.max(0.5);
    let dir_mult = downward_direction_multiplier(tool, pt, prev);
    match tool {
        ToolKind::FountainPen => {
            let speed_factor = prev.map_or(1.0, |p| {
                let d = (pt.x - p.x).hypot(pt.y - p.y);
                let dt_s = (f32::from(pt.dt_ms.saturating_sub(p.dt_ms)) / 1000.0).max(0.004);
                let speed = d / dt_s;
                (1.06 - speed * 0.00018).clamp(0.84, 1.06)
            });
            base * (0.44 + 0.94 * pt.pressure) * speed_factor * dir_mult
        }
        ToolKind::BallpointPen => base * (0.88 + 0.24 * pt.pressure),
        ToolKind::Pencil => {
            let tilt_mag = pt.tilt_x.hypot(pt.tilt_y).clamp(0.0, 1.0);
            base * (0.55 + 0.75 * pt.pressure) * (1.0 + 0.65 * tilt_mag)
        }
        ToolKind::BrushPen => base * (0.28 + 1.52 * pt.pressure) * dir_mult,
        ToolKind::Highlighter => base * 4.2,
        ToolKind::LaserPointer => base * 1.4,
        _ => base,
    }
}

fn damp_step(current: f32, target: f32, dt_s: f32, tau_s: f32) -> f32 {
    let alpha = 1.0 - (-dt_s / tau_s.max(1e-4)).exp();
    current + (target - current) * alpha
}

/// Computes time-damped radii (direction, lateral loop acceleration, high pressure boost, and taper)
/// ported from Google Ink `PressurePenVersion::kV1`.
#[must_use]
pub fn compute_stroke_radii(stroke: &Stroke) -> Vec<f32> {
    let pts = &stroke.points;
    if pts.is_empty() {
        return Vec::new();
    }
    let mut running_len = Vec::with_capacity(pts.len());
    running_len.push(0.0_f32);
    let mut total_len = 0.0_f32;
    for i in 1..pts.len() {
        total_len += (pts[i].x - pts[i - 1].x).hypot(pts[i].y - pts[i - 1].y);
        running_len.push(total_len);
    }

    let taper = TaperProfile::for_stroke(stroke.tool, stroke.base_width_pt, total_len);
    let has_ink_behaviors = matches!(stroke.tool, ToolKind::FountainPen | ToolKind::BrushPen);

    let mut out = Vec::with_capacity(pts.len());
    let mut dir_damped = 1.0_f32;
    let mut lat_damped = 1.0_f32;
    let mut pressure_damped = 1.0_f32;
    let mut prev_vel = [0.0_f32, 0.0_f32];

    for i in 0..pts.len() {
        let pt = &pts[i];
        let prev = if i > 0 { Some(&pts[i - 1]) } else { None };
        let base_w = width_for_point(stroke.tool, stroke.base_width_pt, pt, prev);

        let behavior_mult = if has_ink_behaviors {
            let dt_s = prev.map_or(0.008, |p| {
                (f32::from(pt.dt_ms.saturating_sub(p.dt_ms)) / 1000.0).max(0.004)
            });
            let (vx, vy, dir_y) = if let Some(p) = prev {
                let dx = pt.x - p.x;
                let dy = pt.y - p.y;
                let d = dx.hypot(dy);
                let dy_norm = if d > 1e-4 { dy / d } else { 0.0 };
                (dx / dt_s, dy / dt_s, dy_norm)
            } else {
                (0.0, 0.0, 0.0)
            };

            let target_dir = 1.0 + 0.06 * ((dir_y - 0.45) / 0.20).clamp(0.0, 1.0);
            dir_damped = damp_step(dir_damped, target_dir, dt_s, 0.025);

            let speed = vx.hypot(vy);
            let target_lat = if i >= 2 && speed > 5.0 {
                let ax = (vx - prev_vel[0]) / dt_s;
                let ay = (vy - prev_vel[1]) / dt_s;
                let left_nx = -vy / speed;
                let left_ny = vx / speed;
                let lat_accel = ax * left_nx + ay * left_ny;
                let t = ((-lat_accel - 80.0) / 150.0).clamp(0.0, 1.0);
                1.0 + 0.16 * t
            } else {
                1.0
            };
            lat_damped = damp_step(lat_damped, target_lat, dt_s, 0.025);
            prev_vel = [vx, vy];

            let target_p = 1.0 + 0.14 * ((pt.pressure - 0.80) / 0.20).clamp(0.0, 1.0);
            pressure_damped = damp_step(pressure_damped, target_p, dt_s, 0.030);

            dir_damped * lat_damped * pressure_damped
        } else {
            1.0
        };

        let r = (base_w * 0.5 * behavior_mult * taper.factor_at(running_len[i], true)).max(0.2);
        out.push(r);
    }

    out
}
