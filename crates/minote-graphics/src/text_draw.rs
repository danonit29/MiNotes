use std::sync::OnceLock;

use skrifa::{
    FontRef, MetadataProvider,
    instance::{LocationRef, Size},
    outline::{DrawSettings, OutlinePen},
};
use tiny_skia::{Color, FillRule, Paint, PathBuilder, Pixmap, Rect, Transform};

use minote_core::ColorRgba;
use minote_engine::{TextAlign, TextFontFamily, TextRun};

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

struct FontStore {
    handwriting: Option<Vec<u8>>,
    handwriting_bold: Option<Vec<u8>>,
    sans: Option<Vec<u8>>,
    sans_bold: Option<Vec<u8>>,
    sans_italic: Option<Vec<u8>>,
    sans_bold_italic: Option<Vec<u8>>,
    serif: Option<Vec<u8>>,
    serif_bold: Option<Vec<u8>>,
    serif_italic: Option<Vec<u8>>,
    mono: Option<Vec<u8>>,
    mono_bold: Option<Vec<u8>>,
    mono_italic: Option<Vec<u8>>,
}

static FONTS: OnceLock<FontStore> = OnceLock::new();

fn read_win_font(name: &str) -> Option<Vec<u8>> {
    std::fs::read(format!(r"C:\Windows\Fonts\{name}")).ok()
}

fn font_store() -> &'static FontStore {
    FONTS.get_or_init(|| FontStore {
        handwriting: read_win_font("segoepr.ttf").or_else(|| read_win_font("segoeui.ttf")),
        handwriting_bold: read_win_font("segoeprb.ttf"),
        sans: read_win_font("segoeui.ttf"),
        sans_bold: read_win_font("segoeuib.ttf"),
        sans_italic: read_win_font("segoeuii.ttf"),
        sans_bold_italic: read_win_font("segoeuiz.ttf"),
        serif: read_win_font("georgia.ttf").or_else(|| read_win_font("times.ttf")),
        serif_bold: read_win_font("georgiab.ttf").or_else(|| read_win_font("timesbd.ttf")),
        serif_italic: read_win_font("georgiai.ttf").or_else(|| read_win_font("timesi.ttf")),
        mono: read_win_font("consola.ttf"),
        mono_bold: read_win_font("consolab.ttf"),
        mono_italic: read_win_font("consolai.ttf"),
    })
}

fn pick_font_bytes(store: &FontStore, family: TextFontFamily, bold: bool, italic: bool) -> (Option<&[u8]>, bool, bool) {
    match family {
        TextFontFamily::Sans => match (bold, italic) {
            (true, true) if store.sans_bold_italic.is_some() => (store.sans_bold_italic.as_deref(), false, false),
            (true, false) if store.sans_bold.is_some() => (store.sans_bold.as_deref(), false, false),
            (false, true) if store.sans_italic.is_some() => (store.sans_italic.as_deref(), false, false),
            (b, it) => (store.sans.as_deref(), b, it),
        },
        TextFontFamily::Handwriting => {
            if bold && store.handwriting_bold.is_some() {
                (store.handwriting_bold.as_deref(), false, italic)
            } else {
                (store.handwriting.as_deref().or(store.sans.as_deref()), bold, italic)
            }
        }
        TextFontFamily::Serif => match (bold, italic) {
            (true, _) if store.serif_bold.is_some() => (store.serif_bold.as_deref(), false, italic),
            (false, true) if store.serif_italic.is_some() => (store.serif_italic.as_deref(), false, false),
            (b, it) => (store.serif.as_deref().or(store.sans.as_deref()), b, it),
        },
        TextFontFamily::Mono => match (bold, italic) {
            (true, _) if store.mono_bold.is_some() => (store.mono_bold.as_deref(), false, italic),
            (false, true) if store.mono_italic.is_some() => (store.mono_italic.as_deref(), false, false),
            (b, it) => (store.mono.as_deref().or(store.sans.as_deref()), b, it),
        },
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

    let has_card = style.bg_color.is_some() || style.border_color.is_some();
    if has_card && let Some(rect_path) = rounded_box_path(x_px, y_px, wrap_w, box_h, 6.0) {
        if let Some(bg) = style.bg_color {
            let mut p = Paint::default();
            p.set_color(Color::from_rgba8(bg.r, bg.g, bg.b, bg.a));
            p.anti_alias = true;
            pixmap.fill_path(&rect_path, &p, FillRule::Winding, rot_xform, None);
        }
        if let Some(bd) = style.border_color {
            let mut p = Paint::default();
            p.set_color(Color::from_rgba8(bd.r, bd.g, bd.b, bd.a));
            p.anti_alias = true;
            let st = tiny_skia::Stroke {
                width: 1.4,
                ..Default::default()
            };
            pixmap.stroke_path(&rect_path, &p, &st, rot_xform, None);
        }
    }

    let formatted = if style.bullet_list && style.spans.is_empty() {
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
    };

    let (pad_x, pad_y) = if has_card {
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
    };
    let text_x = x_px + pad_x;
    let text_y = y_px + pad_y;
    let text_w = (wrap_w - pad_x * 2.0).max(24.0);

    let store = font_store();
    let fallback_font = store.sans.as_deref().and_then(|b| FontRef::new(b).ok());
    if fallback_font.is_some()
        || pick_font_bytes(store, style.font_family, style.bold, style.italic)
            .0
            .and_then(|b| FontRef::new(b).ok())
            .is_some()
    {
        draw_truetype_rich_block(
            pixmap,
            store,
            fallback_font.as_ref(),
            text_x,
            text_y,
            text_w,
            &formatted,
            color,
            font_size_px,
            style,
            rot_xform,
        );
        return;
    }

    draw_bitmap_fallback(pixmap, text_x, text_y, text_w, &formatted, color, font_size_px);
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

#[derive(Clone, Copy)]
struct RichGlyphSpec {
    ch: char,
    family: TextFontFamily,
    size_px: f32,
    color: ColorRgba,
    bold: bool,
    italic: bool,
    advance: f32,
    ascent: f32,
    line_h: f32,
}

#[allow(clippy::too_many_arguments)]
fn draw_truetype_rich_block(
    pixmap: &mut Pixmap,
    store: &FontStore,
    fallback: Option<&FontRef<'_>>,
    x_px: f32,
    y_px: f32,
    max_w_px: f32,
    text: &str,
    base_color: ColorRgba,
    base_font_size_px: f32,
    style: &TextRenderStyle<'_>,
    rot_xform: Transform,
) {
    let base_sz = base_font_size_px.clamp(6.0, 144.0);
    let loc = LocationRef::default();
    let wrap_w = max_w_px.max(24.0);
    let scale = style.scale_px_per_pt.max(0.25);

    let mut specs = Vec::with_capacity(text.len());
    let mut utf16_idx = 0usize;
    for ch in text.chars() {
        let mut fam = style.font_family;
        let mut sz_px = base_sz;
        let mut col = base_color;
        let mut bld = style.bold;
        let mut itl = style.italic;
        for run in style.spans {
            if utf16_idx >= run.start && utf16_idx < run.end {
                if let Some(c) = run.color {
                    col = c;
                }
                if let Some(pt) = run.font_size_pt {
                    sz_px = (pt * scale).clamp(6.0, 144.0);
                }
                if let Some(b) = run.bold {
                    bld = b;
                }
                if let Some(it) = run.italic {
                    itl = it;
                }
                if let Some(f) = run.font_family {
                    fam = f;
                }
            }
        }
        utf16_idx += ch.len_utf16();

        if ch == '\n' {
            specs.push(RichGlyphSpec {
                ch,
                family: fam,
                size_px: sz_px,
                color: col,
                bold: bld,
                italic: itl,
                advance: 0.0,
                ascent: sz_px * 0.85,
                line_h: sz_px * 1.25,
            });
            continue;
        }
        let (fbytes, _, _) = pick_font_bytes(store, fam, bld, itl);
        let font_opt = fbytes.and_then(|b| FontRef::new(b).ok());
        let active_primary = font_opt.as_ref().or(fallback);
        let size = Size::new(sz_px);
        let (adv, asc, lh) = if let Some(f) = active_primary {
            let m = f.metrics(size, loc);
            let a = if m.ascent > 0.0 { m.ascent } else { sz_px * 0.85 };
            let h = (m.ascent - m.descent + m.leading).max(sz_px * 1.25);
            (glyph_advance(f, fallback, size, loc, ch), a, h)
        } else {
            (sz_px * 0.5, sz_px * 0.85, sz_px * 1.25)
        };
        specs.push(RichGlyphSpec {
            ch,
            family: fam,
            size_px: sz_px,
            color: col,
            bold: bld,
            italic: itl,
            advance: adv,
            ascent: asc,
            line_h: lh,
        });
    }

    // Wrap per paragraph into visual lines of RichGlyphSpec
    let mut lines: Vec<(Vec<RichGlyphSpec>, f32, f32, f32)> = Vec::new();
    for para in specs.split(|g| g.ch == '\n') {
        if para.is_empty() {
            lines.push((Vec::new(), 0.0, base_sz * 0.85, base_sz * 1.25));
            continue;
        }
        let mut cur: Vec<RichGlyphSpec> = Vec::new();
        let mut cur_w = 0.0_f32;
        let mut idx = 0usize;
        while idx < para.len() {
            if para[idx].ch == ' ' {
                let sp = para[idx];
                if !cur.is_empty() && cur_w + sp.advance <= wrap_w {
                    cur.push(sp);
                    cur_w += sp.advance;
                }
                idx += 1;
                continue;
            }
            let word_start = idx;
            let mut word_w = 0.0_f32;
            while idx < para.len() && para[idx].ch != ' ' {
                word_w += para[idx].advance;
                idx += 1;
            }
            let word = &para[word_start..idx];
            if !cur.is_empty() && cur_w + word_w > wrap_w {
                while cur.last().is_some_and(|g| g.ch == ' ') {
                    if let Some(popped) = cur.pop() {
                        cur_w = (cur_w - popped.advance).max(0.0);
                    }
                }
                let asc = cur.iter().map(|g| g.ascent).fold(base_sz * 0.85, f32::max);
                let lh = cur.iter().map(|g| g.line_h).fold(base_sz * 1.25, f32::max);
                lines.push((std::mem::take(&mut cur), cur_w, asc, lh));
                cur_w = 0.0;
            }
            cur.extend_from_slice(word);
            cur_w += word_w;
        }
        while cur.last().is_some_and(|g| g.ch == ' ') {
            if let Some(popped) = cur.pop() {
                cur_w = (cur_w - popped.advance).max(0.0);
            }
        }
        let asc = cur.iter().map(|g| g.ascent).fold(base_sz * 0.85, f32::max);
        let lh = cur.iter().map(|g| g.line_h).fold(base_sz * 1.25, f32::max);
        lines.push((cur, cur_w, asc, lh));
    }

    let mut top_y = y_px;
    for (glyphs, line_w, max_asc, max_lh) in lines {
        let baseline_y = top_y + max_asc;
        let mut cx = match style.align {
            TextAlign::Left => x_px,
            TextAlign::Center => x_px + ((wrap_w - line_w).max(0.0) * 0.5),
            TextAlign::Right => x_px + (wrap_w - line_w).max(0.0),
        };
        for g in glyphs {
            let (fbytes, faux_bold, faux_italic) = pick_font_bytes(store, g.family, g.bold, g.italic);
            let font_opt = fbytes.and_then(|b| FontRef::new(b).ok());
            if let Some(primary) = font_opt.as_ref().or(fallback) {
                let size = Size::new(g.size_px);
                let (active_font, gid) = resolve_glyph(primary, fallback, g.ch);
                if let Some(outline) = active_font.outline_glyphs().get(gid) {
                    let mut pen = TinySkiaPen {
                        pb: PathBuilder::new(),
                        ox: cx,
                        oy: baseline_y,
                    };
                    let _ = outline.draw(DrawSettings::unhinted(size, loc), &mut pen);
                    if let Some(path) = pen.pb.finish() {
                        let mut paint = Paint::default();
                        paint.set_color(Color::from_rgba8(g.color.r, g.color.g, g.color.b, g.color.a));
                        paint.anti_alias = true;
                        let xf = if faux_italic {
                            let skew = Transform::from_row(1.0, 0.0, -0.21, 1.0, 0.21 * baseline_y, 0.0);
                            rot_xform.pre_concat(skew)
                        } else {
                            rot_xform
                        };
                        pixmap.fill_path(&path, &paint, FillRule::Winding, xf, None);
                        if faux_bold {
                            let bold_off = (g.size_px * 0.032).clamp(0.4, 1.4);
                            pixmap.fill_path(
                                &path,
                                &paint,
                                FillRule::Winding,
                                xf.pre_translate(bold_off, 0.0),
                                None,
                            );
                        }
                    }
                }
            }
            cx += g.advance;
        }
        top_y += max_lh;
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
