use rstar::{AABB, RTree, RTreeObject};

use minote_core::{ColorRgba, PagePoint, StrokeId};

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
    pub drawing: bool,
    pub polygon: Vec<PagePoint>,
    pub selected_strokes: Vec<StrokeId>,
    pub selected_bounds: Option<[f32; 4]>,
}

impl LassoState {
    #[must_use]
    pub fn hit_test(&self, strokes: &[Stroke], index: &StrokeSpatialIndex) -> (Vec<StrokeId>, Option<[f32; 4]>) {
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
        .map(|pts| Stroke::new(StrokeId::new(), stroke.tool, stroke.color, stroke.base_width_pt, pts))
        .collect();
    (true, out)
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
        let s = Stroke::new(StrokeId::new(), ToolKind::BallpointPen, ColorRgba::BLACK, 2.0, pts);
        let (changed, parts) = erase_partial_stroke(&s, PagePoint::new(45.0, 50.0), 12.0);
        assert!(changed);
        assert_eq!(parts.len(), 2);

        let idx = StrokeSpatialIndex::build(&parts);
        assert_eq!(idx.query_rect(0.0, 40.0, 35.0, 60.0).len(), 1);
    }
}
