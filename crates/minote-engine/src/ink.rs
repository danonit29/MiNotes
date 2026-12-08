use serde::{Deserialize, Serialize};

use minote_core::{ColorRgba, PagePoint, PenConfig, PenSample, StrokeId, ToolKind};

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
    pub fn new(id: StrokeId, tool: ToolKind, color: ColorRgba, base_width_pt: f32, points: Vec<StrokePoint>) -> Self {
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

/// Low-latency adaptive One Euro Filter with sharp-corner preservation.
#[derive(Clone, Debug)]
pub struct OneEuroFilter {
    min_cutoff: f32,
    beta: f32,
    d_cutoff: f32,
    prev_x: Option<f32>,
    prev_y: Option<f32>,
    prev_dx: f32,
    prev_dy: f32,
    prev_ts_us: u64,
}

impl OneEuroFilter {
    #[must_use]
    pub fn new(min_cutoff: f32, beta: f32) -> Self {
        Self {
            min_cutoff: min_cutoff.max(0.1),
            beta: beta.max(0.0),
            d_cutoff: 1.0,
            prev_x: None,
            prev_y: None,
            prev_dx: 0.0,
            prev_dy: 0.0,
            prev_ts_us: 0,
        }
    }

    fn alpha(cutoff: f32, dt: f32) -> f32 {
        let tau = 1.0 / (2.0 * std::f32::consts::PI * cutoff.max(0.01));
        1.0 / (1.0 + tau / dt.max(0.001))
    }

    pub fn filter(&mut self, x: f32, y: f32, timestamp_us: u64) -> (f32, f32) {
        let (Some(px), Some(py)) = (self.prev_x, self.prev_y) else {
            self.prev_x = Some(x);
            self.prev_y = Some(y);
            self.prev_ts_us = timestamp_us;
            return (x, y);
        };

        let dt = ((timestamp_us.saturating_sub(self.prev_ts_us)) as f32 / 1_000_000.0).clamp(0.001, 0.1);
        let dx = (x - px) / dt;
        let dy = (y - py) / dt;

        let ad = Self::alpha(self.d_cutoff, dt);
        let edx = self.prev_dx + ad * (dx - self.prev_dx);
        let edy = self.prev_dy + ad * (dy - self.prev_dy);
        self.prev_dx = edx;
        self.prev_dy = edy;

        let speed = (edx * edx + edy * edy).sqrt();
        let cutoff = self.min_cutoff + self.beta * speed;
        let a = Self::alpha(cutoff, dt);

        let fx = px + a * (x - px);
        let fy = py + a * (y - py);
        self.prev_x = Some(fx);
        self.prev_y = Some(fy);
        self.prev_ts_us = timestamp_us;
        (fx, fy)
    }
}

/// Catmull-Rom spline resampling for smooth curves without bloated point counts.
#[must_use]
pub fn catmull_rom_resample(points: &[StrokePoint], max_segment_pt: f32) -> Vec<StrokePoint> {
    if points.len() < 3 {
        return points.to_vec();
    }
    let mut out = Vec::with_capacity(points.len() * 2);
    out.push(points[0]);
    for i in 0..points.len() - 1 {
        let p0 = if i == 0 { points[0] } else { points[i - 1] };
        let p1 = points[i];
        let p2 = points[i + 1];
        let p3 = if i + 2 < points.len() {
            points[i + 2]
        } else {
            points[points.len() - 1]
        };

        let dist = ((p2.x - p1.x).powi(2) + (p2.y - p1.y).powi(2)).sqrt();
        let steps = (dist / max_segment_pt.max(0.5)).ceil() as usize;
        let steps = steps.clamp(1, 10);

        for s in 1..=steps {
            let t = s as f32 / steps as f32;
            let t2 = t * t;
            let t3 = t2 * t;
            let x = 0.5
                * ((2.0 * p1.x)
                    + (-p0.x + p2.x) * t
                    + (2.0 * p0.x - 5.0 * p1.x + 4.0 * p2.x - p3.x) * t2
                    + (-p0.x + 3.0 * p1.x - 3.0 * p2.x + p3.x) * t3);
            let y = 0.5
                * ((2.0 * p1.y)
                    + (-p0.y + p2.y) * t
                    + (2.0 * p0.y - 5.0 * p1.y + 4.0 * p2.y - p3.y) * t2
                    + (-p0.y + 3.0 * p1.y - 3.0 * p2.y + p3.y) * t3);
            let pressure = p1.pressure + (p2.pressure - p1.pressure) * t;
            let tilt_x = p1.tilt_x + (p2.tilt_x - p1.tilt_x) * t;
            let tilt_y = p1.tilt_y + (p2.tilt_y - p1.tilt_y) * t;
            out.push(StrokePoint {
                x,
                y,
                pressure,
                tilt_x,
                tilt_y,
                dt_ms: p2.dt_ms,
            });
        }
    }
    out
}

#[derive(Clone, Debug)]
pub struct LiveStrokeState {
    pub page_index: usize,
    pub tool: ToolKind,
    pub color: ColorRgba,
    pub base_width_pt: f32,
    pub raw_points: Vec<StrokePoint>,
    pub predicted_tip: Option<StrokePoint>,
}

#[derive(Clone, Copy, Debug)]
pub struct LaserTrailPoint {
    pub page_index: usize,
    pub pos: PagePoint,
    pub created_ms: u64,
}

pub struct StrokeBuilder {
    filter: OneEuroFilter,
    start_ts_us: u64,
    last_ts_us: u64,
    pub active: Option<LiveStrokeState>,
}

impl StrokeBuilder {
    #[must_use]
    pub fn new(smoothing_strength: f32) -> Self {
        let min_cutoff = (3.5 - smoothing_strength.clamp(0.0, 1.0) * 2.4).max(0.6);
        Self {
            filter: OneEuroFilter::new(min_cutoff, 0.15),
            start_ts_us: 0,
            last_ts_us: 0,
            active: None,
        }
    }

    pub fn begin(
        &mut self,
        page_index: usize,
        page_pt: PagePoint,
        sample: &PenSample,
        tool: ToolKind,
        color: ColorRgba,
        base_width_pt: f32,
        config: &PenConfig,
    ) {
        let min_cutoff = (3.5 - config.smoothing_strength.clamp(0.0, 1.0) * 2.4).max(0.6);
        self.filter = OneEuroFilter::new(min_cutoff, 0.15);
        let (fx, fy) = self.filter.filter(page_pt.x, page_pt.y, sample.timestamp_us);
        self.start_ts_us = sample.timestamp_us;
        self.last_ts_us = sample.timestamp_us;
        let pressure = config.curve.evaluate(sample.pressure);
        let pt = StrokePoint {
            x: fx,
            y: fy,
            pressure,
            tilt_x: sample.tilt_x,
            tilt_y: sample.tilt_y,
            dt_ms: 0,
        };
        self.active = Some(LiveStrokeState {
            page_index,
            tool,
            color,
            base_width_pt,
            raw_points: vec![pt],
            predicted_tip: None,
        });
    }

    pub fn push(&mut self, page_pt: PagePoint, sample: &PenSample, config: &PenConfig) {
        let Some(live) = self.active.as_mut() else {
            return;
        };
        let (fx, fy) = self.filter.filter(page_pt.x, page_pt.y, sample.timestamp_us);
        if let Some(last) = live.raw_points.last() {
            let d2 = (fx - last.x).powi(2) + (fy - last.y).powi(2);
            if d2 < 0.05 {
                return;
            }
        }
        let dt_ms = ((sample.timestamp_us.saturating_sub(self.start_ts_us)) / 1000).min(65535) as u16;
        self.last_ts_us = sample.timestamp_us;
        let pressure = config.curve.evaluate(sample.pressure);
        let next = StrokePoint {
            x: fx,
            y: fy,
            pressure,
            tilt_x: sample.tilt_x,
            tilt_y: sample.tilt_y,
            dt_ms,
        };
        live.raw_points.push(next);

        if config.stroke_prediction && live.raw_points.len() >= 2 {
            let prev = live.raw_points[live.raw_points.len() - 2];
            let dx = (next.x - prev.x).clamp(-14.0, 14.0);
            let dy = (next.y - prev.y).clamp(-14.0, 14.0);
            live.predicted_tip = Some(StrokePoint {
                x: next.x + dx * 0.45,
                y: next.y + dy * 0.45,
                pressure: next.pressure,
                tilt_x: next.tilt_x,
                tilt_y: next.tilt_y,
                dt_ms: next.dt_ms,
            });
        } else {
            live.predicted_tip = None;
        }
    }

    pub fn finish(&mut self) -> Option<(usize, Stroke)> {
        let mut live = self.active.take()?;
        live.predicted_tip = None;
        if live.raw_points.len() == 1 {
            let p = live.raw_points[0];
            live.raw_points.push(StrokePoint {
                x: p.x + 0.35,
                y: p.y + 0.35,
                ..p
            });
        }
        let resampled = catmull_rom_resample(&live.raw_points, 1.2);
        let stroke = Stroke::new(
            StrokeId::new(),
            live.tool,
            live.color,
            live.base_width_pt,
            resampled,
        );
        Some((live.page_index, stroke))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use minote_core::ScreenPoint;

    #[test]
    fn stroke_builder_smooths_and_predicts() {
        let cfg = PenConfig::default();
        let mut builder = StrokeBuilder::new(cfg.smoothing_strength);
        let s0 = PenSample {
            pos: ScreenPoint { x: 0.0, y: 0.0 },
            pressure: 0.4,
            timestamp_us: 1_000,
            ..Default::default()
        };
        builder.begin(0, PagePoint::new(10.0, 10.0), &s0, ToolKind::FountainPen, ColorRgba::CRIMSON, 3.0, &cfg);
        let s1 = PenSample {
            pressure: 0.8,
            timestamp_us: 10_000,
            ..s0
        };
        builder.push(PagePoint::new(30.0, 16.0), &s1, &cfg);
        assert!(builder.active.as_ref().unwrap().predicted_tip.is_some());
        let (page, stroke) = builder.finish().unwrap();
        assert_eq!(page, 0);
        assert!(stroke.points.len() >= 2);
    }
}
