use minote_core::PagePoint;

use crate::ink::StrokePoint;
use crate::smart_stroke::shape_classifier::classify_closed_stroke_points;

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

/// Converts a closed freehand loop into canonical shape points (`Circle`, `Ellipse`, `Star`,
/// `Triangle`, `Rectangle`, `Polygon`) using competitive residual classification.
#[must_use]
pub fn snap_closed_shape_points(raw: &[StrokePoint], pressure: f32) -> Option<Vec<StrokePoint>> {
    classify_closed_stroke_points(raw, pressure).map(|(_, pts)| pts)
}
