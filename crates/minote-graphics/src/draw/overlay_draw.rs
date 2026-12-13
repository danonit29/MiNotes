//! Rendering of interactive overlays: laser trail, lasso polygon, selection box, ruler, and cursor.

use std::time::{SystemTime, UNIX_EPOCH};

use tiny_skia::{
    Color, FillRule, LineCap, LineJoin, Paint, PathBuilder, Pixmap, Rect, Stroke as SkiaStroke,
    StrokeDash, Transform,
};

use minote_core::{PagePoint, PageTransform, ToolKind};
use minote_engine::{LaserTrailPoint, RulerState};

use crate::compositor::OverlayCursor;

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
    let now_ms = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as u64);

    // Draw each continuous laser stroke separately and fade out smoothly in the final 900ms of 2800ms.
    let mut start = 0usize;
    while start < pts.len() {
        let seq = pts[start].stroke_seq;
        let mut end = start + 1;
        while end < pts.len() && pts[end].stroke_seq == seq {
            end += 1;
        }
        let seg = &pts[start..end];
        start = end;
        if seg.len() < 2 {
            continue;
        }
        let newest_ms = seg.last().map_or(now_ms, |p| p.created_ms);
        let age_ms = now_ms.saturating_sub(newest_ms);
        if age_ms >= 2800 {
            continue;
        }
        let fade = if age_ms <= 1900 {
            1.0_f32
        } else {
            (1.0 - (age_ms - 1900) as f32 / 900.0).clamp(0.0, 1.0)
        };
        let mut pb = PathBuilder::new();
        let p0 = xf.page_to_screen(seg[0].pos);
        pb.move_to(p0.x, p0.y);
        for p in seg.iter().skip(1) {
            let sp = xf.page_to_screen(p.pos);
            pb.line_to(sp.x, sp.y);
        }
        if let Some(path) = pb.finish() {
            let mut glow = Paint::default();
            glow.set_color(Color::from_rgba8(239, 68, 68, (95.0 * fade).round() as u8));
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
            core.set_color(Color::from_rgba8(255, 235, 235, (240.0 * fade).round() as u8));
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

pub(super) fn draw_object_highlight(pixmap: &mut Pixmap, rect_pt: [f32; 4], xf: &PageTransform) {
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

pub(crate) fn draw_selection_box(
    pixmap: &mut Pixmap,
    sb: [f32; 4],
    preview_box: Option<[f32; 5]>,
    rotate_side: minote_engine::RotateHandleSide,
    frame_w: f32,
    frame_h: f32,
    dpi_scale: f32,
    xf: &PageTransform,
) {
    let accent = Color::from_rgba8(211, 50, 64, 235);
    let accent_dash = Color::from_rgba8(211, 50, 64, 210);
    if let Some([cx_pt, cy_pt, hw_pt, hh_pt, angle_rad]) = preview_box {
        let center_px = xf.page_to_screen(PagePoint::new(cx_pt, cy_pt));
        let (ca, sa) = (angle_rad.cos(), angle_rad.sin());
        let rot = |dx_pt: f32, dy_pt: f32| {
            let px = cx_pt + dx_pt * ca - dy_pt * sa;
            let py = cy_pt + dx_pt * sa + dy_pt * ca;
            xf.page_to_screen(PagePoint::new(px, py))
        };
        let corners = [rot(-hw_pt, -hh_pt), rot(hw_pt, -hh_pt), rot(hw_pt, hh_pt), rot(-hw_pt, hh_pt)];
        let mut pb = PathBuilder::new();
        pb.move_to(corners[0].x, corners[0].y);
        for c in &corners[1..] {
            pb.line_to(c.x, c.y);
        }
        pb.close();
        if let Some(path) = pb.finish() {
            let mut sp = Paint::default();
            sp.set_color(accent_dash);
            sp.anti_alias = true;
            let st = SkiaStroke {
                width: 1.6,
                dash: StrokeDash::new(vec![5.0, 3.0], 0.0),
                ..Default::default()
            };
            pixmap.stroke_path(&path, &sp, &st, Transform::identity(), None);
        }
        let ext = (24.0 * dpi_scale) / xf.scale.max(0.25);
        let (anchor_local, handle_local) = match rotate_side {
            minote_engine::RotateHandleSide::Top => ((0.0, -hh_pt), (0.0, -(hh_pt + ext))),
            minote_engine::RotateHandleSide::Right => ((hw_pt, 0.0), (hw_pt + ext, 0.0)),
            minote_engine::RotateHandleSide::Bottom => ((0.0, hh_pt), (0.0, hh_pt + ext)),
            minote_engine::RotateHandleSide::Left => ((-hw_pt, 0.0), (-(hw_pt + ext), 0.0)),
        };
        let edge_mid = rot(anchor_local.0, anchor_local.1);
        let handle_px = rot(handle_local.0, handle_local.1);
        draw_rotate_stem_and_handle(pixmap, edge_mid, handle_px, accent, center_px);
        let mut deg = angle_rad.to_degrees().rem_euclid(360.0);
        if deg > 180.0 {
            deg -= 360.0;
        }
        let label = format!("{:+.0}°", deg);
        let bx = (handle_px.x + 16.0).min(pixmap.width() as f32 - 58.0).max(6.0);
        let by = (handle_px.y - 10.0).max(6.0);
        if let Some(badge_rect) = Rect::from_xywh(bx, by, 46.0, 20.0) {
            let mut bg = Paint::default();
            bg.set_color(Color::from_rgba8(28, 28, 32, 230));
            pixmap.fill_rect(badge_rect, &bg, Transform::identity(), None);
            crate::text_draw::draw_text_block(
                pixmap,
                bx + 4.0,
                by + 3.0,
                40.0,
                &label,
                minote_core::ColorRgba::WHITE,
                11.0,
            );
        }
        return;
    }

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
            sp.set_color(accent_dash);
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
    // Subtle outer corner rotate dots (Top-Left, Top-Right, Bottom-Left) showing corner rotate zones
    for (cx, cy, ox, oy) in [
        (x, y, -7.5_f32, -7.5_f32),
        (x + w, y, 7.5_f32, -7.5_f32),
        (x, y + h, -7.5_f32, 7.5_f32),
    ] {
        if let Some(dot) = Rect::from_xywh(cx + ox - 2.2, cy + oy - 2.2, 4.4, 4.4) {
            let mut pb = PathBuilder::new();
            pb.push_oval(dot);
            if let Some(path) = pb.finish() {
                let mut dp = Paint::default();
                dp.set_color(Color::from_rgba8(211, 50, 64, 150));
                dp.anti_alias = true;
                pixmap.fill_path(&path, &dp, FillRule::Winding, Transform::identity(), None);
            }
        }
    }
    let (_, anchor_pt, handle_pt) = minote_engine::resolve_lasso_rotate_handle(
        sb,
        rotate_side,
        xf,
        frame_w,
        frame_h,
        dpi_scale,
    );
    let edge_mid = xf.page_to_screen(anchor_pt);
    let handle_px = xf.page_to_screen(handle_pt);
    draw_rotate_stem_and_handle(
        pixmap,
        edge_mid,
        handle_px,
        accent,
        minote_core::ScreenPoint {
            x: x + w * 0.5,
            y: y + h * 0.5,
        },
    );
}

fn draw_rotate_stem_and_handle(
    pixmap: &mut Pixmap,
    edge_mid: minote_core::ScreenPoint,
    handle_px: minote_core::ScreenPoint,
    accent: Color,
    _box_center: minote_core::ScreenPoint,
) {
    let mut stem = PathBuilder::new();
    stem.move_to(edge_mid.x, edge_mid.y);
    stem.line_to(handle_px.x, handle_px.y);
    if let Some(path) = stem.finish() {
        let mut sp = Paint::default();
        sp.set_color(accent);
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

    let r = 10.5_f32;
    if let Some(circle) = Rect::from_xywh(handle_px.x - r, handle_px.y - r, r * 2.0, r * 2.0) {
        let mut pb = PathBuilder::new();
        pb.push_oval(circle);
        if let Some(path) = pb.finish() {
            let mut fill = Paint::default();
            fill.set_color(Color::from_rgba8(255, 255, 255, 248));
            fill.anti_alias = true;
            pixmap.fill_path(&path, &fill, FillRule::Winding, Transform::identity(), None);

            let mut border = Paint::default();
            border.set_color(accent);
            border.anti_alias = true;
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

    // Draw circular rotate arrow icon inside the button
    let ir = 5.0_f32;
    let mut arc = PathBuilder::new();
    for i in 0..=14 {
        let a = -0.35 + (i as f32 / 14.0) * 4.6;
        let ax = handle_px.x + ir * a.cos();
        let ay = handle_px.y + ir * a.sin();
        if i == 0 {
            arc.move_to(ax, ay);
        } else {
            arc.line_to(ax, ay);
        }
    }
    let tip_a = -0.35 + 4.6_f32;
    let tx = handle_px.x + ir * tip_a.cos();
    let ty = handle_px.y + ir * tip_a.sin();
    arc.move_to(tx - 2.6, ty - 1.2);
    arc.line_to(tx, ty);
    arc.line_to(tx + 2.4, ty - 2.2);
    if let Some(path) = arc.finish() {
        let mut icon_p = Paint::default();
        icon_p.set_color(accent);
        icon_p.anti_alias = true;
        pixmap.stroke_path(
            &path,
            &icon_p,
            &SkiaStroke {
                width: 1.5,
                line_cap: tiny_skia::LineCap::Round,
                ..Default::default()
            },
            Transform::identity(),
            None,
        );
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
