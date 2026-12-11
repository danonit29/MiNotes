use std::collections::{HashMap, HashSet, VecDeque};

use tiny_skia::{
    BlendMode, Color, FillRule, LineCap, LineJoin, Paint, PathBuilder, Pixmap, PixmapPaint, Rect,
    Stroke as SkiaStroke, StrokeDash, Transform,
};

use minote_core::{
    ColorRgba, PagePoint, PageTransform, PaperColor, PaperTemplate, ScreenPoint, StrokeId, ToolKind,
};
use minote_engine::{
    LaserTrailPoint, LassoState, LiveStrokeState, NoteDocument, Page, PageBackground, PageLayoutMode,
    PlacedPage, RulerState, ShapeKind, ShapeObject, Stroke, TapeObject, ViewportEngine,
    build_stroke_segments,
    viewport::{BASE_BACKDROP_SIDE, TILE_SIZE_PX, TILE_THRESHOLD_PX},
};
use minote_pdf::{SearchHit, Tile};
use minote_storage::{CachedTileKey, LruTileCache};

use crate::text_draw::draw_text_block;

#[derive(Clone, Debug)]
pub struct OverlayCursor {
    pub pos: ScreenPoint,
    pub tool: ToolKind,
    pub radius_px: f32,
    pub visible: bool,
}

pub struct CanvasFrame {
    pub width: u32,
    pub height: u32,
    pub rgba_premul: Vec<u8>,
}

pub struct CanvasRenderInput<'a> {
    pub doc: &'a NoteDocument,
    pub doc_key: &'a str,
    pub viewport: &'a ViewportEngine,
    pub tile_cache: &'a mut LruTileCache,
    pub live_stroke: Option<&'a LiveStrokeState>,
    pub laser_trail: &'a [LaserTrailPoint],
    pub lasso: &'a LassoState,
    pub ruler: &'a RulerState,
    pub search_hits: &'a [SearchHit],
    pub cursor: Option<&'a OverlayCursor>,
    pub canvas_bg: ColorRgba,
    pub dpi_scale: f32,
    pub pdf_epoch: u64,
    /// In-progress drag-to-size shape preview (page index + shape).
    pub live_shape: Option<(usize, ShapeObject)>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
struct PageCacheKey {
    page_id: u128,
    scale_milli: u32,
    rotation_deg: u16,
    reading_preset: u8,
    content_hash: u64,
}

struct CachedPageEntry {
    pixmap: Pixmap,
    stroke_ids: Vec<u128>,
}

/// LRU raster cache for static page layers (Paper/PDF + Objects + Committed Ink).
/// Supports incremental stroke append so adding a new stroke only draws that single stroke (< 0.3 ms)
/// instead of re-rasterizing paper grids, TrueType glyphs, and hundreds of existing strokes.
pub struct StaticPageCache {
    entries: HashMap<PageCacheKey, CachedPageEntry>,
    order: VecDeque<PageCacheKey>,
    max_entries: usize,
    frame_pixmap: Option<Pixmap>,
}

impl Default for StaticPageCache {
    fn default() -> Self {
        Self::new(16)
    }
}

impl StaticPageCache {
    #[must_use]
    pub fn new(max_entries: usize) -> Self {
        Self {
            entries: HashMap::new(),
            order: VecDeque::new(),
            max_entries: max_entries.max(4),
            frame_pixmap: None,
        }
    }

    pub fn clear(&mut self) {
        self.entries.clear();
        self.order.clear();
    }

    fn get_mut(&mut self, key: &PageCacheKey) -> Option<&mut CachedPageEntry> {
        if self.entries.contains_key(key) {
            if let Some(pos) = self.order.iter().position(|k| k == key) {
                self.order.remove(pos);
                self.order.push_back(*key);
            }
            return self.entries.get_mut(key);
        }
        None
    }

    fn insert(&mut self, key: PageCacheKey, entry: CachedPageEntry) {
        if !self.entries.contains_key(&key) {
            while self.entries.len() >= self.max_entries {
                if let Some(oldest) = self.order.pop_front() {
                    self.entries.remove(&oldest);
                } else {
                    break;
                }
            }
            self.order.push_back(key);
        }
        self.entries.insert(key, entry);
    }
}

fn fnv1a_mix(mut h: u64, val: u64) -> u64 {
    h ^= val;
    h.wrapping_mul(1_099_511_628_211)
}

/// Per-stroke signature (id + bounding box) so moved/resized strokes invalidate the incremental page cache.
fn stroke_sig(s: &Stroke) -> u128 {
    let id = s.id.0.as_u128();
    let mut h = fnv1a_mix(14_695_981_039_346_656_037, (id as u64) ^ ((id >> 64) as u64));
    for v in s.bbox {
        h = fnv1a_mix(h, u64::from(v.to_bits()));
    }
    (id & !u128::from(u64::MAX)) | u128::from(h)
}

fn compute_base_content_hash(
    page: &Page,
    lasso: &LassoState,
    search_hits: &[SearchHit],
    pdf_epoch: u64,
) -> u64 {
    let mut h: u64 = 14_695_981_039_346_656_037;
    h = fnv1a_mix(h, lasso.selected_strokes.len() as u64);
    for id in &lasso.selected_strokes {
        h = fnv1a_mix(h, id.0.as_u128() as u64);
    }
    h = fnv1a_mix(h, page.shapes.len() as u64);
    for sh in &page.shapes {
        h = fnv1a_mix(h, sh.id.0.as_u128() as u64);
        h = fnv1a_mix(h, sh.kind as u64);
        h = fnv1a_mix(h, u64::from(sh.stroke_width_pt.to_bits()));
        for v in sh.rect_pt {
            h = fnv1a_mix(h, u64::from(v.to_bits()));
        }
    }
    h = fnv1a_mix(h, page.texts.len() as u64);
    for tx in &page.texts {
        h = fnv1a_mix(h, tx.id.0.as_u128() as u64);
        h = fnv1a_mix(h, tx.text.len() as u64);
        for v in tx.rect_pt {
            h = fnv1a_mix(h, u64::from(v.to_bits()));
        }
    }
    h = fnv1a_mix(h, lasso.selected_shapes.len() as u64);
    for id in &lasso.selected_shapes {
        h = fnv1a_mix(h, id.0.as_u128() as u64);
    }
    h = fnv1a_mix(h, lasso.selected_texts.len() as u64);
    for id in &lasso.selected_texts {
        h = fnv1a_mix(h, id.0.as_u128() as u64);
    }
    h = fnv1a_mix(h, page.tapes.len() as u64);
    for tp in &page.tapes {
        h = fnv1a_mix(h, tp.id.0.as_u128() as u64);
        h = fnv1a_mix(h, u64::from(tp.revealed));
    }
    if let PageBackground::PdfPage { pdf_page_index, .. } = &page.background {
        h = fnv1a_mix(h, pdf_epoch);
        let hit_cnt = search_hits
            .iter()
            .filter(|hit| hit.page == *pdf_page_index)
            .count() as u64;
        h = fnv1a_mix(h, hit_cnt);
    }
    h
}

/// Renders the complete 6-Layer Scene Graph into a premultiplied RGBA8 framebuffer.
pub fn render_canvas(input: &mut CanvasRenderInput<'_>) -> CanvasFrame {
    let mut cache = StaticPageCache::new(4);
    let mut out = Vec::new();
    let (width, height) = render_canvas_cached_into(input, &mut cache, &mut out, false);
    CanvasFrame {
        width,
        height,
        rgba_premul: out,
    }
}

/// Fast cached 6-Layer Scene Graph renderer that reuses static page layers & framebuffer memory.
/// When `unpremultiply` is true, converts premultiplied RGBA8 in-place to straight RGBA8 for Flutter.
pub fn render_canvas_cached_into(
    input: &mut CanvasRenderInput<'_>,
    page_cache: &mut StaticPageCache,
    out_rgba: &mut Vec<u8>,
    unpremultiply: bool,
) -> (u32, u32) {
    let w = (input.viewport.viewport_w * input.dpi_scale)
        .round()
        .clamp(16.0, 4096.0) as u32;
    let h = (input.viewport.viewport_h * input.dpi_scale)
        .round()
        .clamp(16.0, 4096.0) as u32;

    let need_alloc = page_cache
        .frame_pixmap
        .as_ref()
        .is_none_or(|pm| pm.width() != w || pm.height() != h);
    if need_alloc {
        page_cache.frame_pixmap =
            Some(Pixmap::new(w, h).unwrap_or_else(|| Pixmap::new(16, 16).expect("pixmap")));
    }
    let mut pixmap = page_cache.frame_pixmap.take().expect("frame pixmap allocated");
    pixmap.fill(Color::from_rgba8(
        input.canvas_bg.r,
        input.canvas_bg.g,
        input.canvas_bg.b,
        255,
    ));

    let placed = input.viewport.visible_pages(&input.doc.pages);
    let reading_preset = input.doc.reading_colors.preset as u8;

    for p in &placed {
        let Some(page) = input.doc.pages.get(p.page_index) else {
            continue;
        };
        let mut xf = p.xform;
        xf.origin_x *= input.dpi_scale;
        xf.origin_y *= input.dpi_scale;
        xf.scale *= input.dpi_scale;

        let (dw, dh) = xf.displayed_size_px();
        let ox_i = xf.origin_x.round() as i32;
        let oy_i = xf.origin_y.round() as i32;

        if input.viewport.layout == PageLayoutMode::Infinite {
            render_infinite_board_page(&mut pixmap, page, &xf, input.lasso, w, h);
        } else {
            // Subtle drop shadow when gaps are visible
            if input.viewport.show_gaps
                && let Some(shadow_rect) = Rect::from_xywh(ox_i as f32 + 3.0, oy_i as f32 + 4.0, dw, dh)
            {
                let mut sp = Paint::default();
                sp.set_color(Color::from_rgba8(0, 0, 0, 42));
                pixmap.fill_rect(shadow_rect, &sp, Transform::identity(), None);
            }

            // Static Layers 1-4 (Paper/PDF + Objects + Committed Ink) via Incremental LRU Page Cache
            let pw_px = (dw.ceil() as u32).clamp(1, 4096);
            let ph_px = (dh.ceil() as u32).clamp(1, 4096);
            let key = PageCacheKey {
                page_id: page.id.0.as_u128(),
                scale_milli: (xf.scale * 1000.0).round() as u32,
                rotation_deg: xf.rotation_deg,
                reading_preset,
                content_hash: compute_base_content_hash(
                    page,
                    input.lasso,
                    input.search_hits,
                    input.pdf_epoch,
                ),
            };

            let mut local_xf = xf;
            local_xf.origin_x = 0.0;
            local_xf.origin_y = 0.0;

            let mut reused_ok = false;
            if let Some(cached) = page_cache.get_mut(&key)
                && cached.pixmap.width() == pw_px
                && cached.pixmap.height() == ph_px
                && cached.stroke_ids.len() <= page.strokes.len()
                && cached
                    .stroke_ids
                    .iter()
                    .zip(&page.strokes)
                    .all(|(id, s)| *id == stroke_sig(s))
                && !page.strokes[cached.stroke_ids.len()..]
                    .iter()
                    .any(|s| s.tool == ToolKind::Highlighter)
            {
                for stroke in &page.strokes[cached.stroke_ids.len()..] {
                    let selected = input.lasso.selected_strokes.contains(&stroke.id);
                    draw_vector_stroke(&mut cached.pixmap, stroke, &local_xf, selected);
                    cached.stroke_ids.push(stroke_sig(stroke));
                }
                let paint = PixmapPaint {
                    opacity: 1.0,
                    blend_mode: BlendMode::SourceOver,
                    quality: tiny_skia::FilterQuality::Nearest,
                };
                pixmap.draw_pixmap(
                    ox_i,
                    oy_i,
                    cached.pixmap.as_ref(),
                    &paint,
                    Transform::identity(),
                    None,
                );
                reused_ok = true;
            }

            if !reused_ok && let Some(mut page_pm) = Pixmap::new(pw_px, ph_px) {
                draw_page_background_and_pdf(
                    &mut page_pm,
                    page,
                    &local_xf,
                    input.doc_key,
                    reading_preset,
                    input.tile_cache,
                    input.search_hits,
                );
                draw_page_objects(&mut page_pm, page, &local_xf, input.lasso);
                draw_strokes_layered(
                    &mut page_pm,
                    &page.strokes,
                    &local_xf,
                    &input.lasso.selected_strokes,
                    None,
                );
                let stroke_ids: Vec<u128> = page.strokes.iter().map(stroke_sig).collect();

                let paint = PixmapPaint {
                    opacity: 1.0,
                    blend_mode: BlendMode::SourceOver,
                    quality: tiny_skia::FilterQuality::Nearest,
                };
                pixmap.draw_pixmap(ox_i, oy_i, page_pm.as_ref(), &paint, Transform::identity(), None);
                page_cache.insert(
                    key,
                    CachedPageEntry {
                        pixmap: page_pm,
                        stroke_ids,
                    },
                );
            }
        }

        // Dynamic Layers 5 & 6 (Live Ink, Laser, Lasso, Ruler)
        if let Some(live) = input.live_stroke
            && live.page_index == p.page_index
        {
            draw_live_stroke(&mut pixmap, live, &xf);
        }
        if let Some((sh_page, sh)) = &input.live_shape
            && *sh_page == p.page_index
        {
            draw_shape_object(&mut pixmap, sh, &xf);
        }
        draw_laser_trail(&mut pixmap, p.page_index, input.laser_trail, &xf);

        if input.lasso.drawing && !input.lasso.polygon.is_empty() {
            draw_lasso_polygon(&mut pixmap, &input.lasso.polygon, &xf);
        }
        if let Some(sb) = input.lasso.selected_bounds
            && p.page_index == input.lasso.page_index.unwrap_or(input.viewport.current_page)
        {
            draw_selection_box(&mut pixmap, sb, &xf);
        }
        if input.ruler.visible && p.page_index == input.viewport.current_page {
            draw_ruler(&mut pixmap, input.ruler, &xf);
        }
    }

    if let Some(cur) = input.cursor
        && cur.visible
    {
        draw_overlay_cursor(&mut pixmap, cur, input.dpi_scale);
    }

    let raw = pixmap.data();
    out_rgba.clear();
    out_rgba.extend_from_slice(raw);
    let out_w = pixmap.width();
    let out_h = pixmap.height();
    page_cache.frame_pixmap = Some(pixmap);
    if unpremultiply {
        for px in out_rgba.as_chunks_mut::<4>().0 {
            let a = px[3];
            if a > 0 && a < 255 {
                let a16 = u16::from(a);
                let half = a16 >> 1;
                px[0] = ((u16::from(px[0]) * 255 + half) / a16).min(255) as u8;
                px[1] = ((u16::from(px[1]) * 255 + half) / a16).min(255) as u8;
                px[2] = ((u16::from(px[2]) * 255 + half) / a16).min(255) as u8;
            }
        }
    }

    (out_w, out_h)
}

pub fn render_thumbnail(
    page: &Page,
    doc_key: &str,
    tile_cache: &mut LruTileCache,
    reading_preset: u8,
    width: u32,
    height: u32,
) -> Vec<u8> {
    let w = width.clamp(32, 512);
    let h = height.clamp(32, 512);
    let mut pixmap = Pixmap::new(w, h).unwrap_or_else(|| Pixmap::new(64, 80).expect("thumb"));
    let (bx, by, bw, bh) = if let Some(b) = page.content_bounds()
        && (b[0] < 0.0 || b[1] < 0.0 || b[2] > page.width_pt || b[3] > page.height_pt)
    {
        let pad = 32.0;
        let min_x = b[0] - pad;
        let min_y = b[1] - pad;
        let max_x = b[2] + pad;
        let max_y = b[3] + pad;
        (
            min_x,
            min_y,
            (max_x - min_x).max(120.0),
            (max_y - min_y).max(120.0),
        )
    } else {
        (0.0, 0.0, page.width_pt.max(1.0), page.height_pt.max(1.0))
    };
    let scale_x = w as f32 / bw;
    let scale_y = h as f32 / bh;
    let scale = scale_x.min(scale_y);
    let xf = PageTransform {
        origin_x: (w as f32 - bw * scale) * 0.5 - bx * scale,
        origin_y: (h as f32 - bh * scale) * 0.5 - by * scale,
        scale,
        width_pt: page.width_pt,
        height_pt: page.height_pt,
        rotation_deg: 0,
    };
    pixmap.fill(Color::from_rgba8(245, 245, 248, 255));
    draw_page_background_and_pdf(&mut pixmap, page, &xf, doc_key, reading_preset, tile_cache, &[]);
    draw_page_objects(&mut pixmap, page, &xf, &LassoState::default());
    draw_strokes_layered(&mut pixmap, &page.strokes, &xf, &[], None);
    pixmap.take()
}

fn render_infinite_board_page(
    pixmap: &mut Pixmap,
    page: &Page,
    xf: &PageTransform,
    lasso: &LassoState,
    frame_w: u32,
    frame_h: u32,
) {
    if let PageBackground::Paper {
        template,
        color,
        spacing_pt,
    } = &page.background
    {
        let bg = color.background_rgba();
        pixmap.fill(Color::from_rgba8(bg.r, bg.g, bg.b, 255));
        draw_infinite_paper_pattern(pixmap, *template, *color, *spacing_pt, xf, frame_w, frame_h);
    } else {
        pixmap.fill(Color::WHITE);
    }

    draw_page_objects(pixmap, page, xf, lasso);

    // Spatial culling via R-Tree so infinite boards with thousands of strokes stay 60-144 FPS.
    let tl = xf.screen_to_page(ScreenPoint { x: 0.0, y: 0.0 });
    let br = xf.screen_to_page(ScreenPoint {
        x: frame_w as f32,
        y: frame_h as f32,
    });
    let pad = 48.0 / xf.scale.max(0.05);
    let min_x = tl.x.min(br.x) - pad;
    let min_y = tl.y.min(br.y) - pad;
    let max_x = tl.x.max(br.x) + pad;
    let max_y = tl.y.max(br.y) + pad;

    let visible_ids: HashSet<StrokeId> = page
        .spatial_index
        .query_rect(min_x, min_y, max_x, max_y)
        .into_iter()
        .collect();

    draw_strokes_layered(
        pixmap,
        &page.strokes,
        xf,
        &lasso.selected_strokes,
        Some(&visible_ids),
    );
}

fn draw_infinite_paper_pattern(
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

fn draw_page_background_and_pdf(
    pixmap: &mut Pixmap,
    page: &Page,
    xf: &PageTransform,
    doc_key: &str,
    reading_preset: u8,
    tile_cache: &mut LruTileCache,
    search_hits: &[SearchHit],
) {
    let (dw, dh) = xf.displayed_size_px();
    let Some(page_rect) = Rect::from_xywh(xf.origin_x, xf.origin_y, dw.max(1.0), dh.max(1.0)) else {
        return;
    };

    match &page.background {
        PageBackground::Paper {
            template,
            color,
            spacing_pt,
        } => {
            let bg = color.background_rgba();
            let mut p = Paint::default();
            p.set_color(Color::from_rgba8(bg.r, bg.g, bg.b, 255));
            pixmap.fill_rect(page_rect, &p, Transform::identity(), None);
            draw_paper_pattern(pixmap, *template, *color, *spacing_pt, xf);
        }
        PageBackground::PdfPage { pdf_page_index, .. } => {
            let mut p = Paint::default();
            p.set_color(Color::WHITE);
            pixmap.fill_rect(page_rect, &p, Transform::identity(), None);

            // Find best cached backdrop or tile for this PDF page
            let target_quant = (xf.scale * 100.0).round() as u32;
            let backdrop_scale = (BASE_BACKDROP_SIDE / page.width_pt.max(page.height_pt))
                .min(xf.scale)
                .max(0.6);
            let backdrop_quant = (backdrop_scale * 100.0).round() as u32;
            let pw_px = dw.ceil().max(1.0) as u32;
            let ph_px = dh.ceil().max(1.0) as u32;

            let mut drew_backdrop = false;
            for q in [target_quant, backdrop_quant, 150, 100, 60] {
                let key = CachedTileKey {
                    doc_key: doc_key.to_string(),
                    page_index: *pdf_page_index,
                    scale_quantized: q,
                    tile: None,
                    reading_preset,
                    revision_tag: 0,
                };
                if let Some(entry) = tile_cache.get(&key)
                    && let Some(tile_pm) =
                        tiny_skia::PixmapRef::from_bytes(&entry.rgba_premul, entry.width, entry.height)
                {
                    let exact_px = entry.width == pw_px && entry.height == ph_px;
                    let paint = PixmapPaint {
                        opacity: 1.0,
                        blend_mode: BlendMode::SourceOver,
                        quality: if exact_px {
                            tiny_skia::FilterQuality::Nearest
                        } else {
                            tiny_skia::FilterQuality::Bilinear
                        },
                    };
                    if exact_px {
                        pixmap.draw_pixmap(
                            xf.origin_x.round() as i32,
                            xf.origin_y.round() as i32,
                            tile_pm,
                            &paint,
                            Transform::identity(),
                            None,
                        );
                    } else {
                        let sx = dw / entry.width as f32;
                        let sy = dh / entry.height as f32;
                        pixmap.draw_pixmap(
                            0,
                            0,
                            tile_pm,
                            &paint,
                            Transform::from_translate(xf.origin_x, xf.origin_y).pre_scale(sx, sy),
                            None,
                        );
                    }
                    drew_backdrop = true;
                    break;
                }
            }

            // Composite crisp 1:1 high-DPI 512x512 tiles over the backdrop when zoomed in
            if dw > TILE_THRESHOLD_PX || dh > TILE_THRESHOLD_PX {
                let cols = pw_px.div_ceil(TILE_SIZE_PX);
                let rows = ph_px.div_ceil(TILE_SIZE_PX);
                let ox_i = xf.origin_x.round() as i32;
                let oy_i = xf.origin_y.round() as i32;
                let tile_paint = PixmapPaint {
                    opacity: 1.0,
                    blend_mode: BlendMode::SourceOver,
                    quality: tiny_skia::FilterQuality::Nearest,
                };
                for row in 0..rows {
                    for col in 0..cols {
                        let tx = col * TILE_SIZE_PX;
                        let ty = row * TILE_SIZE_PX;
                        let tw = pw_px.saturating_sub(tx).min(TILE_SIZE_PX);
                        let th = ph_px.saturating_sub(ty).min(TILE_SIZE_PX);
                        if tw == 0 || th == 0 {
                            continue;
                        }
                        let tkey = CachedTileKey {
                            doc_key: doc_key.to_string(),
                            page_index: *pdf_page_index,
                            scale_quantized: target_quant,
                            tile: Some(Tile {
                                x: tx,
                                y: ty,
                                width: tw,
                                height: th,
                            }),
                            reading_preset,
                            revision_tag: 0,
                        };
                        if let Some(entry) = tile_cache.get(&tkey)
                            && let Some(tile_pm) = tiny_skia::PixmapRef::from_bytes(
                                &entry.rgba_premul,
                                entry.width,
                                entry.height,
                            )
                        {
                            pixmap.draw_pixmap(
                                ox_i + tx as i32,
                                oy_i + ty as i32,
                                tile_pm,
                                &tile_paint,
                                Transform::identity(),
                                None,
                            );
                            drew_backdrop = true;
                        }
                    }
                }
            }
            if !drew_backdrop {
                draw_text_block(
                    pixmap,
                    xf.origin_x + 24.0,
                    xf.origin_y + 28.0,
                    dw - 48.0,
                    &format!("Rendering PDF page {}...", pdf_page_index + 1),
                    ColorRgba::rgb(130, 134, 145),
                    13.0,
                );
            }

            // Highlight search matches on this PDF page
            for hit in search_hits {
                if hit.page == *pdf_page_index {
                    for r in &hit.rects {
                        let s0 = xf.page_to_screen(PagePoint::new(r[0], r[1]));
                        let s1 = xf.page_to_screen(PagePoint::new(r[2], r[3]));
                        let rx = s0.x.min(s1.x);
                        let ry = s0.y.min(s1.y);
                        let rw = (s1.x - s0.x).abs().max(4.0);
                        let rh = (s1.y - s0.y).abs().max(4.0);
                        if let Some(hr) = Rect::from_xywh(rx, ry, rw, rh) {
                            let mut hp = Paint::default();
                            hp.set_color(Color::from_rgba8(255, 224, 50, 115));
                            pixmap.fill_rect(hr, &hp, Transform::identity(), None);
                        }
                    }
                }
            }
        }
    }
}

fn draw_paper_pattern(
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

fn draw_page_objects(pixmap: &mut Pixmap, page: &Page, xf: &PageTransform, lasso: &LassoState) {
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

fn draw_shape_object(pixmap: &mut Pixmap, shape: &ShapeObject, xf: &PageTransform) {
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
            let r = ((x1 - x0).min(y1 - y0) * 0.22).clamp(2.0, 18.0 * xf.scale);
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
            // Horizontal X-axis + right arrowhead
            pb.move_to(x0, cy);
            pb.line_to(x1, cy);
            pb.move_to(x1, cy);
            pb.line_to(x1 - head, cy - wing);
            pb.move_to(x1, cy);
            pb.line_to(x1 - head, cy + wing);
            // Vertical Y-axis + top arrowhead
            pb.move_to(cx, y1);
            pb.line_to(cx, y0);
            pb.move_to(cx, y0);
            pb.line_to(cx - wing, y0 + head);
            pb.move_to(cx, y0);
            pb.line_to(cx + wing, y0 + head);
            // Axis tick marks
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

fn draw_strokes_layered(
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
            p.set_color(Color::from_rgba8(
                stroke.color.r,
                stroke.color.g,
                stroke.color.b,
                a,
            ));
            p.anti_alias = true;
            pixmap.fill_path(&path, &p, FillRule::Winding, Transform::identity(), None);
        }
    }
}

fn draw_vector_stroke(pixmap: &mut Pixmap, stroke: &Stroke, xf: &PageTransform, selected: bool) {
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

fn draw_live_stroke(pixmap: &mut Pixmap, live: &LiveStrokeState, xf: &PageTransform) {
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

fn draw_laser_trail(pixmap: &mut Pixmap, page_index: usize, trail: &[LaserTrailPoint], xf: &PageTransform) {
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

fn draw_lasso_polygon(pixmap: &mut Pixmap, poly: &[PagePoint], xf: &PageTransform) {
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

fn draw_selection_box(pixmap: &mut Pixmap, sb: [f32; 4], xf: &PageTransform) {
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

fn draw_ruler(pixmap: &mut Pixmap, ruler: &RulerState, xf: &PageTransform) {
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

fn draw_overlay_cursor(pixmap: &mut Pixmap, cur: &OverlayCursor, dpi_scale: f32) {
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

#[allow(dead_code)]
fn _keep_placed_used(_: PlacedPage) {}

#[cfg(test)]
mod tests {
    use super::*;
    use minote_core::{PaperColor, PaperSize, PaperTemplate};

    #[test]
    fn static_page_cache_reuses_page_across_scrolls() {
        let doc = NoteDocument::new_notebook(
            "PerfTest".into(),
            PaperSize::A4Landscape,
            PaperTemplate::Grid,
            PaperColor::PureWhite,
            ColorRgba::CRIMSON,
            None,
        );
        let mut viewport = ViewportEngine::default();
        viewport.set_viewport_size(&doc.pages, 900.0, 620.0);
        let mut tile_cache = LruTileCache::new(8 * 1024 * 1024);
        let mut page_cache = StaticPageCache::new(8);
        let mut out_rgba = Vec::new();
        let lasso = LassoState::default();
        let ruler = RulerState::default();

        let mut input = CanvasRenderInput {
            doc: &doc,
            doc_key: "doc-1",
            viewport: &viewport,
            tile_cache: &mut tile_cache,
            live_stroke: None,
            laser_trail: &[],
            lasso: &lasso,
            ruler: &ruler,
            search_hits: &[],
            cursor: None,
            canvas_bg: ColorRgba::rgb(20, 20, 22),
            dpi_scale: 1.0,
            pdf_epoch: 0,
            live_shape: None,
        };
        let (w1, h1) = render_canvas_cached_into(&mut input, &mut page_cache, &mut out_rgba, true);
        assert_eq!((w1, h1), (900, 620));
        assert_eq!(page_cache.entries.len(), 1);

        // Simulate scrolling without changing zoom or page contents -> cache stays 1 entry & hits!
        viewport.scroll_by(&doc.pages, 0.0, 40.0);
        let mut input2 = CanvasRenderInput {
            doc: &doc,
            doc_key: "doc-1",
            viewport: &viewport,
            tile_cache: &mut tile_cache,
            live_stroke: None,
            laser_trail: &[],
            lasso: &lasso,
            ruler: &ruler,
            search_hits: &[],
            cursor: None,
            canvas_bg: ColorRgba::rgb(20, 20, 22),
            dpi_scale: 1.0,
            pdf_epoch: 0,
            live_shape: None,
        };
        let (w2, h2) = render_canvas_cached_into(&mut input2, &mut page_cache, &mut out_rgba, true);
        assert_eq!((w2, h2), (900, 620));
        assert_eq!(page_cache.entries.len(), 1);

        // Appending a new stroke updates the cached page surface incrementally (still 1 cache entry)
        let mut doc2 = doc;
        doc2.pages[0].strokes.push(Stroke::new(
            minote_core::StrokeId::new(),
            ToolKind::FountainPen,
            ColorRgba::CRIMSON,
            3.0,
            vec![
                minote_engine::StrokePoint {
                    x: 40.0,
                    y: 40.0,
                    pressure: 0.7,
                    tilt_x: 0.0,
                    tilt_y: 0.0,
                    dt_ms: 0,
                },
                minote_engine::StrokePoint {
                    x: 120.0,
                    y: 90.0,
                    pressure: 0.8,
                    tilt_x: 0.0,
                    tilt_y: 0.0,
                    dt_ms: 16,
                },
            ],
        ));
        let mut input3 = CanvasRenderInput {
            doc: &doc2,
            doc_key: "doc-1",
            viewport: &viewport,
            tile_cache: &mut tile_cache,
            live_stroke: None,
            laser_trail: &[],
            lasso: &lasso,
            ruler: &ruler,
            search_hits: &[],
            cursor: None,
            canvas_bg: ColorRgba::rgb(20, 20, 22),
            dpi_scale: 1.0,
            pdf_epoch: 0,
            live_shape: None,
        };
        let (w3, h3) = render_canvas_cached_into(&mut input3, &mut page_cache, &mut out_rgba, true);
        assert_eq!((w3, h3), (900, 620));
        assert_eq!(page_cache.entries.len(), 1);
    }
}
