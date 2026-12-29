use tiny_skia::{BlendMode, Color, Pixmap, PixmapPaint, Transform};

use minote_core::PageTransform;
use minote_engine::{LassoState, Page, PageBackground};

use crate::draw::{draw_page_objects, draw_page_tapes, draw_strokes_layered};
use crate::paper::{draw_infinite_paper_pattern, draw_paper_pattern};

/// Converts premultiplied RGBA8 pixels to straight RGBA8 in place using fixed-point integer math.
pub fn unpremultiply_rgba_in_place(rgba: &mut [u8]) {
    for px in rgba.as_chunks_mut::<4>().0 {
        let a = px[3];
        if a == 0 || a == 255 {
            continue;
        }
        let a_u32 = u32::from(a);
        let half = a_u32 >> 1;
        px[0] = ((u32::from(px[0]) * 255 + half) / a_u32).min(255) as u8;
        px[1] = ((u32::from(px[1]) * 255 + half) / a_u32).min(255) as u8;
        px[2] = ((u32::from(px[2]) * 255 + half) / a_u32).min(255) as u8;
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
    let Some(mut pixmap) = Pixmap::new(w_px, h_px) else {
        log::error!("render_page_for_export: failed to allocate pixmap {w_px}x{h_px}");
        return (0, 0, Vec::new());
    };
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
    draw_page_tapes(&mut pixmap, page, &xf);

    let mut rgba = pixmap.take();
    unpremultiply_rgba_in_place(&mut rgba);
    (w_px, h_px, rgba)
}

#[cfg(test)]
mod tests {
    use super::unpremultiply_rgba_in_place;

    #[test]
    fn unpremultiply_handles_zero_full_and_half_alpha() {
        let mut buf = vec![
            10, 20, 30, 0, // a == 0: unchanged
            10, 128, 255, 255, // a == 255: unchanged
            64, 128, 200, 128, // a == 128: 64->128, 128->255, 200->clamped 255
        ];
        unpremultiply_rgba_in_place(&mut buf);
        assert_eq!(
            buf,
            vec![
                10, 20, 30, 0, //
                10, 128, 255, 255, //
                128, 255, 255, 128, //
            ]
        );
    }
}
