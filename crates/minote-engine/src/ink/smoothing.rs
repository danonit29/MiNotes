use super::types::StrokePoint;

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
