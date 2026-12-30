use tiny_skia::{BlendMode, Color, Paint, Pixmap, PixmapPaint, Rect, Transform};

use minote_core::{ColorRgba, PagePoint, PageTransform};
use minote_engine::{
    Page, PageBackground,
    viewport::{TILE_SIZE_PX, TILE_THRESHOLD_PX, pdf_backdrop_scale},
};
use minote_pdf::{SearchHit, Tile};
use crate::tile_cache::{CachedTileKey, LruTileCache, TileEntry};

use crate::paper::draw_paper_pattern;
use crate::text_draw::draw_text_block;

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
pub(super) fn draw_page_background_and_pdf(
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
