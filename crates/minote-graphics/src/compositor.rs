use std::collections::{HashMap, HashSet};

use tiny_skia::{BlendMode, Color, Paint, Pixmap, PixmapPaint, Rect, Transform};

use minote_core::{ColorRgba, PagePoint, PageTransform, ScreenPoint, StrokeId, ToolKind};
use minote_engine::{
    LaserTrailPoint, LassoState, LiveStrokeState, NoteDocument, Page, PageBackground, PageLayoutMode,
    PlacedPage, RulerState, ShapeObject, ViewportEngine,
    viewport::{TILE_SIZE_PX, TILE_THRESHOLD_PX, pdf_backdrop_scale},
};
use minote_pdf::{SearchHit, Tile};
use minote_storage::{CachedTileKey, LruTileCache, TileEntry};

use crate::cache::{CachedPageEntry, PageCacheKey, StaticPageCache, compute_base_content_hash, stroke_sig};
use crate::draw::{
    draw_laser_trail, draw_lasso_polygon, draw_live_stroke, draw_overlay_cursor, draw_page_objects,
    draw_ruler, draw_selection_box, draw_shape_object, draw_strokes_layered, draw_vector_stroke,
};
use crate::paper::{draw_infinite_paper_pattern, draw_paper_pattern};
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

fn unpremultiply_rgba_in_place(rgba: &mut [u8]) {
    for px in rgba.as_chunks_mut::<4>().0 {
        let a = px[3];
        if a == 255 || a == 0 {
            continue;
        }
        let inv = 255.0 / f32::from(a);
        px[0] = (f32::from(px[0]) * inv).round().clamp(0.0, 255.0) as u8;
        px[1] = (f32::from(px[1]) * inv).round().clamp(0.0, 255.0) as u8;
        px[2] = (f32::from(px[2]) * inv).round().clamp(0.0, 255.0) as u8;
    }
}

/// Options for rendering a single page cleanly to an export image (straight RGBA8).
pub struct PageExportOptions<'a> {
    /// Target pixels per page point (e.g. `dpi / 72.0`). Clamped automatically if oversized.
    pub scale: f32,
    /// Optional crop rectangle `[min_x, min_y, max_x, max_y]` in page/world points (for infinite whiteboards).
    pub crop_bounds_pt: Option<[f32; 4]>,
    /// Optional freshly-rendered premultiplied RGBA8 PDF backdrop `(width, height, rgba_premul)`.
    pub pdf_backdrop: Option<(u32, u32, &'a [u8])>,
    /// Optional document `assets` directory for embedded SVG/SVGZ and raster images.
    pub assets_dir: Option<&'a std::path::Path>,
    /// Max pixel dimension per edge to guard against OOM on very large pages.
    pub max_edge_px: u32,
    /// Whether to draw the paper background pattern (ruled/grid/dots) on Paper pages.
    pub include_paper_pattern: bool,
}

/// Renders a single page cleanly for image export (straight RGBA8):
/// includes paper/PDF background, images, shapes, texts, tapes, and strokes;
/// excludes UI overlays, laser trail, lasso, ruler, cursor, and search highlights.
pub fn render_page_for_export(page: &Page, opts: PageExportOptions<'_>) -> (u32, u32, Vec<u8>) {
    let rotation_deg = match page.background {
        PageBackground::PdfPage { rotation_deg, .. } => rotation_deg,
        _ => 0,
    };
    let (origin_pt_x, origin_pt_y, logical_w_pt, logical_h_pt) =
        if let Some([x0, y0, x1, y1]) = opts.crop_bounds_pt {
            let min_x = x0.min(x1);
            let min_y = y0.min(y1);
            let w = (x1 - x0).abs().max(16.0);
            let h = (y1 - y0).abs().max(16.0);
            (min_x, min_y, w, h)
        } else {
            let (w, h) = if rotation_deg % 180 == 90 {
                (page.height_pt, page.width_pt)
            } else {
                (page.width_pt, page.height_pt)
            };
            (0.0, 0.0, w.max(16.0), h.max(16.0))
        };

    let max_edge = opts.max_edge_px.clamp(256, 8192) as f32;
    let raw_scale = opts.scale.clamp(0.25, 8.0);
    let max_pt = logical_w_pt.max(logical_h_pt).max(1.0);
    let scale = if max_pt * raw_scale > max_edge {
        (max_edge / max_pt).max(0.25)
    } else {
        raw_scale
    };

    let w_px = (logical_w_pt * scale).round().clamp(16.0, max_edge) as u32;
    let h_px = (logical_h_pt * scale).round().clamp(16.0, max_edge) as u32;
    let mut pixmap = Pixmap::new(w_px, h_px).expect("export pixmap");
    let xf = PageTransform {
        origin_x: -origin_pt_x * scale,
        origin_y: -origin_pt_y * scale,
        scale,
        width_pt: page.width_pt,
        height_pt: page.height_pt,
        rotation_deg,
    };

    match &page.background {
        PageBackground::Paper {
            template,
            color,
            spacing_pt,
        } => {
            let bg = color.background_rgba();
            pixmap.fill(Color::from_rgba8(bg.r, bg.g, bg.b, 255));
            if opts.include_paper_pattern {
                if opts.crop_bounds_pt.is_some() {
                    draw_infinite_paper_pattern(
                        &mut pixmap,
                        *template,
                        *color,
                        *spacing_pt,
                        &xf,
                        w_px,
                        h_px,
                    );
                } else {
                    draw_paper_pattern(&mut pixmap, *template, *color, *spacing_pt, &xf);
                }
            }
        }
        PageBackground::PdfPage { .. } => {
            pixmap.fill(Color::WHITE);
            if let Some((bw, bh, rgba_premul)) = opts.pdf_backdrop
                && bw > 0
                && bh > 0
                && rgba_premul.len() == (bw as usize) * (bh as usize) * 4
                && let Some(tile_pm) = tiny_skia::PixmapRef::from_bytes(rgba_premul, bw, bh)
            {
                let (dw, dh) = xf.displayed_size_px();
                let sx = dw / bw as f32;
                let sy = dh / bh as f32;
                let exact = bw == w_px && bh == h_px;
                let paint = PixmapPaint {
                    opacity: 1.0,
                    blend_mode: BlendMode::SourceOver,
                    quality: if exact {
                        tiny_skia::FilterQuality::Nearest
                    } else {
                        tiny_skia::FilterQuality::Bicubic
                    },
                };
                if exact {
                    pixmap.draw_pixmap(0, 0, tile_pm, &paint, Transform::identity(), None);
                } else {
                    pixmap.draw_pixmap(
                        0,
                        0,
                        tile_pm,
                        &paint,
                        Transform::from_scale(sx, sy),
                        None,
                    );
                }
            }
        }
    }

    draw_page_objects(
        &mut pixmap,
        page,
        &xf,
        &LassoState::default(),
        None,
        opts.assets_dir,
    );
    draw_strokes_layered(&mut pixmap, &page.strokes, &xf, &[], None);

    let mut rgba = pixmap.take();
    unpremultiply_rgba_in_place(&mut rgba);
    (w_px, h_px, rgba)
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

    let mut pixmap = Pixmap::new(tw, th).expect("viewport thumb pixmap");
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
    let mut pixmap = Pixmap::new(tw, th).expect("thumb pixmap");
    let sx = (tw as f32 - pad_px) / page.width_pt.max(100.0);
    let sy = (th as f32 - pad_px) / page.height_pt.max(100.0);
    let scale = if cover_fit { sx.max(sy) } else { sx.min(sy) };
    let dw = page.width_pt * scale;
    let dh = page.height_pt * scale;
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
        rotation_deg: match page.background {
            PageBackground::PdfPage { rotation_deg, .. } => rotation_deg,
            _ => 0,
        },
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

#[allow(clippy::too_many_arguments)]
fn render_infinite_board_page(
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

fn draw_cached_backdrop_entry(
    pixmap: &mut Pixmap,
    xf: &PageTransform,
    dw: f32,
    dh: f32,
    pw_px: u32,
    ph_px: u32,
    entry: &TileEntry,
) -> bool {
    let Some(tile_pm) =
        tiny_skia::PixmapRef::from_bytes(&entry.rgba_premul, entry.width, entry.height)
    else {
        return false;
    };
    let exact_px = entry.width == pw_px && entry.height == ph_px;
    let near_1to1 = entry.width.abs_diff(pw_px) <= 1 && entry.height.abs_diff(ph_px) <= 1;
    let paint = PixmapPaint {
        opacity: 1.0,
        blend_mode: BlendMode::SourceOver,
        quality: if exact_px || near_1to1 {
            tiny_skia::FilterQuality::Nearest
        } else {
            tiny_skia::FilterQuality::Bicubic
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
            Transform::from_translate(xf.origin_x.round(), xf.origin_y.round()).pre_scale(sx, sy),
            None,
        );
    }
    true
}

#[allow(clippy::too_many_arguments)]
fn draw_page_background_and_pdf(
    pixmap: &mut Pixmap,
    page: &Page,
    xf: &PageTransform,
    doc_key: &str,
    reading_preset: u8,
    tile_cache: &mut LruTileCache,
    search_hits: &[SearchHit],
    show_pending_label: bool,
) -> bool {
    let (dw, dh) = xf.displayed_size_px();
    let Some(page_rect) = Rect::from_xywh(xf.origin_x, xf.origin_y, dw.max(1.0), dh.max(1.0)) else {
        return false;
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
            true
        }
        PageBackground::PdfPage { pdf_page_index, .. } => {
            let mut p = Paint::default();
            p.set_color(Color::WHITE);
            pixmap.fill_rect(page_rect, &p, Transform::identity(), None);

            // Find best cached backdrop or tile for this PDF page
            let target_quant = (xf.scale * 100.0).round() as u32;
            let backdrop_scale = pdf_backdrop_scale(page.width_pt, page.height_pt, xf.scale);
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
                    && draw_cached_backdrop_entry(pixmap, xf, dw, dh, pw_px, ph_px, entry)
                {
                    drew_backdrop = true;
                    break;
                }
            }
            if !drew_backdrop
                && let Some(entry) = tile_cache.get_nearest_backdrop(
                    doc_key,
                    *pdf_page_index,
                    target_quant,
                    reading_preset,
                    0,
                )
            {
                drew_backdrop =
                    draw_cached_backdrop_entry(pixmap, xf, dw, dh, pw_px, ph_px, entry);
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
                        let tile_x0 = ox_i + tx as i32;
                        let tile_y0 = oy_i + ty as i32;
                        let tile_x1 = tile_x0 + tw as i32;
                        let tile_y1 = tile_y0 + th as i32;
                        if tile_x1 <= 0
                            || tile_y1 <= 0
                            || tile_x0 >= pixmap.width() as i32
                            || tile_y0 >= pixmap.height() as i32
                        {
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
            if !drew_backdrop && show_pending_label {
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
            drew_backdrop
        }
    }
}

#[allow(dead_code)]
fn _keep_placed_used(_: PlacedPage) {}

#[cfg(test)]
mod tests {
    use super::*;
    use minote_core::{PaperColor, PaperSize, PaperTemplate};
    use minote_engine::{Stroke, StrokePoint};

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
            page_pdf_epochs: None,
            live_shape: None,
            editing_text_id: None,
            assets_dir: None,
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
            page_pdf_epochs: None,
            live_shape: None,
            editing_text_id: None,
            assets_dir: None,
        };
        let (w2, h2) = render_canvas_cached_into(&mut input2, &mut page_cache, &mut out_rgba, true);
        assert_eq!((w2, h2), (900, 620));
        assert_eq!(page_cache.entries.len(), 1);

        // Appending a new stroke updates the cached page surface incrementally (still 1 cache entry)
        let mut doc2 = doc;
        doc2.pages[0].strokes.push(Stroke::new(
            StrokeId::new(),
            ToolKind::FountainPen,
            ColorRgba::CRIMSON,
            3.0,
            vec![
                StrokePoint {
                    x: 40.0,
                    y: 40.0,
                    pressure: 0.7,
                    tilt_x: 0.0,
                    tilt_y: 0.0,
                    dt_ms: 0,
                },
                StrokePoint {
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
            page_pdf_epochs: None,
            live_shape: None,
            editing_text_id: None,
            assets_dir: None,
        };
        let (w3, h3) = render_canvas_cached_into(&mut input3, &mut page_cache, &mut out_rgba, true);
        assert_eq!((w3, h3), (900, 620));
        assert_eq!(page_cache.entries.len(), 1);
    }

    #[test]
    fn viewport_cover_thumbnail_captures_current_pan_and_zoom() {
        let mut doc = NoteDocument::new_whiteboard("Test Board".to_string(), None);
        let mut viewport = ViewportEngine::default();
        viewport.layout = PageLayoutMode::Infinite;
        viewport.viewport_w = 800.0;
        viewport.viewport_h = 600.0;
        viewport.zoom = 2.0;
        viewport.scroll_x = 1200.0;
        viewport.scroll_y = 900.0;
        let scale = viewport.zoom * minote_core::PT_TO_PX_AT_100;
        let center_pt_x = (1200.0 + 400.0) / scale;
        let center_pt_y = (900.0 + 300.0) / scale;

        doc.pages[0].strokes.push(Stroke::new(
            StrokeId::new(),
            ToolKind::FountainPen,
            ColorRgba::CRIMSON,
            10.0,
            vec![
                StrokePoint {
                    x: center_pt_x - 20.0,
                    y: center_pt_y,
                    pressure: 0.9,
                    tilt_x: 0.0,
                    tilt_y: 0.0,
                    dt_ms: 0,
                },
                StrokePoint {
                    x: center_pt_x + 20.0,
                    y: center_pt_y,
                    pressure: 0.9,
                    tilt_x: 0.0,
                    tilt_y: 0.0,
                    dt_ms: 16,
                },
            ],
        ));
        doc.pages[0].rebuild_spatial_index();
        let _ = viewport.visible_pages(&doc.pages);

        let mut tile_cache = LruTileCache::new(16 * 1024 * 1024);
        let rgba = render_viewport_cover_thumbnail(
            &doc,
            &viewport,
            &mut tile_cache,
            ColorRgba::rgb(20, 20, 22),
            240,
            320,
        );
        assert_eq!(rgba.len(), 240 * 320 * 4);
        let center_idx = (160 * 240 + 120) * 4;
        assert!(
            i16::from(rgba[center_idx]) > i16::from(rgba[center_idx + 1]) + 40,
            "expected crimson stroke pixel at thumbnail center, got {:?}",
            &rgba[center_idx..center_idx + 4]
        );
    }

    #[test]
    fn try_render_cover_thumbnail_returns_none_when_pdf_backdrop_missing() {
        let pdf_page = Page::new_pdf(0, 595.0, 842.0);
        let mut tile_cache = LruTileCache::new(8 * 1024 * 1024);
        assert!(
            try_render_cover_thumbnail_with_assets(
                &pdf_page,
                "missing-doc",
                &mut tile_cache,
                0,
                240,
                320,
                None,
            )
            .is_none()
        );
    }

    #[test]
    fn per_page_pdf_epoch_keeps_other_cached_pages_and_deep_zoom_uses_clipped_scratch() {
        let mut doc = NoteDocument::new_whiteboard("PDF Multi".to_string(), None);
        doc.pages = vec![Page::new_pdf(0, 595.0, 842.0), Page::new_pdf(1, 595.0, 842.0)];
        let mut viewport = ViewportEngine::default();
        viewport.set_viewport_size(&doc.pages, 900.0, 1400.0);
        let mut tile_cache = LruTileCache::new(8 * 1024 * 1024);
        let mut page_cache = StaticPageCache::new(8);
        let mut out_rgba = Vec::new();
        let lasso = LassoState::default();
        let ruler = RulerState::default();
        let mut page_epochs = HashMap::new();
        page_epochs.insert(0, 1);
        page_epochs.insert(1, 1);

        let mut input = CanvasRenderInput {
            doc: &doc,
            doc_key: "doc-pdf",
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
            page_pdf_epochs: Some(&page_epochs),
            live_shape: None,
            editing_text_id: None,
            assets_dir: None,
        };
        render_canvas_cached_into(&mut input, &mut page_cache, &mut out_rgba, true);
        assert_eq!(page_cache.entries.len(), 2);

        // Bumping only page 1 epoch leaves page 0's cached surface intact (2 -> 3 entries: page 0 + old/new page 1).
        page_epochs.insert(1, 2);
        let mut input2 = CanvasRenderInput {
            doc: &doc,
            doc_key: "doc-pdf",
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
            page_pdf_epochs: Some(&page_epochs),
            live_shape: None,
            editing_text_id: None,
            assets_dir: None,
        };
        render_canvas_cached_into(&mut input2, &mut page_cache, &mut out_rgba, true);
        assert_eq!(page_cache.entries.len(), 3);

        // Deep zoom (> 2560px) renders via viewport-clipped scratch without adding a huge cache entry.
        viewport.zoom_at_screen_point(&doc.pages, 4.0, ScreenPoint { x: 450.0, y: 400.0 });
        let before_deep = page_cache.entries.len();
        let mut input_deep = CanvasRenderInput {
            doc: &doc,
            doc_key: "doc-pdf",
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
            page_pdf_epochs: Some(&page_epochs),
            live_shape: None,
            editing_text_id: None,
            assets_dir: None,
        };
        render_canvas_cached_into(&mut input_deep, &mut page_cache, &mut out_rgba, true);
        assert_eq!(page_cache.entries.len(), before_deep);
        assert!(page_cache.clipped_scratch.is_some());

        let (ow, oh, ox_l, oy_l) = render_canvas_cached_with_overscan_into(
            &mut input_deep,
            &mut page_cache,
            &mut out_rgba,
            true,
            (96.0, 200.0),
        );
        assert_eq!((ow, oh), (900 + 192, 1400 + 400));
        assert!((ox_l - 96.0).abs() < 1e-4);
        assert!((oy_l - 200.0).abs() < 1e-4);
    }

    #[test]
    fn render_page_for_export_supports_crop_and_clamps_max_edge() {
        let mut page = Page::new_paper(
            PaperSize::A4Portrait,
            PaperTemplate::Grid,
            PaperColor::PureWhite,
        );
        page.strokes.push(Stroke::new(
            StrokeId::new(),
            ToolKind::BallpointPen,
            ColorRgba::CRIMSON,
            8.0,
            vec![
                StrokePoint {
                    x: 100.0,
                    y: 120.0,
                    pressure: 1.0,
                    tilt_x: 0.0,
                    tilt_y: 0.0,
                    dt_ms: 0,
                },
                StrokePoint {
                    x: 200.0,
                    y: 120.0,
                    pressure: 1.0,
                    tilt_x: 0.0,
                    tilt_y: 0.0,
                    dt_ms: 16,
                },
            ],
        ));

        let (w, h, rgba) = render_page_for_export(
            &page,
            PageExportOptions {
                scale: 2.0,
                crop_bounds_pt: Some([80.0, 100.0, 220.0, 140.0]),
                pdf_backdrop: None,
                assets_dir: None,
                max_edge_px: 2048,
                include_paper_pattern: true,
            },
        );
        assert_eq!((w, h), (280, 80));
        assert_eq!(rgba.len(), (w * h * 4) as usize);
        let center_idx = (((h / 2) * w + (w / 2)) * 4) as usize;
        assert!(
            i16::from(rgba[center_idx]) > i16::from(rgba[center_idx + 1]) + 50,
            "expected crimson stroke at center of cropped export, got {:?}",
            &rgba[center_idx..center_idx + 4]
        );

        let (cw, ch, _) = render_page_for_export(
            &page,
            PageExportOptions {
                scale: 8.0,
                crop_bounds_pt: None,
                pdf_backdrop: None,
                assets_dir: None,
                max_edge_px: 512,
                include_paper_pattern: false,
            },
        );
        assert!(cw <= 512 && ch <= 512);
    }
}
