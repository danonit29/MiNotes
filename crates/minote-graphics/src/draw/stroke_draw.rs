//! Rendering of layered vector ink strokes, textured pencil grain, and live preview strokes.

use std::collections::HashSet;

use tiny_skia::{
    BlendMode, Color, FillRule, LineCap, LineJoin, Paint, PathBuilder, Pixmap, Rect,
    Stroke as SkiaStroke, Transform,
};

use minote_core::{PageTransform, StrokeId, ToolKind};
use minote_engine::{LiveStrokeState, Stroke, build_stroke_segments};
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

