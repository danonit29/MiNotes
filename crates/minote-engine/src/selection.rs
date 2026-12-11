use rstar::{AABB, RTree, RTreeObject};

use minote_core::{ColorRgba, ObjectId, PagePoint, StrokeId};

use crate::document::{ShapeKind, ShapeObject, TextObject};
use crate::ink::{Stroke, StrokePoint};

#[derive(Clone, Debug, PartialEq)]
pub struct IndexedStroke {
    pub id: StrokeId,
    pub bbox: [f32; 4],
}

impl RTreeObject for IndexedStroke {
    type Envelope = AABB<[f32; 2]>;

    fn envelope(&self) -> Self::Envelope {
        AABB::from_corners([self.bbox[0], self.bbox[1]], [self.bbox[2], self.bbox[3]])
    }
}

/// R-tree spatial index for fast O(log N) Lasso and Eraser queries across tens of thousands of strokes.
#[derive(Clone, Debug, Default)]
pub struct StrokeSpatialIndex {
    tree: RTree<IndexedStroke>,
}

impl StrokeSpatialIndex {
    #[must_use]
    pub fn build(strokes: &[Stroke]) -> Self {
        let items: Vec<IndexedStroke> = strokes
            .iter()
            .map(|s| IndexedStroke {
                id: s.id,
                bbox: s.bbox,
            })
            .collect();
        Self {
            tree: RTree::bulk_load(items),
        }
    }

    pub fn insert_stroke(&mut self, stroke: &Stroke) {
        self.tree.insert(IndexedStroke {
            id: stroke.id,
            bbox: stroke.bbox,
        });
    }

    #[must_use]
    pub fn query_rect(&self, min_x: f32, min_y: f32, max_x: f32, max_y: f32) -> Vec<StrokeId> {
        let env = AABB::from_corners([min_x, min_y], [max_x, max_y]);
        self.tree
            .locate_in_envelope_intersecting(&env)
            .map(|item| item.id)
            .collect()
    }
}

#[derive(Clone, Debug, Default)]
pub struct LassoState {
    pub page_index: Option<usize>,
    pub drawing: bool,
    pub polygon: Vec<PagePoint>,
    pub selected_strokes: Vec<StrokeId>,
    pub selected_shapes: Vec<ObjectId>,
    pub selected_texts: Vec<ObjectId>,
    pub selected_bounds: Option<[f32; 4]>,
}

impl LassoState {
    #[must_use]
    pub fn has_selection(&self) -> bool {
        !self.selected_strokes.is_empty()
            || !self.selected_shapes.is_empty()
            || !self.selected_texts.is_empty()
    }

    pub fn clear(&mut self) {
        *self = Self::default();
    }

    /// Recomputes the union bounding box of every selected stroke, shape and text block.
    pub fn recompute_bounds(&mut self, strokes: &[Stroke], shapes: &[ShapeObject], texts: &[TextObject]) {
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
            grow(normalized_rect(sh.rect_pt));
        }
        for t in texts.iter().filter(|t| self.selected_texts.contains(&t.id)) {
            grow(normalized_rect(t.rect_pt));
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
        self.selected_strokes.clear();
        self.selected_shapes.clear();
        self.selected_texts.clear();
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
            if let Some(sh) = shapes.iter().rev().find(|s| point_hits_shape(pt, s, 8.0)) {
                self.selected_shapes.push(sh.id);
            } else if let Some(tx) = texts.iter().rev().find(|t| point_in_rect(pt, t.rect_pt, 6.0)) {
                self.selected_texts.push(tx.id);
            } else {
                let cands = index.query_rect(pt.x - 8.0, pt.y - 8.0, pt.x + 8.0, pt.y + 8.0);
                if let Some(s) = strokes
                    .iter()
                    .rev()
                    .find(|s| cands.contains(&s.id) && stroke_near_point(s, pt, 8.0))
                {
                    self.selected_strokes.push(s.id);
                }
            }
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
                let r = normalized_rect(t.rect_pt);
                let center = PagePoint::new((r[0] + r[2]) * 0.5, (r[1] + r[3]) * 0.5);
                let pts = [PagePoint::new(r[0], r[1]), PagePoint::new(r[2], r[3]), center];
                if pts.iter().any(|p| point_in_polygon(*p, &self.polygon)) {
                    self.selected_texts.push(t.id);
                }
            }
        }
        self.recompute_bounds(strokes, shapes, texts);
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

/// Splits a stroke into 0, 1, or multiple sub-strokes by removing points inside the eraser circle.
#[must_use]
pub fn erase_partial_stroke(stroke: &Stroke, center: PagePoint, radius_pt: f32) -> (bool, Vec<Stroke>) {
    let r2 = radius_pt * radius_pt;
    let mut changed = false;
    let mut segments: Vec<Vec<StrokePoint>> = Vec::new();
    let mut current: Vec<StrokePoint> = Vec::new();

    for pt in &stroke.points {
        let dx = pt.x - center.x;
        let dy = pt.y - center.y;
        if dx * dx + dy * dy <= r2 {
            changed = true;
            if current.len() >= 2 {
                segments.push(std::mem::take(&mut current));
            } else {
                current.clear();
            }
        } else {
            current.push(*pt);
        }
    }
    if current.len() >= 2 {
        segments.push(current);
    }

    if !changed {
        return (false, vec![stroke.clone()]);
    }

    let out = segments
        .into_iter()
        .map(|pts| {
            Stroke::new(
                StrokeId::new(),
                stroke.tool,
                stroke.color,
                stroke.base_width_pt,
                pts,
            )
        })
        .collect();
    (true, out)
}

#[must_use]
pub fn normalized_rect(r: [f32; 4]) -> [f32; 4] {
    [r[0].min(r[2]), r[1].min(r[3]), r[0].max(r[2]), r[1].max(r[3])]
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

pub fn translate_shapes(shapes: &mut [ShapeObject], ids: &[ObjectId], dx: f32, dy: f32) {
    for s in shapes.iter_mut().filter(|s| ids.contains(&s.id)) {
        s.rect_pt = [
            s.rect_pt[0] + dx,
            s.rect_pt[1] + dy,
            s.rect_pt[2] + dx,
            s.rect_pt[3] + dy,
        ];
    }
}

pub fn translate_texts(texts: &mut [TextObject], ids: &[ObjectId], dx: f32, dy: f32) {
    for t in texts.iter_mut().filter(|t| ids.contains(&t.id)) {
        t.rect_pt = [
            t.rect_pt[0] + dx,
            t.rect_pt[1] + dy,
            t.rect_pt[2] + dx,
            t.rect_pt[3] + dy,
        ];
    }
}

pub fn scale_shapes_in_box(shapes: &mut [ShapeObject], ids: &[ObjectId], pivot: PagePoint, sx: f32, sy: f32) {
    for s in shapes.iter_mut().filter(|s| ids.contains(&s.id)) {
        s.rect_pt = [
            pivot.x + (s.rect_pt[0] - pivot.x) * sx,
            pivot.y + (s.rect_pt[1] - pivot.y) * sy,
            pivot.x + (s.rect_pt[2] - pivot.x) * sx,
            pivot.y + (s.rect_pt[3] - pivot.y) * sy,
        ];
    }
}

pub fn scale_texts_in_box(texts: &mut [TextObject], ids: &[ObjectId], pivot: PagePoint, sx: f32, sy: f32) {
    let font_scale = ((sx + sy) * 0.5).clamp(0.25, 6.0);
    for t in texts.iter_mut().filter(|t| ids.contains(&t.id)) {
        t.rect_pt = [
            pivot.x + (t.rect_pt[0] - pivot.x) * sx,
            pivot.y + (t.rect_pt[1] - pivot.y) * sy,
            pivot.x + (t.rect_pt[2] - pivot.x) * sx,
            pivot.y + (t.rect_pt[3] - pivot.y) * sy,
        ];
        t.font_size_pt = (t.font_size_pt * font_scale).clamp(4.0, 400.0);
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

pub fn recolor_strokes(strokes: &mut [Stroke], ids: &[StrokeId], color: ColorRgba) {
    for s in strokes {
        if ids.contains(&s.id) {
            s.color = color;
        }
    }
}

#[derive(Clone, Debug)]
pub struct RulerState {
    pub visible: bool,
    pub center: PagePoint,
    pub angle_rad: f32,
    pub length_pt: f32,
}

impl Default for RulerState {
    fn default() -> Self {
        Self {
            visible: false,
            center: PagePoint::new(297.0, 420.0),
            angle_rad: 0.0,
            length_pt: 340.0,
        }
    }
}

impl RulerState {
    #[must_use]
    pub fn snap_point(&self, p: PagePoint, threshold_pt: f32) -> PagePoint {
        if !self.visible {
            return p;
        }
        let dir = PagePoint::new(self.angle_rad.cos(), self.angle_rad.sin());
        let normal = PagePoint::new(-dir.y, dir.x);
        let rel_x = p.x - self.center.x;
        let rel_y = p.y - self.center.y;
        let dist_perp = rel_x * normal.x + rel_y * normal.y;
        let proj = rel_x * dir.x + rel_y * dir.y;
        if dist_perp.abs() <= threshold_pt && proj.abs() <= self.length_pt * 0.52 {
            let sign = if dist_perp >= 0.0 { 1.0 } else { -1.0 };
            let edge_offset = 18.0 * sign;
            PagePoint::new(
                self.center.x + dir.x * proj + normal.x * edge_offset,
                self.center.y + dir.y * proj + normal.y * edge_offset,
            )
        } else {
            p
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use minote_core::ToolKind;

    #[test]
    fn partial_eraser_splits_stroke_and_updates_rtree() {
        let pts: Vec<StrokePoint> = (0..10)
            .map(|i| StrokePoint {
                x: i as f32 * 10.0,
                y: 50.0,
                pressure: 0.7,
                tilt_x: 0.0,
                tilt_y: 0.0,
                dt_ms: i as u16 * 5,
            })
            .collect();
        let s = Stroke::new(
            StrokeId::new(),
            ToolKind::BallpointPen,
            ColorRgba::BLACK,
            2.0,
            pts,
        );
        let (changed, parts) = erase_partial_stroke(&s, PagePoint::new(45.0, 50.0), 12.0);
        assert!(changed);
        assert_eq!(parts.len(), 2);

        let idx = StrokeSpatialIndex::build(&parts);
        assert_eq!(idx.query_rect(0.0, 40.0, 35.0, 60.0).len(), 1);
    }

    fn mk_shape(kind: ShapeKind, rect: [f32; 4]) -> ShapeObject {
        ShapeObject {
            id: ObjectId::new(),
            kind,
            rect_pt: rect,
            color: ColorRgba::BLACK,
            stroke_width_pt: 2.0,
            fill_color: None,
        }
    }

    #[test]
    fn lasso_taps_selects_and_transforms_shapes() {
        let axes = mk_shape(ShapeKind::CoordSystem2D, [100.0, 100.0, 300.0, 260.0]);
        let grid = mk_shape(ShapeKind::Grid, [400.0, 100.0, 520.0, 200.0]);
        let rect = mk_shape(ShapeKind::Rectangle, [100.0, 400.0, 200.0, 460.0]);
        assert!(point_hits_shape(PagePoint::new(200.0, 100.0), &axes, 8.0));
        assert!(!point_hits_shape(PagePoint::new(150.0, 130.0), &axes, 8.0));
        assert!(point_hits_shape(PagePoint::new(450.0, 150.0), &grid, 8.0));
        assert!(!point_hits_shape(PagePoint::new(150.0, 430.0), &rect, 8.0));
        assert!(point_hits_shape(PagePoint::new(100.0, 430.0), &rect, 8.0));

        let mut shapes = vec![axes.clone(), grid.clone(), rect.clone()];
        let idx = StrokeSpatialIndex::default();
        let mut lasso = LassoState {
            polygon: vec![PagePoint::new(200.0, 101.0)],
            ..Default::default()
        };
        lasso.select_on_page(2, &[], &idx, &shapes, &[]);
        assert_eq!(lasso.selected_shapes, vec![axes.id]);
        assert_eq!(lasso.page_index, Some(2));
        assert_eq!(lasso.selected_bounds, Some([100.0, 100.0, 300.0, 260.0]));

        translate_shapes(&mut shapes, &lasso.selected_shapes, 10.0, -5.0);
        assert_eq!(shapes[0].rect_pt, [110.0, 95.0, 310.0, 255.0]);
        scale_shapes_in_box(
            &mut shapes,
            &lasso.selected_shapes,
            PagePoint::new(110.0, 95.0),
            2.0,
            0.5,
        );
        assert_eq!(shapes[0].rect_pt, [110.0, 95.0, 510.0, 175.0]);
        assert_eq!(shapes[1].rect_pt, grid.rect_pt);

        let mut region = LassoState {
            polygon: vec![
                PagePoint::new(80.0, 380.0),
                PagePoint::new(260.0, 380.0),
                PagePoint::new(260.0, 480.0),
                PagePoint::new(80.0, 480.0),
            ],
            ..Default::default()
        };
        region.select_on_page(0, &[], &idx, &shapes, &[]);
        assert_eq!(region.selected_shapes, vec![rect.id]);
        region.clear();
        assert!(!region.has_selection());
    }
}
