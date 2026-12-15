//! Rich cross-platform text shaping & glyph rendering powered by `parley` + `fontique` + `skrifa`.

use std::cell::RefCell;
use std::ops::Range;
use std::sync::{Mutex, OnceLock};

use parley::{
    Alignment, AlignmentOptions, FontContext, FontFamily, FontStyle, FontWeight, GlyphRun,
    Layout, LayoutContext, LineHeight, PositionedLayoutItem, StyleProperty,
};
use skrifa::{
    GlyphId, MetadataProvider,
    instance::{LocationRef, NormalizedCoord, Size},
    outline::{DrawSettings, OutlinePen},
    raw::FontRef,
};
use tiny_skia::{Color, FillRule, Paint, PathBuilder, Pixmap, Rect, Transform};

use minote_core::ColorRgba;
use minote_engine::{TextAlign, TextFontFamily, TextObject, TextRun};

use crate::draw::premul_to_straight_rgba;

#[derive(Clone, Copy, Debug)]
pub struct TextRenderStyle<'a> {
    pub font_family: TextFontFamily,
    pub bold: bool,
    pub italic: bool,
    pub align: TextAlign,
    pub bg_color: Option<ColorRgba>,
    pub border_color: Option<ColorRgba>,
    pub bullet_list: bool,
    pub rotation_rad: f32,
    pub box_h_px: f32,
    pub scale_px_per_pt: f32,
    pub use_box_padding: bool,
    pub spans: &'a [TextRun],
}

impl Default for TextRenderStyle<'_> {
    fn default() -> Self {
        Self {
            font_family: TextFontFamily::Sans,
            bold: false,
            italic: false,
            align: TextAlign::Left,
            bg_color: None,
            border_color: None,
            bullet_list: false,
            rotation_rad: 0.0,
            box_h_px: 44.0,
            scale_px_per_pt: 1.0,
            use_box_padding: false,
            spans: &[],
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct ColorBrush {
    color: Color,
}

impl Default for ColorBrush {
    fn default() -> Self {
        Self { color: Color::BLACK }
    }
}

fn shared_font_context() -> &'static Mutex<FontContext> {
    static FONT_CX: OnceLock<Mutex<FontContext>> = OnceLock::new();
    FONT_CX.get_or_init(|| Mutex::new(FontContext::new()))
}

thread_local! {
    static LAYOUT_CX: RefCell<LayoutContext<ColorBrush>> = RefCell::new(LayoutContext::new());
}

fn font_family_for(family: TextFontFamily) -> FontFamily<'static> {
    match family {
        TextFontFamily::Sans => FontFamily::from("'Segoe UI', Roboto, system-ui, sans-serif"),
        TextFontFamily::Handwriting => FontFamily::from("'Segoe Print', cursive, sans-serif"),
        TextFontFamily::Serif => FontFamily::from("Georgia, 'Noto Serif', 'Times New Roman', serif"),
        TextFontFamily::Mono => FontFamily::from("Consolas, 'Droid Sans Mono', monospace"),
    }
}

fn to_tiny_color(c: ColorRgba) -> Color {
    Color::from_rgba8(c.r, c.g, c.b, c.a)
}

fn build_utf16_to_utf8_offsets(text: &str) -> Vec<usize> {
    let mut map = Vec::with_capacity(text.encode_utf16().count() + 1);
    for (byte_idx, ch) in text.char_indices() {
        map.push(byte_idx);
        if ch.len_utf16() == 2 {
            map.push(byte_idx);
        }
    }
    map.push(text.len());
    map
}

fn utf16_range_to_utf8(text: &str, map: &[usize], start: usize, end: usize) -> Option<Range<usize>> {
    if map.is_empty() || start >= end {
        return None;
    }
    let last_idx = map.len() - 1;
    let b0 = map[start.min(last_idx)];
    let b1 = map[end.min(last_idx)];
    if b0 < b1 && text.is_char_boundary(b0) && text.is_char_boundary(b1) {
        Some(b0..b1)
    } else {
        None
    }
}

struct TinySkiaPen {
    pb: PathBuilder,
    ox: f32,
    oy: f32,
}

impl OutlinePen for TinySkiaPen {
    fn move_to(&mut self, x: f32, y: f32) {
        self.pb.move_to(self.ox + x, self.oy - y);
    }

    fn line_to(&mut self, x: f32, y: f32) {
        self.pb.line_to(self.ox + x, self.oy - y);
    }

    fn quad_to(&mut self, cx0: f32, cy0: f32, x: f32, y: f32) {
        self.pb
            .quad_to(self.ox + cx0, self.oy - cy0, self.ox + x, self.oy - y);
    }

    fn curve_to(&mut self, cx0: f32, cy0: f32, cx1: f32, cy1: f32, x: f32, y: f32) {
        self.pb.cubic_to(
            self.ox + cx0,
            self.oy - cy0,
            self.ox + cx1,
            self.oy - cy1,
            self.ox + x,
            self.oy - y,
        );
    }

    fn close(&mut self) {
        self.pb.close();
    }
}

/// Renders anti-aliased vector text using `parley` + `fontique` + `skrifa`, falling back to 5x7 bitmap glyphs.
pub fn draw_text_block(
    pixmap: &mut Pixmap,
    x_px: f32,
    y_px: f32,
    max_w_px: f32,
    text: &str,
    color: ColorRgba,
    font_size_px: f32,
) {
    draw_styled_text_block(
        pixmap,
        x_px,
        y_px,
        max_w_px,
        text,
        color,
        font_size_px,
        &TextRenderStyle::default(),
    );
}

#[allow(clippy::too_many_arguments)]
pub fn draw_styled_text_block(
    pixmap: &mut Pixmap,
    x_px: f32,
    y_px: f32,
    max_w_px: f32,
    text: &str,
    color: ColorRgba,
    font_size_px: f32,
    style: &TextRenderStyle<'_>,
) {
    let wrap_w = max_w_px.max(40.0);
    let box_h = style.box_h_px.max(font_size_px * 1.4);
    let cx_box = x_px + wrap_w * 0.5;
    let cy_box = y_px + box_h * 0.5;
    let rot_xform = if style.rotation_rad.abs() > 1e-4 {
        Transform::from_rotate_at(style.rotation_rad.to_degrees(), cx_box, cy_box)
    } else {
        Transform::identity()
    };

    draw_text_box_card(pixmap, x_px, y_px, wrap_w, box_h, style, rot_xform);

    let formatted = format_bullet_text(text, style);
    if formatted.is_empty() {
        return;
    }

    let (pad_x, pad_y) = resolve_text_padding(font_size_px, style);
    let text_x = x_px + pad_x;
    let text_y = y_px + pad_y;
    let text_w = (wrap_w - pad_x * 2.0).max(24.0);

    let rendered = draw_parley_rich_block(
        pixmap,
        text_x,
        text_y,
        text_w,
        &formatted,
        color,
        font_size_px,
        style,
        rot_xform,
    );
    if rendered == 0 && !formatted.trim().is_empty() {
        draw_bitmap_fallback(pixmap, text_x, text_y, text_w, &formatted, color, font_size_px);
    }
}

fn draw_text_box_card(
    pixmap: &mut Pixmap,
    x_px: f32,
    y_px: f32,
    wrap_w: f32,
    box_h: f32,
    style: &TextRenderStyle<'_>,
    rot_xform: Transform,
) {
    let has_card = style.bg_color.is_some() || style.border_color.is_some();
    if !has_card {
        return;
    }
    let Some(rect_path) = rounded_box_path(x_px, y_px, wrap_w, box_h, 6.0) else {
        return;
    };
    if let Some(bg) = style.bg_color {
        let mut p = Paint::default();
        p.set_color(to_tiny_color(bg));
        p.anti_alias = true;
        pixmap.fill_path(&rect_path, &p, FillRule::Winding, rot_xform, None);
    }
    if let Some(bd) = style.border_color {
        let mut p = Paint::default();
        p.set_color(to_tiny_color(bd));
        p.anti_alias = true;
        let st = tiny_skia::Stroke {
            width: 1.4,
            ..Default::default()
        };
        pixmap.stroke_path(&rect_path, &p, &st, rot_xform, None);
    }
}

fn format_bullet_text(text: &str, style: &TextRenderStyle<'_>) -> String {
    if style.bullet_list && style.spans.is_empty() {
        text.split('\n')
            .map(|line| {
                let tr = line.trim_start();
                if tr.is_empty() || tr.starts_with("• ") || tr.starts_with("- ") || tr.starts_with("* ") {
                    line.to_string()
                } else {
                    format!("• {line}")
                }
            })
            .collect::<Vec<_>>()
            .join("\n")
    } else {
        text.to_string()
    }
}

fn resolve_text_padding(font_size_px: f32, style: &TextRenderStyle<'_>) -> (f32, f32) {
    if style.bg_color.is_some() || style.border_color.is_some() {
        (
            (font_size_px * 0.45).clamp(4.0, 12.0),
            (font_size_px * 0.35).clamp(4.0, 10.0),
        )
    } else if style.use_box_padding {
        (
            6.0 * style.scale_px_per_pt.clamp(0.5, 3.0),
            4.0 * style.scale_px_per_pt.clamp(0.5, 3.0),
        )
    } else {
        (0.0, 0.0)
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_parley_rich_block(
    pixmap: &mut Pixmap,
    x_px: f32,
    y_px: f32,
    max_w_px: f32,
    text: &str,
    base_color: ColorRgba,
    base_font_size_px: f32,
    style: &TextRenderStyle<'_>,
    rot_xform: Transform,
) -> usize {
    let Ok(mut font_cx) = shared_font_context().lock() else {
        return 0;
    };
    let quantize = style.rotation_rad.abs() <= 1e-4;
    let base_sz = base_font_size_px.clamp(6.0, 144.0);
    let scale = style.scale_px_per_pt.max(0.25);
    let wrap_w = max_w_px.max(24.0);

    let layout: Layout<ColorBrush> = LAYOUT_CX.with(|cell| {
        let mut layout_cx = cell.borrow_mut();
        let mut builder = layout_cx.ranged_builder(&mut font_cx, text, 1.0, quantize);
        builder.push_default(StyleProperty::Brush(ColorBrush {
            color: to_tiny_color(base_color),
        }));
        builder.push_default(StyleProperty::FontFamily(font_family_for(style.font_family)));
        builder.push_default(StyleProperty::FontSize(base_sz));
        builder.push_default(LineHeight::FontSizeRelative(1.25));
        builder.push_default(StyleProperty::FontWeight(if style.bold {
            FontWeight::BOLD
        } else {
            FontWeight::NORMAL
        }));
        builder.push_default(StyleProperty::FontStyle(if style.italic {
            FontStyle::Italic
        } else {
            FontStyle::Normal
        }));

        if !style.spans.is_empty() {
            let utf16_map = build_utf16_to_utf8_offsets(text);
            for run in style.spans {
                let Some(range) = utf16_range_to_utf8(text, &utf16_map, run.start, run.end) else {
                    continue;
                };
                if let Some(c) = run.color {
                    builder.push(
                        StyleProperty::Brush(ColorBrush {
                            color: to_tiny_color(c),
                        }),
                        range.clone(),
                    );
                }
                if let Some(pt) = run.font_size_pt {
                    builder.push(
                        StyleProperty::FontSize((pt * scale).clamp(6.0, 144.0)),
                        range.clone(),
                    );
                }
                if let Some(b) = run.bold {
                    builder.push(
                        StyleProperty::FontWeight(if b {
                            FontWeight::BOLD
                        } else {
                            FontWeight::NORMAL
                        }),
                        range.clone(),
                    );
                }
                if let Some(it) = run.italic {
                    builder.push(
                        StyleProperty::FontStyle(if it {
                            FontStyle::Italic
                        } else {
                            FontStyle::Normal
                        }),
                        range.clone(),
                    );
                }
                if let Some(fam) = run.font_family {
                    builder.push(StyleProperty::FontFamily(font_family_for(fam)), range);
                }
            }
        }

        let mut layout = builder.build(text);
        let align = match style.align {
            TextAlign::Left => Alignment::Start,
            TextAlign::Center => Alignment::Center,
            TextAlign::Right => Alignment::End,
        };
        layout.set_alignment(align, AlignmentOptions::default());
        layout.break_all_lines(Some(wrap_w));
        layout
    });

    drop(font_cx);

    let mut rendered_glyphs = 0usize;
    for line in layout.lines() {
        for item in line.items() {
            if let PositionedLayoutItem::GlyphRun(glyph_run) = item {
                rendered_glyphs += render_glyph_run(pixmap, &glyph_run, x_px, y_px, rot_xform);
            }
        }
    }
    rendered_glyphs
}

fn render_glyph_run(
    pixmap: &mut Pixmap,
    glyph_run: &GlyphRun<'_, ColorBrush>,
    origin_x: f32,
    origin_y: f32,
    rot_xform: Transform,
) -> usize {
    let run = glyph_run.run();
    let font = run.font();
    let Ok(font_ref) = FontRef::from_index(font.data.as_ref(), font.index) else {
        return 0;
    };
    let outlines = font_ref.outline_glyphs();
    let norm_coords: Vec<NormalizedCoord> = run
        .normalized_coords()
        .iter()
        .copied()
        .map(|c| NormalizedCoord::from_bits(c.to_bits()))
        .collect();
    let loc = LocationRef::new(&norm_coords);
    let size = Size::new(run.font_size());

    let mut paint = Paint::default();
    paint.set_color(glyph_run.style().brush.color);
    paint.anti_alias = true;

    let mut run_x = glyph_run.offset();
    let run_y = glyph_run.baseline();
    let mut drawn = 0usize;

    for glyph in glyph_run.glyphs() {
        let gx = origin_x + run_x + glyph.x;
        let gy = origin_y + run_y + glyph.y;
        run_x += glyph.advance;
        if let Some(outline) = outlines.get(GlyphId::from(glyph.id)) {
            let mut pen = TinySkiaPen {
                pb: PathBuilder::new(),
                ox: gx,
                oy: gy,
            };
            let _ = outline.draw(DrawSettings::unhinted(size, loc), &mut pen);
            if let Some(path) = pen.pb.finish() {
                pixmap.fill_path(&path, &paint, FillRule::Winding, rot_xform, None);
                drawn += 1;
            }
        }
    }
    drawn
}

fn rounded_box_path(x: f32, y: f32, w: f32, h: f32, r: f32) -> Option<tiny_skia::Path> {
    let rad = r.min(w * 0.45).min(h * 0.45).max(0.0);
    if rad < 0.5 {
        let mut pb = PathBuilder::new();
        pb.push_rect(Rect::from_xywh(x, y, w, h)?);
        return pb.finish();
    }
    let k = rad * 0.552_284_8;
    let mut pb = PathBuilder::new();
    pb.move_to(x + rad, y);
    pb.line_to(x + w - rad, y);
    pb.cubic_to(x + w - rad + k, y, x + w, y + rad - k, x + w, y + rad);
    pb.line_to(x + w, y + h - rad);
    pb.cubic_to(x + w, y + h - rad + k, x + w - rad + k, y + h, x + w - rad, y + h);
    pb.line_to(x + rad, y + h);
    pb.cubic_to(x + rad - k, y + h, x, y + h - rad + k, x, y + h - rad);
    pb.line_to(x, y + rad);
    pb.cubic_to(x, y + rad - k, x + rad - k, y, x + rad, y);
    pb.close();
    pb.finish()
}

fn draw_bitmap_fallback(
    pixmap: &mut Pixmap,
    x_px: f32,
    y_px: f32,
    max_w_px: f32,
    text: &str,
    color: ColorRgba,
    font_size_px: f32,
) {
    let scale = (font_size_px / 9.0).clamp(0.8, 6.0);
    let adv_x = 6.0 * scale;
    let adv_y = 10.0 * scale;
    let mut paint = Paint::default();
    paint.set_color(to_tiny_color(color));
    paint.anti_alias = false;

    let mut cx = x_px;
    let mut cy = y_px;
    for ch in text.chars() {
        if ch == '\n' {
            cx = x_px;
            cy += adv_y;
            continue;
        }
        if cx + adv_x > x_px + max_w_px.max(32.0) {
            cx = x_px;
            cy += adv_y;
        }
        let glyph = glyph_5x7(ch);
        for (row, bits) in glyph.iter().enumerate() {
            for col in 0..5 {
                if (bits >> (4 - col)) & 1 == 1 {
                    let rx = cx + (col as f32) * scale;
                    let ry = cy + (row as f32) * scale;
                    if let Some(rect) = Rect::from_xywh(rx, ry, scale.max(1.0), scale.max(1.0)) {
                        pixmap.fill_rect(rect, &paint, Transform::identity(), None);
                    }
                }
            }
        }
        cx += adv_x;
    }
}

fn glyph_5x7(ch: char) -> [u8; 7] {
    let folded = match ch {
        'á' | 'à' | 'ả' | 'ã' | 'ạ' | 'ă' | 'ắ' | 'ằ' | 'ẳ' | 'ẵ' | 'ặ' | 'â' | 'ấ' | 'ầ' | 'ẩ' | 'ẫ' | 'ậ' => 'a',
        'Á' | 'À' | 'Ả' | 'Ã' | 'Ạ' | 'Ă' | 'Â' => 'A',
        'é' | 'è' | 'ẻ' | 'ẽ' | 'ẹ' | 'ê' | 'ế' | 'ề' | 'ể' | 'ễ' | 'ệ' => 'e',
        'É' | 'È' | 'Ẻ' | 'Ẽ' | 'Ẹ' | 'Ê' => 'E',
        'í' | 'ì' | 'ỉ' | 'ĩ' | 'ị' => 'i',
        'Í' | 'Ì' | 'Ỉ' | 'Ĩ' | 'Ị' => 'I',
        'ó' | 'ò' | 'ỏ' | 'õ' | 'ọ' | 'ô' | 'ố' | 'ồ' | 'ổ' | 'ỗ' | 'ộ' | 'ơ' | 'ớ' | 'ờ' | 'ở' | 'ỡ' | 'ợ' => 'o',
        'Ó' | 'Ò' | 'Ỏ' | 'Õ' | 'Ọ' | 'Ô' | 'Ơ' => 'O',
        'ú' | 'ù' | 'ủ' | 'ũ' | 'ụ' | 'ư' | 'ứ' | 'ừ' | 'ử' | 'ữ' | 'ự' => 'u',
        'Ú' | 'Ù' | 'Ủ' | 'Ũ' | 'Ụ' | 'Ư' => 'U',
        'ý' | 'ỳ' | 'ỷ' | 'ỹ' | 'ỵ' => 'y',
        'đ' => 'd',
        'Đ' => 'D',
        other => other,
    };
    match folded {
        'A' => [0b01110, 0b10001, 0b10001, 0b11111, 0b10001, 0b10001, 0b10001],
        'B' => [0b11110, 0b10001, 0b10001, 0b11110, 0b10001, 0b10001, 0b11110],
        'C' => [0b01110, 0b10001, 0b10000, 0b10000, 0b10000, 0b10001, 0b01110],
        'D' => [0b11100, 0b10010, 0b10001, 0b10001, 0b10001, 0b10010, 0b11100],
        'E' => [0b11111, 0b10000, 0b10000, 0b11110, 0b10000, 0b10000, 0b11111],
        'F' => [0b11111, 0b10000, 0b10000, 0b11110, 0b10000, 0b10000, 0b10000],
        'G' => [0b01110, 0b10001, 0b10000, 0b10111, 0b10001, 0b10001, 0b01110],
        'H' => [0b10001, 0b10001, 0b10001, 0b11111, 0b10001, 0b10001, 0b10001],
        'I' => [0b01110, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100, 0b01110],
        'J' => [0b00111, 0b00010, 0b00010, 0b00010, 0b10010, 0b10010, 0b01100],
        'K' => [0b10001, 0b10010, 0b10100, 0b11000, 0b10100, 0b10010, 0b10001],
        'L' => [0b10000, 0b10000, 0b10000, 0b10000, 0b10000, 0b10000, 0b11111],
        'M' => [0b10001, 0b11011, 0b10101, 0b10101, 0b10001, 0b10001, 0b10001],
        'N' => [0b10001, 0b11001, 0b10101, 0b10011, 0b10001, 0b10001, 0b10001],
        'O' => [0b01110, 0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b01110],
        'P' => [0b11110, 0b10001, 0b10001, 0b11110, 0b10000, 0b10000, 0b10000],
        'Q' => [0b01110, 0b10001, 0b10001, 0b10001, 0b10101, 0b10010, 0b01101],
        'R' => [0b11110, 0b10001, 0b10001, 0b11110, 0b10100, 0b10010, 0b10001],
        'S' => [0b01111, 0b10000, 0b10000, 0b01110, 0b00001, 0b00001, 0b11110],
        'T' => [0b11111, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100],
        'U' => [0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b01110],
        'V' => [0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b01010, 0b00100],
        'W' => [0b10001, 0b10001, 0b10001, 0b10101, 0b10101, 0b11011, 0b10001],
        'X' => [0b10001, 0b10001, 0b01010, 0b00100, 0b01010, 0b10001, 0b10001],
        'Y' => [0b10001, 0b10001, 0b01010, 0b00100, 0b00100, 0b00100, 0b00100],
        'Z' => [0b11111, 0b00001, 0b00010, 0b00100, 0b01000, 0b10000, 0b11111],
        'a' => [0b00000, 0b00000, 0b01110, 0b00001, 0b01111, 0b10001, 0b01111],
        'b' => [0b10000, 0b10000, 0b11110, 0b10001, 0b10001, 0b10001, 0b11110],
        'c' => [0b00000, 0b00000, 0b01110, 0b10000, 0b10000, 0b10001, 0b01110],
        'd' => [0b00001, 0b00001, 0b01111, 0b10001, 0b10001, 0b10001, 0b01111],
        'e' => [0b00000, 0b00000, 0b01110, 0b10001, 0b11111, 0b10000, 0b01110],
        'f' => [0b00110, 0b01001, 0b01000, 0b11100, 0b01000, 0b01000, 0b01000],
        'g' => [0b00000, 0b01111, 0b10001, 0b10001, 0b01111, 0b00001, 0b01110],
        'h' => [0b10000, 0b10000, 0b11110, 0b10001, 0b10001, 0b10001, 0b10001],
        'i' => [0b00100, 0b00000, 0b01100, 0b00100, 0b00100, 0b00100, 0b01110],
        'j' => [0b00010, 0b00000, 0b00110, 0b00010, 0b00010, 0b10010, 0b01100],
        'k' => [0b10000, 0b10000, 0b10010, 0b10100, 0b11000, 0b10100, 0b10010],
        'l' => [0b01100, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100, 0b01110],
        'm' => [0b00000, 0b00000, 0b11010, 0b10101, 0b10101, 0b10001, 0b10001],
        'n' => [0b00000, 0b00000, 0b11110, 0b10001, 0b10001, 0b10001, 0b10001],
        'o' => [0b00000, 0b00000, 0b01110, 0b10001, 0b10001, 0b10001, 0b01110],
        'p' => [0b00000, 0b11110, 0b10001, 0b10001, 0b11110, 0b10000, 0b10000],
        'q' => [0b00000, 0b01111, 0b10001, 0b10001, 0b01111, 0b00001, 0b00001],
        'r' => [0b00000, 0b00000, 0b10110, 0b11001, 0b10000, 0b10000, 0b10000],
        's' => [0b00000, 0b00000, 0b01111, 0b10000, 0b01110, 0b00001, 0b11110],
        't' => [0b01000, 0b01000, 0b11100, 0b01000, 0b01000, 0b01001, 0b00110],
        'u' => [0b00000, 0b00000, 0b10001, 0b10001, 0b10001, 0b10011, 0b01101],
        'v' => [0b00000, 0b00000, 0b10001, 0b10001, 0b10001, 0b01010, 0b00100],
        'w' => [0b00000, 0b00000, 0b10001, 0b10001, 0b10101, 0b10101, 0b01010],
        'x' => [0b00000, 0b00000, 0b10001, 0b01010, 0b00100, 0b01010, 0b10001],
        'y' => [0b00000, 0b10001, 0b10001, 0b01111, 0b00001, 0b00010, 0b01100],
        'z' => [0b00000, 0b00000, 0b11111, 0b00010, 0b00100, 0b01000, 0b11111],
        '0' => [0b01110, 0b10001, 0b10011, 0b10101, 0b11001, 0b10001, 0b01110],
        '1' => [0b00100, 0b01100, 0b00100, 0b00100, 0b00100, 0b00100, 0b01110],
        '2' => [0b01110, 0b10001, 0b00001, 0b00110, 0b01000, 0b10000, 0b11111],
        '3' => [0b11110, 0b00001, 0b00001, 0b01110, 0b00001, 0b00001, 0b11110],
        '4' => [0b00010, 0b00110, 0b01010, 0b10010, 0b11111, 0b00010, 0b00010],
        '5' => [0b11111, 0b10000, 0b11110, 0b00001, 0b00001, 0b10001, 0b01110],
        '6' => [0b00110, 0b01000, 0b10000, 0b11110, 0b10001, 0b10001, 0b01110],
        '7' => [0b11111, 0b00001, 0b00010, 0b00100, 0b01000, 0b01000, 0b01000],
        '8' => [0b01110, 0b10001, 0b10001, 0b01110, 0b10001, 0b10001, 0b01110],
        '9' => [0b01110, 0b10001, 0b10001, 0b01111, 0b00001, 0b00010, 0b01100],
        '.' => [0b00000, 0b00000, 0b00000, 0b00000, 0b00000, 0b01100, 0b01100],
        ',' => [0b00000, 0b00000, 0b00000, 0b00000, 0b00110, 0b00100, 0b01000],
        ':' => [0b00000, 0b01100, 0b01100, 0b00000, 0b01100, 0b01100, 0b00000],
        '!' => [0b00100, 0b00100, 0b00100, 0b00100, 0b00100, 0b00000, 0b00100],
        '(' => [0b00010, 0b00100, 0b01000, 0b01000, 0b01000, 0b00100, 0b00010],
        ')' => [0b01000, 0b00100, 0b00010, 0b00010, 0b00010, 0b00100, 0b01000],
        '+' => [0b00000, 0b00100, 0b00100, 0b11111, 0b00100, 0b00100, 0b00000],
        '-' => [0b00000, 0b00000, 0b00000, 0b11111, 0b00000, 0b00000, 0b00000],
        '=' => [0b00000, 0b00000, 0b11111, 0b00000, 0b11111, 0b00000, 0b00000],
        '>' => [0b00000, 0b01000, 0b00100, 0b00010, 0b00100, 0b01000, 0b00000],
        '<' => [0b00000, 0b00010, 0b00100, 0b01000, 0b00100, 0b00010, 0b00000],
        '|' => [0b00100, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100],
        '^' => [0b00100, 0b01010, 0b10001, 0b00000, 0b00000, 0b00000, 0b00000],
        ' ' => [0; 7],
        _ => [0b00000, 0b00000, 0b01110, 0b01010, 0b01110, 0b00000, 0b00000],
    }
}

/// Rasterizes a `TextObject` (unrotated) to straight RGBA8 pixels for crisp PDF export.
#[must_use]
pub fn rasterize_text_object_straight_rgba(
    text: &TextObject,
    dpi: f32,
) -> Option<(u32, u32, [f32; 4], Vec<u8>)> {
    if text.text.trim().is_empty() && text.bg_color.is_none() && text.border_color.is_none() {
        return None;
    }
    let x0 = text.rect_pt[0].min(text.rect_pt[2]);
    let y0 = text.rect_pt[1].min(text.rect_pt[3]);
    let w_pt = (text.rect_pt[2] - text.rect_pt[0]).abs().max(40.0);
    let h_pt = (text.rect_pt[3] - text.rect_pt[1]).abs().max(24.0);

    let mut scale = (dpi / 72.0).clamp(0.5, 6.0);
    let mut w_px = (w_pt * scale).round().max(1.0);
    let mut h_px = (h_pt * scale).round().max(1.0);
    let max_dim = w_px.max(h_px);
    if max_dim > 2048.0 {
        let shrink = 2048.0 / max_dim;
        scale *= shrink;
        w_px = (w_px * shrink).round().max(1.0);
        h_px = (h_px * shrink).round().max(1.0);
    }
    let pw = (w_px as u32).clamp(1, 2048);
    let ph = (h_px as u32).clamp(1, 2048);
    let mut pm = Pixmap::new(pw, ph)?;
    let style = TextRenderStyle {
        font_family: text.font_family,
        bold: text.bold,
        italic: text.italic,
        align: text.align,
        bg_color: text.bg_color,
        border_color: text.border_color,
        bullet_list: text.bullet_list,
        rotation_rad: 0.0,
        box_h_px: ph as f32,
        scale_px_per_pt: scale,
        use_box_padding: true,
        spans: &text.spans,
    };
    draw_styled_text_block(
        &mut pm,
        0.0,
        0.0,
        pw as f32,
        &text.text,
        text.color,
        text.font_size_pt * scale,
        &style,
    );
    Some((
        pw,
        ph,
        [x0, y0, x0 + w_pt, y0 + h_pt],
        premul_to_straight_rgba(pm.data()),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn has_ink_pixels(pixmap: &Pixmap, bg: ColorRgba) -> usize {
        pixmap
            .pixels()
            .iter()
            .filter(|px| px.red() != bg.r || px.green() != bg.g || px.blue() != bg.b)
            .count()
    }

    #[test]
    fn parley_renders_vietnamese_nfc_and_nfd_text() {
        let mut pm_nfc = Pixmap::new(360, 100).expect("pixmap");
        pm_nfc.fill(Color::WHITE);
        draw_text_block(
            &mut pm_nfc,
            12.0,
            14.0,
            320.0,
            "Tiếng Việt & Toán ∑ ∫ √",
            ColorRgba::BLACK,
            20.0,
        );
        assert!(has_ink_pixels(&pm_nfc, ColorRgba::WHITE) > 40);

        // NFD decomposed combining diacritics for "Tiếng Việt"
        let nfd = "Tie\u{0302}\u{0301}ng Vie\u{0323}\u{0302}t";
        let mut pm_nfd = Pixmap::new(300, 90).expect("pixmap");
        pm_nfd.fill(Color::WHITE);
        draw_text_block(&mut pm_nfd, 10.0, 12.0, 260.0, nfd, ColorRgba::BLACK, 20.0);
        assert!(has_ink_pixels(&pm_nfd, ColorRgba::WHITE) > 30);
    }

    #[test]
    fn utf16_rich_spans_with_emoji_and_diacritics_do_not_panic() {
        let text = "Chào 🚀 MiNotes Việt";
        // "Chào " = 5 UTF-16 units; "🚀" = 2 UTF-16 units (indices 5..7)
        let spans = [
            TextRun {
                start: 0,
                end: 4,
                color: Some(ColorRgba::CRIMSON),
                font_size_pt: Some(18.0),
                bold: Some(true),
                italic: None,
                font_family: None,
            },
            TextRun {
                start: 6, // intentionally inside surrogate pair to test safe clamping
                end: 19,
                color: Some(ColorRgba::BLUE),
                font_size_pt: None,
                bold: None,
                italic: Some(true),
                font_family: Some(TextFontFamily::Serif),
            },
        ];
        let style = TextRenderStyle {
            spans: &spans,
            ..Default::default()
        };
        let mut pm = Pixmap::new(360, 100).expect("pixmap");
        pm.fill(Color::WHITE);
        draw_styled_text_block(&mut pm, 12.0, 14.0, 320.0, text, ColorRgba::BLACK, 18.0, &style);
        assert!(has_ink_pixels(&pm, ColorRgba::WHITE) > 30);
    }

    #[test]
    fn center_and_right_alignment_and_rotation_render_cleanly() {
        for align in [TextAlign::Center, TextAlign::Right] {
            let mut pm = Pixmap::new(320, 140).expect("pixmap");
            pm.fill(Color::WHITE);
            let style = TextRenderStyle {
                align,
                rotation_rad: 0.35,
                box_h_px: 80.0,
                bg_color: Some(ColorRgba::rgb(245, 245, 248)),
                border_color: Some(ColorRgba::CRIMSON),
                ..Default::default()
            };
            draw_styled_text_block(
                &mut pm,
                40.0,
                30.0,
                220.0,
                "Centered & Rotated",
                ColorRgba::BLACK,
                18.0,
                &style,
            );
            assert!(has_ink_pixels(&pm, ColorRgba::WHITE) > 50);
        }
    }

    #[test]
    fn rasterizes_text_object_to_straight_rgba_for_pdf() {
        let tx = TextObject {
            rect_pt: [20.0, 30.0, 220.0, 90.0],
            text: "Xin chào tiếng Việt!".into(),
            color: ColorRgba::CRIMSON,
            font_size_pt: 16.0,
            ..Default::default()
        };
        let (w, h, rect_pt, rgba) =
            rasterize_text_object_straight_rgba(&tx, 144.0).expect("rasterized text");
        assert_eq!(rect_pt, [20.0, 30.0, 220.0, 90.0]);
        assert_eq!(rgba.len(), (w as usize) * (h as usize) * 4);
        assert!(rgba.as_chunks::<4>().0.iter().any(|px| px[3] > 128 && px[0] > 160));
    }
}
