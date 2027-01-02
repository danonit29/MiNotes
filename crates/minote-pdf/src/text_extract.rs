use std::collections::BTreeMap;
use std::sync::Arc;

use hayro::hayro_interpret::font::Glyph;
use hayro::hayro_interpret::hayro_cmap::BfString;
use hayro::hayro_interpret::util::TransformExt;
use hayro::hayro_interpret::{
    BlendMode, ClipPath, Context, Device, DrawMode, DrawProps, Image, ImageDrawProps,
    InterpreterCache, InterpreterSettings, SoftMask, interpret_page,
};
use hayro::hayro_syntax::page::Page;
use hayro::kurbo::{BezPath, Point, Rect};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TextGlyph {
    pub text: String,
    /// Bounding box in PDF page view coordinates (points, y down): [x0, y0, x1, y1].
    pub rect: [f32; 4],
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct PageText {
    pub glyphs: Vec<TextGlyph>,
    pub line_of: Vec<u32>,
    pub space_before: Vec<bool>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SearchHit {
    pub page: u32,
    pub snippet: String,
    pub rects: Vec<[f32; 4]>,
}

impl PageText {
    #[must_use]
    pub fn plain_text(&self) -> String {
        let mut out = String::new();
        let mut prev_line = None;
        for (idx, g) in self.glyphs.iter().enumerate() {
            if idx > 0 {
                if prev_line != self.line_of.get(idx).copied() {
                    out.push('\n');
                } else if self.space_before.get(idx).copied().unwrap_or(false) {
                    out.push(' ');
                }
            }
            out.push_str(&g.text);
            prev_line = self.line_of.get(idx).copied();
        }
        out
    }

    #[must_use]
    pub fn find(&self, query: &str, case_sensitive: bool) -> Vec<(String, Vec<[f32; 4]>)> {
        let needle = query.trim();
        if needle.is_empty() || self.glyphs.is_empty() {
            return Vec::new();
        }

        let mut chars: Vec<char> = Vec::new();
        let mut owners: Vec<Option<usize>> = Vec::new();
        let mut prev_line = None;
        for (i, g) in self.glyphs.iter().enumerate() {
            let line = self.line_of.get(i).copied();
            if i > 0 && (prev_line != line || self.space_before.get(i).copied().unwrap_or(false)) {
                chars.push(' ');
                owners.push(None);
            }
            prev_line = line;
            for c in g.text.chars() {
                if case_sensitive {
                    chars.push(c);
                } else {
                    for lc in c.to_lowercase() {
                        chars.push(lc);
                    }
                }
                owners.push(Some(i));
            }
        }

        let haystack: String = chars.iter().collect();
        let needle_folded = if case_sensitive {
            needle.to_string()
        } else {
            needle.to_lowercase()
        };

        let mut byte_to_char = BTreeMap::new();
        for (char_idx, (byte_idx, _)) in haystack.char_indices().enumerate() {
            byte_to_char.insert(byte_idx, char_idx);
        }
        byte_to_char.insert(haystack.len(), chars.len());

        let mut results = Vec::new();
        let mut start_byte = 0;
        while let Some(rel) = haystack[start_byte..].find(&needle_folded) {
            let abs_start = start_byte + rel;
            let abs_end = abs_start + needle_folded.len();
            if let (Some(&c_start), Some(&c_end)) =
                (byte_to_char.get(&abs_start), byte_to_char.get(&abs_end))
            {
                let mut rects: Vec<[f32; 4]> = Vec::new();
                for owner in owners[c_start..c_end].iter().flatten() {
                    let r = self.glyphs[*owner].rect;
                    if let Some(last) = rects.last_mut()
                        && (last[1] - r[1]).abs() < 4.0
                        && r[0] <= last[2] + 6.0
                    {
                        last[0] = last[0].min(r[0]);
                        last[1] = last[1].min(r[1]);
                        last[2] = last[2].max(r[2]);
                        last[3] = last[3].max(r[3]);
                    } else {
                        rects.push(r);
                    }
                }
                let snip_lo = c_start.saturating_sub(18);
                let snip_hi = (c_end + 18).min(chars.len());
                let snippet: String = chars[snip_lo..snip_hi].iter().collect();
                if !rects.is_empty() {
                    results.push((snippet.trim().to_string(), rects));
                }
            }
            start_byte = abs_start + needle_folded.len().max(1);
        }
        results
    }
}

struct TextCollector {
    glyphs: Vec<TextGlyph>,
}

impl<'a> Device<'a> for TextCollector {
    fn draw_image(&mut self, _: Image<'a, '_>, _: ImageDrawProps<'a>) {}
    fn push_clip_path(&mut self, _: &ClipPath) {}
    fn push_clip_rect(&mut self, _: &Rect) {}
    fn push_transparency_group(
        &mut self,
        _: f32,
        _: Option<SoftMask<'a>>,
        _: BlendMode,
        _: bool,
        _: bool,
    ) {}
    fn pop_clip(&mut self) {}
    fn pop_transparency_group(&mut self) {}
    fn draw_path(&mut self, _: &BezPath, _: DrawProps<'a>, _: &DrawMode) {}
    fn draw_rect(&mut self, _: &Rect, _: DrawProps<'a>, _: &DrawMode) {}

    fn draw_glyph_run(
        &mut self,
        glyph_run: &hayro::hayro_interpret::font::GlyphRun<'_, 'a>,
        props: DrawProps<'a>,
        _draw_mode: &DrawMode,
    ) {
        for positioned in glyph_run.glyphs() {
            let glyph = &**positioned;
            let text = match glyph.as_unicode() {
                Some(BfString::Char(c)) => c.to_string(),
                Some(BfString::String(s)) => s,
                None => continue,
            };
            if text.chars().all(char::is_control) {
                continue;
            }
            let xf = props.transform * positioned.transform();
            let advance = match glyph {
                Glyph::Outline(g) => g
                    .advance_width()
                    .filter(|a| a.is_finite() && *a > 0.0)
                    .map(f64::from)
                    .unwrap_or(550.0),
                Glyph::Type3(_) => 550.0,
            };
            let p0 = xf * Point::new(0.0, -200.0);
            let p1 = xf * Point::new(advance, 800.0);
            let x0 = p0.x.min(p1.x) as f32;
            let y0 = p0.y.min(p1.y) as f32;
            let x1 = p0.x.max(p1.x) as f32;
            let y1 = p0.y.max(p1.y) as f32;
            self.glyphs.push(TextGlyph {
                text,
                rect: [x0, y0, x1.max(x0 + 1.0), y1.max(y0 + 1.0)],
            });
        }
    }
}

pub fn extract_page_text(page: &Page<'_>) -> PageText {
    let cache = InterpreterCache::new();
    let settings = InterpreterSettings {
        font_resolver: Arc::new(crate::system_font::resolve_font),
        ..Default::default()
    };
    let transform = page.initial_transform(true);
    let (w, h) = page.render_dimensions();
    let target = Rect::new(0.0, 0.0, f64::from(w), f64::from(h));
    let mut ctx = Context::new(
        transform.to_kurbo(),
        target,
        &cache,
        page.xref(),
        settings,
    );
    let mut collector = TextCollector { glyphs: Vec::new() };
    interpret_page(page, &mut ctx, &mut collector);

    let mut glyphs = collector.glyphs;
    let mut line_of = Vec::with_capacity(glyphs.len());
    let mut space_before = Vec::with_capacity(glyphs.len());
    let mut current_line = 0_u32;
    let mut prev_rect: Option<[f32; 4]> = None;

    for g in &glyphs {
        if let Some(prev) = prev_rect {
            let prev_cy = (prev[1] + prev[3]) * 0.5;
            let cur_cy = (g.rect[1] + g.rect[3]) * 0.5;
            let h_est = (prev[3] - prev[1]).max(6.0);
            if (cur_cy - prev_cy).abs() > h_est * 0.55 || g.rect[0] + h_est * 0.5 < prev[0] {
                current_line += 1;
                space_before.push(false);
            } else {
                let gap = g.rect[0] - prev[2];
                space_before.push(gap > h_est * 0.22);
            }
        } else {
            space_before.push(false);
        }
        line_of.push(current_line);
        prev_rect = Some(g.rect);
    }

    // Filter empty whitespace glyphs while keeping alignment consistent
    let _ = &mut glyphs;
    PageText {
        glyphs,
        line_of,
        space_before,
    }
}
