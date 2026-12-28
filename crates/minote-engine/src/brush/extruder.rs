//! Stroke extrusion, self-intersection pivot clamping, chisel-tip highlighter contour,
//! and anti-aliased GPU mesh builder ported from Google Ink (`brush_tip_extruder` & `stroke_anti_aliasing`).

use minote_core::{PagePoint, ToolKind};

use crate::ink::Stroke;

use super::behaviors::{BrushTipSpec, compute_stroke_radii};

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

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct StrokeAaVertex {
    pub position: [f32; 2],
    /// `[edge_label (-1..=1), side_derivative]`
    pub normal_dist: [f32; 2],
    pub color: [f32; 4],
}

#[derive(Clone, Debug, Default)]
pub struct StrokeAaMesh {
    pub vertices: Vec<StrokeAaVertex>,
    pub indices: Vec<u32>,
}

/// Generates RNote-style variable-width capsule segments driven by Google Ink behavioral radii.
#[must_use]
pub fn build_stroke_segments(stroke: &Stroke) -> Vec<StrokeSegment> {
    let pts = &stroke.points;
    if pts.is_empty() {
        return Vec::new();
    }
    let radii = compute_stroke_radii(stroke);
    if pts.len() == 1 {
        let r = radii[0].max(0.25);
        return vec![StrokeSegment {
            p0: pts[0].pos(),
            r0: r,
            p1: pts[0].pos(),
            r1: r,
        }];
    }

    let mut out = Vec::with_capacity(pts.len());
    let mut prev_pt = &pts[0];
    let mut prev_r = radii[0].max(0.2);

    for i in 1..pts.len() {
        let cur_pt = &pts[i];
        let dx = cur_pt.x - prev_pt.x;
        let dy = cur_pt.y - prev_pt.y;
        let is_last = i + 1 == pts.len();
        if dx * dx + dy * dy < 0.0004 && !is_last {
            continue;
        }
        let cur_r = radii[i].max(0.2);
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
        let r = radii[0].max(0.25);
        out.push(StrokeSegment {
            p0: pts[0].pos(),
            r0: r,
            p1: pts[0].pos(),
            r1: r,
        });
    }
    out
}

struct ExtrudedSides {
    left_pts: Vec<[f32; 2]>,
    right_pts: Vec<[f32; 2]>,
    spine_pts: Vec<[f32; 2]>,
    spine_radii: Vec<f32>,
    start_cap: Vec<[f32; 2]>,
    end_cap: Vec<[f32; 2]>,
}

fn extrude_round_sides(stroke: &Stroke) -> Option<ExtrudedSides> {
    let pts = &stroke.points;
    if pts.is_empty() {
        return None;
    }

    let mut vectors = Vec::with_capacity(pts.len());
    vectors.push([1.0_f32, 0.0_f32]);

    let mut total_length = 0.0_f32;
    for i in 1..pts.len() {
        let dx = pts[i].x - pts[i - 1].x;
        let dy = pts[i].y - pts[i - 1].y;
        let d = dx.hypot(dy);
        total_length += d;
        vectors.push(if d > 1e-4 { [dx / d, dy / d] } else { vectors[i - 1] });
    }
    if pts.len() >= 2 {
        vectors[0] = vectors[1];
    }
    if pts.len() == 1 || total_length < 0.45 {
        return None;
    }

    let radii = compute_stroke_radii(stroke);
    let base = stroke.base_width_pt.max(0.5);
    let min_dist_sq = (base * 0.12).powi(2);

    let mut left_pts: Vec<[f32; 2]> = Vec::with_capacity(pts.len());
    let mut right_pts: Vec<[f32; 2]> = Vec::with_capacity(pts.len());
    let mut spine_pts: Vec<[f32; 2]> = Vec::with_capacity(pts.len());
    let mut spine_radii: Vec<f32> = Vec::with_capacity(pts.len());

    let p0 = [pts[0].x, pts[0].y];
    let mut pl = p0;
    let mut pr = p0;
    let mut prev_vector = vectors[0];
    let mut is_prev_sharp = false;
    let mut last_radius = radii[0];

    for i in 0..pts.len() {
        let pt = [pts[i].x, pts[i].y];
        let radius = radii[i].max(0.05);
        last_radius = radius;
        spine_pts.push(pt);
        spine_radii.push(radius);

        let cur_vec = vectors[i];
        let next_vec = if i + 1 < pts.len() { vectors[i + 1] } else { cur_vec };
        let prev_dpr = v_dot(cur_vec, prev_vector);
        let next_dpr = if i + 1 < pts.len() { v_dot(cur_vec, next_vec) } else { 1.0 };

        let is_sharp = prev_dpr < 0.0 && !is_prev_sharp;
        let is_next_sharp = next_dpr < 0.0;

        if is_sharp || is_next_sharp {
            let offset = v_mul(v_perp(prev_vector), radius);
            let turn_vec = if is_next_sharp { next_vec } else { cur_vec };
            let cross = prev_vector[0] * turn_vec[1] - prev_vector[1] * turn_vec[0];
            const FIXED_PI: f32 = std::f32::consts::PI + 0.0001;
            if cross >= 0.0 {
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
            let tl = v_sub(pt, offset);
            let tr = v_add(pt, offset);
            left_pts.push(clamp_backtrack(pl, tl, cur_vec));
            right_pts.push(clamp_backtrack(pr, tr, cur_vec));
            prev_vector = cur_vec;
            continue;
        }

        let dir = v_unit(v_lerp(next_vec, cur_vec, next_dpr.clamp(0.0, 1.0)));
        let offset = v_mul(v_perp(dir), radius);
        let raw_tl = v_sub(pt, offset);
        let tl = if i > 0 { clamp_backtrack(pl, raw_tl, cur_vec) } else { raw_tl };
        if i <= 1 || v_dist2(pl, tl) > min_dist_sq {
            left_pts.push(tl);
            pl = tl;
        }
        let raw_tr = v_add(pt, offset);
        let tr = if i > 0 { clamp_backtrack(pr, raw_tr, cur_vec) } else { raw_tr };
        if i <= 1 || v_dist2(pr, tr) > min_dist_sq {
            right_pts.push(tr);
            pr = tr;
        }
        prev_vector = cur_vec;
    }

    let first_pt = [pts[0].x, pts[0].y];
    let last_pt = [pts[pts.len() - 1].x, pts[pts.len() - 1].y];
    let mut start_cap = Vec::with_capacity(13);
    let mut end_cap = Vec::with_capacity(14);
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

    Some(ExtrudedSides {
        left_pts,
        right_pts,
        spine_pts,
        spine_radii,
        start_cap,
        end_cap,
    })
}

/// Clamps self-intersection backtracking on the inner edge of tight turns (`line_mesh_generation.md`).
#[inline]
fn clamp_backtrack(prev_edge: [f32; 2], candidate: [f32; 2], tangent: [f32; 2]) -> [f32; 2] {
    let delta = v_sub(candidate, prev_edge);
    if v_dot(delta, tangent) < -1e-3 {
        prev_edge
    } else {
        candidate
    }
}

/// Generates a closed variable-width outline ribbon with rounded caps, sharp-corner
/// rounding, and self-intersection pivot clamping for GPU / tiny-skia rendering.
#[must_use]
pub fn build_stroke_contour(stroke: &Stroke) -> StrokeContour {
    if stroke.points.is_empty() {
        return StrokeContour { polygon: Vec::new() };
    }
    if stroke.tool == ToolKind::Highlighter {
        return build_chisel_highlighter_contour(stroke);
    }
    let Some(sides) = extrude_round_sides(stroke) else {
        let radii = compute_stroke_radii(stroke);
        let r = radii.first().copied().unwrap_or(stroke.base_width_pt * 0.5).max(0.4);
        return StrokeContour {
            polygon: build_dot_cap([stroke.points[0].x, stroke.points[0].y], r),
        };
    };

    let mut polygon = Vec::with_capacity(
        sides.left_pts.len() + sides.end_cap.len() + sides.right_pts.len() + sides.start_cap.len(),
    );
    for p in sides.left_pts {
        polygon.push(PagePoint::new(p[0], p[1]));
    }
    for p in sides.end_cap {
        polygon.push(PagePoint::new(p[0], p[1]));
    }
    for p in sides.right_pts.into_iter().rev() {
        polygon.push(PagePoint::new(p[0], p[1]));
    }
    for p in sides.start_cap {
        polygon.push(PagePoint::new(p[0], p[1]));
    }

    StrokeContour { polygon }
}

/// Builds an 8-vertex CCW rounded chisel tip polygon around `center` for `HighlighterVersion::kV1`.
fn chisel_tip_offsets(half_major: f32, half_minor: f32, angle_rad: f32) -> [[f32; 2]; 8] {
    let bevel_x = (half_major * 0.22).min(half_minor * 0.75);
    let bevel_y = (half_minor * 0.30).min(half_major * 0.20);
    let local = [
        [half_major - bevel_x, -half_minor],
        [half_major, -half_minor + bevel_y],
        [half_major, half_minor - bevel_y],
        [half_major - bevel_x, half_minor],
        [-half_major + bevel_x, half_minor],
        [-half_major, half_minor - bevel_y],
        [-half_major, -half_minor + bevel_y],
        [-half_major + bevel_x, -half_minor],
    ];
    let (s, c) = angle_rad.sin_cos();
    let mut out = [[0.0_f32; 2]; 8];
    for (idx, [lx, ly]) in local.into_iter().enumerate() {
        out[idx] = [lx * c - ly * s, lx * s + ly * c];
    }
    out
}

fn extreme_chisel_indices(offsets: &[[f32; 2]; 8], dir: [f32; 2]) -> (usize, usize) {
    let mut left_idx = 0usize;
    let mut right_idx = 0usize;
    let mut max_cross = f32::NEG_INFINITY;
    let mut min_cross = f32::INFINITY;
    for (idx, off) in offsets.iter().enumerate() {
        // Screen/page coordinates have +Y down, so cross(dir, off) > 0 is right-hand and < 0 is left-hand,
        // or consistently opposing sides; keeping opposite signs gives valid left/right envelope pairs.
        let cross = dir[0] * off[1] - dir[1] * off[0];
        if cross > max_cross {
            max_cross = cross;
            right_idx = idx;
        }
        if cross < min_cross {
            min_cross = cross;
            left_idx = idx;
        }
    }
    (left_idx, right_idx)
}

fn push_chisel_arc_ccw(
    out: &mut Vec<[f32; 2]>,
    center: [f32; 2],
    offsets: &[[f32; 2]; 8],
    from_idx: usize,
    to_idx: usize,
) {
    let mut idx = from_idx;
    out.push(v_add(center, offsets[idx]));
    while idx != to_idx {
        idx = (idx + 1) % 8;
        out.push(v_add(center, offsets[idx]));
    }
}

/// Builds a swept chisel-tip highlighter polygon ported from Google Ink (`HighlighterVersion::kV1`).
#[must_use]
pub fn build_chisel_highlighter_contour(stroke: &Stroke) -> StrokeContour {
    let pts = &stroke.points;
    if pts.is_empty() {
        return StrokeContour { polygon: Vec::new() };
    }
    let tip = BrushTipSpec::for_tool(ToolKind::Highlighter);
    let (aspect, default_angle) = match tip {
        BrushTipSpec::Chisel { aspect, angle_rad } => (aspect, angle_rad),
        BrushTipSpec::Round => (1.0, 0.0),
    };
    let half_major = (stroke.base_width_pt * 2.1).max(1.2);
    let half_minor = (half_major * aspect).max(0.6);

    if pts.len() == 1 {
        let offsets = chisel_tip_offsets(half_major, half_minor, default_angle);
        let c = [pts[0].x, pts[0].y];
        let polygon = offsets
            .into_iter()
            .map(|o| PagePoint::new(c[0] + o[0], c[1] + o[1]))
            .collect();
        return StrokeContour { polygon };
    }

    let mut clean_pts: Vec<[f32; 2]> = Vec::with_capacity(pts.len());
    let mut angles: Vec<f32> = Vec::with_capacity(pts.len());
    for p in pts {
        let pos = [p.x, p.y];
        if let Some(last) = clean_pts.last()
            && v_dist2(*last, pos) < 0.04
        {
            continue;
        }
        clean_pts.push(pos);
        angles.push(BrushTipSpec::Chisel { aspect, angle_rad: default_angle }.resolved_angle(p));
    }
    if clean_pts.len() == 1 {
        let offsets = chisel_tip_offsets(half_major, half_minor, angles[0]);
        let c = clean_pts[0];
        let polygon = offsets
            .into_iter()
            .map(|o| PagePoint::new(c[0] + o[0], c[1] + o[1]))
            .collect();
        return StrokeContour { polygon };
    }

    let mut dirs = Vec::with_capacity(clean_pts.len());
    for i in 0..clean_pts.len() {
        let dir = if i + 1 < clean_pts.len() {
            v_unit(v_sub(clean_pts[i + 1], clean_pts[i]))
        } else {
            v_unit(v_sub(clean_pts[i], clean_pts[i - 1]))
        };
        dirs.push(dir);
    }

    let n = clean_pts.len();
    let mut left_pts: Vec<[f32; 2]> = Vec::with_capacity(n * 2);
    let mut right_pts: Vec<[f32; 2]> = Vec::with_capacity(n * 2);

    let first_off = chisel_tip_offsets(half_major, half_minor, angles[0]);
    let (l0, r0) = extreme_chisel_indices(&first_off, dirs[0]);
    left_pts.push(v_add(clean_pts[0], first_off[l0]));
    right_pts.push(v_add(clean_pts[0], first_off[r0]));

    for i in 1..(n - 1) {
        let off = chisel_tip_offsets(half_major, half_minor, angles[i]);
        let prev_d = dirs[i - 1];
        let next_d = dirs[i];
        let (li_prev, ri_prev) = extreme_chisel_indices(&off, prev_d);
        let (li_next, ri_next) = extreme_chisel_indices(&off, next_d);
        let turn = prev_d[0] * next_d[1] - prev_d[1] * next_d[0];
        if turn >= 0.0 {
            push_chisel_arc_ccw(&mut left_pts, clean_pts[i], &off, li_prev, li_next);
            let cand_r = v_add(clean_pts[i], off[ri_next]);
            let Some(&prev_r) = right_pts.last() else {
                continue;
            };
            right_pts.push(clamp_backtrack(prev_r, cand_r, next_d));
        } else {
            let cand_l = v_add(clean_pts[i], off[li_next]);
            let Some(&prev_l) = left_pts.last() else {
                continue;
            };
            left_pts.push(clamp_backtrack(prev_l, cand_l, next_d));
            push_chisel_arc_ccw(&mut right_pts, clean_pts[i], &off, ri_prev, ri_next);
        }
    }

    let last_off = chisel_tip_offsets(half_major, half_minor, angles[n - 1]);
    let (ln, rn) = extreme_chisel_indices(&last_off, dirs[n - 1]);
    let mut end_cap = Vec::with_capacity(8);
    push_chisel_arc_ccw(&mut end_cap, clean_pts[n - 1], &last_off, ln, rn);

    let mut start_cap = Vec::with_capacity(8);
    push_chisel_arc_ccw(&mut start_cap, clean_pts[0], &first_off, r0, l0);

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

/// Builds an indexed anti-aliased triangle mesh compatible with `shaders/ink.wgsl`.
#[must_use]
pub fn build_stroke_aa_mesh(stroke: &Stroke) -> StrokeAaMesh {
    let mut mesh = StrokeAaMesh::default();
    let Some(sides) = extrude_round_sides(stroke) else {
        return mesh;
    };
    let color = [
        f32::from(stroke.color.r) / 255.0,
        f32::from(stroke.color.g) / 255.0,
        f32::from(stroke.color.b) / 255.0,
        f32::from(stroke.color.a) / 255.0,
    ];
    let count = sides.spine_pts.len().min(sides.left_pts.len()).min(sides.right_pts.len());
    if count < 2 {
        return mesh;
    }

    mesh.vertices.reserve(count * 3 + sides.start_cap.len() + sides.end_cap.len() + 2);
    mesh.indices.reserve((count - 1) * 12 + (sides.start_cap.len() + sides.end_cap.len()) * 3);

    for i in 0..count {
        let deriv = 1.0 / sides.spine_radii[i].max(0.25);
        mesh.vertices.push(StrokeAaVertex {
            position: sides.left_pts[i],
            normal_dist: [-1.0, deriv],
            color,
        });
        mesh.vertices.push(StrokeAaVertex {
            position: sides.spine_pts[i],
            normal_dist: [0.0, deriv],
            color,
        });
        mesh.vertices.push(StrokeAaVertex {
            position: sides.right_pts[i],
            normal_dist: [1.0, deriv],
            color,
        });
    }

    for i in 0..(count - 1) {
        let b0 = (i * 3) as u32;
        let b1 = ((i + 1) * 3) as u32;
        mesh.indices.extend_from_slice(&[b0, b0 + 1, b1 + 1, b0, b1 + 1, b1]);
        mesh.indices.extend_from_slice(&[b0 + 1, b0 + 2, b1 + 2, b0 + 1, b1 + 2, b1 + 1]);
    }

    if !sides.start_cap.is_empty() {
        let center_idx = mesh.vertices.len() as u32;
        let d0 = 1.0 / sides.spine_radii[0].max(0.25);
        mesh.vertices.push(StrokeAaVertex {
            position: sides.spine_pts[0],
            normal_dist: [0.0, d0],
            color,
        });
        let first_ring = mesh.vertices.len() as u32;
        for &p in &sides.start_cap {
            mesh.vertices.push(StrokeAaVertex {
                position: p,
                normal_dist: [1.0, d0],
                color,
            });
        }
        for i in 0..(sides.start_cap.len().saturating_sub(1)) {
            let v1 = first_ring + i as u32;
            mesh.indices.extend_from_slice(&[center_idx, v1, v1 + 1]);
        }
    }

    if !sides.end_cap.is_empty() {
        let center_idx = mesh.vertices.len() as u32;
        let dn = 1.0 / sides.spine_radii[count - 1].max(0.25);
        mesh.vertices.push(StrokeAaVertex {
            position: sides.spine_pts[count - 1],
            normal_dist: [0.0, dn],
            color,
        });
        let first_ring = mesh.vertices.len() as u32;
        for &p in &sides.end_cap {
            mesh.vertices.push(StrokeAaVertex {
                position: p,
                normal_dist: [1.0, dn],
                color,
            });
        }
        for i in 0..(sides.end_cap.len().saturating_sub(1)) {
            let v1 = first_ring + i as u32;
            mesh.indices.extend_from_slice(&[center_idx, v1, v1 + 1]);
        }
    }

    mesh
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
    let len = a[0].hypot(a[1]);
    if len > 1e-5 { [a[0] / len, a[1] / len] } else { [1.0, 0.0] }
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
    use crate::ink::StrokePoint;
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
        assert!(contour.polygon.iter().all(|p| p.x.is_finite() && p.y.is_finite()));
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
        assert!(contour.polygon.iter().all(|p| p.x.is_finite() && p.y.is_finite()));
    }

    #[test]
    fn chisel_highlighter_contour_covers_centerline_and_has_finite_vertices() {
        let stroke = Stroke::new(
            StrokeId::new(),
            ToolKind::Highlighter,
            ColorRgba::YELLOW,
            3.0,
            vec![make_pt(20.0, 50.0, 0.5), make_pt(180.0, 50.0, 0.5)],
        );
        let contour = build_chisel_highlighter_contour(&stroke);
        assert!(contour.polygon.len() >= 8);
        assert!(contour.polygon.iter().all(|p| p.x.is_finite() && p.y.is_finite()));
        let min_y = contour.polygon.iter().map(|p| p.y).fold(f32::INFINITY, f32::min);
        let max_y = contour.polygon.iter().map(|p| p.y).fold(f32::NEG_INFINITY, f32::max);
        assert!(min_y < 48.0 && max_y > 52.0);
    }

    #[test]
    fn aa_mesh_builds_valid_indexed_triangles() {
        let stroke = Stroke::new(
            StrokeId::new(),
            ToolKind::FountainPen,
            ColorRgba::BLUE,
            4.0,
            vec![
                make_pt(0.0, 0.0, 0.5),
                make_pt(25.0, 10.0, 0.8),
                make_pt(50.0, 12.0, 0.6),
            ],
        );
        let mesh = build_stroke_aa_mesh(&stroke);
        assert!(!mesh.vertices.is_empty());
        assert_eq!(mesh.indices.len() % 3, 0);
        let vlen = mesh.vertices.len() as u32;
        assert!(mesh.indices.iter().all(|&idx| idx < vlen));
    }
}
