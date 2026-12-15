//! Rendering of layered vector ink strokes, textured pencil grain, and live preview strokes.

use std::collections::HashSet;

use tiny_skia::{
    BlendMode, Color, FillRule, LineCap, LineJoin, Paint, Path, PathBuilder, Pixmap, PixmapPaint,
    Rect, Stroke as SkiaStroke, Transform,
};

use minote_core::{PagePoint, PageTransform, StrokeId, ToolKind};
use minote_engine::{
    LiveStrokeState, Stroke, build_chisel_highlighter_contour, build_stroke_contour,
    build_stroke_segments, prediction_fade_opacity, width_for_point,
};

fn build_smooth_polyline_path(
    stroke: &Stroke,
    xf: &PageTransform,
    offset_x: f32,
    offset_y: f32,
) -> Option<Path> {
    if stroke.points.len() < 2 {
        return None;
    }
    let mut pb = PathBuilder::new();
    let s0 = xf.page_to_screen(stroke.points[0].pos());
    pb.move_to(s0.x - offset_x, s0.y - offset_y);
    if stroke.points.len() == 2 {
        let s1 = xf.page_to_screen(stroke.points[1].pos());
        pb.line_to(s1.x - offset_x, s1.y - offset_y);
    } else {
        let mut prev_x = s0.x - offset_x;
        let mut prev_y = s0.y - offset_y;
        for p in stroke.points.iter().skip(1) {
            let sp = xf.page_to_screen(p.pos());
            let sx = sp.x - offset_x;
            let sy = sp.y - offset_y;
            pb.quad_to(prev_x, prev_y, (prev_x + sx) * 0.5, (prev_y + sy) * 0.5);
            prev_x = sx;
            prev_y = sy;
        }
        pb.line_to(prev_x, prev_y);
    }
    pb.finish()
}

fn contour_to_screen_path(
    polygon: &[PagePoint],
    xf: &PageTransform,
    offset_x: f32,
    offset_y: f32,
) -> Option<Path> {
    if polygon.len() < 3 {
        return None;
    }
    let mut pb = PathBuilder::new();
    let s0 = xf.page_to_screen(polygon[0]);
    pb.move_to(s0.x - offset_x, s0.y - offset_y);
    for &pt in polygon.iter().skip(1) {
        let sp = xf.page_to_screen(pt);
        pb.line_to(sp.x - offset_x, sp.y - offset_y);
    }
    pb.close();
    pb.finish()
}

fn build_chisel_highlighter_path(
    stroke: &Stroke,
    xf: &PageTransform,
    offset_x: f32,
    offset_y: f32,
) -> Option<Path> {
    let contour = build_chisel_highlighter_contour(stroke);
    contour_to_screen_path(&contour.polygon, xf, offset_x, offset_y)
}

fn draw_highlighter_selection_glow(pixmap: &mut Pixmap, stroke: &Stroke, xf: &PageTransform) {
    if let Some(path) = build_smooth_polyline_path(stroke, xf, 0.0, 0.0) {
        let mut glow = Paint::default();
        glow.set_color(Color::from_rgba8(211, 50, 64, 90));
        glow.anti_alias = true;
        let st = SkiaStroke {
            width: (stroke.base_width_pt * 4.2 * xf.scale + 7.0).max(6.0),
            line_cap: LineCap::Butt,
            line_join: LineJoin::Round,
            ..Default::default()
        };
        pixmap.stroke_path(&path, &glow, &st, Transform::identity(), None);
    }
}

struct HlColorGroup<'a> {
    rgb: (u8, u8, u8),
    strokes: Vec<&'a Stroke>,
}

fn draw_highlighters_non_accumulating(
    pixmap: &mut Pixmap,
    strokes: &[&Stroke],
    xf: &PageTransform,
    selected_strokes: &[StrokeId],
) {
    let mut groups: Vec<HlColorGroup<'_>> = Vec::new();
    for &st in strokes {
        let key = (st.color.r, st.color.g, st.color.b);
        if let Some(grp) = groups.iter_mut().find(|g| g.rgb == key) {
            grp.strokes.push(st);
        } else {
            groups.push(HlColorGroup {
                rgb: key,
                strokes: vec![st],
            });
        }
    }

    for grp in groups {
        let (r, g, b) = grp.rgb;
        let group = grp.strokes;
        if group.len() == 1 {
            let st = group[0];
            draw_vector_stroke(pixmap, st, xf, selected_strokes.contains(&st.id));
            continue;
        }
        let mut min_x = f32::MAX;
        let mut min_y = f32::MAX;
        let mut max_x = f32::MIN;
        let mut max_y = f32::MIN;
        let mut max_w = 0.0_f32;
        for &st in &group {
            max_w = max_w.max(st.base_width_pt * 4.2 * xf.scale);
            for pt in &st.points {
                let sp = xf.page_to_screen(pt.pos());
                min_x = min_x.min(sp.x);
                min_y = min_y.min(sp.y);
                max_x = max_x.max(sp.x);
                max_y = max_y.max(sp.y);
            }
        }
        let pad = (max_w * 0.6 + 4.0).ceil();
        let x0 = ((min_x - pad).floor() as i32).clamp(0, pixmap.width() as i32);
        let y0 = ((min_y - pad).floor() as i32).clamp(0, pixmap.height() as i32);
        let x1 = ((max_x + pad).ceil() as i32).clamp(0, pixmap.width() as i32);
        let y1 = ((max_y + pad).ceil() as i32).clamp(0, pixmap.height() as i32);
        let bw = (x1 - x0) as u32;
        let bh = (y1 - y0) as u32;
        if bw == 0 || bh == 0 {
            continue;
        }
        let Some(mut layer_pm) = Pixmap::new(bw, bh) else {
            for &st in &group {
                draw_vector_stroke(pixmap, st, xf, selected_strokes.contains(&st.id));
            }
            continue;
        };

        let mut opaque_paint = Paint::default();
        opaque_paint.set_color(Color::from_rgba8(r, g, b, 255));
        opaque_paint.anti_alias = true;
        for &st in &group {
            if selected_strokes.contains(&st.id) {
                draw_highlighter_selection_glow(pixmap, st, xf);
            }
            if let Some(path) = build_chisel_highlighter_path(st, xf, x0 as f32, y0 as f32) {
                layer_pm.fill_path(&path, &opaque_paint, FillRule::Winding, Transform::identity(), None);
            }
        }

        let comp_paint = PixmapPaint {
            opacity: 92.0 / 255.0,
            blend_mode: BlendMode::Multiply,
            quality: tiny_skia::FilterQuality::Nearest,
        };
        pixmap.draw_pixmap(x0, y0, layer_pm.as_ref(), &comp_paint, Transform::identity(), None);
    }
}

pub(crate) fn draw_strokes_layered(
    pixmap: &mut Pixmap,
    strokes: &[Stroke],
    xf: &PageTransform,
    selected_strokes: &[StrokeId],
    filter_ids: Option<&HashSet<StrokeId>>,
) {
    // Pass 1: Highlighters always sit underneath ink without darkening overlaps.
    let hl_strokes: Vec<&Stroke> = strokes
        .iter()
        .filter(|s| {
            s.tool == ToolKind::Highlighter
                && s.points.len() >= 2
                && filter_ids.is_none_or(|vis| vis.contains(&s.id))
        })
        .collect();
    if !hl_strokes.is_empty() {
        draw_highlighters_non_accumulating(pixmap, &hl_strokes, xf, selected_strokes);
    }

    // Pass 2: Pen / Pencil / Brush strokes on top.
    for stroke in strokes {
        if stroke.tool == ToolKind::Highlighter {
            continue;
        }
        if let Some(vis) = filter_ids
            && !vis.contains(&stroke.id)
        {
            continue;
        }
        let selected = selected_strokes.contains(&stroke.id);
        draw_vector_stroke(pixmap, stroke, xf, selected);
    }
}

fn draw_pencil_textured_stroke(pixmap: &mut Pixmap, stroke: &Stroke, xf: &PageTransform) {
    let segments = build_stroke_segments(stroke);
    if segments.is_empty() {
        return;
    }
    let mut pb_light = PathBuilder::new();
    let mut pb_mid = PathBuilder::new();
    let mut pb_dark = PathBuilder::new();

    for seg in segments {
        let s0 = xf.page_to_screen(seg.p0);
        let s1 = xf.page_to_screen(seg.p1);
        let r0 = (seg.r0 * xf.scale).max(0.45);
        let r1 = (seg.r1 * xf.scale).max(0.45);
        let dx = s1.x - s0.x;
        let dy = s1.y - s0.y;
        let len = (dx * dx + dy * dy).sqrt();
        let step_px = (len / 1.4).ceil().clamp(1.0, 48.0) as usize;

        for st in 0..=step_px {
            let t = st as f32 / step_px as f32;
            let px = seg.p0.x + (seg.p1.x - seg.p0.x) * t;
            let py = seg.p0.y + (seg.p1.y - seg.p0.y) * t;
            let sx = s0.x + dx * t;
            let sy = s0.y + dy * t;
            let r = r0 + (r1 - r0) * t;

            // Deterministic spatial hash in PagePoint space so grain stays locked when zooming/panning
            let qx = (px * 13.0).round() as i32 as u32;
            let qy = (py * 13.0).round() as i32 as u32;
            let mut h = qx.wrapping_mul(374_761_393) ^ qy.wrapping_mul(668_265_263);

            for _ in 0..3 {
                h = h.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                let ang = ((h & 0xFF) as f32 / 255.0) * std::f32::consts::TAU;
                let dist = (((h >> 8) & 0xFF) as f32 / 255.0).sqrt() * r;
                let grain_r =
                    (0.45 + (((h >> 16) & 0x3F) as f32 / 63.0) * 0.55) * (r * 0.42).clamp(0.45, 1.35);
                let gx = sx + ang.cos() * dist;
                let gy = sy + ang.sin() * dist;
                let bucket = (h >> 24) % 3;
                if let Some(rect) = Rect::from_xywh(gx - grain_r, gy - grain_r, grain_r * 2.0, grain_r * 2.0)
                {
                    match bucket {
                        0 => pb_light.push_oval(rect),
                        1 => pb_mid.push_oval(rect),
                        _ => pb_dark.push_oval(rect),
                    }
                }
            }
        }
    }

    let base_a = f32::from(stroke.color.a);
    for (pb, mult) in [(pb_light, 0.35_f32), (pb_mid, 0.60_f32), (pb_dark, 0.85_f32)] {
        if let Some(path) = pb.finish() {
            let mut p = Paint::default();
            let a = (base_a * mult).round().clamp(20.0, 235.0) as u8;
            p.set_color(Color::from_rgba8(stroke.color.r, stroke.color.g, stroke.color.b, a));
            p.anti_alias = true;
            pixmap.fill_path(&path, &p, FillRule::Winding, Transform::identity(), None);
        }
    }
}

pub(crate) fn draw_vector_stroke(pixmap: &mut Pixmap, stroke: &Stroke, xf: &PageTransform, selected: bool) {
    if stroke.points.len() < 2 {
        return;
    }

    let mut paint = Paint::default();
    let alpha = if stroke.tool == ToolKind::Highlighter {
        stroke.color.a.min(95)
    } else {
        stroke.color.a
    };
    paint.set_color(Color::from_rgba8(
        stroke.color.r,
        stroke.color.g,
        stroke.color.b,
        alpha,
    ));
    paint.anti_alias = true;
    if stroke.tool == ToolKind::Highlighter {
        paint.blend_mode = BlendMode::Multiply;
    }

    if selected {
        let mut glow = Paint::default();
        glow.set_color(Color::from_rgba8(211, 50, 64, 90));
        glow.anti_alias = true;
        let mut pb = PathBuilder::new();
        let s0 = xf.page_to_screen(stroke.points[0].pos());
        pb.move_to(s0.x, s0.y);
        for p in stroke.points.iter().skip(1) {
            let sp = xf.page_to_screen(p.pos());
            pb.line_to(sp.x, sp.y);
        }
        if let Some(path) = pb.finish() {
            let st = SkiaStroke {
                width: (stroke.base_width_pt * xf.scale + 7.0).max(6.0),
                line_cap: LineCap::Round,
                line_join: LineJoin::Round,
                ..Default::default()
            };
            pixmap.stroke_path(&path, &glow, &st, Transform::identity(), None);
        }
    }

    if stroke.tool == ToolKind::Highlighter {
        if let Some(path) = build_chisel_highlighter_path(stroke, xf, 0.0, 0.0) {
            pixmap.fill_path(&path, &paint, FillRule::Winding, Transform::identity(), None);
        }
        return;
    }

    if stroke.tool == ToolKind::BallpointPen {
        let mut pb = PathBuilder::new();
        let s0 = xf.page_to_screen(stroke.points[0].pos());
        pb.move_to(s0.x, s0.y);
        if stroke.points.len() == 2 {
            let s1 = xf.page_to_screen(stroke.points[1].pos());
            pb.line_to(s1.x, s1.y);
        } else {
            let mut prev = s0;
            for p in stroke.points.iter().skip(1) {
                let sp = xf.page_to_screen(p.pos());
                let mid_x = (prev.x + sp.x) * 0.5;
                let mid_y = (prev.y + sp.y) * 0.5;
                pb.quad_to(prev.x, prev.y, mid_x, mid_y);
                prev = sp;
            }
            pb.line_to(prev.x, prev.y);
        }
        if let Some(path) = pb.finish() {
            let st = SkiaStroke {
                width: (stroke.base_width_pt * xf.scale).max(1.0),
                line_cap: LineCap::Round,
                line_join: LineJoin::Round,
                ..Default::default()
            };
            pixmap.stroke_path(&path, &paint, &st, Transform::identity(), None);
        }
        return;
    }

    if stroke.tool == ToolKind::Pencil {
        draw_pencil_textured_stroke(pixmap, stroke, xf);
        return;
    }

    // Translucent FountainPen / BrushPen strokes render as a single non-overlapping extruded contour
    // so capsule joints never double-darken (`brush_tip_extruder` parity).
    if stroke.color.a < 255 {
        let contour = build_stroke_contour(stroke);
        if let Some(path) = contour_to_screen_path(&contour.polygon, xf, 0.0, 0.0) {
            pixmap.fill_path(&path, &paint, FillRule::Winding, Transform::identity(), None);
        }
        return;
    }

    // RNote-style variable-width capsule path for FountainPen, BrushPen
    let segments = build_stroke_segments(stroke);
    if segments.is_empty() {
        return;
    }
    let mut pb = PathBuilder::new();
    const CAP_K: f32 = 4.0 / 3.0;
    for seg in segments {
        let s0 = xf.page_to_screen(seg.p0);
        let s1 = xf.page_to_screen(seg.p1);
        let r0 = (seg.r0 * xf.scale).max(0.25);
        let r1 = (seg.r1 * xf.scale).max(0.25);
        let dx = s1.x - s0.x;
        let dy = s1.y - s0.y;
        let len = (dx * dx + dy * dy).sqrt();
        if len < 1e-3 {
            let k = r0 * CAP_K;
            pb.move_to(s0.x, s0.y - r0);
            pb.cubic_to(s0.x + k, s0.y - r0, s0.x + k, s0.y + r0, s0.x, s0.y + r0);
            pb.cubic_to(s0.x - k, s0.y + r0, s0.x - k, s0.y - r0, s0.x, s0.y - r0);
            pb.close();
            continue;
        }
        let ux = dx / len;
        let uy = dy / len;
        let nx = -uy;
        let ny = ux;
        let k0 = r0 * CAP_K;
        let k1 = r1 * CAP_K;

        let p0_pos_x = s0.x + nx * r0;
        let p0_pos_y = s0.y + ny * r0;
        let p0_neg_x = s0.x - nx * r0;
        let p0_neg_y = s0.y - ny * r0;

        let p1_pos_x = s1.x + nx * r1;
        let p1_pos_y = s1.y + ny * r1;
        let p1_neg_x = s1.x - nx * r1;
        let p1_neg_y = s1.y - ny * r1;

        pb.move_to(p0_neg_x, p0_neg_y);
        pb.cubic_to(
            p0_neg_x - ux * k0,
            p0_neg_y - uy * k0,
            p0_pos_x - ux * k0,
            p0_pos_y - uy * k0,
            p0_pos_x,
            p0_pos_y,
        );
        pb.line_to(p1_pos_x, p1_pos_y);
        pb.cubic_to(
            p1_pos_x + ux * k1,
            p1_pos_y + uy * k1,
            p1_neg_x + ux * k1,
            p1_neg_y + uy * k1,
            p1_neg_x,
            p1_neg_y,
        );
        pb.close();
    }
    if let Some(path) = pb.finish() {
        pixmap.fill_path(&path, &paint, FillRule::Winding, Transform::identity(), None);
    }
}

fn draw_predicted_tail(pixmap: &mut Pixmap, live: &LiveStrokeState, xf: &PageTransform) {
    let Some(anchor) = live.raw_points.last().copied() else {
        return;
    };
    let tail: Vec<_> = if !live.predicted_points.is_empty() {
        live.predicted_points.clone()
    } else if let Some(tip) = live.predicted_tip {
        vec![tip]
    } else {
        return;
    };

    let base_alpha = if live.tool == ToolKind::Highlighter {
        f32::from(live.color.a.min(92))
    } else {
        f32::from(live.color.a)
    };
    let mut prev = anchor;
    for pt in tail {
        let dt_s = (f32::from(pt.dt_ms.saturating_sub(anchor.dt_ms)) / 1000.0).max(0.0);
        let dist_pt = (pt.x - anchor.x).hypot(pt.y - anchor.y);
        let fade = prediction_fade_opacity(dt_s, dist_pt, live.base_width_pt);
        let alpha = (base_alpha * fade).round().clamp(16.0, 255.0) as u8;

        let mut paint = Paint::default();
        paint.set_color(Color::from_rgba8(live.color.r, live.color.g, live.color.b, alpha));
        paint.anti_alias = true;
        if live.tool == ToolKind::Highlighter {
            paint.blend_mode = BlendMode::Multiply;
        }

        let s0 = xf.page_to_screen(prev.pos());
        let s1 = xf.page_to_screen(pt.pos());
        let w_px = (width_for_point(live.tool, live.base_width_pt, &pt, Some(&prev)) * xf.scale).max(1.0);
        let mut pb = PathBuilder::new();
        pb.move_to(s0.x, s0.y);
        pb.line_to(s1.x, s1.y);
        if let Some(path) = pb.finish() {
            let st = SkiaStroke {
                width: w_px,
                line_cap: LineCap::Round,
                line_join: LineJoin::Round,
                ..Default::default()
            };
            pixmap.stroke_path(&path, &paint, &st, Transform::identity(), None);
        }
        prev = pt;
    }
}

pub(crate) fn draw_live_stroke(pixmap: &mut Pixmap, live: &LiveStrokeState, xf: &PageTransform) {
    let temp = Stroke::new(
        minote_core::StrokeId::new(),
        live.tool,
        live.color,
        live.base_width_pt,
        live.raw_points.clone(),
    );
    draw_vector_stroke(pixmap, &temp, xf, false);
    draw_predicted_tail(pixmap, live, xf);
}

#[cfg(test)]
mod tests {
    use super::*;
    use minote_core::ColorRgba;
    use minote_engine::StrokePoint;

    fn mk_hl(pts: &[(f32, f32)], color: ColorRgba) -> Stroke {
        Stroke::new(
            StrokeId::new(),
            ToolKind::Highlighter,
            color,
            3.0,
            pts.iter()
                .map(|&(x, y)| StrokePoint {
                    x,
                    y,
                    pressure: 0.5,
                    tilt_x: 0.0,
                    tilt_y: 0.0,
                    dt_ms: 0,
                })
                .collect(),
        )
    }

    #[test]
    fn highlighter_overlap_does_not_darken_intersection() {
        let mut pixmap = Pixmap::new(200, 100).expect("pixmap");
        pixmap.fill(Color::WHITE);
        let xf = PageTransform {
            origin_x: 0.0,
            origin_y: 0.0,
            scale: 1.0,
            width_pt: 200.0,
            height_pt: 100.0,
            rotation_deg: 0,
        };
        let yellow = ColorRgba::rgb(250, 204, 21);
        let h1 = mk_hl(&[(20.0, 50.0), (180.0, 50.0)], yellow);
        let h2 = mk_hl(&[(100.0, 15.0), (100.0, 85.0)], yellow);
        draw_strokes_layered(&mut pixmap, &[h1, h2], &xf, &[], None);

        let single_px = pixmap.pixel(40, 50).expect("single px");
        let overlap_px = pixmap.pixel(100, 50).expect("overlap px");
        assert_eq!(single_px.red(), overlap_px.red());
        assert_eq!(single_px.green(), overlap_px.green());
        assert_eq!(single_px.blue(), overlap_px.blue());
    }
}

