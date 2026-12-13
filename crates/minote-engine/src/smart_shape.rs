use minote_core::{ColorRgba, ObjectId, PagePoint};

use crate::document::{ShapeKind, ShapeObject};
use crate::ink::Stroke;

/// Recognizes freehand strokes into canonical geometric shapes (Line, Rectangle, Ellipse, Triangle).
#[must_use]
pub fn recognize_smart_shape(stroke: &Stroke) -> Option<ShapeObject> {
    let pts = &stroke.points;
    if pts.len() < 4 {
        return None;
    }

    let first = pts[0].pos();
    let last = pts[pts.len() - 1].pos();
    let mut min_x = f32::INFINITY;
    let mut min_y = f32::INFINITY;
    let mut max_x = f32::NEG_INFINITY;
    let mut max_y = f32::NEG_INFINITY;
    let mut total_len = 0.0_f32;

    for i in 0..pts.len() {
        min_x = min_x.min(pts[i].x);
        min_y = min_y.min(pts[i].y);
        max_x = max_x.max(pts[i].x);
        max_y = max_y.max(pts[i].y);
        if i > 0 {
            total_len += pts[i - 1].pos().distance_to(pts[i].pos());
        }
    }

    let diag = ((max_x - min_x).powi(2) + (max_y - min_y).powi(2)).sqrt();
    if diag < 12.0 {
        return None;
    }

    let end_to_end = first.distance_to(last);
    // 1. Straight line check: path length closely matches direct chord
    if end_to_end > 15.0 && total_len / end_to_end < 1.14 {
        return Some(ShapeObject {
            id: ObjectId::new(),
            kind: ShapeKind::Line,
            rect_pt: [first.x, first.y, last.x, last.y],
            color: stroke.color,
            stroke_width_pt: stroke.base_width_pt,
            fill_color: None,
            stroke_style: crate::document::ShapeStrokeStyle::Solid,
            ..Default::default()
        });
    }

    // 2. Closed contour checks
    let is_closed = end_to_end < diag * 0.28;
    if !is_closed {
        return None;
    }

    let w = (max_x - min_x).max(8.0);
    let h = (max_y - min_y).max(8.0);
    let cx = (min_x + max_x) * 0.5;
    let cy = (min_y + max_y) * 0.5;

    // Measure radial variance around bounding ellipse
    let mut radial_err = 0.0_f32;
    for p in pts {
        let nx = (p.x - cx) / (w * 0.5);
        let ny = (p.y - cy) / (h * 0.5);
        let r = (nx * nx + ny * ny).sqrt();
        radial_err += (r - 1.0).abs();
    }
    radial_err /= pts.len() as f32;

    let kind = if radial_err < 0.16 {
        ShapeKind::Ellipse
    } else if count_corners(pts) <= 3 {
        ShapeKind::Triangle
    } else {
        ShapeKind::Rectangle
    };

    Some(ShapeObject {
        id: ObjectId::new(),
        kind,
        rect_pt: [min_x, min_y, max_x, max_y],
        color: stroke.color,
        stroke_width_pt: stroke.base_width_pt,
        fill_color: Some(ColorRgba::new(stroke.color.r, stroke.color.g, stroke.color.b, 24)),
        stroke_style: crate::document::ShapeStrokeStyle::Solid,
        ..Default::default()
    })
}

fn count_corners(pts: &[crate::ink::StrokePoint]) -> usize {
    if pts.len() < 8 {
        return 4;
    }
    let step = (pts.len() / 12).max(2);
    let mut corners = 0;
    let mut i = step;
    while i + step < pts.len() {
        let a = PagePoint::new(pts[i].x - pts[i - step].x, pts[i].y - pts[i - step].y);
        let b = PagePoint::new(pts[i + step].x - pts[i].x, pts[i + step].y - pts[i].y);
        let la = (a.x * a.x + a.y * a.y).sqrt();
        let lb = (b.x * b.x + b.y * b.y).sqrt();
        if la > 2.0 && lb > 2.0 {
            let cos_theta = ((a.x * b.x + a.y * b.y) / (la * lb)).clamp(-1.0, 1.0);
            if cos_theta < 0.45 {
                corners += 1;
                i += step;
            }
        }
        i += 1;
    }
    corners
}
