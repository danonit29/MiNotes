pub mod highlighter;
pub mod shape_classifier;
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

    #[test]
    fn outline_and_crossed_stars_are_classified_as_star_not_rectangle() {
        // 1. 10-vertex outline star (outer=50, inner=22)
        let mut outline_pts = Vec::new();
        for edge in 0..10 {
            let a0 = (edge as f32) * std::f32::consts::TAU / 10.0;
            let a1 = ((edge + 1) as f32) * std::f32::consts::TAU / 10.0;
            let r0 = if edge % 2 == 0 { 50.0 } else { 22.0 };
            let r1 = if (edge + 1) % 2 == 0 { 50.0 } else { 22.0 };
            for s in 0..6 {
                let t = s as f32 / 6.0;
                let x0 = 120.0 + r0 * a0.cos();
                let y0 = 120.0 + r0 * a0.sin();
                let x1 = 120.0 + r1 * a1.cos();
                let y1 = 120.0 + r1 * a1.sin();
                outline_pts.push(pt(x0 + (x1 - x0) * t, y0 + (y1 - y0) * t, 0));
            }
        }
        outline_pts.push(outline_pts[0]);
        let (kind1, _) = super::shape_classifier::classify_closed_stroke_points(&outline_pts, 0.6)
            .expect("outline star recognized");
        assert_eq!(kind1, super::shape_classifier::QuickShapeKind::Star);

        // 2. 5-stroke crossed star ({5/2} pentagram)
        let mut crossed_pts = Vec::new();
        for edge in 0..5 {
            let a0 = -std::f32::consts::FRAC_PI_2 + (edge as f32) * 2.0 * std::f32::consts::TAU / 5.0;
            let a1 = -std::f32::consts::FRAC_PI_2 + ((edge + 1) as f32) * 2.0 * std::f32::consts::TAU / 5.0;
            let (x0, y0) = (120.0 + 55.0 * a0.cos(), 120.0 + 55.0 * a0.sin());
            let (x1, y1) = (120.0 + 55.0 * a1.cos(), 120.0 + 55.0 * a1.sin());
            for s in 0..8 {
                let t = s as f32 / 8.0;
                crossed_pts.push(pt(x0 + (x1 - x0) * t, y0 + (y1 - y0) * t, 0));
            }
        }
        crossed_pts.push(crossed_pts[0]);
        let (kind2, _) = super::shape_classifier::classify_closed_stroke_points(&crossed_pts, 0.6)
            .expect("crossed star recognized");
        assert_eq!(kind2, super::shape_classifier::QuickShapeKind::Star);
    }

    #[test]
    fn hexagon_and_rotated_ellipse_keep_exact_geometry() {
        let mut hex = Vec::new();
        for edge in 0..6 {
            let a0 = (edge as f32) * std::f32::consts::TAU / 6.0;
            let a1 = ((edge + 1) as f32) * std::f32::consts::TAU / 6.0;
            let (x0, y0) = (100.0 + 50.0 * a0.cos(), 100.0 + 50.0 * a0.sin());
            let (x1, y1) = (100.0 + 50.0 * a1.cos(), 100.0 + 50.0 * a1.sin());
            for s in 0..7 {
                let t = s as f32 / 7.0;
                hex.push(pt(x0 + (x1 - x0) * t, y0 + (y1 - y0) * t, 0));
            }
        }
        hex.push(hex[0]);
        let (kind_hex, _) = super::shape_classifier::classify_closed_stroke_points(&hex, 0.6)
            .expect("hexagon recognized");
        assert_eq!(kind_hex, super::shape_classifier::QuickShapeKind::Polygon);

        let mut ell = Vec::new();
        let rot = 0.6_f32;
        for i in 0..=36 {
            let t = (i as f32 / 36.0) * std::f32::consts::TAU;
            let u = 60.0 * t.cos();
            let v = 25.0 * t.sin();
            ell.push(pt(
                150.0 + u * rot.cos() - v * rot.sin(),
                150.0 + u * rot.sin() + v * rot.cos(),
                0,
            ));
        }
        let (kind_ell, _) = super::shape_classifier::classify_closed_stroke_points(&ell, 0.6)
            .expect("rotated ellipse recognized");
        assert_eq!(kind_ell, super::shape_classifier::QuickShapeKind::Ellipse);
    }

    #[test]
    fn hand_drawn_circle_with_wobble_and_hold_cluster_does_not_become_polygon() {
        let mut pts = Vec::new();
        for i in 0..=44 {
            let t = (i as f32 / 44.0) * std::f32::consts::TAU;
            let wobble = 1.0 + 0.03 * (3.0 * t).sin();
            pts.push(pt(
                180.0 + 62.0 * wobble * t.cos(),
                180.0 + 57.0 * wobble * t.sin(),
                (i * 10) as u16,
            ));
        }
        // Simulate 20 jittery hold samples clustered at the endpoint
        let end_pt = *pts.last().unwrap();
        for k in 1..=20 {
            pts.push(pt(
                end_pt.x + ((k % 3) as f32) * 0.5,
                end_pt.y - ((k % 2) as f32) * 0.4,
                450 + k * 15,
            ));
        }
        let (kind, out) = super::shape_classifier::classify_closed_stroke_points(&pts, 0.6)
            .expect("imperfect circle should classify");
        assert_eq!(kind, super::shape_classifier::QuickShapeKind::Circle);
        assert!(out.len() >= 60);
    }

    #[test]
    fn hand_drawn_triangle_from_mid_edge_with_bow_and_gap_stays_triangle() {
        // Start mid-edge on right side, go to top -> bottom-left -> bottom-right -> stop with gap
        let mid_right = (145.0_f32, 130.0_f32);
        let top = (110.0_f32, 40.0_f32);
        let bl = (35.0_f32, 200.0_f32);
        let br = (175.0_f32, 185.0_f32);
        let near_mid = (150.0_f32, 142.0_f32);

        let mut pts = Vec::new();
        let push_seg = |acc: &mut Vec<StrokePoint>, a: (f32, f32), b: (f32, f32), bow: f32| {
            for s in 0..8 {
                let t = s as f32 / 8.0;
                let arc = (t * std::f32::consts::PI).sin() * bow;
                acc.push(pt(a.0 + (b.0 - a.0) * t + arc, a.1 + (b.1 - a.1) * t, 0));
            }
        };
        push_seg(&mut pts, mid_right, top, 0.0);
        push_seg(&mut pts, top, bl, 1.5);
        push_seg(&mut pts, bl, br, 0.0);
        push_seg(&mut pts, br, near_mid, 3.5);
        pts.push(pt(near_mid.0, near_mid.1, 300));

        let (kind, out) = super::shape_classifier::classify_closed_stroke_points(&pts, 0.6)
            .expect("triangle should classify");
        assert_eq!(kind, super::shape_classifier::QuickShapeKind::Triangle);
        // 3 edges * 6 samples + 1 = 19 points
        assert_eq!(out.len(), 19);

        // Ensure genuine 4-vertex trapezoid is NOT collapsed to Triangle
        let mut trap = Vec::new();
        let tv = [(70.0, 50.0), (160.0, 50.0), (200.0, 170.0), (40.0, 170.0)];
        for i in 0..4 {
            let a = tv[i];
            let b = tv[(i + 1) % 4];
            for s in 0..7 {
                let t = s as f32 / 7.0;
                trap.push(pt(a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t, 0));
            }
        }
        trap.push(pt(tv[0].0, tv[0].1, 200));
        let (kind_trap, _) = super::shape_classifier::classify_closed_stroke_points(&trap, 0.6)
            .expect("trapezoid should classify");
        assert_eq!(kind_trap, super::shape_classifier::QuickShapeKind::Polygon);
    }

    #[test]
    fn open_curved_stroke_fits_smooth_arc_and_endpoints_snap() {
        let mut pts = Vec::new();
        for i in 0..=20 {
            let t = i as f32 / 20.0;
            let x = 20.0 + 140.0 * t;
            let y = 120.0 - 48.0 * (t * std::f32::consts::PI).sin();
            pts.push(pt(x, y, (i * 15) as u16));
        }
        let arc = super::straightener::fit_open_arc_points(&pts, 0.55)
            .expect("curved open arc should fit smoothly");
        assert!(arc.len() >= 20);
        assert!(arc.first().unwrap().pos().distance_to(PagePoint::new(20.0, 120.0)) < 1.0);
        assert!(arc.last().unwrap().pos().distance_to(PagePoint::new(160.0, 120.0)) < 1.0);

        let snapped = super::straightener::snap_to_nearby_endpoints(
            PagePoint::new(164.0, 123.0),
            &[PagePoint::new(160.0, 120.0)],
            10.0,
        );
        assert_eq!(snapped, PagePoint::new(160.0, 120.0));
    }
}
