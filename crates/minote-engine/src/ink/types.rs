use serde::{Deserialize, Serialize};

use minote_core::{ColorRgba, PagePoint, StrokeId, ToolKind};

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct StrokePoint {
    pub x: f32,
    pub y: f32,
    pub pressure: f32,
    pub tilt_x: f32,
    pub tilt_y: f32,
    pub dt_ms: u16,
}

impl StrokePoint {
    #[must_use]
    pub fn pos(self) -> PagePoint {
        PagePoint::new(self.x, self.y)
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Stroke {
    pub id: StrokeId,
    pub tool: ToolKind,
    pub color: ColorRgba,
    pub base_width_pt: f32,
    pub points: Vec<StrokePoint>,
    /// Axis-aligned bounding box in Page Coordinates: [min_x, min_y, max_x, max_y].
    pub bbox: [f32; 4],
}

impl Stroke {
    pub fn recompute_bbox(&mut self) {
        if self.points.is_empty() {
            self.bbox = [0.0, 0.0, 0.0, 0.0];
            return;
        }
        let pad = (self.base_width_pt * 1.5).max(2.0);
        let mut min_x = f32::INFINITY;
        let mut min_y = f32::INFINITY;
        let mut max_x = f32::NEG_INFINITY;
        let mut max_y = f32::NEG_INFINITY;
        for p in &self.points {
            min_x = min_x.min(p.x);
            min_y = min_y.min(p.y);
            max_x = max_x.max(p.x);
            max_y = max_y.max(p.y);
        }
        self.bbox = [min_x - pad, min_y - pad, max_x + pad, max_y + pad];
    }

    #[must_use]
    pub fn new(
        id: StrokeId,
        tool: ToolKind,
        color: ColorRgba,
        base_width_pt: f32,
        points: Vec<StrokePoint>,
    ) -> Self {
        let mut s = Self {
            id,
            tool,
            color,
            base_width_pt,
            points,
            bbox: [0.0; 4],
        };
        s.recompute_bbox();
        s
    }
}

#[derive(Clone, Debug)]
pub struct LiveStrokeState {
    pub page_index: usize,
    pub tool: ToolKind,
    pub color: ColorRgba,
    pub base_width_pt: f32,
    pub raw_points: Vec<StrokePoint>,
    pub stable_count: usize,
    pub predicted_points: Vec<StrokePoint>,
    pub predicted_tip: Option<StrokePoint>,
}

#[derive(Clone, Copy, Debug)]
pub struct LaserTrailPoint {
    pub page_index: usize,
    pub pos: PagePoint,
    pub created_ms: u64,
    pub stroke_seq: u64,
}
