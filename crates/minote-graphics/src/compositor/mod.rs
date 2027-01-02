mod backend;
mod export_raster;
mod pdf_backdrop;
mod thumbnail;

#[cfg(test)]
mod tests;

use std::collections::{HashMap, HashSet};

use tiny_skia::{BlendMode, Color, Paint, Pixmap, PixmapPaint, Rect, Transform};

use minote_core::{ColorRgba, PageTransform, ScreenPoint, StrokeId, ToolKind};
use minote_engine::{
    LaserTrailPoint, LassoState, LiveStrokeState, NoteDocument, Page, PageBackground, PageLayoutMode,
    PlacedPage, RulerState, ShapeObject, ViewportEngine,
};
use minote_pdf::SearchHit;
use crate::tile_cache::LruTileCache;

use crate::cache::{CachedPageEntry, PageCacheKey, StaticPageCache, compute_base_content_hash, stroke_sig};
use crate::draw::{
    draw_laser_trail, draw_lasso_polygon, draw_live_stroke, draw_overlay_cursor, draw_page_objects,
    draw_page_tapes, draw_ruler, draw_selection_box, draw_shape_object, draw_strokes_layered,
    draw_vector_stroke,
};
use crate::paper::draw_infinite_paper_pattern;

pub use backend::{CompositorBackend, CompositorKind, CpuTinySkiaBackend};
pub use export_raster::{PageExportOptions, render_page_for_export, unpremultiply_rgba_in_place};
use pdf_backdrop::draw_page_background_and_pdf;
pub use thumbnail::{
    compute_tight_thumbnail_size, render_cover_thumbnail, render_cover_thumbnail_with_assets,
    render_thumbnail, render_thumbnail_with_assets, render_tight_thumbnail_with_assets,
    render_viewport_cover_thumbnail, render_viewport_cover_thumbnail_with_assets,
    try_render_cover_thumbnail_with_assets,
};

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
    /// Optional per-PDF-page epochs so finishing one PDF page doesn't invalidate unrelated cached pages.
    pub page_pdf_epochs: Option<&'a HashMap<u32, u64>>,
    /// In-progress drag-to-size shape preview (page index + shape).
    pub live_shape: Option<(usize, ShapeObject)>,
    /// Active text object currently edited by Flutter inline overlay (skip raster draw).
    pub editing_text_id: Option<minote_core::ObjectId>,
    /// Optional document `assets` directory for SVG/SVGZ and raster images.
    pub assets_dir: Option<&'a std::path::Path>,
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

/// High-FPS cached compositor reusing both the frame `Pixmap` and static page surfaces.
/// Set `unpremultiply_out = true` when handing pixels directly to Flutter `ui.decodeImageFromPixels`.
pub fn render_canvas_cached_into(
    input: &mut CanvasRenderInput<'_>,
    page_cache: &mut StaticPageCache,
    out_rgba: &mut Vec<u8>,
    unpremultiply_out: bool,
) -> (u32, u32) {
    let (w, h, _, _) = render_canvas_cached_with_overscan_into(
        input,
        page_cache,
        out_rgba,
        unpremultiply_out,
        (0.0, 0.0),
    );
    (w, h)
}

/// Renders the cached 6-layer scene with optional `(overscan_x, overscan_y)` logical pixel padding
/// around the viewport so GPU pan/scroll stays seamless without edge flicker while frames arrive.
/// Returns `(width_px, height_px, used_overscan_x_logical, used_overscan_y_logical)`.
pub fn render_canvas_cached_with_overscan_into(
    input: &mut CanvasRenderInput<'_>,
    page_cache: &mut StaticPageCache,
    out_rgba: &mut Vec<u8>,
    unpremultiply_out: bool,
    overscan_logical: (f32, f32),
) -> (u32, u32, f32, f32) {
    let dpr = input.dpi_scale.max(0.5);
    let base_w = (input.viewport.viewport_w * input.dpi_scale)
        .round()
        .clamp(16.0, 4096.0) as u32;
    let base_h = (input.viewport.viewport_h * input.dpi_scale)
        .round()
        .clamp(16.0, 4096.0) as u32;
    let req_ox_px = (overscan_logical.0.max(0.0) * dpr).round() as u32;
    let req_oy_px = (overscan_logical.1.max(0.0) * dpr).round() as u32;
    let ox_pad_px = req_ox_px.min(4096_u32.saturating_sub(base_w) / 2);
    let oy_pad_px = req_oy_px.min(4096_u32.saturating_sub(base_h) / 2);
    let w = base_w + ox_pad_px * 2;
    let h = base_h + oy_pad_px * 2;
    let used_ox_logical = ox_pad_px as f32 / dpr;
    let used_oy_logical = oy_pad_px as f32 / dpr;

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
        xf.origin_x = xf.origin_x * input.dpi_scale + ox_pad_px as f32;
        xf.origin_y = xf.origin_y * input.dpi_scale + oy_pad_px as f32;
        xf.scale *= input.dpi_scale;

        let (dw, dh) = xf.displayed_size_px();
        let ox_i = xf.origin_x.round() as i32;
        let oy_i = xf.origin_y.round() as i32;

        if input.viewport.layout == PageLayoutMode::Infinite {
            render_infinite_board_page(
                &mut pixmap,
                page,
                &xf,
                input.lasso,
                input.editing_text_id,
                input.assets_dir,
                w,
                h,
            );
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
            // Avoid caching huge zoomed page surfaces (> 2560px) to prevent 64MB cache thrashing;
            // render only the viewport-clipped visible rectangle directly instead.
            const MAX_CACHED_PAGE_DIM: u32 = 2560;
            let pw_px = (dw.ceil() as u32).clamp(1, 4096);
            let ph_px = (dh.ceil() as u32).clamp(1, 4096);
            if pw_px > MAX_CACHED_PAGE_DIM || ph_px > MAX_CACHED_PAGE_DIM {
                let vis_x0 = ox_i.max(0);
                let vis_y0 = oy_i.max(0);
                let vis_x1 = ox_i.saturating_add(pw_px as i32).min(w as i32);
                let vis_y1 = oy_i.saturating_add(ph_px as i32).min(h as i32);
                let vis_w = (vis_x1 - vis_x0).max(0) as u32;
                let vis_h = (vis_y1 - vis_y0).max(0) as u32;
                if vis_w > 0 && vis_h > 0 {
                    let mut sub_pm = match page_cache.clipped_scratch.take() {
                        Some(mut pm) if pm.width() == vis_w && pm.height() == vis_h => {
                            pm.fill(Color::TRANSPARENT);
                            pm
                        }
                        _ => Pixmap::new(vis_w, vis_h)
                            .unwrap_or_else(|| Pixmap::new(16, 16).expect("clipped pixmap")),
                    };
                    let mut clipped_xf = xf;
                    clipped_xf.origin_x = xf.origin_x - vis_x0 as f32;
                    clipped_xf.origin_y = xf.origin_y - vis_y0 as f32;
                    let _ = draw_page_background_and_pdf(
                        &mut sub_pm,
                        page,
                        &clipped_xf,
                        input.doc_key,
                        reading_preset,
                        input.tile_cache,
                        input.search_hits,
                        true,
                    );
                    draw_page_objects(
                        &mut sub_pm,
                        page,
                        &clipped_xf,
                        input.lasso,
                        input.editing_text_id,
                        input.assets_dir,
                    );
                    let visible_strokes = if page.strokes.is_empty() {
                        None
                    } else {
                        let tl = clipped_xf.screen_to_page(ScreenPoint { x: 0.0, y: 0.0 });
                        let br = clipped_xf.screen_to_page(ScreenPoint {
                            x: vis_w as f32,
                            y: vis_h as f32,
                        });
                        let pad = 48.0 / clipped_xf.scale.max(0.05);
                        let min_x = tl.x.min(br.x) - pad;
                        let min_y = tl.y.min(br.y) - pad;
                        let max_x = tl.x.max(br.x) + pad;
                        let max_y = tl.y.max(br.y) + pad;
                        Some(
                            page.spatial_index
                                .query_rect(min_x, min_y, max_x, max_y)
                                .into_iter()
                                .collect::<HashSet<StrokeId>>(),
                        )
                    };
                    draw_strokes_layered(
                        &mut sub_pm,
                        &page.strokes,
                        &clipped_xf,
                        &input.lasso.selected_strokes,
                        visible_strokes.as_ref(),
                    );
                    let paint = PixmapPaint {
                        opacity: 1.0,
                        blend_mode: BlendMode::SourceOver,
                        quality: tiny_skia::FilterQuality::Nearest,
                    };
                    pixmap.draw_pixmap(
                        vis_x0,
                        vis_y0,
                        sub_pm.as_ref(),
                        &paint,
                        Transform::identity(),
                        None,
                    );
                    page_cache.clipped_scratch = Some(sub_pm);
                }
            } else {
                let page_pdf_epoch = match &page.background {
                    PageBackground::PdfPage { pdf_page_index, .. } => input
                        .page_pdf_epochs
                        .and_then(|m| m.get(pdf_page_index).copied())
                        .unwrap_or(input.pdf_epoch),
                    PageBackground::Paper { .. } => 0,
                };
                let key = PageCacheKey {
                    page_id: page.id.0.as_u128(),
                    scale_milli: (xf.scale * 1000.0).round() as u32,
                    rotation_deg: xf.rotation_deg,
                    reading_preset,
                    content_hash: compute_base_content_hash(
                        page,
                        input.lasso,
                        input.search_hits,
                        page_pdf_epoch,
                        input.editing_text_id,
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
                    let _ = draw_page_background_and_pdf(
                        &mut page_pm,
                        page,
                        &local_xf,
                        input.doc_key,
                        reading_preset,
                        input.tile_cache,
                        input.search_hits,
                        true,
                    );
                    draw_page_objects(
                        &mut page_pm,
                        page,
                        &local_xf,
                        input.lasso,
                        input.editing_text_id,
                        input.assets_dir,
                    );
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
        }

        // Dynamic Layers 5 & 6 (Study Tapes Overlay, Live Ink, Laser, Lasso, Ruler)
        // Tapes render above the cached static page so tap-to-reveal stays instantaneous.
        draw_page_tapes(&mut pixmap, page, &xf);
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
            draw_selection_box(
                &mut pixmap,
                sb,
                input.lasso.preview_box,
                input.lasso.rotate_side,
                w as f32,
                h as f32,
                input.dpi_scale,
                &xf,
            );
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
    if unpremultiply_out {
        unpremultiply_rgba_in_place(out_rgba);
    }
    page_cache.frame_pixmap = Some(pixmap);
    (w, h, used_ox_logical, used_oy_logical)
}

#[allow(clippy::too_many_arguments)]
pub(super) fn render_infinite_board_page(
    pixmap: &mut Pixmap,
    page: &Page,
    xf: &PageTransform,
    lasso: &LassoState,
    editing_text_id: Option<minote_core::ObjectId>,
    assets_dir: Option<&std::path::Path>,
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

    draw_page_objects(pixmap, page, xf, lasso, editing_text_id, assets_dir);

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

#[allow(dead_code)]
fn _keep_placed_used(_: PlacedPage) {}
