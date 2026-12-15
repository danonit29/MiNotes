//! Partial stroke splitting using exact segment-circle intersection ported from Google Ink (`ink/geometry/intersects.cc`).

use minote_core::{PagePoint, StrokeId};

use crate::ink::{Stroke, StrokePoint};

#[inline]
fn lerp_f32(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

fn lerp_stroke_point(a: StrokePoint, b: StrokePoint, t: f32) -> StrokePoint {
    let tc = t.clamp(0.0, 1.0);
    StrokePoint {
        x: lerp_f32(a.x, b.x, tc),
        y: lerp_f32(a.y, b.y, tc),
        pressure: lerp_f32(a.pressure, b.pressure, tc),
        tilt_x: lerp_f32(a.tilt_x, b.tilt_x, tc),
        tilt_y: lerp_f32(a.tilt_y, b.tilt_y, tc),
        dt_ms: lerp_f32(f32::from(a.dt_ms), f32::from(b.dt_ms), tc)
            .round()
            .clamp(0.0, 65535.0) as u16,
    }
}

fn push_if_distinct(segment: &mut Vec<StrokePoint>, pt: StrokePoint) {
    let distinct = segment
        .last()
        .is_none_or(|last| (pt.x - last.x).powi(2) + (pt.y - last.y).powi(2) > 1e-6);
    if distinct {
        segment.push(pt);
    }
}

fn flush_segment(segments: &mut Vec<Vec<StrokePoint>>, current: &mut Vec<StrokePoint>) {
    if current.len() >= 2 {
        segments.push(std::mem::take(current));
    } else {
        current.clear();
    }
}

/// Splits a stroke into 0, 1, or multiple sub-strokes by intersecting each segment against the eraser circle.
#[must_use]
pub fn erase_partial_stroke(stroke: &Stroke, center: PagePoint, radius_pt: f32) -> (bool, Vec<Stroke>) {
    let pts = &stroke.points;
    if pts.is_empty() {
        return (false, vec![stroke.clone()]);
    }
    let r = radius_pt.max(0.0);
    let r2 = r * r;
    if pts.len() == 1 {
        let d2 = (pts[0].x - center.x).powi(2) + (pts[0].y - center.y).powi(2);
        return if d2 <= r2 {
            (true, Vec::new())
        } else {
            (false, vec![stroke.clone()])
        };
    }

    let mut changed = false;
    let mut segments: Vec<Vec<StrokePoint>> = Vec::new();
    let mut current: Vec<StrokePoint> = Vec::new();

    let first_inside = (pts[0].x - center.x).powi(2) + (pts[0].y - center.y).powi(2) <= r2;
    if !first_inside {
        current.push(pts[0]);
    } else {
        changed = true;
    }

    for pair in pts.windows(2) {
        let (a, b) = (pair[0], pair[1]);
        let dx = b.x - a.x;
        let dy = b.y - a.y;
        let fx = a.x - center.x;
        let fy = a.y - center.y;
        let aa = dx * dx + dy * dy;

        if aa < 1e-8 {
            let b_inside = (b.x - center.x).powi(2) + (b.y - center.y).powi(2) <= r2;
            if b_inside {
                changed = true;
                flush_segment(&mut segments, &mut current);
            } else if current.is_empty() {
                current.push(b);
            }
            continue;
        }

        let bb = 2.0 * (fx * dx + fy * dy);
        let cc = fx * fx + fy * fy - r2;
        let disc = bb * bb - 4.0 * aa * cc;

        if disc <= 0.0 {
            if current.is_empty() {
                current.push(a);
            }
            push_if_distinct(&mut current, b);
            continue;
        }

        let sqrt_d = disc.sqrt();
        let t1 = (-bb - sqrt_d) / (2.0 * aa);
        let t2 = (-bb + sqrt_d) / (2.0 * aa);

        if t2 <= 0.0 || t1 >= 1.0 || (t2 - t1) <= 1e-4 {
            if current.is_empty() {
                current.push(a);
            }
            push_if_distinct(&mut current, b);
        } else if t1 <= 0.0 && t2 >= 1.0 {
            changed = true;
            flush_segment(&mut segments, &mut current);
        } else if t1 > 0.0 && t2 >= 1.0 {
            changed = true;
            if current.is_empty() {
                current.push(a);
            }
            push_if_distinct(&mut current, lerp_stroke_point(a, b, t1));
            flush_segment(&mut segments, &mut current);
        } else if t1 <= 0.0 && t2 < 1.0 {
            changed = true;
            flush_segment(&mut segments, &mut current);
            current.push(lerp_stroke_point(a, b, t2));
            push_if_distinct(&mut current, b);
        } else {
            changed = true;
            if current.is_empty() {
                current.push(a);
            }
            push_if_distinct(&mut current, lerp_stroke_point(a, b, t1));
            flush_segment(&mut segments, &mut current);
            current.push(lerp_stroke_point(a, b, t2));
            push_if_distinct(&mut current, b);
        }
    }

    flush_segment(&mut segments, &mut current);

    if !changed {
        return (false, vec![stroke.clone()]);
    }

    let out = segments
        .into_iter()
        .map(|pts| Stroke::new(StrokeId::new(), stroke.tool, stroke.color, stroke.base_width_pt, pts))
        .collect();
    (true, out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use minote_core::{ColorRgba, ToolKind};

    fn mk_pt(x: f32, y: f32) -> StrokePoint {
        StrokePoint {
            x,
            y,
            pressure: 0.6,
            tilt_x: 0.0,
            tilt_y: 0.0,
            dt_ms: 10,
        }
    }

    #[test]
    fn fast_two_point_stroke_splits_exactly_at_eraser_circle_boundary() {
        let stroke = Stroke::new(
            StrokeId::new(),
            ToolKind::FountainPen,
            ColorRgba::BLACK,
            3.0,
            vec![mk_pt(0.0, 50.0), mk_pt(100.0, 50.0)],
        );
        let (changed, parts) = erase_partial_stroke(&stroke, PagePoint::new(50.0, 50.0), 10.0);
        assert!(changed);
        assert_eq!(parts.len(), 2);
        assert!((parts[0].points[0].x - 0.0).abs() < 1e-3);
        assert!((parts[0].points[1].x - 40.0).abs() < 1e-3);
        assert!((parts[1].points[0].x - 60.0).abs() < 1e-3);
        assert!((parts[1].points[1].x - 100.0).abs() < 1e-3);
    }
}
