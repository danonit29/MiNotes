use tiny_skia::{Color, Pixmap};

use minote_core::{ColorRgba, PageTransform};
use minote_engine::{LassoState, NoteDocument, Page, PageBackground, PageLayoutMode, ViewportEngine};
use crate::tile_cache::LruTileCache;

use crate::draw::{draw_page_objects, draw_strokes_layered};

use super::pdf_backdrop::draw_page_background_and_pdf;
use super::render_infinite_board_page;

/// Computes tight pixel dimensions fitting a page's displayed aspect ratio inside `(max_w, max_h)`
/// with no padding or letterboxing, clamped to `24..=400`.
#[must_use]
pub fn compute_tight_thumbnail_size(
    width_pt: f32,
    height_pt: f32,
    rotation_deg: u16,
    max_w: u32,
    max_h: u32,
) -> (u32, u32) {
    let max_w = max_w.clamp(24, 400);
    let max_h = max_h.clamp(24, 400);
    let (disp_w_pt, disp_h_pt) =
        minote_core::displayed_dimensions_pt(width_pt, height_pt, rotation_deg % 360);
    let dw = disp_w_pt.max(1.0);
    let dh = disp_h_pt.max(1.0);
    let scale = (max_w as f32 / dw).min(max_h as f32 / dh);
    let tw = (dw * scale).round().clamp(24.0, max_w as f32) as u32;
    let th = (dh * scale).round().clamp(24.0, max_h as f32) as u32;
    (tw, th)
}

/// Renders a tight aspect-ratio-preserving page thumbnail (Premultiplied RGBA8) with no outer
/// padding or baked gray letterbox/pillarbox border. Returns `(rgba_premul, width, height)`.
pub fn render_tight_thumbnail_with_assets(
    page: &Page,
    doc_key: &str,
    tile_cache: &mut LruTileCache,
    reading_preset: u8,
    max_w: u32,
    max_h: u32,
    assets_dir: Option<&std::path::Path>,
) -> (Vec<u8>, u32, u32) {
    let rotation_deg = match page.background {
        PageBackground::PdfPage { rotation_deg, .. } => rotation_deg % 360,
        _ => 0,
    };
    let (tw, th) =
        compute_tight_thumbnail_size(page.width_pt, page.height_pt, rotation_deg, max_w, max_h);
    let Some(mut pixmap) = Pixmap::new(tw, th) else {
        log::error!("render_tight_thumbnail_with_assets: failed to allocate pixmap {tw}x{th}");
        return (Vec::new(), 0, 0);
    };
    let (disp_w_pt, disp_h_pt) =
        minote_core::displayed_dimensions_pt(page.width_pt, page.height_pt, rotation_deg);
    let sx = tw as f32 / disp_w_pt.max(1.0);
    let sy = th as f32 / disp_h_pt.max(1.0);
    // Cover the tight integer canvas edge-to-edge (sub-pixel difference only for normal ratios).
    let scale = sx.max(sy);
    let dw = disp_w_pt * scale;
    let dh = disp_h_pt * scale;
    let xf = PageTransform {
        origin_x: (tw as f32 - dw) * 0.5,
        origin_y: (th as f32 - dh) * 0.5,
        scale,
        width_pt: page.width_pt,
        height_pt: page.height_pt,
        rotation_deg,
    };
    pixmap.fill(Color::WHITE);
    let _ = draw_page_background_and_pdf(
        &mut pixmap,
        page,
        &xf,
        doc_key,
        reading_preset,
        tile_cache,
        &[],
        false,
    );
    draw_page_objects(&mut pixmap, page, &xf, &LassoState::default(), None, assets_dir);
    draw_strokes_layered(&mut pixmap, &page.strokes, &xf, &[], None);
    (pixmap.take(), tw, th)
}

/// Renders a crisp small page thumbnail (Premultiplied RGBA8) for the Editor page sidebar.
pub fn render_thumbnail(
    page: &Page,
    doc_key: &str,
    tile_cache: &mut LruTileCache,
    reading_preset: u8,
    thumb_w: u32,
    thumb_h: u32,
) -> Vec<u8> {
    render_thumbnail_with_assets(page, doc_key, tile_cache, reading_preset, thumb_w, thumb_h, None)
}

/// Renders a crisp small page thumbnail with embedded document image/SVG assets.
pub fn render_thumbnail_with_assets(
    page: &Page,
    doc_key: &str,
    tile_cache: &mut LruTileCache,
    reading_preset: u8,
    thumb_w: u32,
    thumb_h: u32,
    assets_dir: Option<&std::path::Path>,
) -> Vec<u8> {
    render_thumbnail_inner(
        page,
        doc_key,
        tile_cache,
        reading_preset,
        thumb_w,
        thumb_h,
        8.0,
        false,
        assets_dir,
    )
    .0
}

/// Renders a full-bleed cover thumbnail (no outer gray margins) for Library cards.
pub fn render_cover_thumbnail(
    page: &Page,
    doc_key: &str,
    tile_cache: &mut LruTileCache,
    reading_preset: u8,
    thumb_w: u32,
    thumb_h: u32,
) -> Vec<u8> {
    render_cover_thumbnail_with_assets(
        page,
        doc_key,
        tile_cache,
        reading_preset,
        thumb_w,
        thumb_h,
        None,
    )
}

/// Renders a full-bleed cover thumbnail with embedded document image/SVG assets.
pub fn render_cover_thumbnail_with_assets(
    page: &Page,
    doc_key: &str,
    tile_cache: &mut LruTileCache,
    reading_preset: u8,
    thumb_w: u32,
    thumb_h: u32,
    assets_dir: Option<&std::path::Path>,
) -> Vec<u8> {
    render_thumbnail_inner(
        page,
        doc_key,
        tile_cache,
        reading_preset,
        thumb_w,
        thumb_h,
        0.0,
        true,
        assets_dir,
    )
    .0
}

/// Renders a full-bleed cover thumbnail, returning `None` if a PDF page had no rendered backdrop yet.
pub fn try_render_cover_thumbnail_with_assets(
    page: &Page,
    doc_key: &str,
    tile_cache: &mut LruTileCache,
    reading_preset: u8,
    thumb_w: u32,
    thumb_h: u32,
    assets_dir: Option<&std::path::Path>,
) -> Option<Vec<u8>> {
    let (rgba, has_bg) = render_thumbnail_inner(
        page,
        doc_key,
        tile_cache,
        reading_preset,
        thumb_w,
        thumb_h,
        0.0,
        true,
        assets_dir,
    );
    has_bg.then_some(rgba)
}

/// Renders a Library cover thumbnail matching the user's exact current viewport pan and zoom.
pub fn render_viewport_cover_thumbnail(
    doc: &NoteDocument,
    viewport: &ViewportEngine,
    tile_cache: &mut LruTileCache,
    canvas_bg: ColorRgba,
    thumb_w: u32,
    thumb_h: u32,
) -> Vec<u8> {
    render_viewport_cover_thumbnail_with_assets(
        doc,
        viewport,
        tile_cache,
        canvas_bg,
        thumb_w,
        thumb_h,
        None,
    )
}

/// Renders a Library cover thumbnail matching the current viewport pan and zoom with image/SVG assets.
pub fn render_viewport_cover_thumbnail_with_assets(
    doc: &NoteDocument,
    viewport: &ViewportEngine,
    tile_cache: &mut LruTileCache,
    canvas_bg: ColorRgba,
    thumb_w: u32,
    thumb_h: u32,
    assets_dir: Option<&std::path::Path>,
) -> Vec<u8> {
    let placed = viewport.visible_pages(&doc.pages);
    if placed.is_empty() {
        return doc
            .pages
            .first()
            .map(|p| {
                render_cover_thumbnail_with_assets(
                    p,
                    &doc.id.as_str_hyphenated(),
                    tile_cache,
                    doc.reading_colors.preset as u8,
                    thumb_w,
                    thumb_h,
                    assets_dir,
                )
            })
            .unwrap_or_default();
    }

    let tw = thumb_w.clamp(32, 400);
    let th = thumb_h.clamp(32, 400);
    let vw = viewport.viewport_w.max(100.0);
    let vh = viewport.viewport_h.max(100.0);
    let ratio = (tw as f32 / vw).max(th as f32 / vh);

    let Some(mut pixmap) = Pixmap::new(tw, th) else {
        log::error!("render_viewport_thumbnail: failed to allocate pixmap {tw}x{th}");
        return Vec::new();
    };
    pixmap.fill(Color::from_rgba8(canvas_bg.r, canvas_bg.g, canvas_bg.b, 255));

    let doc_key = doc.id.as_str_hyphenated();
    let reading_preset = doc.reading_colors.preset as u8;
    let empty_lasso = LassoState::default();

    for p in &placed {
        let Some(page) = doc.pages.get(p.page_index) else {
            continue;
        };
        let mut xf = p.xform;
        xf.origin_x = (xf.origin_x - vw * 0.5) * ratio + tw as f32 * 0.5;
        xf.origin_y = (xf.origin_y - vh * 0.5) * ratio + th as f32 * 0.5;
        xf.scale *= ratio;

        if viewport.layout == PageLayoutMode::Infinite {
            render_infinite_board_page(
                &mut pixmap,
                page,
                &xf,
                &empty_lasso,
                None,
                assets_dir,
                tw,
                th,
            );
        } else {
            let _ = draw_page_background_and_pdf(
                &mut pixmap,
                page,
                &xf,
                &doc_key,
                reading_preset,
                tile_cache,
                &[],
                false,
            );
            draw_page_objects(&mut pixmap, page, &xf, &empty_lasso, None, assets_dir);
            draw_strokes_layered(&mut pixmap, &page.strokes, &xf, &[], None);
        }
    }

    pixmap.take()
}

#[allow(clippy::too_many_arguments)]
fn render_thumbnail_inner(
    page: &Page,
    doc_key: &str,
    tile_cache: &mut LruTileCache,
    reading_preset: u8,
    thumb_w: u32,
    thumb_h: u32,
    pad_px: f32,
    cover_fit: bool,
    assets_dir: Option<&std::path::Path>,
) -> (Vec<u8>, bool) {
    let tw = thumb_w.clamp(32, 400);
    let th = thumb_h.clamp(32, 400);
    let Some(mut pixmap) = Pixmap::new(tw, th) else {
        log::error!("render_thumbnail_inner: failed to allocate pixmap {tw}x{th}");
        return (Vec::new(), false);
    };
    let rotation_deg = match page.background {
        PageBackground::PdfPage { rotation_deg, .. } => rotation_deg % 360,
        _ => 0,
    };
    let (disp_w_pt, disp_h_pt) =
        minote_core::displayed_dimensions_pt(page.width_pt, page.height_pt, rotation_deg);
    let sx = (tw as f32 - pad_px) / disp_w_pt.max(100.0);
    let sy = (th as f32 - pad_px) / disp_h_pt.max(100.0);
    let scale = if cover_fit { sx.max(sy) } else { sx.min(sy) };
    let dw = disp_w_pt * scale;
    let dh = disp_h_pt * scale;
    let origin_x = if cover_fit && dw > tw as f32 {
        (tw as f32 - dw) * 0.25
    } else {
        (tw as f32 - dw) * 0.5
    };
    let origin_y = if cover_fit && dh > th as f32 {
        0.0
    } else {
        (th as f32 - dh) * 0.5
    };
    let xf = PageTransform {
        origin_x,
        origin_y,
        scale,
        width_pt: page.width_pt,
        height_pt: page.height_pt,
        rotation_deg,
    };
    pixmap.fill(Color::from_rgba8(245, 245, 248, 255));
    let has_bg = draw_page_background_and_pdf(
        &mut pixmap,
        page,
        &xf,
        doc_key,
        reading_preset,
        tile_cache,
        &[],
        false,
    );
    draw_page_objects(&mut pixmap, page, &xf, &LassoState::default(), None, assets_dir);
    draw_strokes_layered(&mut pixmap, &page.strokes, &xf, &[], None);
    (pixmap.take(), has_bg)
}
