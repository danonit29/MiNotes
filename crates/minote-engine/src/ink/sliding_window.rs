//! Sliding-window stroke input modeler and prediction fade-out ported from Google Ink (`ink/strokes/internal/stroke_input_modeler/sliding_window_input_modeler.cc`).

use super::types::StrokePoint;

/// Maximum upsampling subdivisions between two consecutive raw inputs (protects against huge clock jumps).
pub const MAX_UPSAMPLE_DIVISIONS: usize = 100;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RawStrokeSample {
    pub x: f32,
    pub y: f32,
    pub pressure: f32,
    pub tilt_x: f32,
    pub tilt_y: f32,
    pub elapsed_s: f64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ModeledStrokePoint {
    pub x: f32,
    pub y: f32,
    pub pressure: f32,
    pub tilt_x: f32,
    pub tilt_y: f32,
    pub elapsed_s: f64,
    pub traveled_distance: f32,
    pub velocity: [f32; 2],
    pub acceleration: [f32; 2],
}

impl ModeledStrokePoint {
    #[must_use]
    pub fn to_stroke_point(self) -> StrokePoint {
        StrokePoint {
            x: self.x,
            y: self.y,
            pressure: self.pressure.clamp(0.01, 1.0),
            tilt_x: self.tilt_x,
            tilt_y: self.tilt_y,
            dt_ms: (self.elapsed_s * 1000.0).round().clamp(0.0, 65535.0) as u16,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SlidingWindowConfig {
    pub window_size_s: f64,
    pub upsampling_period_s: f64,
    pub position_epsilon: f32,
}

impl Default for SlidingWindowConfig {
    fn default() -> Self {
        Self {
            window_size_s: 0.020,
            upsampling_period_s: 1.0 / 180.0,
            position_epsilon: 0.06,
        }
    }
}

#[derive(Default)]
struct Integrals {
    x_dt: f64,
    y_dt: f64,
    pressure_dt: f64,
    tilt_x_dt: f64,
    tilt_y_dt: f64,
}

impl Integrals {
    fn add_trapezoid(&mut self, a: &RawStrokeSample, b: &RawStrokeSample) {
        let half_dt = 0.5 * (b.elapsed_s - a.elapsed_s).max(0.0);
        self.x_dt += half_dt * (f64::from(a.x) + f64::from(b.x));
        self.y_dt += half_dt * (f64::from(a.y) + f64::from(b.y));
        self.pressure_dt += half_dt * (f64::from(a.pressure) + f64::from(b.pressure));
        self.tilt_x_dt += half_dt * (f64::from(a.tilt_x) + f64::from(b.tilt_x));
        self.tilt_y_dt += half_dt * (f64::from(a.tilt_y) + f64::from(b.tilt_y));
    }
}

fn lerp_f32(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

fn interpolate_raw_sample(a: &RawStrokeSample, b: &RawStrokeSample, elapsed_s: f64) -> RawStrokeSample {
    let dt = b.elapsed_s - a.elapsed_s;
    let ratio = if dt > 1e-12 {
        ((elapsed_s - a.elapsed_s) / dt).clamp(0.0, 1.0) as f32
    } else {
        0.0
    };
    RawStrokeSample {
        x: lerp_f32(a.x, b.x, ratio),
        y: lerp_f32(a.y, b.y, ratio),
        pressure: lerp_f32(a.pressure, b.pressure, ratio),
        tilt_x: lerp_f32(a.tilt_x, b.tilt_x, ratio),
        tilt_y: lerp_f32(a.tilt_y, b.tilt_y, ratio),
        elapsed_s,
    }
}

fn interpolate_modeled_pos(a: &ModeledStrokePoint, b: &ModeledStrokePoint, t_s: f64) -> [f32; 2] {
    let dt = b.elapsed_s - a.elapsed_s;
    let ratio = if dt > 1e-12 {
        ((t_s - a.elapsed_s) / dt).clamp(0.0, 1.0) as f32
    } else {
        0.0
    };
    [lerp_f32(a.x, b.x, ratio), lerp_f32(a.y, b.y, ratio)]
}

fn interpolate_modeled_vel(a: &ModeledStrokePoint, b: &ModeledStrokePoint, t_s: f64) -> [f32; 2] {
    let dt = b.elapsed_s - a.elapsed_s;
    let ratio = if dt > 1e-12 {
        ((t_s - a.elapsed_s) / dt).clamp(0.0, 1.0) as f32
    } else {
        0.0
    };
    [
        lerp_f32(a.velocity[0], b.velocity[0], ratio),
        lerp_f32(a.velocity[1], b.velocity[1], ratio),
    ]
}

/// Computes `PredictionFadeOutBehavior` opacity multiplier (1.0 -> 0.3) from Google Ink `stock_brushes.cc`.
#[must_use]
pub fn prediction_fade_opacity(
    predicted_dt_s: f32,
    predicted_dist_pt: f32,
    base_width_pt: f32,
) -> f32 {
    let t_time = (predicted_dt_s / 0.024).clamp(0.0, 1.0);
    let dist_mult = predicted_dist_pt / base_width_pt.max(0.5);
    let t_dist_raw = ((dist_mult - 1.5) / 0.5).clamp(0.0, 1.0);
    let t_dist = t_dist_raw * t_dist_raw * (3.0 - 2.0 * t_dist_raw);
    (1.0 - 0.7 * (t_time * t_dist)).clamp(0.3, 1.0)
}

#[derive(Clone, Debug)]
pub struct SlidingWindowModeler {
    half_window_s: f64,
    upsampling_period_s: f64,
    position_epsilon: f32,
    raw_queue: Vec<RawStrokeSample>,
    modeled: Vec<ModeledStrokePoint>,
    stable_count: usize,
    real_count: usize,
}

impl Default for SlidingWindowModeler {
    fn default() -> Self {
        Self::new(SlidingWindowConfig::default())
    }
}

impl SlidingWindowModeler {
    #[must_use]
    pub fn new(config: SlidingWindowConfig) -> Self {
        Self {
            half_window_s: (config.window_size_s.max(0.0)) * 0.5,
            upsampling_period_s: config.upsampling_period_s.max(1e-4),
            position_epsilon: config.position_epsilon.max(0.0),
            raw_queue: Vec::new(),
            modeled: Vec::new(),
            stable_count: 0,
            real_count: 0,
        }
    }

    pub fn reset(&mut self, config: SlidingWindowConfig) {
        self.half_window_s = (config.window_size_s.max(0.0)) * 0.5;
        self.upsampling_period_s = config.upsampling_period_s.max(1e-4);
        self.position_epsilon = config.position_epsilon.max(0.0);
        self.raw_queue.clear();
        self.modeled.clear();
        self.stable_count = 0;
        self.real_count = 0;
    }

    #[must_use]
    pub fn stable_count(&self) -> usize {
        self.stable_count
    }

    #[must_use]
    pub fn real_count(&self) -> usize {
        self.real_count
    }

    #[must_use]
    pub fn real_points(&self) -> Vec<StrokePoint> {
        self.modeled[..self.real_count]
            .iter()
            .copied()
            .map(ModeledStrokePoint::to_stroke_point)
            .collect()
    }

    #[must_use]
    pub fn predicted_points(&self) -> Vec<StrokePoint> {
        self.modeled[self.real_count..]
            .iter()
            .copied()
            .map(ModeledStrokePoint::to_stroke_point)
            .collect()
    }

    #[must_use]
    pub fn modeled_real_slice(&self) -> &[ModeledStrokePoint] {
        &self.modeled[..self.real_count]
    }

    pub fn extend(&mut self, real_samples: &[RawStrokeSample], predicted_samples: &[RawStrokeSample]) {
        if real_samples.is_empty() && predicted_samples.is_empty() && self.raw_queue.is_empty() {
            return;
        }
        self.modeled.truncate(self.stable_count);
        self.real_count = self.stable_count;

        for &s in real_samples {
            self.push_raw_monotonic(s);
        }
        let real_queue_len = self.raw_queue.len();
        for &s in predicted_samples {
            self.push_raw_monotonic(s);
        }

        if !self.raw_queue.is_empty() {
            let real_cutoff = if real_queue_len == 0 {
                f64::NEG_INFINITY
            } else {
                self.raw_queue[real_queue_len - 1].elapsed_s
            };
            self.model_unstable_positions(real_cutoff);
            self.compute_derivatives_for_unstable();
            self.mark_stable_inputs();
        }

        self.trim_raw_queue(real_queue_len);
    }

    #[must_use]
    pub fn predict_samples(&self, horizon_s: f64, steps: usize) -> Vec<RawStrokeSample> {
        if steps == 0 || horizon_s <= 0.0 || self.real_count < 2 {
            return Vec::new();
        }
        let last = self.modeled[self.real_count - 1];
        let (mut vx, mut vy) = (last.velocity[0], last.velocity[1]);
        if vx.hypot(vy) < 1e-3 && self.raw_queue.len() >= 2 {
            let a = self.raw_queue[self.raw_queue.len() - 2];
            let b = self.raw_queue[self.raw_queue.len() - 1];
            let dt = (b.elapsed_s - a.elapsed_s) as f32;
            if dt > 1e-4 {
                vx = (b.x - a.x) / dt;
                vy = (b.y - a.y) / dt;
            }
        }
        let speed = vx.hypot(vy);
        if speed < 1e-3 {
            return Vec::new();
        }
        let (ax, ay) = (last.acceleration[0] * 0.25, last.acceleration[1] * 0.25);
        let mut out = Vec::with_capacity(steps);
        for i in 1..=steps {
            let dt = horizon_s * (i as f64 / steps as f64);
            let dtf = dt as f32;
            let dx = (vx * dtf + 0.5 * ax * dtf * dtf).clamp(-45.0, 45.0);
            let dy = (vy * dtf + 0.5 * ay * dtf * dtf).clamp(-45.0, 45.0);
            out.push(RawStrokeSample {
                x: last.x + dx,
                y: last.y + dy,
                pressure: last.pressure,
                tilt_x: last.tilt_x,
                tilt_y: last.tilt_y,
                elapsed_s: last.elapsed_s + dt,
            });
        }
        out
    }

    fn push_raw_monotonic(&mut self, mut s: RawStrokeSample) {
        if let Some(last) = self.raw_queue.last() {
            if s.elapsed_s < last.elapsed_s {
                s.elapsed_s = last.elapsed_s;
            }
            if (s.elapsed_s - last.elapsed_s).abs() < 1e-9
                && (s.x - last.x).abs() < 1e-5
                && (s.y - last.y).abs() < 1e-5
            {
                return;
            }
        }
        self.raw_queue.push(s);
    }

    fn is_within_epsilon_of_last(&self, x: f32, y: f32) -> bool {
        let Some(last) = self.modeled.last() else {
            return false;
        };
        let dx = x - last.x;
        let dy = y - last.y;
        (dx * dx + dy * dy).sqrt() <= self.position_epsilon
    }

    fn traveled_distance_to(&self, x: f32, y: f32) -> f32 {
        let Some(last) = self.modeled.last() else {
            return 0.0;
        };
        last.traveled_distance + (x - last.x).hypot(y - last.y)
    }

    fn model_point_at(&mut self, t_s: f64, start_idx: &mut usize, end_idx: &mut usize) {
        let n = self.raw_queue.len();
        if n == 0 {
            return;
        }
        let first_t = self.raw_queue[0].elapsed_s;
        let last_t = self.raw_queue[n - 1].elapsed_s;
        let half_w = self.half_window_s.min(t_s - first_t).min(last_t - t_s).max(0.0);
        let win_start = (t_s - half_w).max(first_t);
        let win_end = (t_s + half_w).min(last_t);

        while *start_idx + 1 < n && self.raw_queue[*start_idx + 1].elapsed_s <= win_start {
            *start_idx += 1;
        }
        while *end_idx + 1 < n && self.raw_queue[*end_idx].elapsed_s <= win_end {
            *end_idx += 1;
        }

        let dt = win_end - win_start;
        if dt <= 1e-9 || *start_idx >= *end_idx {
            let s = self.raw_queue[*start_idx];
            if self.is_within_epsilon_of_last(s.x, s.y) {
                return;
            }
            self.modeled.push(ModeledStrokePoint {
                x: s.x,
                y: s.y,
                pressure: s.pressure,
                tilt_x: s.tilt_x,
                tilt_y: s.tilt_y,
                elapsed_s: t_s,
                traveled_distance: self.traveled_distance_to(s.x, s.y),
                velocity: [0.0, 0.0],
                acceleration: [0.0, 0.0],
            });
            return;
        }

        let mut integrals = Integrals::default();
        for i in *start_idx..*end_idx {
            let mut s1 = self.raw_queue[i];
            let mut s2 = self.raw_queue[i + 1];
            if s1.elapsed_s < win_start {
                s1 = interpolate_raw_sample(&s1, &s2, win_start);
            }
            if s2.elapsed_s > win_end {
                s2 = interpolate_raw_sample(&s1, &s2, win_end);
            }
            integrals.add_trapezoid(&s1, &s2);
        }

        let x = (integrals.x_dt / dt) as f32;
        let y = (integrals.y_dt / dt) as f32;
        if self.is_within_epsilon_of_last(x, y) {
            return;
        }
        self.modeled.push(ModeledStrokePoint {
            x,
            y,
            pressure: (integrals.pressure_dt / dt) as f32,
            tilt_x: (integrals.tilt_x_dt / dt) as f32,
            tilt_y: (integrals.tilt_y_dt / dt) as f32,
            elapsed_s: t_s,
            traveled_distance: self.traveled_distance_to(x, y),
            velocity: [0.0, 0.0],
            acceleration: [0.0, 0.0],
        });
    }

    fn model_unstable_positions(&mut self, real_cutoff: f64) {
        let n = self.raw_queue.len();
        let mut start_idx = 0usize;
        let mut end_idx = 0usize;
        let mut prev_time = self.modeled.last().map_or(f64::NEG_INFINITY, |m| m.elapsed_s);

        for i in 0..n {
            let raw_time = self.raw_queue[i].elapsed_s;
            if raw_time <= prev_time {
                continue;
            }
            if prev_time.is_finite() {
                let dt = raw_time - prev_time;
                let divisions = ((dt / self.upsampling_period_s).ceil() as usize)
                    .clamp(1, MAX_UPSAMPLE_DIVISIONS);
                if divisions > 1 {
                    let step = dt / (divisions as f64);
                    for d in 1..divisions {
                        let t = prev_time + step * (d as f64);
                        self.model_point_at(t, &mut start_idx, &mut end_idx);
                    }
                }
            }
            self.model_point_at(raw_time, &mut start_idx, &mut end_idx);
            if raw_time <= real_cutoff {
                self.real_count = self.modeled.len();
            }
            prev_time = raw_time;
        }
    }

    fn compute_derivatives_for_unstable(&mut self) {
        let len = self.modeled.len();
        if len == 0 || self.stable_count >= len {
            return;
        }
        let first_t = self.modeled[0].elapsed_s;
        let last_t = self.modeled[len - 1].elapsed_s;

        self.compute_derivative_pass(first_t, last_t, true);
        self.compute_derivative_pass(first_t, last_t, false);
    }

    fn compute_derivative_pass(&mut self, first_t: f64, last_t: f64, velocity_pass: bool) {
        let len = self.modeled.len();
        let earliest = (self.modeled[self.stable_count].elapsed_s - self.half_window_s).max(first_t);
        let mut start_idx = self
            .modeled
            .partition_point(|m| m.elapsed_s < earliest)
            .saturating_sub(1);
        let mut end_idx = self.stable_count;

        for idx in self.stable_count..len {
            let t = self.modeled[idx].elapsed_s;
            let win_start = (t - self.half_window_s).max(first_t);
            let win_end = (t + self.half_window_s).min(last_t);
            let dt = (win_end - win_start) as f32;
            if dt <= 1e-6 {
                if velocity_pass {
                    self.modeled[idx].velocity = [0.0, 0.0];
                } else {
                    self.modeled[idx].acceleration = [0.0, 0.0];
                }
                continue;
            }
            while start_idx + 1 < len && self.modeled[start_idx + 1].elapsed_s <= win_start {
                start_idx += 1;
            }
            while end_idx + 1 < len && self.modeled[end_idx].elapsed_s <= win_end {
                end_idx += 1;
            }
            let start_val = if start_idx + 1 < len {
                if velocity_pass {
                    interpolate_modeled_pos(&self.modeled[start_idx], &self.modeled[start_idx + 1], win_start)
                } else {
                    interpolate_modeled_vel(&self.modeled[start_idx], &self.modeled[start_idx + 1], win_start)
                }
            } else if velocity_pass {
                [self.modeled[start_idx].x, self.modeled[start_idx].y]
            } else {
                self.modeled[start_idx].velocity
            };
            let end_val = if end_idx > 0 {
                if velocity_pass {
                    interpolate_modeled_pos(&self.modeled[end_idx - 1], &self.modeled[end_idx], win_end)
                } else {
                    interpolate_modeled_vel(&self.modeled[end_idx - 1], &self.modeled[end_idx], win_end)
                }
            } else if velocity_pass {
                [self.modeled[end_idx].x, self.modeled[end_idx].y]
            } else {
                self.modeled[end_idx].velocity
            };
            let deriv = [(end_val[0] - start_val[0]) / dt, (end_val[1] - start_val[1]) / dt];
            if velocity_pass {
                self.modeled[idx].velocity = deriv;
            } else {
                self.modeled[idx].acceleration = deriv;
            }
        }
    }

    fn mark_stable_inputs(&mut self) {
        if self.real_count == 0 {
            return;
        }
        let last_real_t = self.modeled[self.real_count - 1].elapsed_s;
        while self.stable_count < self.real_count
            && self.modeled[self.stable_count].elapsed_s + self.half_window_s < last_real_t
        {
            self.stable_count += 1;
        }
    }

    fn trim_raw_queue(&mut self, real_queue_len: usize) {
        self.raw_queue.truncate(real_queue_len);
        if self.stable_count == 0 || real_queue_len <= 1 {
            return;
        }
        let cutoff = self.modeled[self.stable_count - 1].elapsed_s - self.half_window_s;
        let mut next_idx = 1usize;
        while next_idx < real_queue_len && self.raw_queue[next_idx].elapsed_s <= cutoff {
            next_idx += 1;
        }
        let trim = next_idx - 1;
        if trim > 0 {
            self.raw_queue.drain(0..trim);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mk_raw(x: f32, y: f32, p: f32, elapsed_s: f64) -> RawStrokeSample {
        RawStrokeSample {
            x,
            y,
            pressure: p,
            tilt_x: 0.0,
            tilt_y: 0.0,
            elapsed_s,
        }
    }

    #[test]
    fn sliding_window_preserves_exact_start_and_end_positions() {
        let mut modeler = SlidingWindowModeler::new(SlidingWindowConfig::default());
        let samples = [
            mk_raw(10.0, 20.0, 0.4, 0.000),
            mk_raw(24.0, 28.0, 0.6, 0.010),
            mk_raw(42.0, 32.0, 0.8, 0.020),
            mk_raw(65.0, 48.0, 0.7, 0.030),
        ];
        for s in samples {
            modeler.extend(&[s], &[]);
        }
        modeler.extend(&[], &[]);
        let pts = modeler.real_points();
        assert!(pts.len() >= 4);
        assert!((pts[0].x - 10.0).abs() < 1e-4);
        assert!((pts[0].y - 20.0).abs() < 1e-4);
        let last = pts.last().unwrap();
        assert!((last.x - 65.0).abs() < 1e-4);
        assert!((last.y - 48.0).abs() < 1e-4);
    }

    #[test]
    fn sliding_window_caps_upsampling_and_advances_stable_count() {
        let mut modeler = SlidingWindowModeler::new(SlidingWindowConfig::default());
        modeler.extend(&[mk_raw(0.0, 0.0, 0.5, 0.0)], &[]);
        modeler.extend(&[mk_raw(200.0, 0.0, 0.5, 2.0)], &[]);
        assert!(modeler.real_count() <= MAX_UPSAMPLE_DIVISIONS + 1);
        assert!(modeler.stable_count() > 0);
        assert!(modeler.stable_count() <= modeler.real_count());
    }

    #[test]
    fn prediction_fade_opacity_stays_in_expected_range() {
        assert!((prediction_fade_opacity(0.0, 0.0, 4.0) - 1.0).abs() < 1e-5);
        assert!((prediction_fade_opacity(0.024, 2.0, 4.0) - 1.0).abs() < 1e-5);
        assert!((prediction_fade_opacity(0.024, 8.0, 4.0) - 0.3).abs() < 1e-5);
        let mid = prediction_fade_opacity(0.012, 7.0, 4.0);
        assert!(mid > 0.3 && mid < 1.0);
    }
}
