//! Procedural paper templates (Blank, Ruled, Grid, DotGrid, Cornell, Music) for finite & infinite pages.

use tiny_skia::{Color, Paint, PathBuilder, Pixmap, Rect, Stroke as SkiaStroke, Transform};

use minote_core::{PagePoint, PageTransform, PaperColor, PaperTemplate, ScreenPoint};

pub(crate) fn draw_infinite_paper_pattern(
    pixmap: &mut Pixmap,
    template: PaperTemplate,
    color: PaperColor,
    spacing_pt: f32,
    xf: &PageTransform,
    frame_w: u32,
    frame_h: u32,
) {
    let rc = color.rule_rgba();
    let mut paint = Paint::default();
    paint.set_color(Color::from_rgba8(rc.r, rc.g, rc.b, rc.a));
    let stroke_style = SkiaStroke {
        width: (0.8 * xf.scale).clamp(0.5, 2.0),
        ..Default::default()
    };

    // Adaptive LOD spacing when zoomed far out so grid lines/dots never saturate the screen.
    let mut spacing = spacing_pt.max(10.0);
    while spacing * xf.scale < 10.0 && spacing < 2048.0 {
        spacing *= 2.0;
    }

    let tl = xf.screen_to_page(ScreenPoint { x: 0.0, y: 0.0 });
    let br = xf.screen_to_page(ScreenPoint {
        x: frame_w as f32,
        y: frame_h as f32,
    });
    let min_x = tl.x.min(br.x);
    let min_y = tl.y.min(br.y);
    let max_x = tl.x.max(br.x);
    let max_y = tl.y.max(br.y);

    let start_x = (min_x / spacing).floor() * spacing;
    let start_y = (min_y / spacing).floor() * spacing;

    match template {
        PaperTemplate::Blank => {}
        PaperTemplate::Ruled | PaperTemplate::Cornell | PaperTemplate::Music => {
            let mut pb = PathBuilder::new();
            let mut y = start_y;
            while y <= max_y {
                let p0 = xf.page_to_screen(PagePoint::new(min_x, y));
                let p1 = xf.page_to_screen(PagePoint::new(max_x, y));
                pb.move_to(p0.x, p0.y);
                pb.line_to(p1.x, p1.y);
                y += spacing;
            }
            if let Some(path) = pb.finish() {
                pixmap.stroke_path(&path, &paint, &stroke_style, Transform::identity(), None);
            }
        }
        PaperTemplate::Grid => {
            let mut pb = PathBuilder::new();
            let mut x = start_x;
            while x <= max_x {
                let p0 = xf.page_to_screen(PagePoint::new(x, min_y));
                let p1 = xf.page_to_screen(PagePoint::new(x, max_y));
                pb.move_to(p0.x, p0.y);
                pb.line_to(p1.x, p1.y);
                x += spacing;
            }
            let mut y = start_y;
            while y <= max_y {
                let p0 = xf.page_to_screen(PagePoint::new(min_x, y));
                let p1 = xf.page_to_screen(PagePoint::new(max_x, y));
                pb.move_to(p0.x, p0.y);
                pb.line_to(p1.x, p1.y);
                y += spacing;
            }
            if let Some(path) = pb.finish() {
                pixmap.stroke_path(&path, &paint, &stroke_style, Transform::identity(), None);
            }
        }
        PaperTemplate::DotGrid => {
            let dot_r = (1.6 * xf.scale).clamp(1.2, 3.0);
            let mut y = start_y;
            while y <= max_y {
                let mut x = start_x;
                while x <= max_x {
                    let s = xf.page_to_screen(PagePoint::new(x, y));
                    if let Some(r) = Rect::from_xywh(s.x - dot_r * 0.5, s.y - dot_r * 0.5, dot_r, dot_r) {
                        pixmap.fill_rect(r, &paint, Transform::identity(), None);
                    }
                    x += spacing;
                }
                y += spacing;
            }
        }
    }

    // Subtle origin crosshair at world (0, 0) for spatial orientation
    if min_x <= 0.0 && max_x >= 0.0 && min_y <= 0.0 && max_y >= 0.0 {
        let o = xf.page_to_screen(PagePoint::new(0.0, 0.0));
        let mut pb = PathBuilder::new();
        pb.move_to(o.x - 8.0, o.y);
        pb.line_to(o.x + 8.0, o.y);
        pb.move_to(o.x, o.y - 8.0);
        pb.line_to(o.x, o.y + 8.0);
        if let Some(path) = pb.finish() {
            let mut op = Paint::default();
            op.set_color(Color::from_rgba8(211, 50, 64, 120));
            pixmap.stroke_path(
                &path,
                &op,
                &SkiaStroke {
                    width: 1.2,
                    ..Default::default()
                },
                Transform::identity(),
                None,
            );
        }
    }
}

pub(crate) fn draw_paper_pattern(
    pixmap: &mut Pixmap,
    template: PaperTemplate,
    color: PaperColor,
    spacing_pt: f32,
    xf: &PageTransform,
) {
    let rc = color.rule_rgba();
    let mut paint = Paint::default();
    paint.set_color(Color::from_rgba8(rc.r, rc.g, rc.b, rc.a));
    let mut stroke_style = SkiaStroke {
        width: (0.8 * xf.scale).clamp(0.5, 2.0),
        ..Default::default()
    };

    let spacing = spacing_pt.max(10.0);
    match template {
        PaperTemplate::Blank => {}
        PaperTemplate::Ruled => {
            let mut y = spacing * 2.0;
            while y < xf.height_pt - spacing {
                let p0 = xf.page_to_screen(PagePoint::new(12.0, y));
                let p1 = xf.page_to_screen(PagePoint::new(xf.width_pt - 12.0, y));
                let mut pb = PathBuilder::new();
                pb.move_to(p0.x, p0.y);
                pb.line_to(p1.x, p1.y);
                if let Some(path) = pb.finish() {
                    pixmap.stroke_path(&path, &paint, &stroke_style, Transform::identity(), None);
                }
                y += spacing;
            }
        }
        PaperTemplate::Grid => {
            let mut pb = PathBuilder::new();
            let mut x = spacing;
            while x < xf.width_pt {
                let p0 = xf.page_to_screen(PagePoint::new(x, 0.0));
                let p1 = xf.page_to_screen(PagePoint::new(x, xf.height_pt));
                pb.move_to(p0.x, p0.y);
                pb.line_to(p1.x, p1.y);
                x += spacing;
            }
            let mut y = spacing;
            while y < xf.height_pt {
                let p0 = xf.page_to_screen(PagePoint::new(0.0, y));
                let p1 = xf.page_to_screen(PagePoint::new(xf.width_pt, y));
                pb.move_to(p0.x, p0.y);
                pb.line_to(p1.x, p1.y);
                y += spacing;
            }
            if let Some(path) = pb.finish() {
                pixmap.stroke_path(&path, &paint, &stroke_style, Transform::identity(), None);
            }
        }
        PaperTemplate::DotGrid => {
            let dot_r = (1.6 * xf.scale).clamp(1.2, 3.0);
            let mut y = spacing;
            while y < xf.height_pt {
                let mut x = spacing;
                while x < xf.width_pt {
                    let s = xf.page_to_screen(PagePoint::new(x, y));
                    if let Some(r) = Rect::from_xywh(s.x - dot_r * 0.5, s.y - dot_r * 0.5, dot_r, dot_r) {
                        pixmap.fill_rect(r, &paint, Transform::identity(), None);
                    }
                    x += spacing;
                }
                y += spacing;
            }
        }
        PaperTemplate::Cornell => {
            draw_paper_pattern(pixmap, PaperTemplate::Ruled, color, spacing_pt, xf);
            let mut red = Paint::default();
            red.set_color(Color::from_rgba8(205, 110, 115, 175));
            stroke_style.width = (1.4 * xf.scale).clamp(1.0, 3.0);
            let mut pb = PathBuilder::new();
            let top = xf.page_to_screen(PagePoint::new(155.0, 0.0));
            let bot = xf.page_to_screen(PagePoint::new(155.0, xf.height_pt - 90.0));
            pb.move_to(top.x, top.y);
            pb.line_to(bot.x, bot.y);
            let sum_l = xf.page_to_screen(PagePoint::new(0.0, xf.height_pt - 90.0));
            let sum_r = xf.page_to_screen(PagePoint::new(xf.width_pt, xf.height_pt - 90.0));
            pb.move_to(sum_l.x, sum_l.y);
            pb.line_to(sum_r.x, sum_r.y);
            if let Some(path) = pb.finish() {
                pixmap.stroke_path(&path, &red, &stroke_style, Transform::identity(), None);
            }
        }
        PaperTemplate::Music => {
            let mut pb = PathBuilder::new();
            let mut staff_y = 55.0;
            while staff_y < xf.height_pt - 60.0 {
                for line in 0..5 {
                    let y = staff_y + line as f32 * 7.5;
                    let p0 = xf.page_to_screen(PagePoint::new(36.0, y));
                    let p1 = xf.page_to_screen(PagePoint::new(xf.width_pt - 36.0, y));
                    pb.move_to(p0.x, p0.y);
                    pb.line_to(p1.x, p1.y);
                }
                staff_y += 72.0;
            }
            if let Some(path) = pb.finish() {
                pixmap.stroke_path(&path, &paint, &stroke_style, Transform::identity(), None);
            }
        }
    }
}
