use minote_core::{ColorRgba, PagePoint, ToolKind};

use crate::document::ShapeKind;
use crate::ink::{Stroke, StrokePoint};
use crate::smart_shape::recognize_smart_shape;

#[derive(Clone, Copy, Debug, Default)]
pub struct LinearityMetrics {
    pub chord_len: f32,
    pub path_len: f32,
    pub max_dev: f32,
    pub mean_dev: f32,
}

fn perp_distance_to_segment(p: PagePoint, a: PagePoint, b: PagePoint) -> f32 {
    let dx = b.x - a.x;
    let dy = b.y - a.y;
    let len_sq = dx * dx + dy * dy;
    if len_sq <= 1e-6 {
        return p.distance_to(a);
    }
    let cross = ((p.x - a.x) * dy - (p.y - a.y) * dx).abs();
    cross / len_sq.sqrt()
}

/// Ramer–Douglas–Peucker polyline simplification keeping start and end endpoints intact.
#[must_use]
pub fn rdp_simplify(points: &[PagePoint], epsilon: f32) -> Vec<PagePoint> {
    if points.len() <= 2 {
        return points.to_vec();
    }
    let a = points[0];
    let b = points[points.len() - 1];
    let mut max_d = 0.0_f32;
    let mut max_idx = 0usize;
    for (i, &p) in points.iter().enumerate().take(points.len() - 1).skip(1) {
        let d = perp_distance_to_segment(p, a, b);
        if d > max_d {
            max_d = d;
            max_idx = i;
        }
    }
    if max_d > epsilon && max_idx > 0 && max_idx < points.len() - 1 {
        let mut left = rdp_simplify(&points[..=max_idx], epsilon);
        let right = rdp_simplify(&points[max_idx..], epsilon);
        left.pop();
        left.extend(right);
        left
    } else {
        vec![a, b]
    }
}

/// Computes chord length, polyline length, and perpendicular deviations from the start–end chord.
#[must_use]
pub fn analyze_linearity(points: &[StrokePoint]) -> LinearityMetrics {
    if points.len() < 2 {
        return LinearityMetrics::default();
    }
    let a = points[0].pos();
    let b = points[points.len() - 1].pos();
    let chord_len = a.distance_to(b);
    let mut path_len = 0.0_f32;
    let mut max_dev = 0.0_f32;
    let mut sum_dev = 0.0_f32;

    for i in 0..points.len() {
        let p = points[i].pos();
        if i > 0 {
            path_len += points[i - 1].pos().distance_to(p);
        }
        let d = perp_distance_to_segment(p, a, b);
        if d > max_dev {
            max_dev = d;
        }
        sum_dev += d;
    }

    LinearityMetrics {
        chord_len,
        path_len,
        max_dev,
        mean_dev: sum_dev / (points.len() as f32),
    }
}

/// Snaps `end` onto multiples of 45° (`0°, 45°, 90°, 135°, 180°`) when within `snap_tolerance_deg`.
#[must_use]
pub fn snap_endpoint_angle(start: PagePoint, end: PagePoint, snap_tolerance_deg: f32) -> PagePoint {
    let dx = end.x - start.x;
    let dy = end.y - start.y;
    let len = (dx * dx + dy * dy).sqrt();
    if len < 16.0 {
        return end;
    }
    let angle_rad = dy.atan2(dx);
    let step_rad = std::f32::consts::FRAC_PI_4;
    let nearest = (angle_rad / step_rad).round() * step_rad;
    let diff_deg = (angle_rad - nearest).abs().to_degrees();
    if diff_deg <= snap_tolerance_deg {
        PagePoint::new(
            start.x + len * nearest.cos(),
            start.y + len * nearest.sin(),
        )
    } else {
        end
    }
}

/// Generates evenly spaced `StrokePoint`s forming a straight segment from `start` to `end_pt`.
#[must_use]
pub fn build_straight_stroke_points(
    start: StrokePoint,
    end_pt: PagePoint,
    pressure: f32,
    end_dt_ms: u16,
    steps: usize,
) -> Vec<StrokePoint> {
    let count = steps.max(1);
    let mut pts = Vec::with_capacity(count + 1);
    let p = pressure.clamp(0.05, 1.0);
    for i in 0..=count {
        let t = i as f32 / count as f32;
        pts.push(StrokePoint {
            x: start.x + (end_pt.x - start.x) * t,
            y: start.y + (end_pt.y - start.y) * t,
            pressure: p,
            tilt_x: start.tilt_x,
            tilt_y: start.tilt_y,
            dt_ms: ((f32::from(end_dt_ms)) * t).round() as u16,
        });
    }
    pts
}

fn push_edge_points(
    out: &mut Vec<StrokePoint>,
    a: PagePoint,
    b: PagePoint,
    pressure: f32,
    steps: usize,
    start_idx: usize,
) {
    for i in start_idx..=steps {
        let t = i as f32 / steps as f32;
        out.push(StrokePoint {
            x: a.x + (b.x - a.x) * t,
            y: a.y + (b.y - a.y) * t,
            pressure,
            tilt_x: 0.0,
            tilt_y: 0.0,
            dt_ms: (out.len() as u16).saturating_mul(8),
        });
    }
}

/// Converts a closed freehand loop into canonical shape points (`Ellipse`, `Rectangle`, `Triangle`)
/// when Draw & Hold triggers on a closed or nearly closed gesture.
#[must_use]
pub fn snap_closed_shape_points(raw: &[StrokePoint], pressure: f32) -> Option<Vec<StrokePoint>> {
    if raw.len() < 6 {
        return None;
    }
    let first = raw[0].pos();
    let last = raw[raw.len() - 1].pos();
    let (mut min_x, mut min_y) = (f32::INFINITY, f32::INFINITY);
    let (mut max_x, mut max_y) = (f32::NEG_INFINITY, f32::NEG_INFINITY);
    for pt in raw {
        min_x = min_x.min(pt.x);
        min_y = min_y.min(pt.y);
        max_x = max_x.max(pt.x);
        max_y = max_y.max(pt.y);
    }
    let diag = ((max_x - min_x).powi(2) + (max_y - min_y).powi(2)).sqrt();
    if diag < 16.0 || first.distance_to(last) >= diag * 0.35 {
        return None;
    }

    let temp = Stroke::new(
        minote_core::StrokeId::new(),
        ToolKind::FountainPen,
        ColorRgba::BLACK,
        2.0,
        raw.to_vec(),
    );
    let shape = recognize_smart_shape(&temp)?;
    let [x0, y0, x1, y1] = shape.rect_pt;
    let p = pressure.clamp(0.1, 1.0);
    let mut out = Vec::new();

    match shape.kind {
        ShapeKind::Ellipse => {
            let cx = (x0 + x1) * 0.5;
            let cy = (y0 + y1) * 0.5;
            let rx = ((x1 - x0) * 0.5).max(4.0);
            let ry = ((y1 - y0) * 0.5).max(4.0);
            const SEGMENTS: usize = 48;
            for i in 0..=SEGMENTS {
                let theta = (i as f32 / SEGMENTS as f32) * std::f32::consts::TAU;
                out.push(StrokePoint {
                    x: cx + rx * theta.cos(),
                    y: cy + ry * theta.sin(),
                    pressure: p,
                    tilt_x: 0.0,
                    tilt_y: 0.0,
                    dt_ms: (i as u16).saturating_mul(6),
                });
            }
            Some(out)
        }
        ShapeKind::Rectangle => {
            let corners = [
                PagePoint::new(x0, y0),
                PagePoint::new(x1, y0),
                PagePoint::new(x1, y1),
                PagePoint::new(x0, y1),
            ];
            for i in 0..4 {
                push_edge_points(&mut out, corners[i], corners[(i + 1) % 4], p, 6, usize::from(i > 0));
            }
            Some(out)
        }
        ShapeKind::Triangle => {
            let verts = [
                PagePoint::new((x0 + x1) * 0.5, y0),
                PagePoint::new(x1, y1),
                PagePoint::new(x0, y1),
            ];
            for i in 0..3 {
                push_edge_points(&mut out, verts[i], verts[(i + 1) % 3], p, 6, usize::from(i > 0));
            }
            Some(out)
        }
        _ => None,
    }
}
