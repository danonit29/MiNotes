//! Rendering of geometric shapes, tape objects, and page text/object blocks.

use tiny_skia::{
    Color, FillRule, LineCap, LineJoin, Paint, PathBuilder, Pixmap, Rect, Stroke as SkiaStroke,
    StrokeDash, Transform,
};

use minote_core::{ObjectId, PagePoint, PageTransform};
use minote_engine::{LassoState, Page, ShapeKind, ShapeObject, ShapeStrokeStyle, TapeObject};

use std::path::Path;

use super::image_draw::draw_image_objects;
use super::overlay_draw::draw_object_highlight;
use crate::text_draw::{TextRenderStyle, draw_styled_text_block};

pub(crate) fn draw_page_objects(
    pixmap: &mut Pixmap,
    page: &Page,
    xf: &PageTransform,
    lasso: &LassoState,
    editing_text_id: Option<ObjectId>,
    assets_dir: Option<&Path>,
) {
    draw_image_objects(pixmap, &page.images, &lasso.selected_images, xf, assets_dir);
    for shape in &page.shapes {
        if lasso.selected_shapes.contains(&shape.id) {
            draw_object_highlight(pixmap, shape.rect_pt, xf);
        }
        draw_shape_object(pixmap, shape, xf);
    }
    for text in &page.texts {
        if editing_text_id == Some(text.id) {
            continue;
        }
        if lasso.selected_texts.contains(&text.id) {
            draw_object_highlight(pixmap, text.rect_pt, xf);
        }
        let s0 = xf.page_to_screen(PagePoint::new(text.rect_pt[0], text.rect_pt[1]));
        let s1 = xf.page_to_screen(PagePoint::new(text.rect_pt[2], text.rect_pt[3]));
        let w = (s1.x - s0.x).abs().max(40.0);
        let h = (s1.y - s0.y).abs().max(24.0);
        let style = TextRenderStyle {
            font_family: text.font_family,
            bold: text.bold,
            italic: text.italic,
            align: text.align,
            bg_color: text.bg_color,
            border_color: text.border_color,
            bullet_list: text.bullet_list,
            rotation_rad: text.rotation_rad,
            box_h_px: h,
            scale_px_per_pt: xf.scale,
            use_box_padding: true,
            spans: &text.spans,
        };
        draw_styled_text_block(
            pixmap,
            s0.x.min(s1.x),
            s0.y.min(s1.y),
            w,
            &text.text,
            text.color,
            text.font_size_pt * xf.scale,
            &style,
        );
    }
}

/// Draws study-recall tapes as a fast overlay layer (excluded from StaticPageCache).
pub(crate) fn draw_page_tapes(pixmap: &mut Pixmap, page: &Page, xf: &PageTransform) {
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
    let rot_xf = if shape.rotation_rad.abs() > 1e-4 {
        Transform::from_rotate_at(shape.rotation_rad.to_degrees(), (p0.x + p1.x) * 0.5, (p0.y + p1.y) * 0.5)
    } else {
        Transform::identity()
    };
    if let Some(fc) = shape.fill_color {
        let mut fp = Paint::default();
        fp.set_color(Color::from_rgba8(fc.r, fc.g, fc.b, fc.a));
        fp.anti_alias = true;
        pixmap.fill_path(&path, &fp, FillRule::Winding, rot_xf, None);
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
        let w = (shape.stroke_width_pt * xf.scale).max(1.0);
        let dash = match shape.stroke_style {
            ShapeStrokeStyle::Solid => None,
            ShapeStrokeStyle::Dashed => StrokeDash::new(vec![(w * 3.2).max(4.0), (w * 2.2).max(3.0)], 0.0),
            ShapeStrokeStyle::Dotted => StrokeDash::new(vec![0.5, (w * 2.1).max(3.0)], 0.0),
        };
        let st = SkiaStroke {
            width: w,
            line_cap: LineCap::Round,
            line_join: LineJoin::Round,
            dash,
            ..Default::default()
        };
        pixmap.stroke_path(&path, &sp, &st, rot_xf, None);
    }
}

fn draw_tape_object(pixmap: &mut Pixmap, tape: &TapeObject, xf: &PageTransform) {
    let p0 = xf.page_to_screen(PagePoint::new(tape.rect_pt[0], tape.rect_pt[1]));
    let p1 = xf.page_to_screen(PagePoint::new(tape.rect_pt[2], tape.rect_pt[3]));
    let x = p0.x.min(p1.x);
    let y = p0.y.min(p1.y);
    let w = (p1.x - p0.x).abs().max(8.0);
    let h = (p1.y - p0.y).abs().max(8.0);
    let rad = (h * 0.2).clamp(2.5, 6.0).min(w * 0.25);

    let rounded_path = |rx: f32, ry: f32, rw: f32, rh: f32, rr: f32| {
        let mut pb = PathBuilder::new();
        let rr = rr.min(rw * 0.5).min(rh * 0.5);
        pb.move_to(rx + rr, ry);
        pb.line_to(rx + rw - rr, ry);
        pb.quad_to(rx + rw, ry, rx + rw, ry + rr);
        pb.line_to(rx + rw, ry + rh - rr);
        pb.quad_to(rx + rw, ry + rh, rx + rw - rr, ry + rh);
        pb.line_to(rx + rr, ry + rh);
        pb.quad_to(rx, ry + rh, rx, ry + rh - rr);
        pb.line_to(rx, ry + rr);
        pb.quad_to(rx, ry, rx + rr, ry);
        pb.close();
        pb.finish()
    };

    if tape.revealed {
        if let Some(path) = rounded_path(x, y, w, h, rad) {
            let mut paint = Paint {
                anti_alias: true,
                ..Default::default()
            };
            paint.set_color(Color::from_rgba8(tape.color.r, tape.color.g, tape.color.b, 28));
            pixmap.fill_path(
                &path,
                &paint,
                FillRule::Winding,
                Transform::identity(),
                None,
            );
            let mut sp = Paint {
                anti_alias: true,
                ..Default::default()
            };
            sp.set_color(Color::from_rgba8(tape.color.r, tape.color.g, tape.color.b, 165));
            let st = SkiaStroke {
                width: 1.4,
                dash: StrokeDash::new(vec![5.0, 4.0], 0.0),
                ..Default::default()
            };
            pixmap.stroke_path(&path, &sp, &st, Transform::identity(), None);
        }
    } else if let Some(path) = rounded_path(x, y, w, h, rad) {
        // Subtle soft shadow underneath the washi strip
        if let Some(sh_path) = rounded_path(x + 0.5, y + 1.5, w, h, rad) {
            let mut sh_p = Paint {
                anti_alias: true,
                ..Default::default()
            };
            sh_p.set_color(Color::from_rgba8(0, 0, 0, 32));
            pixmap.fill_path(
                &sh_path,
                &sh_p,
                FillRule::Winding,
                Transform::identity(),
                None,
            );
        }
        // Solid opaque washi tape strip
        let mut paint = Paint {
            anti_alias: true,
            ..Default::default()
        };
        paint.set_color(Color::from_rgba8(tape.color.r, tape.color.g, tape.color.b, 248));
        pixmap.fill_path(
            &path,
            &paint,
            FillRule::Winding,
            Transform::identity(),
            None,
        );
        // Delicate diagonal sheen stripes for unmistakable tape texture (no harsh label!)
        let step = (h * 0.65).clamp(10.0, 20.0);
        let mut stripe_pb = PathBuilder::new();
        let mut sx = x - h;
        while sx < x + w + h {
            let x0 = sx.max(x + 2.0);
            let y0 = y + (x0 - sx).clamp(0.0, h);
            let x1 = (sx + h).min(x + w - 2.0);
            let y1 = y + h - ((sx + h) - x1).clamp(0.0, h);
            if x1 > x0 + 1.0 && y1 > y0 + 1.0 {
                stripe_pb.move_to(x0, y1);
                stripe_pb.line_to(x1, y0);
            }
            sx += step;
        }
        if let Some(sp_path) = stripe_pb.finish() {
            let mut sp = Paint {
                anti_alias: true,
                ..Default::default()
            };
            sp.set_color(Color::from_rgba8(255, 255, 255, 42));
            let st = SkiaStroke {
                width: (h * 0.14).clamp(1.5, 4.0),
                ..Default::default()
            };
            pixmap.stroke_path(&sp_path, &sp, &st, Transform::identity(), None);
        }
        // Soft edge outline for light pastel colors on white paper
        let mut border = Paint {
            anti_alias: true,
            ..Default::default()
        };
        let br = (u16::from(tape.color.r) * 82 / 100) as u8;
        let bg = (u16::from(tape.color.g) * 82 / 100) as u8;
        let bb = (u16::from(tape.color.b) * 82 / 100) as u8;
        border.set_color(Color::from_rgba8(br, bg, bb, 150));
        let bst = SkiaStroke {
            width: 1.0,
            ..Default::default()
        };
        pixmap.stroke_path(&path, &border, &bst, Transform::identity(), None);
    }
}



#[cfg(test)]
mod tests {
    use super::*;
    use minote_core::ColorRgba;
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
            stroke_style: ShapeStrokeStyle::Solid,
            ..Default::default()
        };
        draw_shape_object(&mut pixmap, &shape, &xf);
    }
}
