use minote_core::PagePoint;

use crate::ink::StrokePoint;
use crate::smart_stroke::shape_classifier::{QuickShapeKind, classify_closed_stroke_points};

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

/// Classifies a closed loop and returns both its `QuickShapeKind` and canonical points.
#[must_use]
pub fn classify_closed_shape_with_kind(
    raw: &[StrokePoint],
    pressure: f32,
) -> Option<(QuickShapeKind, Vec<StrokePoint>)> {
    classify_closed_stroke_points(raw, pressure)
}

/// Computes the bounding-box center of a stroke point sequence.
#[must_use]
pub fn shape_centroid(points: &[StrokePoint]) -> PagePoint {
    if points.is_empty() {
        return PagePoint::new(0.0, 0.0);
    }
    let (mut min_x, mut min_y) = (f32::MAX, f32::MAX);
    let (mut max_x, mut max_y) = (f32::MIN, f32::MIN);
    for pt in points {
        min_x = min_x.min(pt.x);
        min_y = min_y.min(pt.y);
        max_x = max_x.max(pt.x);
        max_y = max_y.max(pt.y);
    }
    PagePoint::new((min_x + max_x) * 0.5, (min_y + max_y) * 0.5)
}

/// Scales and rotates canonical `base` points around `center` based on the vector movement from
/// `anchor` to `current`, enabling GoodNotes/Samsung-style post-snap resize and rotation.
#[must_use]
pub fn scale_rotate_shape_points(
    base: &[StrokePoint],
    center: PagePoint,
    anchor: PagePoint,
    current: PagePoint,
) -> Vec<StrokePoint> {
    let ax = anchor.x - center.x;
    let ay = anchor.y - center.y;
    let anchor_len = (ax * ax + ay * ay).sqrt();
    if anchor_len < 4.0 {
        return base.to_vec();
    }
    let cx = current.x - center.x;
    let cy = current.y - center.y;
    let cur_len = (cx * cx + cy * cy).sqrt().max(2.0);
    let scale = (cur_len / anchor_len).clamp(0.2, 5.0);
    let delta = cy.atan2(cx) - ay.atan2(ax);
    let (sin_d, cos_d) = delta.sin_cos();

    base.iter()
        .map(|pt| {
            let rx = (pt.x - center.x) * scale;
            let ry = (pt.y - center.y) * scale;
            StrokePoint {
                x: center.x + rx * cos_d - ry * sin_d,
                y: center.y + rx * sin_d + ry * cos_d,
                ..*pt
            }
        })
        .collect()
}

/// Fits a smooth single-sided quadratic Bezier arc to an open curved stroke.
/// Returns `None` if the stroke is nearly linear (should snap to a line) or multi-inflected (handwriting).
#[must_use]
pub fn fit_open_arc_points(raw: &[StrokePoint], pressure: f32) -> Option<Vec<StrokePoint>> {
    if raw.len() < 6 {
        return None;
    }
    let start = raw[0].pos();
    let end = raw[raw.len() - 1].pos();
    let dx = end.x - start.x;
    let dy = end.y - start.y;
    let chord_len = (dx * dx + dy * dy).sqrt();
    if chord_len < 24.0 {
        return None;
    }

    let mut max_signed_d = 0.0_f32;
    let mut apex = start;
    let mut pos_count = 0usize;
    let mut neg_count = 0usize;
    let significant_thresh = (chord_len * 0.03).max(1.5);

    for pt in &raw[1..raw.len() - 1] {
        let px = pt.x - start.x;
        let py = pt.y - start.y;
        let signed = (px * dy - py * dx) / chord_len;
        if signed > significant_thresh {
            pos_count += 1;
        } else if signed < -significant_thresh {
            neg_count += 1;
        }
        if signed.abs() > max_signed_d.abs() {
            max_signed_d = signed;
            apex = pt.pos();
        }
    }

    let bend_ratio = max_signed_d.abs() / chord_len;
    if !(0.16..=0.72).contains(&bend_ratio) {
        return None;
    }
    let total_sig = pos_count + neg_count;
    if total_sig == 0 {
        return None;
    }
    let same_side_ratio = (pos_count.max(neg_count) as f32) / (total_sig as f32);
    if same_side_ratio < 0.86 {
        return None;
    }

    // Quadratic Bezier passing through `apex` at t = 0.5 => ctrl = 2*apex - 0.5*(start + end).
    let ctrl = PagePoint::new(
        2.0 * apex.x - 0.5 * (start.x + end.x),
        2.0 * apex.y - 0.5 * (start.y + end.y),
    );
    const STEPS: usize = 24;
    let mut arc_samples = Vec::with_capacity(STEPS + 1);
    for i in 0..=STEPS {
        let t = i as f32 / STEPS as f32;
        let mt = 1.0 - t;
        arc_samples.push(PagePoint::new(
            mt * mt * start.x + 2.0 * mt * t * ctrl.x + t * t * end.x,
            mt * mt * start.y + 2.0 * mt * t * ctrl.y + t * t * end.y,
        ));
    }

    // Verify all raw points lie close enough to the fitted quadratic curve (rejects handwriting/loops).
    let mut max_err = 0.0_f32;
    for pt in raw {
        let p = pt.pos();
        let mut best_d = f32::MAX;
        for seg in arc_samples.windows(2) {
            let d = point_to_segment_dist(p, seg[0], seg[1]);
            if d < best_d {
                best_d = d;
            }
        }
        if best_d > max_err {
            max_err = best_d;
        }
    }
    if max_err > (chord_len * 0.11).max(6.0) {
        return None;
    }

    let end_dt = raw.last().map_or(1, |pt| pt.dt_ms.max(1));
    let p = pressure.clamp(0.05, 1.0);
    Some(
        arc_samples
            .into_iter()
            .enumerate()
            .map(|(i, pos)| StrokePoint {
                x: pos.x,
                y: pos.y,
                pressure: p,
                tilt_x: raw[0].tilt_x,
                tilt_y: raw[0].tilt_y,
                dt_ms: ((f32::from(end_dt)) * (i as f32 / STEPS as f32)).round() as u16,
            })
            .collect(),
    )
}

fn point_to_segment_dist(p: PagePoint, a: PagePoint, b: PagePoint) -> f32 {
    let dx = b.x - a.x;
    let dy = b.y - a.y;
    let len_sq = dx * dx + dy * dy;
    if len_sq <= 1e-6 {
        return p.distance_to(a);
    }
    let t = (((p.x - a.x) * dx + (p.y - a.y) * dy) / len_sq).clamp(0.0, 1.0);
    p.distance_to(PagePoint::new(a.x + dx * t, a.y + dy * t))
}

/// Snaps `pt` to the nearest endpoint in `candidates` within `radius_pt` (GoodNotes endpoint snapping).
#[must_use]
pub fn snap_to_nearby_endpoints(
    pt: PagePoint,
    candidates: &[PagePoint],
    radius_pt: f32,
) -> PagePoint {
    let mut best = pt;
    let mut best_d = radius_pt;
    for &c in candidates {
        let d = pt.distance_to(c);
        if d <= best_d {
            best_d = d;
            best = c;
        }
    }
    best
}
