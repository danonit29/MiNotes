use minote_core::{PagePoint, ToolKind};

use crate::ink::{Stroke, StrokePoint};

#[derive(Clone, Debug)]
pub struct StrokeContour {
    pub polygon: Vec<PagePoint>,
}

#[derive(Clone, Copy, Debug)]
pub struct StrokeSegment {
    pub p0: PagePoint,
    pub r0: f32,
    pub p1: PagePoint,
    pub r1: f32,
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
                let dt_s = (f32::from(pt.dt_ms.saturating_sub(p.dt_ms)) / 1000.0).max(0.004);
                let speed = d / dt_s;
                (1.06 - speed * 0.00018).clamp(0.84, 1.06)
            });
            base * (0.44 + 0.94 * pt.pressure) * speed_factor
        }
        ToolKind::BallpointPen => base * (0.88 + 0.24 * pt.pressure),
        ToolKind::Pencil => {
            let tilt_mag = (pt.tilt_x * pt.tilt_x + pt.tilt_y * pt.tilt_y).sqrt().clamp(0.0, 1.0);
            base * (0.55 + 0.75 * pt.pressure) * (1.0 + 0.65 * tilt_mag)
        }
        ToolKind::BrushPen => base * (0.28 + 1.52 * pt.pressure),
        ToolKind::Highlighter => base * 4.2,
        ToolKind::LaserPointer => base * 1.4,
        _ => base,
    }
}

/// Generates RNote-style variable-width capsule segments driven directly by natural pen pressure.
#[must_use]
pub fn build_stroke_segments(stroke: &Stroke) -> Vec<StrokeSegment> {
    let pts = &stroke.points;
    if pts.is_empty() {
        return Vec::new();
    }
    if pts.len() == 1 {
        let r = (width_for_point(stroke.tool, stroke.base_width_pt, &pts[0], None) * 0.5).max(0.25);
        return vec![StrokeSegment {
            p0: pts[0].pos(),
            r0: r,
            p1: pts[0].pos(),
            r1: r,
        }];
    }

    let mut out = Vec::with_capacity(pts.len());
    let mut prev_pt = &pts[0];
    let mut prev_r = (width_for_point(stroke.tool, stroke.base_width_pt, prev_pt, None) * 0.5).max(0.2);

    for i in 1..pts.len() {
        let cur_pt = &pts[i];
        let dx = cur_pt.x - prev_pt.x;
        let dy = cur_pt.y - prev_pt.y;
        let is_last = i + 1 == pts.len();
        if dx * dx + dy * dy < 0.0004 && !is_last {
            continue;
        }
        let cur_r = (width_for_point(stroke.tool, stroke.base_width_pt, cur_pt, Some(prev_pt)) * 0.5)
            .max(0.2);
        out.push(StrokeSegment {
            p0: prev_pt.pos(),
            r0: prev_r,
            p1: cur_pt.pos(),
            r1: cur_r,
        });
        prev_pt = cur_pt;
        prev_r = cur_r;
    }

    if out.is_empty() {
        let r = (width_for_point(stroke.tool, stroke.base_width_pt, &pts[0], None) * 0.5).max(0.25);
        out.push(StrokeSegment {
            p0: pts[0].pos(),
            r0: r,
            p1: pts[0].pos(),
            r1: r,
        });
    }
    out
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
                (base * 1.8).min(total_len * 0.25),
                0.42_f32,
            ),
            ToolKind::BrushPen => (
                (base * 1.2).min(total_len * 0.22),
                (base * 2.5).min(total_len * 0.32),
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
            self.min_factor + (1.0 - self.min_factor) * smooth
        } else {
            1.0
        };
        ts.min(te)
    }
}

/// Generates a closed variable-width outline ribbon with rounded caps, sharp-corner
/// rounding, and pen tapering for GPU / tiny-skia rendering.
#[must_use]
pub fn build_stroke_contour(stroke: &Stroke) -> StrokeContour {
    let pts = &stroke.points;
    if pts.is_empty() {
        return StrokeContour {
            polygon: Vec::new(),
        };
    }

    let mut running_len = Vec::with_capacity(pts.len());
    let mut vectors = Vec::with_capacity(pts.len());
    running_len.push(0.0_f32);
    vectors.push([1.0_f32, 0.0_f32]);

    let mut total_length = 0.0_f32;
    for i in 1..pts.len() {
        let dx = pts[i].x - pts[i - 1].x;
        let dy = pts[i].y - pts[i - 1].y;
        let d = (dx * dx + dy * dy).sqrt();
        total_length += d;
        running_len.push(total_length);
        vectors.push(if d > 1e-4 {
            [dx / d, dy / d]
        } else {
            vectors[i - 1]
        });
    }
    if pts.len() >= 2 {
        vectors[0] = vectors[1];
    }

    // Very short tap / dot stroke -> closed circular dot cap.
    if pts.len() == 1 || total_length < 0.45 {
        let r = (width_for_point(stroke.tool, stroke.base_width_pt, &pts[0], None) * 0.5).max(0.4);
        return StrokeContour {
            polygon: build_dot_cap([pts[0].x, pts[0].y], r),
        };
    }

    let base = stroke.base_width_pt.max(0.5);
    let taper = TaperProfile::for_stroke(stroke.tool, base, total_length);

    let min_dist_sq = (base * 0.12).powi(2);
    let mut left_pts: Vec<[f32; 2]> = Vec::with_capacity(pts.len());
    let mut right_pts: Vec<[f32; 2]> = Vec::with_capacity(pts.len());

    let p0 = [pts[0].x, pts[0].y];
    let mut pl = p0;
    let mut pr = p0;
    let mut prev_vector = vectors[0];
    let mut is_prev_sharp = false;
    let mut last_radius = base * 0.5;

    for i in 0..pts.len() {
        let p = &pts[i];
        let pt = [p.x, p.y];
        let prev = if i > 0 { Some(&pts[i - 1]) } else { None };
        let mut radius = width_for_point(stroke.tool, stroke.base_width_pt, p, prev) * 0.5;
        radius = (radius * taper.factor_at(running_len[i], true)).max(0.05);
        last_radius = radius;

        let cur_vec = vectors[i];
        let next_vec = if i + 1 < pts.len() {
            vectors[i + 1]
        } else {
            cur_vec
        };
        let prev_dpr = v_dot(cur_vec, prev_vector);
        let next_dpr = if i + 1 < pts.len() {
            v_dot(cur_vec, next_vec)
        } else {
            1.0
        };

        let is_sharp = prev_dpr < 0.0 && !is_prev_sharp;
        let is_next_sharp = next_dpr < 0.0;

        if is_sharp || is_next_sharp {
            let offset = v_mul(v_perp(prev_vector), radius);
            let turn_vec = if is_next_sharp { next_vec } else { cur_vec };
            let cross = prev_vector[0] * turn_vec[1] - prev_vector[1] * turn_vec[0];
            const FIXED_PI: f32 = std::f32::consts::PI + 0.0001;
            if cross >= 0.0 {
                // Turning toward left_pts: clamp inner edge to vertex `pt` to prevent self-intersection
                left_pts.push(pt);
                pl = pt;
                let mut tr = pr;
                for step in 0..=10 {
                    let t = step as f32 / 10.0;
                    tr = v_rot_around(v_add(pt, offset), pt, -FIXED_PI * t);
                    right_pts.push(tr);
                }
                pr = tr;
            } else {
                // Turning toward right_pts: clamp inner edge to vertex `pt` to prevent self-intersection
                let mut tl = pl;
                for step in 0..=10 {
                    let t = step as f32 / 10.0;
                    tl = v_rot_around(v_sub(pt, offset), pt, FIXED_PI * t);
                    left_pts.push(tl);
                }
                pl = tl;
                right_pts.push(pt);
                pr = pt;
            }
            is_prev_sharp = is_next_sharp;
            prev_vector = cur_vec;
            continue;
        }
        is_prev_sharp = false;

        if i + 1 == pts.len() {
            let offset = v_mul(v_perp(cur_vec), radius);
            left_pts.push(v_sub(pt, offset));
            right_pts.push(v_add(pt, offset));
            prev_vector = cur_vec;
            continue;
        }

        let dir = v_unit(v_lerp(next_vec, cur_vec, next_dpr.clamp(0.0, 1.0)));
        let offset = v_mul(v_perp(dir), radius);
        let tl = v_sub(pt, offset);
        if i <= 1 || v_dist2(pl, tl) > min_dist_sq {
            left_pts.push(tl);
            pl = tl;
        }
        let tr = v_add(pt, offset);
        if i <= 1 || v_dist2(pr, tr) > min_dist_sq {
            right_pts.push(tr);
            pr = tr;
        }
        prev_vector = cur_vec;
    }

    let first_pt = [pts[0].x, pts[0].y];
    let last_pt = [pts[pts.len() - 1].x, pts[pts.len() - 1].y];
    let mut start_cap = Vec::new();
    let mut end_cap = Vec::new();
    const FIXED_PI: f32 = std::f32::consts::PI + 0.0001;

    if !right_pts.is_empty() {
        for step in 1..=13 {
            let t = step as f32 / 13.0;
            start_cap.push(v_rot_around(right_pts[0], first_pt, FIXED_PI * t));
        }
    }

    let dir = v_perp(v_mul(vectors[vectors.len() - 1], -1.0));
    let start = v_add(last_pt, v_mul(dir, last_radius));
    for step in 1..=14 {
        let t = step as f32 / 14.0;
        end_cap.push(v_rot_around(start, last_pt, FIXED_PI * t));
    }

    let mut polygon = Vec::with_capacity(
        left_pts.len() + end_cap.len() + right_pts.len() + start_cap.len(),
    );
    for p in left_pts {
        polygon.push(PagePoint::new(p[0], p[1]));
    }
    for p in end_cap {
        polygon.push(PagePoint::new(p[0], p[1]));
    }
    for p in right_pts.into_iter().rev() {
        polygon.push(PagePoint::new(p[0], p[1]));
    }
    for p in start_cap {
        polygon.push(PagePoint::new(p[0], p[1]));
    }

    StrokeContour { polygon }
}

fn build_dot_cap(center: [f32; 2], radius: f32) -> Vec<PagePoint> {
    let mut out = Vec::with_capacity(14);
    for step in 0..14 {
        let angle = (step as f32 / 14.0) * std::f32::consts::TAU;
        out.push(PagePoint::new(
            center[0] + radius * angle.cos(),
            center[1] + radius * angle.sin(),
        ));
    }
    out
}

#[inline]
fn v_sub(a: [f32; 2], b: [f32; 2]) -> [f32; 2] {
    [a[0] - b[0], a[1] - b[1]]
}

#[inline]
fn v_add(a: [f32; 2], b: [f32; 2]) -> [f32; 2] {
    [a[0] + b[0], a[1] + b[1]]
}

#[inline]
fn v_mul(a: [f32; 2], s: f32) -> [f32; 2] {
    [a[0] * s, a[1] * s]
}

#[inline]
fn v_perp(a: [f32; 2]) -> [f32; 2] {
    [-a[1], a[0]]
}

#[inline]
fn v_dot(a: [f32; 2], b: [f32; 2]) -> f32 {
    a[0] * b[0] + a[1] * b[1]
}

#[inline]
fn v_dist2(a: [f32; 2], b: [f32; 2]) -> f32 {
    let dx = a[0] - b[0];
    let dy = a[1] - b[1];
    dx * dx + dy * dy
}

#[inline]
fn v_lerp(a: [f32; 2], b: [f32; 2], t: f32) -> [f32; 2] {
    [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t]
}

#[inline]
fn v_unit(a: [f32; 2]) -> [f32; 2] {
    let len = (a[0] * a[0] + a[1] * a[1]).sqrt();
    if len > 1e-5 {
        [a[0] / len, a[1] / len]
    } else {
        [1.0, 0.0]
    }
}

#[inline]
fn v_rot_around(a: [f32; 2], center: [f32; 2], angle: f32) -> [f32; 2] {
    let (s, c) = angle.sin_cos();
    let dx = a[0] - center[0];
    let dy = a[1] - center[1];
    [center[0] + dx * c - dy * s, center[1] + dx * s + dy * c]
}

#[cfg(test)]
mod tests {
    use super::*;
    use minote_core::{ColorRgba, StrokeId};

    fn make_pt(x: f32, y: f32, pressure: f32) -> StrokePoint {
        StrokePoint {
            x,
            y,
            pressure,
            tilt_x: 0.0,
            tilt_y: 0.0,
            dt_ms: 8,
        }
    }

    #[test]
    fn contour_rounds_sharp_corner_and_end_caps() {
        let stroke = Stroke::new(
            StrokeId::new(),
            ToolKind::FountainPen,
            ColorRgba::BLACK,
            4.0,
            vec![
                make_pt(0.0, 0.0, 0.6),
                make_pt(30.0, 0.0, 0.7),
                make_pt(30.0, 30.0, 0.7),
                make_pt(0.0, 30.0, 0.6),
                make_pt(0.0, 5.0, 0.5),
            ],
        );
        let contour = build_stroke_contour(&stroke);
        assert!(contour.polygon.len() > 20);
        assert!(contour
            .polygon
            .iter()
            .all(|p| p.x.is_finite() && p.y.is_finite()));
    }

    #[test]
    fn contour_builds_dot_cap_for_short_tap() {
        let stroke = Stroke::new(
            StrokeId::new(),
            ToolKind::BrushPen,
            ColorRgba::CRIMSON,
            6.0,
            vec![make_pt(12.0, 18.0, 0.8)],
        );
        let contour = build_stroke_contour(&stroke);
        assert_eq!(contour.polygon.len(), 14);
        assert!(contour
            .polygon
            .iter()
            .all(|p| p.x.is_finite() && p.y.is_finite()));
    }
}
