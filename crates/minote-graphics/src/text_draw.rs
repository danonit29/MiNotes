use std::sync::OnceLock;

use skrifa::{
    FontRef, MetadataProvider,
    instance::{LocationRef, Size},
    outline::{DrawSettings, OutlinePen},
};
use tiny_skia::{Color, FillRule, Paint, PathBuilder, Pixmap, Rect, Transform};

use minote_core::ColorRgba;

struct FontStore {
    handwriting: Option<Vec<u8>>,
    sans: Option<Vec<u8>>,
}

static FONTS: OnceLock<FontStore> = OnceLock::new();

fn font_store() -> &'static FontStore {
    FONTS.get_or_init(|| FontStore {
        handwriting: std::fs::read(r"C:\Windows\Fonts\segoepr.ttf")
            .or_else(|_| std::fs::read(r"C:\Windows\Fonts\segoeui.ttf"))
            .ok(),
        sans: std::fs::read(r"C:\Windows\Fonts\segoeui.ttf").ok(),
    })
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

/// Renders anti-aliased TrueType vector text (with word wrap), falling back to 5x7 bitmap glyphs.
pub fn draw_text_block(
    pixmap: &mut Pixmap,
    x_px: f32,
    y_px: f32,
    max_w_px: f32,
    text: &str,
    color: ColorRgba,
    font_size_px: f32,
) {
    let store = font_store();
    let primary_bytes = store.handwriting.as_deref().or(store.sans.as_deref());
    if let Some(bytes) = primary_bytes
        && let Ok(font) = FontRef::new(bytes)
    {
        let fallback_font = store
            .sans
            .as_deref()
            .and_then(|b| FontRef::new(b).ok());
        draw_truetype_block(
            pixmap,
            &font,
            fallback_font.as_ref(),
            x_px,
            y_px,
            max_w_px,
            text,
            color,
            font_size_px,
        );
        return;
    }

    draw_bitmap_fallback(pixmap, x_px, y_px, max_w_px, text, color, font_size_px);
}

#[allow(clippy::too_many_arguments)]
fn draw_truetype_block(
    pixmap: &mut Pixmap,
    font: &FontRef<'_>,
    fallback: Option<&FontRef<'_>>,
    x_px: f32,
    y_px: f32,
    max_w_px: f32,
    text: &str,
    color: ColorRgba,
    font_size_px: f32,
) {
    let size_px = font_size_px.clamp(6.0, 96.0);
    let size = Size::new(size_px);
    let loc = LocationRef::default();
    let metrics = font.metrics(size, loc);
    let line_h = (metrics.ascent - metrics.descent + metrics.leading)
        .max(size_px * 1.25);
    let ascent = if metrics.ascent > 0.0 {
        metrics.ascent
    } else {
        size_px * 0.85
    };

    let mut paint = Paint::default();
    paint.set_color(Color::from_rgba8(color.r, color.g, color.b, color.a));
    paint.anti_alias = true;

    let wrap_w = max_w_px.max(40.0);
    let mut cy = y_px + ascent;

    for raw_line in text.split('\n') {
        let mut cx = x_px;
        let words: Vec<&str> = raw_line.split(' ').collect();
        for (wi, word) in words.iter().enumerate() {
            let word_w = measure_word_width(font, fallback, size, loc, word);
            if wi > 0 {
                let space_w = glyph_advance(font, fallback, size, loc, ' ');
                if cx + space_w + word_w > x_px + wrap_w {
                    cx = x_px;
                    cy += line_h;
                } else {
                    cx += space_w;
                }
            }
            for ch in word.chars() {
                let (active_font, gid) = resolve_glyph(font, fallback, ch);
                let adv = active_font
                    .glyph_metrics(size, loc)
                    .advance_width(gid)
                    .unwrap_or(size_px * 0.45);
                if let Some(glyph) = active_font.outline_glyphs().get(gid) {
                    let mut pen = TinySkiaPen {
                        pb: PathBuilder::new(),
                        ox: cx,
                        oy: cy,
                    };
                    let _ = glyph.draw(DrawSettings::unhinted(size, loc), &mut pen);
                    if let Some(path) = pen.pb.finish() {
                        pixmap.fill_path(
                            &path,
                            &paint,
                            FillRule::Winding,
                            Transform::identity(),
                            None,
                        );
                    }
                }
                cx += adv;
            }
        }
        cy += line_h;
    }
}

fn resolve_glyph<'a>(
    font: &'a FontRef<'a>,
    fallback: Option<&'a FontRef<'a>>,
    ch: char,
) -> (&'a FontRef<'a>, skrifa::GlyphId) {
    if let Some(gid) = font.charmap().map(ch) {
        return (font, gid);
    }
    if let Some(fb) = fallback
        && let Some(gid) = fb.charmap().map(ch)
    {
        return (fb, gid);
    }
    (font, skrifa::GlyphId::NOTDEF)
}

fn glyph_advance(
    font: &FontRef<'_>,
    fallback: Option<&FontRef<'_>>,
    size: Size,
    loc: LocationRef<'_>,
    ch: char,
) -> f32 {
    let (f, gid) = resolve_glyph(font, fallback, ch);
    f.glyph_metrics(size, loc)
        .advance_width(gid)
        .unwrap_or(size.ppem().unwrap_or(14.0) * 0.35)
}

fn measure_word_width(
    font: &FontRef<'_>,
    fallback: Option<&FontRef<'_>>,
    size: Size,
    loc: LocationRef<'_>,
    word: &str,
) -> f32 {
    word.chars()
        .map(|ch| glyph_advance(font, fallback, size, loc, ch))
        .sum()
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
    paint.set_color(Color::from_rgba8(color.r, color.g, color.b, color.a));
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
