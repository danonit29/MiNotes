use minote_core::PagePoint;

use crate::ink::{StrokePoint, catmull_rom_resample};
use crate::smart_stroke::straightener::{
    analyze_linearity, build_straight_stroke_points, rdp_simplify,
};

/// Smooths a curved highlighter stroke with strong stabilization while preserving endpoints.
#[must_use]
pub fn smooth_highlighter_curve(points: &[StrokePoint]) -> Vec<StrokePoint> {
    if points.len() < 2 {
        return points.to_vec();
    }
    let mut work: Vec<StrokePoint> = points
        .iter()
        .map(|p| StrokePoint {
            pressure: 0.5,
            ..*p
        })
        .collect();

    if work.len() >= 3 {
        for _pass in 0..2 {
            let prev = work.clone();
            for i in 1..(work.len() - 1) {
                work[i].x = 0.25 * prev[i - 1].x + 0.5 * prev[i].x + 0.25 * prev[i + 1].x;
                work[i].y = 0.25 * prev[i - 1].y + 0.5 * prev[i].y + 0.25 * prev[i + 1].y;
            }
        }
    }

    catmull_rom_resample(&work, 1.2)
}

/// Finalizes highlighter points: straightens near-linear marks (snapping near-horizontal/vertical),
/// while preserving intentional curves smoothly.
#[must_use]
pub fn finalize_highlighter_points(
    raw_points: &[StrokePoint],
    smart_straight_enabled: bool,
    already_hold_snapped: bool,
) -> Vec<StrokePoint> {
    if raw_points.len() < 2 || already_hold_snapped {
        return raw_points.to_vec();
    }
    if !smart_straight_enabled {
        return smooth_highlighter_curve(raw_points);
    }

    let m = analyze_linearity(raw_points);
    let page_pts: Vec<PagePoint> = raw_points.iter().map(|p| p.pos()).collect();
    let rdp_eps = (m.chord_len * 0.03).clamp(2.5, 6.0);
    let rdp = rdp_simplify(&page_pts, rdp_eps);

    let max_dev_limit = (m.chord_len * 0.085).clamp(4.0, 14.0);
    let mean_dev_limit = (m.chord_len * 0.045).clamp(2.0, 7.5);
    let is_near_straight = m.chord_len >= 14.0
        && (m.path_len / m.chord_len.max(1e-3)) <= 1.16
        && m.max_dev <= max_dev_limit
        && m.mean_dev <= mean_dev_limit
        && rdp.len() <= 5;

    if !is_near_straight {
        return smooth_highlighter_curve(raw_points);
    }

    let mut first = raw_points[0];
    let last = raw_points[raw_points.len() - 1];
    let mut end_pt = last.pos();

    let dx = end_pt.x - first.x;
    let dy = end_pt.y - first.y;
    let angle_deg = dy.abs().atan2(dx.abs()).to_degrees();
    if m.chord_len >= 18.0 {
        if angle_deg <= 5.0 {
            let avg_y = (first.y + end_pt.y) * 0.5;
            first.y = avg_y;
            end_pt.y = avg_y;
        } else if angle_deg >= 85.0 {
            let avg_x = (first.x + end_pt.x) * 0.5;
            first.x = avg_x;
            end_pt.x = avg_x;
        }
    }

    build_straight_stroke_points(first, end_pt, 0.5, last.dt_ms.max(1), 12)
}
