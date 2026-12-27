//! Lasso polygon selection, shape hit-testing, and selection transform operations.

use minote_core::{ColorRgba, ObjectId, PagePoint, PageTransform, StrokeId};

use super::spatial_index::StrokeSpatialIndex;
use crate::document::{ImageObject, ShapeKind, ShapeObject, TapeObject, TextObject};
use crate::ink::Stroke;
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum RotateHandleSide {
    Top,
    #[default]
    Right,
    Bottom,
    Left,
}

#[derive(Clone, Debug, Default)]
pub struct LassoState {
    pub page_index: Option<usize>,
    pub drawing: bool,
    pub polygon: Vec<PagePoint>,
    pub selected_strokes: Vec<StrokeId>,
    pub selected_shapes: Vec<ObjectId>,
    pub selected_texts: Vec<ObjectId>,
    pub selected_images: Vec<ObjectId>,
    pub selected_tapes: Vec<ObjectId>,
    pub selected_bounds: Option<[f32; 4]>,
    /// Oriented preview box `[cx, cy, half_w, half_h, angle_rad]` while rotating.
    pub preview_box: Option<[f32; 5]>,
    pub rotate_side: RotateHandleSide,
}

impl LassoState {
    #[must_use]
    pub fn has_selection(&self) -> bool {
        !self.selected_strokes.is_empty()
            || !self.selected_shapes.is_empty()
            || !self.selected_texts.is_empty()
            || !self.selected_images.is_empty()
            || !self.selected_tapes.is_empty()
    }

    pub fn clear(&mut self) {
        *self = Self::default();
    }

    /// Recomputes the union bounding box of every selected stroke, shape and text block.
    pub fn recompute_bounds(&mut self, strokes: &[Stroke], shapes: &[ShapeObject], texts: &[TextObject]) {
        self.recompute_bounds_with_images(strokes, shapes, texts, &[]);
    }

    /// Recomputes the union bounding box including selected image/SVG objects.
    pub fn recompute_bounds_with_images(
        &mut self,
        strokes: &[Stroke],
        shapes: &[ShapeObject],
        texts: &[TextObject],
        images: &[ImageObject],
    ) {
        self.recompute_bounds_with_all(strokes, shapes, texts, images, &[]);
    }

    /// Recomputes the union bounding box including selected images and study tapes.
    pub fn recompute_bounds_with_all(
        &mut self,
        strokes: &[Stroke],
        shapes: &[ShapeObject],
        texts: &[TextObject],
        images: &[ImageObject],
        tapes: &[TapeObject],
    ) {
        let mut b = [f32::INFINITY, f32::INFINITY, f32::NEG_INFINITY, f32::NEG_INFINITY];
        let mut any = false;
        let mut grow = |r: [f32; 4]| {
            b[0] = b[0].min(r[0]);
            b[1] = b[1].min(r[1]);
            b[2] = b[2].max(r[2]);
            b[3] = b[3].max(r[3]);
            any = true;
        };
        for s in strokes.iter().filter(|s| self.selected_strokes.contains(&s.id)) {
            grow(s.bbox);
        }
        for sh in shapes.iter().filter(|s| self.selected_shapes.contains(&s.id)) {
            grow(rotated_rect_bounds(sh.rect_pt, sh.rotation_rad));
        }
        for t in texts.iter().filter(|t| self.selected_texts.contains(&t.id)) {
            grow(rotated_rect_bounds(t.rect_pt, t.rotation_rad));
        }
        for img in images.iter().filter(|i| self.selected_images.contains(&i.id)) {
            grow(rotated_rect_bounds(img.rect_pt, img.rotation_rad));
        }
        for tp in tapes.iter().filter(|t| self.selected_tapes.contains(&t.id)) {
            grow(normalized_rect(tp.rect_pt));
        }
        self.selected_bounds = any.then_some(b);
    }

    /// Finalizes a lasso gesture: a tiny gesture is a tap-select, otherwise a polygon region select.
    pub fn select_on_page(
        &mut self,
        page_index: usize,
        strokes: &[Stroke],
        index: &StrokeSpatialIndex,
        shapes: &[ShapeObject],
        texts: &[TextObject],
    ) {
        self.select_on_page_with_images(page_index, strokes, index, shapes, texts, &[]);
    }

    /// Finalizes a lasso gesture including page image/SVG objects.
    pub fn select_on_page_with_images(
        &mut self,
        page_index: usize,
        strokes: &[Stroke],
        index: &StrokeSpatialIndex,
        shapes: &[ShapeObject],
        texts: &[TextObject],
        images: &[ImageObject],
    ) {
        self.select_on_page_with_all(page_index, strokes, index, shapes, texts, images, &[]);
    }

    /// Selects the topmost single object (tape / shape / text / image / stroke) at `pt`
    /// with a generous touch-friendly hit radius. Returns `true` if something was selected.
    #[allow(clippy::too_many_arguments)]
    pub fn select_single_at_point(
        &mut self,
        page_index: usize,
        pt: PagePoint,
        strokes: &[Stroke],
        index: &StrokeSpatialIndex,
        shapes: &[ShapeObject],
        texts: &[TextObject],
        images: &[ImageObject],
        tapes: &[TapeObject],
    ) -> bool {
        self.selected_strokes.clear();
        self.selected_shapes.clear();
        self.selected_texts.clear();
        self.selected_images.clear();
        self.selected_tapes.clear();
        self.selected_bounds = None;
        self.page_index = None;

        if let Some(tp) = tapes.iter().rev().find(|t| point_hits_tape(pt, t, 8.0)) {
            self.selected_tapes.push(tp.id);
        } else if let Some(sh) = shapes.iter().rev().find(|s| point_hits_shape(pt, s, 9.0)) {
            self.selected_shapes.push(sh.id);
        } else if let Some(tx) = texts.iter().rev().find(|t| point_hits_text(pt, t, 8.0)) {
            self.selected_texts.push(tx.id);
        } else if let Some(img) = images.iter().rev().find(|i| point_hits_image(pt, i, 8.0)) {
            self.selected_images.push(img.id);
        } else {
            let cands = index.query_rect(pt.x - 10.0, pt.y - 10.0, pt.x + 10.0, pt.y + 10.0);
            if let Some(s) = strokes
                .iter()
                .rev()
                .find(|s| cands.contains(&s.id) && stroke_near_point(s, pt, 10.0))
            {
                self.selected_strokes.push(s.id);
            }
        }
        self.recompute_bounds_with_all(strokes, shapes, texts, images, tapes);
        self.rotate_side = RotateHandleSide::Right;
        let hit = self.has_selection();
        self.page_index = hit.then_some(page_index);
        hit
    }

    /// Finalizes a lasso gesture including page images and study tapes.
    #[allow(clippy::too_many_arguments)]
    pub fn select_on_page_with_all(
        &mut self,
        page_index: usize,
        strokes: &[Stroke],
        index: &StrokeSpatialIndex,
        shapes: &[ShapeObject],
        texts: &[TextObject],
        images: &[ImageObject],
        tapes: &[TapeObject],
    ) {
        self.selected_strokes.clear();
        self.selected_shapes.clear();
        self.selected_texts.clear();
        self.selected_images.clear();
        self.selected_tapes.clear();
        self.selected_bounds = None;
        self.page_index = None;

        let path_len: f32 = self
            .polygon
            .windows(2)
            .map(|w| ((w[1].x - w[0].x).powi(2) + (w[1].y - w[0].y).powi(2)).sqrt())
            .sum();
        if path_len < 6.0 {
            let Some(pt) = self.polygon.first().copied() else {
                return;
            };
            let _ = self.select_single_at_point(page_index, pt, strokes, index, shapes, texts, images, tapes);
            return;
        } else if self.polygon.len() >= 3 {
            let (sel, _) = self.hit_test(strokes, index);
            self.selected_strokes = sel;
            for sh in shapes {
                if shape_sample_points(sh)
                    .into_iter()
                    .any(|p| point_in_polygon(p, &self.polygon))
                {
                    self.selected_shapes.push(sh.id);
                }
            }
            for t in texts {
                if rect_sample_points(t.rect_pt, t.rotation_rad)
                    .iter()
                    .any(|p| point_in_polygon(*p, &self.polygon))
                {
                    self.selected_texts.push(t.id);
                }
            }
            for img in images {
                if rect_sample_points(img.rect_pt, img.rotation_rad)
                    .iter()
                    .any(|p| point_in_polygon(*p, &self.polygon))
                {
                    self.selected_images.push(img.id);
                }
            }
            for tp in tapes {
                if rect_sample_points(tp.rect_pt, 0.0)
                    .iter()
                    .any(|p| point_in_polygon(*p, &self.polygon))
                {
                    self.selected_tapes.push(tp.id);
                }
            }
        }
        self.recompute_bounds_with_all(strokes, shapes, texts, images, tapes);
        self.rotate_side = RotateHandleSide::Right;
        self.page_index = self.has_selection().then_some(page_index);
    }

    #[must_use]
    pub fn hit_test(
        &self,
        strokes: &[Stroke],
        index: &StrokeSpatialIndex,
    ) -> (Vec<StrokeId>, Option<[f32; 4]>) {
        if self.polygon.len() < 3 {
            return (Vec::new(), None);
        }
        let mut min_x = f32::INFINITY;
        let mut min_y = f32::INFINITY;
        let mut max_x = f32::NEG_INFINITY;
        let mut max_y = f32::NEG_INFINITY;
        for p in &self.polygon {
            min_x = min_x.min(p.x);
            min_y = min_y.min(p.y);
            max_x = max_x.max(p.x);
            max_y = max_y.max(p.y);
        }

        let candidates = index.query_rect(min_x, min_y, max_x, max_y);
        let mut selected = Vec::new();
        let mut sb = [f32::INFINITY, f32::INFINITY, f32::NEG_INFINITY, f32::NEG_INFINITY];

        for s in strokes {
            if !candidates.contains(&s.id) {
                continue;
            }
            if s.points.iter().any(|p| point_in_polygon(p.pos(), &self.polygon)) {
                selected.push(s.id);
                sb[0] = sb[0].min(s.bbox[0]);
                sb[1] = sb[1].min(s.bbox[1]);
                sb[2] = sb[2].max(s.bbox[2]);
                sb[3] = sb[3].max(s.bbox[3]);
            }
        }
        let bounds = (!selected.is_empty()).then_some(sb);
        (selected, bounds)
    }
}

#[must_use]
pub fn point_in_polygon(pt: PagePoint, poly: &[PagePoint]) -> bool {
    let mut inside = false;
    let n = poly.len();
    if n < 3 {
        return false;
    }
    let mut j = n - 1;
    for i in 0..n {
        let xi = poly[i].x;
        let yi = poly[i].y;
        let xj = poly[j].x;
        let yj = poly[j].y;
        let intersect = ((yi > pt.y) != (yj > pt.y))
            && (pt.x < (xj - xi) * (pt.y - yi) / ((yj - yi).abs().max(1e-6) * (yj - yi).signum()) + xi);
        if intersect {
            inside = !inside;
        }
        j = i;
    }
    inside
}

#[must_use]
pub fn normalized_rect(r: [f32; 4]) -> [f32; 4] {
    [r[0].min(r[2]), r[1].min(r[3]), r[0].max(r[2]), r[1].max(r[3])]
}

#[must_use]
pub fn rotated_rect_bounds(rect_pt: [f32; 4], rotation_rad: f32) -> [f32; 4] {
    let r = normalized_rect(rect_pt);
    if rotation_rad.abs() <= 1e-4 {
        return r;
    }
    let (cx, cy) = ((r[0] + r[2]) * 0.5, (r[1] + r[3]) * 0.5);
    let (ca, sa) = (rotation_rad.cos(), rotation_rad.sin());
    let corners = [(r[0], r[1]), (r[2], r[1]), (r[2], r[3]), (r[0], r[3])];
    let mut b = [f32::INFINITY, f32::INFINITY, f32::NEG_INFINITY, f32::NEG_INFINITY];
    for (x, y) in corners {
        let dx = x - cx;
        let dy = y - cy;
        let rx = cx + dx * ca - dy * sa;
        let ry = cy + dx * sa + dy * ca;
        b[0] = b[0].min(rx);
        b[1] = b[1].min(ry);
        b[2] = b[2].max(rx);
        b[3] = b[3].max(ry);
    }
    b
}

#[must_use]
pub fn side_midpoint_and_handle(sb: [f32; 4], side: RotateHandleSide, offset_pt: f32) -> (PagePoint, PagePoint) {
    let cx = (sb[0] + sb[2]) * 0.5;
    let cy = (sb[1] + sb[3]) * 0.5;
    match side {
        RotateHandleSide::Top => (PagePoint::new(cx, sb[1]), PagePoint::new(cx, sb[1] - offset_pt)),
        RotateHandleSide::Right => (PagePoint::new(sb[2], cy), PagePoint::new(sb[2] + offset_pt, cy)),
        RotateHandleSide::Bottom => (PagePoint::new(cx, sb[3]), PagePoint::new(cx, sb[3] + offset_pt)),
        RotateHandleSide::Left => (PagePoint::new(sb[0], cy), PagePoint::new(sb[0] - offset_pt, cy)),
    }
}

#[must_use]
pub fn nearest_side_to_point(sb: [f32; 4], pt: PagePoint) -> RotateHandleSide {
    let sides = [
        RotateHandleSide::Top,
        RotateHandleSide::Right,
        RotateHandleSide::Bottom,
        RotateHandleSide::Left,
    ];
    sides
        .into_iter()
        .min_by(|&a, &b| {
            let (ma, _) = side_midpoint_and_handle(sb, a, 0.0);
            let (mb, _) = side_midpoint_and_handle(sb, b, 0.0);
            ma.distance_to(pt).total_cmp(&mb.distance_to(pt))
        })
        .unwrap_or(RotateHandleSide::Right)
}

/// Resolves the best visible `(side, stem_anchor_pt, handle_pos_pt)` avoiding toolbar & viewport edges.
#[must_use]
pub fn resolve_lasso_rotate_handle(
    sb: [f32; 4],
    preferred: RotateHandleSide,
    xf: &PageTransform,
    viewport_w: f32,
    viewport_h: f32,
    dpi_scale: f32,
) -> (RotateHandleSide, PagePoint, PagePoint) {
    let s = xf.scale.max(0.25);
    let offset_pt = (24.0 * dpi_scale) / s;
    let edge_pad = 16.0 * dpi_scale;
    let top_pad = 54.0 * dpi_scale;
    let fits = |pt: PagePoint| -> bool {
        let sp = xf.page_to_screen(pt);
        sp.x >= edge_pad
            && sp.x <= (viewport_w - edge_pad).max(edge_pad + 1.0)
            && sp.y >= top_pad
            && sp.y <= (viewport_h - edge_pad).max(top_pad + 1.0)
    };
    let candidates = [
        preferred,
        RotateHandleSide::Right,
        RotateHandleSide::Left,
        RotateHandleSide::Bottom,
        RotateHandleSide::Top,
    ];
    for side in candidates {
        let (anchor, handle) = side_midpoint_and_handle(sb, side, offset_pt);
        if fits(handle) {
            return (side, anchor, handle);
        }
    }
    let (anchor, handle) = side_midpoint_and_handle(sb, preferred, offset_pt);
    let sp = xf.page_to_screen(handle);
    let clamped = minote_core::ScreenPoint {
        x: sp.x.clamp(edge_pad, (viewport_w - edge_pad).max(edge_pad + 1.0)),
        y: sp.y.clamp(top_pad, (viewport_h - edge_pad).max(top_pad + 1.0)),
    };
    (preferred, anchor, xf.screen_to_page(clamped))
}

#[must_use]
pub fn is_outer_corner_rotate_hit(sb: [f32; 4], pt: PagePoint, xf_scale: f32) -> bool {
    let inside_box = pt.x >= sb[0] && pt.x <= sb[2] && pt.y >= sb[1] && pt.y <= sb[3];
    if inside_box {
        return false;
    }
    let r = 22.0 / xf_scale.max(0.25);
    let corners = [(sb[0], sb[1]), (sb[2], sb[1]), (sb[0], sb[3])];
    corners
        .into_iter()
        .any(|(cx, cy)| ((pt.x - cx).powi(2) + (pt.y - cy).powi(2)).sqrt() <= r)
}

#[must_use]
pub fn rotate_handle_side_by_angle(side: RotateHandleSide, delta_rad: f32) -> RotateHandleSide {
    use std::f32::consts::{FRAC_PI_2, PI};
    let base = match side {
        RotateHandleSide::Top => -FRAC_PI_2,
        RotateHandleSide::Right => 0.0,
        RotateHandleSide::Bottom => FRAC_PI_2,
        RotateHandleSide::Left => PI,
    };
    let ang = (base + delta_rad).rem_euclid(std::f32::consts::TAU);
    if ang < std::f32::consts::FRAC_PI_4 || ang >= 7.0 * std::f32::consts::FRAC_PI_4 {
        RotateHandleSide::Right
    } else if ang < 3.0 * std::f32::consts::FRAC_PI_4 {
        RotateHandleSide::Bottom
    } else if ang < 5.0 * std::f32::consts::FRAC_PI_4 {
        RotateHandleSide::Left
    } else {
        RotateHandleSide::Top
    }
}

/// Returns `(handle_pos_pt, flipped_to_bottom)` in page coordinates for the Lasso rotation handle.
#[must_use]
pub fn lasso_rotate_handle_pos(sb: [f32; 4], scale: f32) -> (PagePoint, bool) {
    let s = scale.max(0.25);
    let offset = 24.0 / s;
    let cx = (sb[0] + sb[2]) * 0.5;
    if sb[1] - offset < 8.0 {
        (PagePoint::new(cx, sb[3] + offset), true)
    } else {
        (PagePoint::new(cx, sb[1] - offset), false)
    }
}

fn unrotate_point(pt: PagePoint, rect_pt: [f32; 4], rotation_rad: f32) -> PagePoint {
    if rotation_rad.abs() <= 1e-4 {
        return pt;
    }
    let (cx, cy) = ((rect_pt[0] + rect_pt[2]) * 0.5, (rect_pt[1] + rect_pt[3]) * 0.5);
    let (ca, sa) = ((-rotation_rad).cos(), (-rotation_rad).sin());
    let (dx, dy) = (pt.x - cx, pt.y - cy);
    PagePoint::new(cx + dx * ca - dy * sa, cy + dx * sa + dy * ca)
}

#[must_use]
pub fn point_hits_text(pt: PagePoint, text: &TextObject, tol_pt: f32) -> bool {
    let local = unrotate_point(pt, text.rect_pt, text.rotation_rad);
    point_in_rect(local, text.rect_pt, tol_pt)
}

#[must_use]
pub fn point_hits_image(pt: PagePoint, image: &ImageObject, tol_pt: f32) -> bool {
    let local = unrotate_point(pt, image.rect_pt, image.rotation_rad);
    point_in_rect(local, image.rect_pt, tol_pt)
}

fn rect_sample_points(rect_pt: [f32; 4], rotation_rad: f32) -> [PagePoint; 5] {
    let r = normalized_rect(rect_pt);
    let (cx, cy) = ((r[0] + r[2]) * 0.5, (r[1] + r[3]) * 0.5);
    let rot = |x: f32, y: f32| {
        if rotation_rad.abs() <= 1e-4 {
            PagePoint::new(x, y)
        } else {
            let (ca, sa) = (rotation_rad.cos(), rotation_rad.sin());
            let (dx, dy) = (x - cx, y - cy);
            PagePoint::new(cx + dx * ca - dy * sa, cy + dx * sa + dy * ca)
        }
    };
    [
        rot(r[0], r[1]),
        rot(r[2], r[1]),
        rot(r[2], r[3]),
        rot(r[0], r[3]),
        PagePoint::new(cx, cy),
    ]
}

fn point_in_rect(pt: PagePoint, r: [f32; 4], pad: f32) -> bool {
    let r = normalized_rect(r);
    pt.x >= r[0] - pad && pt.x <= r[2] + pad && pt.y >= r[1] - pad && pt.y <= r[3] + pad
}

fn dist_to_segment(p: PagePoint, a: PagePoint, b: PagePoint) -> f32 {
    let (abx, aby) = (b.x - a.x, b.y - a.y);
    let len2 = abx * abx + aby * aby;
    let t = if len2 < 1e-9 {
        0.0
    } else {
        (((p.x - a.x) * abx + (p.y - a.y) * aby) / len2).clamp(0.0, 1.0)
    };
    let (qx, qy) = (a.x + abx * t, a.y + aby * t);
    ((p.x - qx).powi(2) + (p.y - qy).powi(2)).sqrt()
}

fn stroke_near_point(s: &Stroke, pt: PagePoint, tol: f32) -> bool {
    if s.points.len() == 1 {
        return s.points[0].pos().distance_to(pt) <= tol;
    }
    s.points
        .windows(2)
        .any(|w| dist_to_segment(pt, w[0].pos(), w[1].pos()) <= tol)
}

fn shape_sample_points(sh: &ShapeObject) -> Vec<PagePoint> {
    let r = normalized_rect(sh.rect_pt);
    let (cx, cy) = ((r[0] + r[2]) * 0.5, (r[1] + r[3]) * 0.5);
    if matches!(
        sh.kind,
        ShapeKind::Line | ShapeKind::Arrow | ShapeKind::ElbowArrow | ShapeKind::CurvedArrow
    ) {
        let [ax, ay, bx, by] = sh.rect_pt;
        return (0..=8)
            .map(|i| {
                let t = i as f32 / 8.0;
                PagePoint::new(ax + (bx - ax) * t, ay + (by - ay) * t)
            })
            .collect();
    }
    vec![
        PagePoint::new(r[0], r[1]),
        PagePoint::new(r[2], r[1]),
        PagePoint::new(r[2], r[3]),
        PagePoint::new(r[0], r[3]),
        PagePoint::new(cx, r[1]),
        PagePoint::new(cx, r[3]),
        PagePoint::new(r[0], cy),
        PagePoint::new(r[2], cy),
        PagePoint::new(cx, cy),
    ]
}

/// Hit test of a page point against a shape outline (or its filled area / grid block).
#[must_use]
pub fn point_hits_shape(pt: PagePoint, shape: &ShapeObject, tol_pt: f32) -> bool {
    let pt = unrotate_point(pt, shape.rect_pt, shape.rotation_rad);
    let tol = tol_pt + shape.stroke_width_pt * 0.5;
    let r = normalized_rect(shape.rect_pt);
    let (x0, y0, x1, y1) = (r[0], r[1], r[2], r[3]);
    let (cx, cy) = ((x0 + x1) * 0.5, (y0 + y1) * 0.5);
    let inside = pt.x >= x0 && pt.x <= x1 && pt.y >= y0 && pt.y <= y1;
    let filled = shape.fill_color.is_some();
    match shape.kind {
        ShapeKind::Line | ShapeKind::Arrow => {
            let [ax, ay, bx, by] = shape.rect_pt;
            dist_to_segment(pt, PagePoint::new(ax, ay), PagePoint::new(bx, by)) <= tol
        }
        ShapeKind::ElbowArrow => {
            let [ax, ay, bx, by] = shape.rect_pt;
            let mx = (ax + bx) * 0.5;
            dist_to_segment(pt, PagePoint::new(ax, ay), PagePoint::new(mx, ay)) <= tol
                || dist_to_segment(pt, PagePoint::new(mx, ay), PagePoint::new(mx, by)) <= tol
                || dist_to_segment(pt, PagePoint::new(mx, by), PagePoint::new(bx, by)) <= tol
        }
        ShapeKind::CurvedArrow => {
            let [ax, ay, bx, by] = shape.rect_pt;
            let (c1x, c1y) = (ax + (bx - ax) * 0.55, ay);
            let (c2x, c2y) = (ax + (bx - ax) * 0.45, by);
            let mut prev = PagePoint::new(ax, ay);
            for i in 1..=12 {
                let t = i as f32 / 12.0;
                let u = 1.0 - t;
                let x = u * u * u * ax + 3.0 * u * u * t * c1x + 3.0 * u * t * t * c2x + t * t * t * bx;
                let y = u * u * u * ay + 3.0 * u * u * t * c1y + 3.0 * u * t * t * c2y + t * t * t * by;
                let cur = PagePoint::new(x, y);
                if dist_to_segment(pt, prev, cur) <= tol {
                    return true;
                }
                prev = cur;
            }
            false
        }
        ShapeKind::Rectangle | ShapeKind::RoundedRectangle => {
            if inside && filled {
                return true;
            }
            let dx = (x0 - pt.x).max(0.0).max(pt.x - x1);
            let dy = (y0 - pt.y).max(0.0).max(pt.y - y1);
            let d = if inside {
                (pt.x - x0).min(x1 - pt.x).min(pt.y - y0).min(y1 - pt.y)
            } else {
                (dx * dx + dy * dy).sqrt()
            };
            d <= tol
        }
        ShapeKind::Ellipse => {
            let rx = ((x1 - x0) * 0.5).max(1.0);
            let ry = ((y1 - y0) * 0.5).max(1.0);
            let v = (((pt.x - cx) / rx).powi(2) + ((pt.y - cy) / ry).powi(2)).sqrt();
            (filled && v <= 1.0) || (v - 1.0).abs() * rx.min(ry) <= tol
        }
        ShapeKind::Triangle => {
            let a = PagePoint::new(cx, y0);
            let b = PagePoint::new(x1, y1);
            let c = PagePoint::new(x0, y1);
            let near_edge = dist_to_segment(pt, a, b) <= tol
                || dist_to_segment(pt, b, c) <= tol
                || dist_to_segment(pt, c, a) <= tol;
            near_edge || (filled && point_in_polygon(pt, &[a, b, c]))
        }
        ShapeKind::Diamond => {
            let a = PagePoint::new(cx, y0);
            let b = PagePoint::new(x1, cy);
            let c = PagePoint::new(cx, y1);
            let d = PagePoint::new(x0, cy);
            let near_edge = dist_to_segment(pt, a, b) <= tol
                || dist_to_segment(pt, b, c) <= tol
                || dist_to_segment(pt, c, d) <= tol
                || dist_to_segment(pt, d, a) <= tol;
            near_edge || (filled && point_in_polygon(pt, &[a, b, c, d]))
        }
        ShapeKind::CoordSystem2D => {
            dist_to_segment(pt, PagePoint::new(x0, cy), PagePoint::new(x1, cy)) <= tol
                || dist_to_segment(pt, PagePoint::new(cx, y0), PagePoint::new(cx, y1)) <= tol
        }
        ShapeKind::Grid => point_in_rect(pt, shape.rect_pt, tol),
    }
}

fn translate_rect(r: &mut [f32; 4], dx: f32, dy: f32) {
    *r = [r[0] + dx, r[1] + dy, r[2] + dx, r[3] + dy];
}

fn scale_rect(r: &mut [f32; 4], pivot: PagePoint, sx: f32, sy: f32) {
    *r = [
        pivot.x + (r[0] - pivot.x) * sx,
        pivot.y + (r[1] - pivot.y) * sy,
        pivot.x + (r[2] - pivot.x) * sx,
        pivot.y + (r[3] - pivot.y) * sy,
    ];
}

fn rotate_rect_around(r: &mut [f32; 4], rotation_rad: &mut f32, pivot: PagePoint, angle_rad: f32) {
    let (ca, sa) = (angle_rad.cos(), angle_rad.sin());
    let (cx, cy) = ((r[0] + r[2]) * 0.5, (r[1] + r[3]) * 0.5);
    let (dx, dy) = (cx - pivot.x, cy - pivot.y);
    let shift_x = (pivot.x + dx * ca - dy * sa) - cx;
    let shift_y = (pivot.y + dx * sa + dy * ca) - cy;
    translate_rect(r, shift_x, shift_y);
    *rotation_rad = (*rotation_rad + angle_rad).rem_euclid(std::f32::consts::TAU);
}

pub fn translate_shapes(shapes: &mut [ShapeObject], ids: &[ObjectId], dx: f32, dy: f32) {
    for s in shapes.iter_mut().filter(|s| ids.contains(&s.id)) {
        translate_rect(&mut s.rect_pt, dx, dy);
    }
}

pub fn translate_texts(texts: &mut [TextObject], ids: &[ObjectId], dx: f32, dy: f32) {
    for t in texts.iter_mut().filter(|t| ids.contains(&t.id)) {
        translate_rect(&mut t.rect_pt, dx, dy);
    }
}

pub fn point_hits_tape(pt: PagePoint, tape: &TapeObject, tol: f32) -> bool {
    let r = normalized_rect(tape.rect_pt);
    let cx = (r[0] + r[2]) * 0.5;
    let cy = (r[1] + r[3]) * 0.5;
    let hw = ((r[2] - r[0]) * 0.5 + tol).max(20.0);
    let hh = ((r[3] - r[1]) * 0.5 + tol).max(20.0);
    pt.x >= cx - hw && pt.x <= cx + hw && pt.y >= cy - hh && pt.y <= cy + hh
}

pub fn translate_images(images: &mut [ImageObject], ids: &[ObjectId], dx: f32, dy: f32) {
    for img in images.iter_mut().filter(|i| ids.contains(&i.id)) {
        translate_rect(&mut img.rect_pt, dx, dy);
    }
}

pub fn translate_tapes(tapes: &mut [TapeObject], ids: &[ObjectId], dx: f32, dy: f32) {
    for tp in tapes.iter_mut().filter(|t| ids.contains(&t.id)) {
        translate_rect(&mut tp.rect_pt, dx, dy);
    }
}

pub fn scale_shapes_in_box(shapes: &mut [ShapeObject], ids: &[ObjectId], pivot: PagePoint, sx: f32, sy: f32) {
    for s in shapes.iter_mut().filter(|s| ids.contains(&s.id)) {
        scale_rect(&mut s.rect_pt, pivot, sx, sy);
    }
}

pub fn scale_texts_in_box(texts: &mut [TextObject], ids: &[ObjectId], pivot: PagePoint, sx: f32, sy: f32) {
    let font_scale = ((sx + sy) * 0.5).clamp(0.25, 6.0);
    for t in texts.iter_mut().filter(|t| ids.contains(&t.id)) {
        scale_rect(&mut t.rect_pt, pivot, sx, sy);
        t.font_size_pt = (t.font_size_pt * font_scale).clamp(4.0, 400.0);
    }
}

pub fn scale_images_in_box(images: &mut [ImageObject], ids: &[ObjectId], pivot: PagePoint, sx: f32, sy: f32) {
    for img in images.iter_mut().filter(|i| ids.contains(&i.id)) {
        scale_rect(&mut img.rect_pt, pivot, sx, sy);
    }
}

pub fn scale_tapes_in_box(tapes: &mut [TapeObject], ids: &[ObjectId], pivot: PagePoint, sx: f32, sy: f32) {
    for tp in tapes.iter_mut().filter(|t| ids.contains(&t.id)) {
        scale_rect(&mut tp.rect_pt, pivot, sx, sy);
    }
}

pub fn scale_strokes_anisotropic(
    strokes: &mut [Stroke],
    ids: &[StrokeId],
    pivot: PagePoint,
    sx: f32,
    sy: f32,
) {
    for s in strokes.iter_mut().filter(|s| ids.contains(&s.id)) {
        for p in &mut s.points {
            p.x = pivot.x + (p.x - pivot.x) * sx;
            p.y = pivot.y + (p.y - pivot.y) * sy;
        }
        s.recompute_bbox();
    }
}

pub fn translate_strokes(strokes: &mut [Stroke], ids: &[StrokeId], dx: f32, dy: f32) {
    for s in strokes {
        if ids.contains(&s.id) {
            for p in &mut s.points {
                p.x += dx;
                p.y += dy;
            }
            s.recompute_bbox();
        }
    }
}

pub fn scale_rotate_strokes(
    strokes: &mut [Stroke],
    ids: &[StrokeId],
    pivot: PagePoint,
    scale: f32,
    angle_rad: f32,
) {
    let cos_a = angle_rad.cos();
    let sin_a = angle_rad.sin();
    for s in strokes {
        if ids.contains(&s.id) {
            for p in &mut s.points {
                let vx = (p.x - pivot.x) * scale;
                let vy = (p.y - pivot.y) * scale;
                p.x = pivot.x + vx * cos_a - vy * sin_a;
                p.y = pivot.y + vx * sin_a + vy * cos_a;
            }
            s.recompute_bbox();
        }
    }
}

pub fn rotate_shapes_around(shapes: &mut [ShapeObject], ids: &[ObjectId], pivot: PagePoint, angle_rad: f32) {
    let (ca, sa) = (angle_rad.cos(), angle_rad.sin());
    for s in shapes.iter_mut().filter(|s| ids.contains(&s.id)) {
        if matches!(s.kind, ShapeKind::Line | ShapeKind::Arrow) {
            let (ax, ay) = (s.rect_pt[0] - pivot.x, s.rect_pt[1] - pivot.y);
            let (bx, by) = (s.rect_pt[2] - pivot.x, s.rect_pt[3] - pivot.y);
            s.rect_pt = [
                pivot.x + ax * ca - ay * sa,
                pivot.y + ax * sa + ay * ca,
                pivot.x + bx * ca - by * sa,
                pivot.y + bx * sa + by * ca,
            ];
        } else {
            rotate_rect_around(&mut s.rect_pt, &mut s.rotation_rad, pivot, angle_rad);
        }
    }
}

pub fn rotate_texts_around(texts: &mut [TextObject], ids: &[ObjectId], pivot: PagePoint, angle_rad: f32) {
    for t in texts.iter_mut().filter(|t| ids.contains(&t.id)) {
        rotate_rect_around(&mut t.rect_pt, &mut t.rotation_rad, pivot, angle_rad);
    }
}

pub fn rotate_images_around(images: &mut [ImageObject], ids: &[ObjectId], pivot: PagePoint, angle_rad: f32) {
    for img in images.iter_mut().filter(|i| ids.contains(&i.id)) {
        rotate_rect_around(&mut img.rect_pt, &mut img.rotation_rad, pivot, angle_rad);
    }
}

pub fn recolor_strokes(strokes: &mut [Stroke], ids: &[StrokeId], color: ColorRgba) {
    for s in strokes {
        if ids.contains(&s.id) {
            s.color = color;
        }
    }
}
