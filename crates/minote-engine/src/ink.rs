use ink_stroke_modeler_rs::{
    ModelerInput, ModelerInputEventType, ModelerParams, ModelerResult, StrokeModeler,
};
use serde::{Deserialize, Serialize};

use minote_core::{ColorRgba, PagePoint, PenConfig, PenSample, PointerKind, StrokeId, ToolKind};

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
    pub stroke_seq: u64,
}

const MODELER_MIN_OUTPUT_RATE_HZ: f64 = 120.0;
const MODELER_MAX_OUTPUTS_PER_CALL: usize = 200;

/// Builds `ModelerParams` calibrated closely to RNote (`ModelerParams::suggested()`),
/// eliminating excessive wobble-floor lag while keeping smooth curves.
#[must_use]
fn modeler_params_for_smoothing(smoothing_strength: f32) -> ModelerParams {
    let s = f64::from(smoothing_strength.clamp(0.0, 1.0));
    ModelerParams {
        wobble_smoother_timeout: 0.02 + s * 0.025,
        wobble_smoother_speed_floor: 1.31,
        wobble_smoother_speed_ceiling: 1.44 + s * 1.2,
        position_modeler_spring_mass_constant: (11.0 / 32400.0) * (1.4 - s * 0.45),
        position_modeler_drag_constant: 72.0,
        sampling_min_output_rate: MODELER_MIN_OUTPUT_RATE_HZ,
        sampling_end_of_stroke_stopping_distance: 0.01,
        sampling_end_of_stroke_max_iterations: 20,
        sampling_max_outputs_per_call: MODELER_MAX_OUTPUTS_PER_CALL,
        stylus_state_modeler_max_input_samples: 20,
    }
}

pub struct StrokeBuilder {
    modeler: StrokeModeler,
    one_euro: OneEuroFilter,
    use_modeler: bool,
    filter_low_latency: bool,
    start_ts_us: u64,
    last_ts_us: u64,
    modeler_time_s: f64,
    last_modeler_pos: (f64, f64),
    last_modeler_pressure: f64,
    sim_pressure: f64,
    last_tilt: (f32, f32),
    pub straight_locked: bool,
    pub shape_locked: bool,
    pub arc_locked: bool,
    pub smart_highlighter: bool,
    pub snapped_label: Option<&'static str>,
    hold_anchor_pos: (f32, f32),
    hold_anchor_ts_us: u64,
    total_travel_pt: f32,
    shape_center: PagePoint,
    shape_anchor_pt: PagePoint,
    shape_base_points: Vec<StrokePoint>,
    pub active: Option<LiveStrokeState>,
}

fn shape_kind_label(kind: crate::smart_stroke::shape_classifier::QuickShapeKind) -> &'static str {
    use crate::smart_stroke::shape_classifier::QuickShapeKind;
    match kind {
        QuickShapeKind::None => "Shape",
        QuickShapeKind::Line => "Line",
        QuickShapeKind::Circle => "Circle",
        QuickShapeKind::Ellipse => "Ellipse",
        QuickShapeKind::Triangle => "Triangle",
        QuickShapeKind::Rectangle => "Rectangle",
        QuickShapeKind::Polygon => "Polygon",
        QuickShapeKind::Star => "Star",
    }
}

impl StrokeBuilder {
    #[must_use]
    pub fn new(smoothing_strength: f32) -> Self {
        let params = modeler_params_for_smoothing(smoothing_strength);
        let modeler = StrokeModeler::new(params).unwrap_or_default();
        Self {
            modeler,
            one_euro: OneEuroFilter::new(3.2, 0.08),
            use_modeler: smoothing_strength > 0.72,
            filter_low_latency: smoothing_strength > 0.08,
            start_ts_us: 0,
            last_ts_us: 0,
            modeler_time_s: 0.0,
            last_modeler_pos: (0.0, 0.0),
            last_modeler_pressure: 0.0,
            sim_pressure: 0.5,
            last_tilt: (0.0, 0.0),
            straight_locked: false,
            shape_locked: false,
            arc_locked: false,
            smart_highlighter: true,
            snapped_label: None,
            hold_anchor_pos: (0.0, 0.0),
            hold_anchor_ts_us: 0,
            total_travel_pt: 0.0,
            shape_center: PagePoint::new(0.0, 0.0),
            shape_anchor_pt: PagePoint::new(0.0, 0.0),
            shape_base_points: Vec::new(),
            active: None,
        }
    }

    /// Snaps the active stroke into a straight line (open gesture), smooth arc, or canonical shape (closed loop).
    pub fn lock_straight_line(&mut self) -> bool {
        if self.straight_locked || self.shape_locked || self.arc_locked {
            return true;
        }
        let Some(live) = self.active.as_mut() else {
            return false;
        };
        let Some(first) = live.raw_points.first().copied() else {
            return false;
        };
        let p = live
            .raw_points
            .iter()
            .map(|pt| pt.pressure)
            .sum::<f32>()
            / (live.raw_points.len().max(1) as f32);
        let end_raw = PagePoint::new(
            self.last_modeler_pos.0 as f32,
            self.last_modeler_pos.1 as f32,
        );
        if live.tool != ToolKind::Highlighter
            && let Some((kind, shape_pts)) =
                crate::smart_stroke::straightener::classify_closed_shape_with_kind(&live.raw_points, p)
        {
            self.shape_center = crate::smart_stroke::straightener::shape_centroid(&shape_pts);
            self.shape_anchor_pt = end_raw;
            self.shape_base_points = shape_pts.clone();
            live.raw_points = shape_pts;
            live.predicted_tip = None;
            self.shape_locked = true;
            self.straight_locked = false;
            self.arc_locked = false;
            self.snapped_label = Some(shape_kind_label(kind));
            return true;
        }
        if live.tool != ToolKind::Highlighter
            && let Some(arc_pts) =
                crate::smart_stroke::straightener::fit_open_arc_points(&live.raw_points, p)
        {
            self.shape_center = first.pos();
            self.shape_anchor_pt = end_raw;
            self.shape_base_points = arc_pts.clone();
            live.raw_points = arc_pts;
            live.predicted_tip = None;
            self.arc_locked = true;
            self.shape_locked = false;
            self.straight_locked = false;
            self.snapped_label = Some("Arc");
            return true;
        }
        if first.pos().distance_to(end_raw) < 10.0 {
            return false;
        }
        let snapped_end =
            crate::smart_stroke::straightener::snap_endpoint_angle(first.pos(), end_raw, 4.5);
        let end_dt = live.raw_points.last().map_or(1, |pt| pt.dt_ms.max(1));
        live.raw_points = crate::smart_stroke::straightener::build_straight_stroke_points(
            first,
            snapped_end,
            p.clamp(0.1, 1.0),
            end_dt,
            12,
        );
        live.predicted_tip = None;
        self.straight_locked = true;
        self.shape_locked = false;
        self.arc_locked = false;
        self.snapped_label = Some("Line");
        true
    }

    fn result_to_stroke_point(&self, res: &ModelerResult, fallback_dt_ms: u16) -> StrokePoint {
        let dt_ms = ((res.time * 1000.0).round().clamp(0.0, 65535.0) as u16).max(fallback_dt_ms);
        StrokePoint {
            x: res.pos.0 as f32,
            y: res.pos.1 as f32,
            pressure: (res.pressure as f32).clamp(0.01, 1.0),
            tilt_x: self.last_tilt.0,
            tilt_y: self.last_tilt.1,
            dt_ms,
        }
    }

    fn append_modeler_results(
        &self,
        live: &mut LiveStrokeState,
        results: &[ModelerResult],
        fallback_dt_ms: u16,
    ) {
        for (idx, res) in results.iter().enumerate() {
            let pt = self.result_to_stroke_point(res, fallback_dt_ms);
            let is_last = idx + 1 == results.len();
            if let Some(last) = live.raw_points.last() {
                let d2 = (pt.x - last.x).powi(2) + (pt.y - last.y).powi(2);
                if d2 < 0.02 && !is_last {
                    continue;
                }
                if d2 < 0.0025 {
                    continue;
                }
            }
            live.raw_points.push(pt);
        }
    }

    #[allow(clippy::too_many_arguments)]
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
        self.use_modeler = config.smoothing_strength > 0.72;
        self.filter_low_latency = config.smoothing_strength > 0.08;
        self.one_euro = if config.smoothing_strength <= 0.38 {
            OneEuroFilter::new(4.5, 0.12)
        } else {
            OneEuroFilter::new(2.6, 0.05)
        };
        if self.straight_locked || self.shape_locked || self.arc_locked {
            // Keep straight line / snapped shape intact without modeler curve distortion.
        } else if self.use_modeler {
            let params = modeler_params_for_smoothing(config.smoothing_strength);
            if self.modeler.reset_w_params(params).is_err() {
                self.modeler.reset();
            }
        } else {
            self.modeler.reset();
        }
        self.start_ts_us = sample.timestamp_us;
        self.last_ts_us = sample.timestamp_us;
        self.modeler_time_s = 0.0;
        let pos = (f64::from(page_pt.x), f64::from(page_pt.y));
        let raw_p = if sample.kind == PointerKind::Mouse {
            self.sim_pressure = 0.35;
            0.35_f32
        } else {
            self.sim_pressure = f64::from(sample.pressure);
            sample.pressure
        };
        let pressure = f64::from(config.curve.evaluate(raw_p).clamp(0.01, 1.0));
        self.last_modeler_pos = pos;
        self.last_modeler_pressure = pressure;
        self.last_tilt = (sample.tilt_x, sample.tilt_y);

        let initial_points = if self.use_modeler {
            let down_input = ModelerInput {
                event_type: ModelerInputEventType::Down,
                pos,
                time: 0.0,
                pressure,
            };
            match self.modeler.update(down_input) {
                Ok(results) if !results.is_empty() => results
                    .iter()
                    .map(|r| self.result_to_stroke_point(r, 0))
                    .collect(),
                _ => vec![StrokePoint {
                    x: page_pt.x,
                    y: page_pt.y,
                    pressure: pressure as f32,
                    tilt_x: sample.tilt_x,
                    tilt_y: sample.tilt_y,
                    dt_ms: 0,
                }],
            }
        } else {
            let (fx, fy) = if self.filter_low_latency {
                self.one_euro.filter(page_pt.x, page_pt.y, sample.timestamp_us)
            } else {
                (page_pt.x, page_pt.y)
            };
            vec![StrokePoint {
                x: fx,
                y: fy,
                pressure: pressure as f32,
                tilt_x: sample.tilt_x,
                tilt_y: sample.tilt_y,
                dt_ms: 0,
            }]
        };

        self.straight_locked = false;
        self.shape_locked = false;
        self.arc_locked = false;
        self.snapped_label = None;
        self.shape_base_points.clear();
        self.hold_anchor_pos = (page_pt.x, page_pt.y);
        self.hold_anchor_ts_us = sample.timestamp_us;
        self.total_travel_pt = 0.0;
        self.active = Some(LiveStrokeState {
            page_index,
            tool,
            color,
            base_width_pt,
            raw_points: initial_points,
            predicted_tip: None,
        });
    }

    pub fn push(&mut self, page_pt: PagePoint, sample: &PenSample, config: &PenConfig) {
        if self.active.is_none() {
            return;
        }
        let pos = (f64::from(page_pt.x), f64::from(page_pt.y));
        let raw_dt_s = (sample.timestamp_us.saturating_sub(self.last_ts_us) as f64) / 1_000_000.0;

        // Clamp step delta so long pauses never trigger `TooFarApart`, while enforcing strictly
        // monotonic time so `NegativeTimeDelta` / `Duplicate` never occur.
        let max_dt_s = (MODELER_MAX_OUTPUTS_PER_CALL as f64 - 2.0) / MODELER_MIN_OUTPUT_RATE_HZ;
        let step_dt_s = raw_dt_s.clamp(0.0001, max_dt_s);

        let raw_p = if sample.kind == PointerKind::Mouse {
            let dx = pos.0 - self.last_modeler_pos.0;
            let dy = pos.1 - self.last_modeler_pos.1;
            let speed = (dx * dx + dy * dy).sqrt() / step_dt_s.max(0.001);
            let target = (1.0 - (speed / 900.0).clamp(0.0, 1.0)) * 0.75 + 0.15;
            self.sim_pressure += (target - self.sim_pressure) * 0.25;
            self.sim_pressure as f32
        } else {
            sample.pressure
        };
        let pressure = f64::from(config.curve.evaluate(raw_p).clamp(0.01, 1.0));

        let same_pos = (pos.0 - self.last_modeler_pos.0).abs() < 1e-4
            && (pos.1 - self.last_modeler_pos.1).abs() < 1e-4;
        if same_pos && (pressure - self.last_modeler_pressure).abs() < 1e-4 && raw_dt_s < 0.002 {
            return;
        }

        self.modeler_time_s += step_dt_s;
        self.last_ts_us = sample.timestamp_us.max(self.last_ts_us);
        let step_dist = ((page_pt.x - self.last_modeler_pos.0 as f32).powi(2)
            + (page_pt.y - self.last_modeler_pos.1 as f32).powi(2))
        .sqrt();
        self.total_travel_pt += step_dist;
        self.last_modeler_pos = pos;
        self.last_modeler_pressure = pressure;
        self.last_tilt = (sample.tilt_x, sample.tilt_y);

        let dt_ms = ((sample.timestamp_us.saturating_sub(self.start_ts_us)) / 1000).min(65535) as u16;
        if self.shape_locked || self.arc_locked {
            if let Some(live) = self.active.as_mut()
                && !self.shape_base_points.is_empty()
            {
                live.raw_points = crate::smart_stroke::straightener::scale_rotate_shape_points(
                    &self.shape_base_points,
                    self.shape_center,
                    self.shape_anchor_pt,
                    page_pt,
                );
                live.predicted_tip = None;
            }
            return;
        }
        if self.straight_locked
            && let Some(live) = self.active.as_mut()
            && let Some(first) = live.raw_points.first().copied()
        {
            let avg_p = live.raw_points.last().map_or(pressure as f32, |pt| pt.pressure);
            let snapped_end =
                crate::smart_stroke::straightener::snap_endpoint_angle(first.pos(), page_pt, 4.5);
            live.raw_points = crate::smart_stroke::straightener::build_straight_stroke_points(
                first,
                snapped_end,
                avg_p,
                dt_ms.max(1),
                12,
            );
            live.predicted_tip = None;
            return;
        }
        let anchor_dist = ((page_pt.x - self.hold_anchor_pos.0).powi(2)
            + (page_pt.y - self.hold_anchor_pos.1).powi(2))
        .sqrt();
        let hold_us = u64::from(config.draw_and_hold_ms.clamp(500, 1000)) * 1_000;
        if anchor_dist > 7.5 {
            self.hold_anchor_pos = (page_pt.x, page_pt.y);
            self.hold_anchor_ts_us = sample.timestamp_us;
        } else if config.draw_and_hold_enabled
            && sample.timestamp_us.saturating_sub(self.hold_anchor_ts_us) >= hold_us
            && self.total_travel_pt >= 16.0
            && self.lock_straight_line()
        {
            return;
        }
        if !self.use_modeler {
            let (fx, fy) = if self.filter_low_latency {
                self.one_euro.filter(page_pt.x, page_pt.y, sample.timestamp_us)
            } else {
                (page_pt.x, page_pt.y)
            };
            let pt = StrokePoint {
                x: fx,
                y: fy,
                pressure: pressure as f32,
                tilt_x: sample.tilt_x,
                tilt_y: sample.tilt_y,
                dt_ms,
            };
            let mut live = self.active.take().unwrap();
            let should_push = live.raw_points.last().is_none_or(|last| {
                (pt.x - last.x).powi(2) + (pt.y - last.y).powi(2) >= 0.04
            });
            if should_push {
                live.raw_points.push(pt);
            }
            live.predicted_tip = None;
            self.active = Some(live);
            return;
        }

        let move_input = ModelerInput {
            event_type: ModelerInputEventType::Move,
            pos,
            time: self.modeler_time_s,
            pressure,
        };

        let update_res = self.modeler.update(move_input);
        let predicted = if config.stroke_prediction {
            self.modeler.predict().ok().and_then(|preds| {
                preds
                    .last()
                    .map(|r| self.result_to_stroke_point(r, dt_ms))
            })
        } else {
            None
        };

        let mut live = self.active.take().unwrap();
        match update_res {
            Ok(results) if !results.is_empty() => {
                self.append_modeler_results(&mut live, &results, dt_ms);
            }
            _ => {
                let fallback = StrokePoint {
                    x: page_pt.x,
                    y: page_pt.y,
                    pressure: pressure as f32,
                    tilt_x: sample.tilt_x,
                    tilt_y: sample.tilt_y,
                    dt_ms,
                };
                let should_push = live.raw_points.last().is_none_or(|last| {
                    (fallback.x - last.x).powi(2) + (fallback.y - last.y).powi(2) >= 0.05
                });
                if should_push {
                    live.raw_points.push(fallback);
                }
            }
        }
        live.predicted_tip = predicted;
        self.active = Some(live);
    }

    pub fn finish(&mut self) -> Option<(usize, Stroke)> {
        self.finish_with_options(false, &[])
    }

    pub fn finish_with_options(
        &mut self,
        auto_fix_on_lift: bool,
        nearby_endpoints: &[PagePoint],
    ) -> Option<(usize, Stroke)> {
        if auto_fix_on_lift
            && !self.straight_locked
            && !self.shape_locked
            && !self.arc_locked
            && self.total_travel_pt >= 16.0
        {
            let should_auto_fix = self.active.as_ref().is_some_and(|live| {
                if live.tool != ToolKind::Highlighter
                    && crate::smart_stroke::straightener::classify_closed_shape_with_kind(
                        &live.raw_points,
                        0.5,
                    )
                    .is_some()
                {
                    return true;
                }
                let lin = crate::smart_stroke::straightener::analyze_linearity(&live.raw_points);
                lin.chord_len >= 24.0 && lin.max_dev <= lin.chord_len * 0.10
            });
            if should_auto_fix {
                let _ = self.lock_straight_line();
            }
        }

        if self.straight_locked
            && !nearby_endpoints.is_empty()
            && let Some(live) = self.active.as_mut()
            && let (Some(first), Some(last)) =
                (live.raw_points.first().copied(), live.raw_points.last().copied())
        {
            let s = crate::smart_stroke::straightener::snap_to_nearby_endpoints(
                first.pos(),
                nearby_endpoints,
                10.0,
            );
            let e = crate::smart_stroke::straightener::snap_to_nearby_endpoints(
                last.pos(),
                nearby_endpoints,
                10.0,
            );
            if s.distance_to(e) >= 8.0 && (s != first.pos() || e != last.pos()) {
                let start_pt = StrokePoint {
                    x: s.x,
                    y: s.y,
                    ..first
                };
                let avg_p = live.raw_points.iter().map(|pt| pt.pressure).sum::<f32>()
                    / (live.raw_points.len().max(1) as f32);
                live.raw_points = crate::smart_stroke::straightener::build_straight_stroke_points(
                    start_pt,
                    e,
                    avg_p,
                    last.dt_ms.max(1),
                    12,
                );
            }
        }

        let mut live = self.active.take()?;
        live.predicted_tip = None;

        if self.straight_locked || self.shape_locked || self.arc_locked {
            // Keep straight line / snapped shape / arc intact without modeler curve distortion.
        } else if self.use_modeler {
            self.modeler_time_s += 0.001;
            let up_input = ModelerInput {
                event_type: ModelerInputEventType::Up,
                pos: self.last_modeler_pos,
                time: self.modeler_time_s,
                pressure: self.last_modeler_pressure,
            };
            let fallback_dt_ms = live.raw_points.last().map_or(0, |p| p.dt_ms);
            if let Ok(results) = self.modeler.update(up_input) {
                self.append_modeler_results(&mut live, &results, fallback_dt_ms);
            }
            self.modeler.reset();
        } else if let Some(last) = live.raw_points.last().copied() {
            let ex = self.last_modeler_pos.0 as f32;
            let ey = self.last_modeler_pos.1 as f32;
            if (ex - last.x).powi(2) + (ey - last.y).powi(2) > 0.06 {
                live.raw_points.push(StrokePoint {
                    x: ex,
                    y: ey,
                    pressure: self.last_modeler_pressure as f32,
                    tilt_x: self.last_tilt.0,
                    tilt_y: self.last_tilt.1,
                    dt_ms: last.dt_ms.saturating_add(1),
                });
            }
        }

        if live.raw_points.len() == 1 {
            let p = live.raw_points[0];
            live.raw_points.push(StrokePoint {
                x: p.x + 0.35,
                y: p.y + 0.35,
                ..p
            });
        }
        let points = if live.tool == minote_core::ToolKind::Highlighter {
            crate::smart_stroke::highlighter::finalize_highlighter_points(
                &live.raw_points,
                self.smart_highlighter,
                self.straight_locked,
            )
        } else if self.use_modeler || self.straight_locked || self.shape_locked || self.arc_locked {
            live.raw_points
        } else {
            catmull_rom_resample(&live.raw_points, 1.2)
        };
        let stroke = Stroke::new(
            StrokeId::new(),
            live.tool,
            live.color,
            live.base_width_pt,
            points,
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
        let cfg = PenConfig {
            smoothing_strength: 0.90,
            stroke_prediction: true,
            ..Default::default()
        };
        let mut builder = StrokeBuilder::new(cfg.smoothing_strength);
        let s0 = PenSample {
            pos: ScreenPoint { x: 0.0, y: 0.0 },
            pressure: 0.4,
            timestamp_us: 1_000,
            ..Default::default()
        };
        builder.begin(
            0,
            PagePoint::new(10.0, 10.0),
            &s0,
            ToolKind::FountainPen,
            ColorRgba::CRIMSON,
            3.0,
            &cfg,
        );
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

    #[test]
    fn stroke_builder_handles_long_pause_and_non_monotonic_timestamps() {
        let cfg = PenConfig::default();
        let mut builder = StrokeBuilder::new(cfg.smoothing_strength);
        let s0 = PenSample {
            pos: ScreenPoint { x: 0.0, y: 0.0 },
            pressure: 0.5,
            tilt_x: 0.1,
            tilt_y: -0.2,
            timestamp_us: 100_000,
            ..Default::default()
        };
        builder.begin(
            0,
            PagePoint::new(50.0, 50.0),
            &s0,
            ToolKind::FountainPen,
            ColorRgba::BLACK,
            2.0,
            &cfg,
        );

        // Non-monotonic (earlier) timestamp and duplicate position
        let s1 = PenSample {
            timestamp_us: 90_000,
            ..s0
        };
        builder.push(PagePoint::new(50.0, 50.0), &s1, &cfg);

        // Long pause (2 seconds) before moving again — must not fail with TooFarApart
        let s2 = PenSample {
            pressure: 0.7,
            timestamp_us: 2_100_000,
            ..s0
        };
        builder.push(PagePoint::new(90.0, 80.0), &s2, &cfg);

        let (_, stroke) = builder.finish().unwrap();
        assert!(stroke.points.len() >= 2);
        let last = stroke.points.last().unwrap();
        assert!((last.x - 90.0).abs() < 2.0);
        assert!((last.y - 80.0).abs() < 2.0);
        assert!((last.tilt_x - 0.1).abs() < 1e-4);
    }

    #[test]
    fn mouse_input_simulates_speed_based_pressure() {
        let cfg = PenConfig::default();
        let mut builder = StrokeBuilder::new(cfg.smoothing_strength);
        let s0 = PenSample {
            pos: ScreenPoint { x: 0.0, y: 0.0 },
            pressure: 0.5,
            kind: PointerKind::Mouse,
            timestamp_us: 10_000,
            ..Default::default()
        };
        builder.begin(
            0,
            PagePoint::new(0.0, 0.0),
            &s0,
            ToolKind::BrushPen,
            ColorRgba::BLACK,
            4.0,
            &cfg,
        );
        // Fast movement -> pressure should drop below slow baseline
        let s_fast = PenSample {
            timestamp_us: 20_000,
            ..s0
        };
        builder.push(PagePoint::new(100.0, 0.0), &s_fast, &cfg);
        let fast_p = builder.active.as_ref().unwrap().raw_points.last().unwrap().pressure;
        // Slow movement -> pressure should rise toward slow target
        let s_slow = PenSample {
            timestamp_us: 220_000,
            ..s0
        };
        builder.push(PagePoint::new(102.0, 0.0), &s_slow, &cfg);
        let slow_p = builder.active.as_ref().unwrap().raw_points.last().unwrap().pressure;
        assert!(slow_p > fast_p);
    }

    #[test]
    fn low_latency_one_euro_mode_bypasses_spring_modeler() {
        let cfg = PenConfig {
            smoothing_strength: 0.25,
            ..Default::default()
        };
        let mut builder = StrokeBuilder::new(cfg.smoothing_strength);
        let s0 = PenSample {
            pos: ScreenPoint { x: 0.0, y: 0.0 },
            pressure: 0.6,
            timestamp_us: 10_000,
            ..Default::default()
        };
        builder.begin(
            0,
            PagePoint::new(10.0, 10.0),
            &s0,
            ToolKind::FountainPen,
            ColorRgba::BLACK,
            3.0,
            &cfg,
        );
        let s1 = PenSample {
            pressure: 0.7,
            timestamp_us: 15_000,
            ..s0
        };
        builder.push(PagePoint::new(22.0, 14.0), &s1, &cfg);
        assert!(builder.active.as_ref().unwrap().predicted_tip.is_none());
        let (_, stroke) = builder.finish().unwrap();
        assert!(stroke.points.len() >= 2);
    }

    #[test]
    fn draw_and_hold_respects_500ms_threshold_and_post_snap_shape_scale() {
        let cfg = PenConfig::default();
        assert!(cfg.draw_and_hold_enabled);
        assert_eq!(cfg.draw_and_hold_ms, 500);
        let mut builder = StrokeBuilder::new(cfg.smoothing_strength);
        let s0 = PenSample {
            pos: ScreenPoint { x: 0.0, y: 0.0 },
            pressure: 0.6,
            timestamp_us: 10_000,
            ..Default::default()
        };
        builder.begin(
            0,
            PagePoint::new(100.0, 100.0),
            &s0,
            ToolKind::BallpointPen,
            ColorRgba::BLACK,
            2.0,
            &cfg,
        );
        // Draw a closed triangle-like loop with intermediate samples along each edge
        let verts = [(100.0_f32, 100.0_f32), (180.0, 100.0), (140.0, 180.0), (102.0, 103.0)];
        let mut ts = 20_000_u64;
        for seg in verts.windows(2) {
            for s in 1..=5 {
                let t = s as f32 / 5.0;
                ts += 10_000;
                builder.push(
                    PagePoint::new(
                        seg[0].0 + (seg[1].0 - seg[0].0) * t,
                        seg[0].1 + (seg[1].1 - seg[0].1) * t,
                    ),
                    &PenSample {
                        timestamp_us: ts,
                        ..s0
                    },
                    &cfg,
                );
            }
        }
        // Hold at 350ms (< 500ms) must NOT lock yet
        builder.push(
            PagePoint::new(102.5, 103.5),
            &PenSample {
                timestamp_us: ts + 350_000,
                ..s0
            },
            &cfg,
        );
        assert!(!builder.shape_locked && !builder.straight_locked);

        // Hold at 510ms (>= 500ms) snaps closed shape
        builder.push(
            PagePoint::new(102.5, 103.5),
            &PenSample {
                timestamp_us: ts + 510_000,
                ..s0
            },
            &cfg,
        );
        assert!(builder.shape_locked);
        assert_eq!(builder.snapped_label, Some("Triangle"));

        // Post-snap drag scales/rotates the snapped shape without breaking shape_locked
        let before_pt = builder.active.as_ref().unwrap().raw_points[0];
        builder.push(
            PagePoint::new(60.0, 60.0),
            &PenSample {
                timestamp_us: ts + 550_000,
                ..s0
            },
            &cfg,
        );
        assert!(builder.shape_locked);
        let after_pt = builder.active.as_ref().unwrap().raw_points[0];
        assert_ne!((before_pt.x, before_pt.y), (after_pt.x, after_pt.y));
    }
}
