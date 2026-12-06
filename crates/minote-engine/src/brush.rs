use minote_core::{PagePoint, ToolKind};

use crate::ink::{Stroke, StrokePoint};

#[derive(Clone, Debug)]
pub struct StrokeContour {
    pub polygon: Vec<PagePoint>,
}

#[must_use]
pub fn width_for_point(
    tool: ToolKind,
    base_width_pt: f32,
    pt: &StrokePoint,
    prev: Option<&StrokePoint>,
) -> f32 {
    let base = base_width_pt.max(0.5);
    match tool {
        ToolKind::FountainPen => {
            let speed_factor = prev.map_or(1.0, |p| {
                let d = ((pt.x - p.x).powi(2) + (pt.y - p.y).powi(2)).sqrt();
                (1.18 - d * 0.014).clamp(0.68, 1.18)
            });
            base * (0.38 + 1.12 * pt.pressure) * speed_factor
        }
        ToolKind::BallpointPen => base * (0.88 + 0.24 * pt.pressure),
        ToolKind::Pencil => {
            let tilt_mag = (pt.tilt_x * pt.tilt_x + pt.tilt_y * pt.tilt_y).sqrt().clamp(0.0, 1.0);
            base * (0.55 + 0.75 * pt.pressure) * (1.0 + 0.65 * tilt_mag)
        }
        ToolKind::BrushPen => base * (0.22 + 1.85 * pt.pressure),
        ToolKind::Highlighter => base * 4.2,
        ToolKind::LaserPointer => base * 1.4,
        _ => base,
    }
}

/// Generates a closed variable-width outline ribbon for GPU / tiny-skia rendering.
#[must_use]
pub fn build_stroke_contour(stroke: &Stroke) -> StrokeContour {
    let pts = &stroke.points;
    if pts.len() < 2 {
        return StrokeContour {
            polygon: Vec::new(),
        };
    }

    let mut left = Vec::with_capacity(pts.len());
    let mut right = Vec::with_capacity(pts.len());

    for i in 0..pts.len() {
        let p = &pts[i];
        let prev = if i > 0 { Some(&pts[i - 1]) } else { None };
        let (dx, dy) = if i + 1 < pts.len() && i > 0 {
            (pts[i + 1].x - pts[i - 1].x, pts[i + 1].y - pts[i - 1].y)
        } else if i + 1 < pts.len() {
            (pts[i + 1].x - p.x, pts[i + 1].y - p.y)
        } else {
            (p.x - pts[i - 1].x, p.y - pts[i - 1].y)
        };
        let len = (dx * dx + dy * dy).sqrt();
        let (nx, ny) = if len > 1e-4 {
            (-dy / len, dx / len)
        } else {
            (0.0, 1.0)
        };
        let half_w = width_for_point(stroke.tool, stroke.base_width_pt, p, prev) * 0.5;
        left.push(PagePoint::new(p.x + nx * half_w, p.y + ny * half_w));
        right.push(PagePoint::new(p.x - nx * half_w, p.y - ny * half_w));
    }

    right.reverse();
    left.extend(right);
    StrokeContour { polygon: left }
}
