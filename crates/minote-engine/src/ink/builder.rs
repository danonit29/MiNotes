use minote_core::{ColorRgba, PagePoint, PenConfig, PenSample, PointerKind, StrokeId, ToolKind};

use super::sliding_window::{RawStrokeSample, SlidingWindowConfig, SlidingWindowModeler};
use super::smoothing::{OneEuroFilter, catmull_rom_resample};
use super::types::{LiveStrokeState, Stroke, StrokePoint};

fn sliding_config_for_smoothing(smoothing_strength: f32) -> SlidingWindowConfig {
    let s = f64::from(smoothing_strength.clamp(0.0, 1.0));
    SlidingWindowConfig {
        window_size_s: 0.004 + 0.016 * s,
        upsampling_period_s: 1.0 / 180.0,
        position_epsilon: 0.06,
    }
}

pub struct StrokeBuilder {
    sliding_modeler: SlidingWindowModeler,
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
        let sw_cfg = sliding_config_for_smoothing(smoothing_strength);
        Self {
            sliding_modeler: SlidingWindowModeler::new(sw_cfg),
            one_euro: OneEuroFilter::new(3.2, 0.08),
            use_modeler: smoothing_strength > 0.38,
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
        let p =
            live.raw_points.iter().map(|pt| pt.pressure).sum::<f32>() / (live.raw_points.len().max(1) as f32);
        let end_raw = PagePoint::new(self.last_modeler_pos.0 as f32, self.last_modeler_pos.1 as f32);
        if live.tool != ToolKind::Highlighter
            && let Some((kind, shape_pts)) =
                crate::smart_stroke::straightener::classify_closed_shape_with_kind(&live.raw_points, p)
        {
            self.shape_center = crate::smart_stroke::straightener::shape_centroid(&shape_pts);
            self.shape_anchor_pt = end_raw;
            self.shape_base_points = shape_pts.clone();
            live.raw_points = shape_pts;
            live.stable_count = live.raw_points.len();
            live.predicted_points.clear();
            live.predicted_tip = None;
            self.shape_locked = true;
            self.straight_locked = false;
            self.arc_locked = false;
            self.snapped_label = Some(shape_kind_label(kind));
            return true;
        }
        if live.tool != ToolKind::Highlighter
            && let Some(arc_pts) = crate::smart_stroke::straightener::fit_open_arc_points(&live.raw_points, p)
        {
            self.shape_center = first.pos();
            self.shape_anchor_pt = end_raw;
            self.shape_base_points = arc_pts.clone();
            live.raw_points = arc_pts;
            live.stable_count = live.raw_points.len();
            live.predicted_points.clear();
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
        let snapped_end = crate::smart_stroke::straightener::snap_endpoint_angle(first.pos(), end_raw, 4.5);
        let end_dt = live.raw_points.last().map_or(1, |pt| pt.dt_ms.max(1));
        live.raw_points = crate::smart_stroke::straightener::build_straight_stroke_points(
            first,
            snapped_end,
            p.clamp(0.1, 1.0),
            end_dt,
            12,
        );
        live.stable_count = live.raw_points.len();
        live.predicted_points.clear();
        live.predicted_tip = None;
        self.straight_locked = true;
        self.shape_locked = false;
        self.arc_locked = false;
        self.snapped_label = Some("Line");
        true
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
        self.use_modeler = config.smoothing_strength > 0.38;
        self.filter_low_latency = config.smoothing_strength > 0.08;
        self.one_euro = if config.smoothing_strength <= 0.38 {
            OneEuroFilter::new(4.5, 0.12)
        } else {
            OneEuroFilter::new(2.6, 0.05)
        };
        let sw_cfg = sliding_config_for_smoothing(config.smoothing_strength);
        self.sliding_modeler.reset(sw_cfg);
        self.start_ts_us = sample.timestamp_us;
        self.last_ts_us = sample.timestamp_us;
        self.modeler_time_s = 0.0;
        let pos = (f64::from(page_pt.x), f64::from(page_pt.y));
        let raw_p = match sample.kind {
            PointerKind::Mouse => {
                self.sim_pressure = 0.35;
                0.35_f32
            }
            PointerKind::Touch => {
                self.sim_pressure = 0.5;
                0.5_f32
            }
            PointerKind::Pen => {
                self.sim_pressure = f64::from(sample.pressure);
                sample.pressure
            }
        };
        let pressure = f64::from(config.curve.evaluate(raw_p).clamp(0.01, 1.0));
        self.last_modeler_pos = pos;
        self.last_modeler_pressure = pressure;
        self.last_tilt = (sample.tilt_x, sample.tilt_y);

        let initial_points = if self.use_modeler {
            let raw_sample = RawStrokeSample {
                x: page_pt.x,
                y: page_pt.y,
                pressure: pressure as f32,
                tilt_x: sample.tilt_x,
                tilt_y: sample.tilt_y,
                elapsed_s: 0.0,
            };
            self.sliding_modeler.extend(&[raw_sample], &[]);
            let pts = self.sliding_modeler.real_points();
            if pts.is_empty() {
                vec![StrokePoint {
                    x: page_pt.x,
                    y: page_pt.y,
                    pressure: pressure as f32,
                    tilt_x: sample.tilt_x,
                    tilt_y: sample.tilt_y,
                    dt_ms: 0,
                }]
            } else {
                pts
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
            stable_count: 0,
            predicted_points: Vec::new(),
            predicted_tip: None,
        });
    }

    pub fn push(&mut self, page_pt: PagePoint, sample: &PenSample, config: &PenConfig) {
        if self.active.is_none() {
            return;
        }
        let pos = (f64::from(page_pt.x), f64::from(page_pt.y));
        let raw_dt_s = (sample.timestamp_us.saturating_sub(self.last_ts_us) as f64) / 1_000_000.0;
        let step_dt_s = raw_dt_s.clamp(0.0001, 0.5);

        let raw_p = match sample.kind {
            PointerKind::Mouse => {
                let dx = pos.0 - self.last_modeler_pos.0;
                let dy = pos.1 - self.last_modeler_pos.1;
                let speed = (dx * dx + dy * dy).sqrt() / step_dt_s.max(0.001);
                let target = (1.0 - (speed / 900.0).clamp(0.0, 1.0)) * 0.75 + 0.15;
                self.sim_pressure += (target - self.sim_pressure) * 0.25;
                self.sim_pressure as f32
            }
            PointerKind::Touch => 0.5_f32,
            PointerKind::Pen => sample.pressure,
        };
        let pressure = f64::from(config.curve.evaluate(raw_p).clamp(0.01, 1.0));

        let same_pos =
            (pos.0 - self.last_modeler_pos.0).abs() < 1e-4 && (pos.1 - self.last_modeler_pos.1).abs() < 1e-4;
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
                live.stable_count = live.raw_points.len();
                live.predicted_points.clear();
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
            live.stable_count = live.raw_points.len();
            live.predicted_points.clear();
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
            let Some(mut live) = self.active.take() else {
                return;
            };
            let should_push = live
                .raw_points
                .last()
                .is_none_or(|last| (pt.x - last.x).powi(2) + (pt.y - last.y).powi(2) >= 0.04);
            if should_push {
                live.raw_points.push(pt);
            }
            live.stable_count = live.raw_points.len();
            live.predicted_points.clear();
            live.predicted_tip = None;
            self.active = Some(live);
            return;
        }

        let raw_sample = RawStrokeSample {
            x: page_pt.x,
            y: page_pt.y,
            pressure: pressure as f32,
            tilt_x: sample.tilt_x,
            tilt_y: sample.tilt_y,
            elapsed_s: self.modeler_time_s,
        };
        self.sliding_modeler.extend(&[raw_sample], &[]);
        if config.stroke_prediction {
            let preds = self.sliding_modeler.predict_samples(0.018, 3);
            if !preds.is_empty() {
                self.sliding_modeler.extend(&[], &preds);
            }
        }

        let Some(mut live) = self.active.take() else {
            return;
        };
        let real_pts = self.sliding_modeler.real_points();
        if !real_pts.is_empty() {
            live.raw_points = real_pts;
        }
        live.stable_count = self.sliding_modeler.stable_count();
        live.predicted_points = if config.stroke_prediction {
            self.sliding_modeler.predicted_points()
        } else {
            Vec::new()
        };
        live.predicted_tip = live.predicted_points.last().copied();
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
        live.predicted_points.clear();

        if self.straight_locked || self.shape_locked || self.arc_locked {
            // Keep straight line / snapped shape / arc intact without modeler curve distortion.
        } else if self.use_modeler {
            self.sliding_modeler.extend(&[], &[]);
            let finalized = self.sliding_modeler.real_points();
            if !finalized.is_empty() {
                live.raw_points = finalized;
            }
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
        let stroke = Stroke::new(StrokeId::new(), live.tool, live.color, live.base_width_pt, points);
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
        let fast_p = builder
            .active
            .as_ref()
            .unwrap()
            .raw_points
            .last()
            .unwrap()
            .pressure;
        // Slow movement -> pressure should rise toward slow target
        let s_slow = PenSample {
            timestamp_us: 220_000,
            ..s0
        };
        builder.push(PagePoint::new(102.0, 0.0), &s_slow, &cfg);
        let slow_p = builder
            .active
            .as_ref()
            .unwrap()
            .raw_points
            .last()
            .unwrap()
            .pressure;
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
        let verts = [
            (100.0_f32, 100.0_f32),
            (180.0, 100.0),
            (140.0, 180.0),
            (102.0, 103.0),
        ];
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
