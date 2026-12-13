pub mod highlighter;
pub mod straightener;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum SmartStrokeMode {
    Freehand,
    #[default]
    DrawAndHold,
    SmartStraight,
}

#[cfg(test)]
mod tests {
    use minote_core::PagePoint;

    use crate::ink::StrokePoint;
    use super::highlighter::finalize_highlighter_points;
    use super::straightener::{
        analyze_linearity, build_straight_stroke_points, snap_endpoint_angle,
    };

    fn pt(x: f32, y: f32, dt_ms: u16) -> StrokePoint {
        StrokePoint {
            x,
            y,
            pressure: 0.6,
            tilt_x: 0.0,
            tilt_y: 0.0,
            dt_ms,
        }
    }

    #[test]
    fn draw_and_hold_straightens_wavy_stroke_and_snaps_angle() {
        let start = pt(10.0, 100.0, 0);
        let raw_end = PagePoint::new(150.0, 104.0);
        let snapped = snap_endpoint_angle(start.pos(), raw_end, 4.5);
        assert!((snapped.y - 100.0).abs() < 0.01);

        let straight = build_straight_stroke_points(start, snapped, 0.55, 200, 12);
        assert_eq!(straight.len(), 13);
        let m = analyze_linearity(&straight);
        assert!(m.max_dev < 0.01);
    }

    #[test]
    fn highlighter_straightens_shaky_horizontal_line() {
        let mut pts = Vec::new();
        for i in 0..=20 {
            let t = i as f32 / 20.0;
            let wobble = (t * std::f32::consts::TAU * 2.0).sin() * 2.5;
            pts.push(pt(20.0 + t * 140.0, 80.0 + wobble + t * 3.0, (i * 10) as u16));
        }
        let out = finalize_highlighter_points(&pts, true, false);
        let m = analyze_linearity(&out);
        assert!(m.max_dev < 0.05);
        assert!((out.first().unwrap().y - out.last().unwrap().y).abs() < 0.05);
    }

    #[test]
    fn highlighter_preserves_intentional_curve() {
        let mut pts = Vec::new();
        for i in 0..=24 {
            let t = i as f32 / 24.0;
            let x = 20.0 + t * 120.0;
            let y = 100.0 + (t * std::f32::consts::PI).sin() * 45.0;
            pts.push(pt(x, y, (i * 12) as u16));
        }
        let out = finalize_highlighter_points(&pts, true, false);
        let m = analyze_linearity(&out);
        assert!(m.max_dev > 30.0);
    }

    #[test]
    fn closed_loop_hold_snaps_to_canonical_circle() {
        let mut pts = Vec::new();
        for i in 0..=28 {
            let theta = (i as f32 / 28.0) * std::f32::consts::TAU;
            pts.push(pt(
                100.0 + 40.0 * theta.cos(),
                100.0 + 40.0 * theta.sin(),
                (i * 10) as u16,
            ));
        }
        let snapped = super::straightener::snap_closed_shape_points(&pts, 0.6)
            .expect("circle should snap");
        assert!(snapped.len() >= 40);
        assert!((snapped.first().unwrap().x - snapped.last().unwrap().x).abs() < 0.1);
    }
}
