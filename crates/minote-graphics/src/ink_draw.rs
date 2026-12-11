//! Rendering of ink strokes, textured pencil grain, geometric shapes, tapes and interactive overlays.

use std::collections::HashSet;

use tiny_skia::{
    BlendMode, Color, FillRule, LineCap, LineJoin, Paint, PathBuilder, Pixmap, Rect,
    Stroke as SkiaStroke, StrokeDash, Transform,
};

use minote_core::{ColorRgba, PagePoint, PageTransform, StrokeId, ToolKind};
use minote_engine::{
    LaserTrailPoint, LassoState, LiveStrokeState, Page, RulerState, ShapeKind, ShapeObject, Stroke,
    TapeObject, build_stroke_segments,
};

use crate::compositor::OverlayCursor;
use crate::text_draw::draw_text_block;

pub(crate) fn draw_page_objects(
    pixmap: &mut Pixmap,
    page: &Page,
    xf: &PageTransform,
    lasso: &LassoState,
) {
    for shape in &page.shapes {
        if lasso.selected_shapes.contains(&shape.id) {
            draw_object_highlight(pixmap, shape.rect_pt, xf);
        }
        draw_shape_object(pixmap, shape, xf);
    }
    for text in &page.texts {
        if lasso.selected_texts.contains(&text.id) {
            draw_object_highlight(pixmap, text.rect_pt, xf);
        }
        let s0 = xf.page_to_screen(PagePoint::new(text.rect_pt[0], text.rect_pt[1]));
        let s1 = xf.page_to_screen(PagePoint::new(text.rect_pt[2], text.rect_pt[3]));
        let w = (s1.x - s0.x).abs().max(40.0);
        draw_text_block(
            pixmap,
            s0.x.min(s1.x),
            s0.y.min(s1.y),
            w,
            &text.text,
            text.color,
            text.font_size_pt * xf.scale,
        );
    }
    for tape in &page.tapes {
        draw_tape_object(pixmap, tape, xf);
    }
}

pub(crate) fn draw_shape_object(pixmap: &mut Pixmap, shape: &ShapeObject, xf: &PageTransform) {
    let p0 = xf.page_to_screen(PagePoint::new(shape.rect_pt[0], shape.rect_pt[1]));
    let p1 = xf.page_to_screen(PagePoint::new(shape.rect_pt[2], shape.rect_pt[3]));
    let mut pb = PathBuilder::new();
    match shape.kind {
        ShapeKind::Line => {
            pb.move_to(p0.x, p0.y);
            pb.line_to(p1.x, p1.y);
        }
        ShapeKind::Arrow => {
            pb.move_to(p0.x, p0.y);
            pb.line_to(p1.x, p1.y);
            let dx = p1.x - p0.x;
            let dy = p1.y - p0.y;
            let len = (dx * dx + dy * dy).sqrt().max(1e-3);
            let ux = dx / len;
            let uy = dy / len;
            let nx = -uy;
            let ny = ux;
            let head = (7.5 * xf.scale).clamp(4.0, 14.0);
            let wing = head * 0.55;
            pb.move_to(p1.x, p1.y);
            pb.line_to(p1.x - ux * head + nx * wing, p1.y - uy * head + ny * wing);
            pb.move_to(p1.x, p1.y);
            pb.line_to(p1.x - ux * head - nx * wing, p1.y - uy * head - ny * wing);
        }
        ShapeKind::Rectangle => {
            let x = p0.x.min(p1.x);
            let y = p0.y.min(p1.y);
            let w = (p1.x - p0.x).abs().max(2.0);
            let h = (p1.y - p0.y).abs().max(2.0);
            if let Some(r) = Rect::from_xywh(x, y, w, h) {
                pb.push_rect(r);
            }
        }
        ShapeKind::Ellipse => {
            let x = p0.x.min(p1.x);
            let y = p0.y.min(p1.y);
            let w = (p1.x - p0.x).abs().max(2.0);
            let h = (p1.y - p0.y).abs().max(2.0);
            if let Some(r) = Rect::from_xywh(x, y, w, h) {
                pb.push_oval(r);
            }
        }
        ShapeKind::Triangle => {
            let x0 = p0.x.min(p1.x);
            let x1 = p0.x.max(p1.x);
            let y0 = p0.y.min(p1.y);
            let y1 = p0.y.max(p1.y);
            pb.move_to((x0 + x1) * 0.5, y0);
            pb.line_to(x1, y1);
            pb.line_to(x0, y1);
            pb.close();
        }
        ShapeKind::Diamond => {
            let x0 = p0.x.min(p1.x);
            let x1 = p0.x.max(p1.x);
            let y0 = p0.y.min(p1.y);
            let y1 = p0.y.max(p1.y);
            let (cx, cy) = ((x0 + x1) * 0.5, (y0 + y1) * 0.5);
            pb.move_to(cx, y0);
            pb.line_to(x1, cy);
            pb.line_to(cx, y1);
            pb.line_to(x0, cy);
            pb.close();
        }
        ShapeKind::RoundedRectangle => {
            let x0 = p0.x.min(p1.x);
            let x1 = p0.x.max(p1.x).max(x0 + 2.0);
            let y0 = p0.y.min(p1.y);
            let y1 = p0.y.max(p1.y).max(y0 + 2.0);
            let min_side = (x1 - x0).min(y1 - y0);
            let r = (min_side * 0.22)
                .min(18.0 * xf.scale)
                .clamp(0.0, (min_side * 0.49).max(0.0));
            const K: f32 = 0.552_284_8;
            let kr = r * K;
            pb.move_to(x0 + r, y0);
            pb.line_to(x1 - r, y0);
            pb.cubic_to(x1 - r + kr, y0, x1, y0 + r - kr, x1, y0 + r);
            pb.line_to(x1, y1 - r);
            pb.cubic_to(x1, y1 - r + kr, x1 - r + kr, y1, x1 - r, y1);
            pb.line_to(x0 + r, y1);
            pb.cubic_to(x0 + r - kr, y1, x0, y1 - r + kr, x0, y1 - r);
            pb.line_to(x0, y0 + r);
            pb.cubic_to(x0, y0 + r - kr, x0 + r - kr, y0, x0 + r, y0);
            pb.close();
        }
        ShapeKind::ElbowArrow => {
            let mx = (p0.x + p1.x) * 0.5;
            pb.move_to(p0.x, p0.y);
            pb.line_to(mx, p0.y);
            pb.line_to(mx, p1.y);
            pb.line_to(p1.x, p1.y);
            let dir = if p1.x >= mx { 1.0_f32 } else { -1.0_f32 };
            let head = (7.5 * xf.scale).clamp(4.0, 14.0);
            let wing = head * 0.55;
            pb.move_to(p1.x, p1.y);
            pb.line_to(p1.x - dir * head, p1.y - wing);
            pb.move_to(p1.x, p1.y);
            pb.line_to(p1.x - dir * head, p1.y + wing);
        }
        ShapeKind::CurvedArrow => {
            let (c1x, c1y) = (p0.x + (p1.x - p0.x) * 0.55, p0.y);
            let (c2x, c2y) = (p0.x + (p1.x - p0.x) * 0.45, p1.y);
            pb.move_to(p0.x, p0.y);
            pb.cubic_to(c1x, c1y, c2x, c2y, p1.x, p1.y);
            let (dx, dy) = (p1.x - c2x, p1.y - c2y);
            let len = (dx * dx + dy * dy).sqrt().max(1e-3);
            let (ux, uy) = (dx / len, dy / len);
            let (nx, ny) = (-uy, ux);
            let head = (7.5 * xf.scale).clamp(4.0, 14.0);
            let wing = head * 0.55;
            pb.move_to(p1.x, p1.y);
            pb.line_to(p1.x - ux * head + nx * wing, p1.y - uy * head + ny * wing);
            pb.move_to(p1.x, p1.y);
            pb.line_to(p1.x - ux * head - nx * wing, p1.y - uy * head - ny * wing);
        }
        ShapeKind::CoordSystem2D => {
            let x0 = p0.x.min(p1.x);
            let x1 = p0.x.max(p1.x);
            let y0 = p0.y.min(p1.y);
            let y1 = p0.y.max(p1.y);
            let cx = (x0 + x1) * 0.5;
            let cy = (y0 + y1) * 0.5;
            let head = (6.5 * xf.scale).clamp(4.0, 12.0);
            let wing = head * 0.52;
            pb.move_to(x0, cy);
            pb.line_to(x1, cy);
            pb.move_to(x1, cy);
            pb.line_to(x1 - head, cy - wing);
            pb.move_to(x1, cy);
            pb.line_to(x1 - head, cy + wing);
            pb.move_to(cx, y1);
            pb.line_to(cx, y0);
            pb.move_to(cx, y0);
            pb.line_to(cx - wing, y0 + head);
            pb.move_to(cx, y0);
            pb.line_to(cx + wing, y0 + head);
            let tick_step = (16.0 * xf.scale).max(8.0);
            let tick_half = (3.0 * xf.scale).clamp(2.0, 5.0);
            let mut tx = tick_step;
            while cx + tx < x1 - head {
                pb.move_to(cx + tx, cy - tick_half);
                pb.line_to(cx + tx, cy + tick_half);
                pb.move_to(cx - tx, cy - tick_half);
                pb.line_to(cx - tx, cy + tick_half);
                tx += tick_step;
            }
            let mut ty = tick_step;
            while cy - ty > y0 + head {
                pb.move_to(cx - tick_half, cy - ty);
                pb.line_to(cx + tick_half, cy - ty);
                pb.move_to(cx - tick_half, cy + ty);
                pb.line_to(cx + tick_half, cy + ty);
                ty += tick_step;
            }
        }
        ShapeKind::Grid => {
            let x0 = p0.x.min(p1.x);
            let x1 = p0.x.max(p1.x);
            let y0 = p0.y.min(p1.y);
            let y1 = p0.y.max(p1.y);
            let step = (18.0 * xf.scale).max(8.0);
            let mut gx = x0;
            while gx <= x1 + 0.5 {
                pb.move_to(gx, y0);
                pb.line_to(gx, y1);
                gx += step;
            }
            let mut gy = y0;
            while gy <= y1 + 0.5 {
                pb.move_to(x0, gy);
                pb.line_to(x1, gy);
                gy += step;
            }
        }
    }
    let Some(path) = pb.finish() else {
        return;
    };
    if let Some(fc) = shape.fill_color {
        let mut fp = Paint::default();
        fp.set_color(Color::from_rgba8(fc.r, fc.g, fc.b, fc.a));
        fp.anti_alias = true;
        pixmap.fill_path(&path, &fp, FillRule::Winding, Transform::identity(), None);
    }
    if shape.stroke_width_pt > 0.0 {
        let mut sp = Paint::default();
        sp.set_color(Color::from_rgba8(
            shape.color.r,
            shape.color.g,
            shape.color.b,
            shape.color.a,
        ));
        sp.anti_alias = true;
        let st = SkiaStroke {
            width: (shape.stroke_width_pt * xf.scale).max(1.0),
            line_cap: LineCap::Round,
            line_join: LineJoin::Round,
            ..Default::default()
        };
        pixmap.stroke_path(&path, &sp, &st, Transform::identity(), None);
    }
}

fn draw_tape_object(pixmap: &mut Pixmap, tape: &TapeObject, xf: &PageTransform) {
    let p0 = xf.page_to_screen(PagePoint::new(tape.rect_pt[0], tape.rect_pt[1]));
    let p1 = xf.page_to_screen(PagePoint::new(tape.rect_pt[2], tape.rect_pt[3]));
    let x = p0.x.min(p1.x);
    let y = p0.y.min(p1.y);
    let w = (p1.x - p0.x).abs().max(8.0);
    let h = (p1.y - p0.y).abs().max(8.0);
    let Some(r) = Rect::from_xywh(x, y, w, h) else {
        return;
    };
    let mut paint = Paint::default();
    if tape.revealed {
        paint.set_color(Color::from_rgba8(tape.color.r, tape.color.g, tape.color.b, 28));
        pixmap.fill_rect(r, &paint, Transform::identity(), None);
        let mut pb = PathBuilder::new();
        pb.push_rect(r);
        if let Some(path) = pb.finish() {
            let mut sp = Paint::default();
            sp.set_color(Color::from_rgba8(tape.color.r, tape.color.g, tape.color.b, 175));
            let st = SkiaStroke {
                width: 1.5,
                dash: StrokeDash::new(vec![5.0, 4.0], 0.0),
                ..Default::default()
            };
            pixmap.stroke_path(&path, &sp, &st, Transform::identity(), None);
        }
    } else {
        paint.set_color(Color::from_rgba8(tape.color.r, tape.color.g, tape.color.b, 240));
        pixmap.fill_rect(r, &paint, Transform::identity(), None);
        if w >= 28.0 && h >= 14.0 {
            let label = if w >= 110.0 { "TAP TO REVEAL" } else { "TAP" };
            let font_sz = (h * 0.42).clamp(7.0, 10.0);
            draw_text_block(
                pixmap,
                x + 6.0,
                y + (h - font_sz) * 0.5,
                (w - 12.0).max(8.0),
                label,
                ColorRgba::WHITE,
                font_sz,
            );
        }
    }
}

pub(crate) fn draw_strokes_layered(
    pixmap: &mut Pixmap,
    strokes: &[Stroke],
    xf: &PageTransform,
    selected_strokes: &[StrokeId],
    filter_ids: Option<&HashSet<StrokeId>>,
) {
    // Pass 1: Highlighters always sit underneath ink; Pass 2: Pen / Pencil / Brush strokes.
    for highlighter_pass in [true, false] {
        for stroke in strokes {
            if (stroke.tool == ToolKind::Highlighter) != highlighter_pass {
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

    if stroke.tool == ToolKind::BallpointPen || stroke.tool == ToolKind::Highlighter {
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
            let width_mult = if stroke.tool == ToolKind::Highlighter {
                4.2
            } else {
                1.0
            };
            let st = SkiaStroke {
                width: (stroke.base_width_pt * width_mult * xf.scale).max(1.0),
                line_cap: if stroke.tool == ToolKind::Highlighter {
                    LineCap::Square
                } else {
                    LineCap::Round
                },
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

pub(crate) fn draw_live_stroke(pixmap: &mut Pixmap, live: &LiveStrokeState, xf: &PageTransform) {
    let mut pts = live.raw_points.clone();
    if let Some(pred) = live.predicted_tip {
        pts.push(pred);
    }
    let temp = Stroke::new(
        minote_core::StrokeId::new(),
        live.tool,
        live.color,
        live.base_width_pt,
        pts,
    );
    draw_vector_stroke(pixmap, &temp, xf, false);
}

pub(crate) fn draw_laser_trail(
    pixmap: &mut Pixmap,
    page_index: usize,
    trail: &[LaserTrailPoint],
    xf: &PageTransform,
) {
    let pts: Vec<&LaserTrailPoint> = trail.iter().filter(|t| t.page_index == page_index).collect();
    if pts.len() < 2 {
        return;
    }
    let mut pb = PathBuilder::new();
    let p0 = xf.page_to_screen(pts[0].pos);
    pb.move_to(p0.x, p0.y);
    for p in pts.iter().skip(1) {
        let sp = xf.page_to_screen(p.pos);
        pb.line_to(sp.x, sp.y);
    }
    if let Some(path) = pb.finish() {
        let mut glow = Paint::default();
        glow.set_color(Color::from_rgba8(239, 68, 68, 95));
        glow.anti_alias = true;
        pixmap.stroke_path(
            &path,
            &glow,
            &SkiaStroke {
                width: 9.0,
                line_cap: LineCap::Round,
                line_join: LineJoin::Round,
                ..Default::default()
            },
            Transform::identity(),
            None,
        );
        let mut core = Paint::default();
        core.set_color(Color::from_rgba8(255, 235, 235, 240));
        core.anti_alias = true;
        pixmap.stroke_path(
            &path,
            &core,
            &SkiaStroke {
                width: 3.0,
                line_cap: LineCap::Round,
                line_join: LineJoin::Round,
                ..Default::default()
            },
            Transform::identity(),
            None,
        );
    }
}

pub(crate) fn draw_lasso_polygon(pixmap: &mut Pixmap, poly: &[PagePoint], xf: &PageTransform) {
    if poly.len() < 2 {
        return;
    }
    let mut pb = PathBuilder::new();
    let p0 = xf.page_to_screen(poly[0]);
    pb.move_to(p0.x, p0.y);
    for p in poly.iter().skip(1) {
        let sp = xf.page_to_screen(*p);
        pb.line_to(sp.x, sp.y);
    }
    if let Some(path) = pb.finish() {
        let mut sp = Paint::default();
        sp.set_color(Color::from_rgba8(211, 50, 64, 220));
        sp.anti_alias = true;
        let st = SkiaStroke {
            width: 1.8,
            dash: StrokeDash::new(vec![6.0, 4.0], 0.0),
            ..Default::default()
        };
        pixmap.stroke_path(&path, &sp, &st, Transform::identity(), None);
    }
}

fn draw_object_highlight(pixmap: &mut Pixmap, rect_pt: [f32; 4], xf: &PageTransform) {
    let p0 = xf.page_to_screen(PagePoint::new(rect_pt[0], rect_pt[1]));
    let p1 = xf.page_to_screen(PagePoint::new(rect_pt[2], rect_pt[3]));
    let pad = 3.0;
    let x = p0.x.min(p1.x) - pad;
    let y = p0.y.min(p1.y) - pad;
    let w = (p1.x - p0.x).abs() + pad * 2.0;
    let h = (p1.y - p0.y).abs() + pad * 2.0;
    if let Some(r) = Rect::from_xywh(x, y, w.max(8.0), h.max(8.0)) {
        let mut paint = Paint::default();
        paint.set_color(Color::from_rgba8(211, 50, 64, 32));
        paint.anti_alias = true;
        pixmap.fill_rect(r, &paint, Transform::identity(), None);
    }
}

pub(crate) fn draw_selection_box(pixmap: &mut Pixmap, sb: [f32; 4], xf: &PageTransform) {
    let p0 = xf.page_to_screen(PagePoint::new(sb[0], sb[1]));
    let p1 = xf.page_to_screen(PagePoint::new(sb[2], sb[3]));
    let x = p0.x.min(p1.x);
    let y = p0.y.min(p1.y);
    let w = (p1.x - p0.x).abs().max(8.0);
    let h = (p1.y - p0.y).abs().max(8.0);
    if let Some(r) = Rect::from_xywh(x, y, w, h) {
        let mut pb = PathBuilder::new();
        pb.push_rect(r);
        if let Some(path) = pb.finish() {
            let mut sp = Paint::default();
            sp.set_color(Color::from_rgba8(211, 50, 64, 210));
            let st = SkiaStroke {
                width: 1.5,
                dash: StrokeDash::new(vec![5.0, 3.0], 0.0),
                ..Default::default()
            };
            pixmap.stroke_path(&path, &sp, &st, Transform::identity(), None);
        }
    }
    for (cx, cy, r) in [(x, y, 3.0), (x + w, y, 3.0), (x, y + h, 3.0), (x + w, y + h, 5.5)] {
        if let Some(rect) = Rect::from_xywh(cx - r, cy - r, r * 2.0, r * 2.0) {
            let mut hp = Paint::default();
            hp.set_color(Color::from_rgba8(255, 255, 255, 240));
            pixmap.fill_rect(rect, &hp, Transform::identity(), None);
            let mut pb = PathBuilder::new();
            pb.push_rect(rect);
            if let Some(path) = pb.finish() {
                let mut sp = Paint::default();
                sp.set_color(Color::from_rgba8(211, 50, 64, 255));
                let st = SkiaStroke {
                    width: 1.4,
                    ..Default::default()
                };
                pixmap.stroke_path(&path, &sp, &st, Transform::identity(), None);
            }
        }
    }
}

pub(crate) fn draw_ruler(pixmap: &mut Pixmap, ruler: &RulerState, xf: &PageTransform) {
    let dir = PagePoint::new(ruler.angle_rad.cos(), ruler.angle_rad.sin());
    let norm = PagePoint::new(-dir.y, dir.x);
    let half_l = ruler.length_pt * 0.5;
    let half_w = 18.0;

    let corners = [
        PagePoint::new(
            ruler.center.x - dir.x * half_l - norm.x * half_w,
            ruler.center.y - dir.y * half_l - norm.y * half_w,
        ),
        PagePoint::new(
            ruler.center.x + dir.x * half_l - norm.x * half_w,
            ruler.center.y + dir.y * half_l - norm.y * half_w,
        ),
        PagePoint::new(
            ruler.center.x + dir.x * half_l + norm.x * half_w,
            ruler.center.y + dir.y * half_l + norm.y * half_w,
        ),
        PagePoint::new(
            ruler.center.x - dir.x * half_l + norm.x * half_w,
            ruler.center.y - dir.y * half_l + norm.y * half_w,
        ),
    ];

    let mut pb = PathBuilder::new();
    let s0 = xf.page_to_screen(corners[0]);
    pb.move_to(s0.x, s0.y);
    for c in corners.iter().skip(1) {
        let s = xf.page_to_screen(*c);
        pb.line_to(s.x, s.y);
    }
    pb.close();
    if let Some(path) = pb.finish() {
        let mut fill = Paint::default();
        fill.set_color(Color::from_rgba8(230, 235, 245, 165));
        pixmap.fill_path(&path, &fill, FillRule::Winding, Transform::identity(), None);

        let mut border = Paint::default();
        border.set_color(Color::from_rgba8(80, 90, 110, 210));
        pixmap.stroke_path(
            &path,
            &border,
            &SkiaStroke {
                width: 1.5,
                ..Default::default()
            },
            Transform::identity(),
            None,
        );
    }
}

pub(crate) fn draw_overlay_cursor(pixmap: &mut Pixmap, cur: &OverlayCursor, dpi_scale: f32) {
    let cx = cur.pos.x * dpi_scale;
    let cy = cur.pos.y * dpi_scale;
    let r = (cur.radius_px * dpi_scale).clamp(2.5, 42.0);
    if let Some(rect) = Rect::from_xywh(cx - r, cy - r, r * 2.0, r * 2.0) {
        let mut pb = PathBuilder::new();
        pb.push_oval(rect);
        if let Some(path) = pb.finish() {
            let mut sp = Paint::default();
            let col = match cur.tool {
                ToolKind::WholeEraser | ToolKind::PartialEraser => Color::from_rgba8(211, 50, 64, 210),
                ToolKind::LaserPointer => Color::from_rgba8(239, 68, 68, 245),
                _ => Color::from_rgba8(90, 95, 110, 180),
            };
            sp.set_color(col);
            sp.anti_alias = true;
            pixmap.stroke_path(
                &path,
                &sp,
                &SkiaStroke {
                    width: 1.4,
                    ..Default::default()
                },
                Transform::identity(),
                None,
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use minote_core::ObjectId;

    #[test]
    fn rounded_rectangle_does_not_panic_at_thumbnail_scale() {
        let mut pixmap = Pixmap::new(64, 64).expect("pixmap");
        let xf = PageTransform {
            origin_x: 0.0,
            origin_y: 0.0,
            scale: 0.0433,
            width_pt: 595.0,
            height_pt: 842.0,
            rotation_deg: 0,
        };
        let shape = ShapeObject {
            id: ObjectId::new(),
            kind: ShapeKind::RoundedRectangle,
            rect_pt: [50.0, 50.0, 250.0, 180.0],
            color: ColorRgba::rgb(30, 60, 200),
            fill_color: Some(ColorRgba::new(30, 60, 200, 64)),
            stroke_width_pt: 2.0,
        };
        draw_shape_object(&mut pixmap, &shape, &xf);
    }
}
