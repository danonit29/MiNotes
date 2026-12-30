//! Generation and atomic disk caching of page-1 library cover thumbnails.

use std::fs;
use std::io::Cursor;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use image::{ExtendedColorType, ImageEncoder, codecs::png::PngEncoder};
use minote_core::{ColorRgba, ObjectId};
use minote_engine::{
    DocumentKind, NoteDocument, PageBackground, TextObject, ViewportEngine,
};
use minote_graphics::{
    CachedTileKey, LruTileCache, TileEntry, render_viewport_cover_thumbnail_with_assets,
    try_render_cover_thumbnail_with_assets,
};
use minote_pdf::{AutoPdfBackend, PdfBackend, PdfHandle, PdfSource, RenderRequest};
use minote_storage::MiNoteWorkspace;

use super::snapshot::unpremultiply_rgba_in_place;

const COVER_THUMB_W: u32 = 240;
const COVER_THUMB_H: u32 = 320;

/// Renders `doc` from the active viewport (or page 0 cover when `viewport_ctx` is `None`)
/// and atomically writes `cover_thumb_v2.png` into its document folder.
pub(crate) fn write_cover_thumbnail(
    ws: &MiNoteWorkspace,
    doc: &NoteDocument,
    tile_cache: &Arc<Mutex<LruTileCache>>,
    pdf_backend: &mut AutoPdfBackend,
    open_pdf_handle: Option<PdfHandle>,
    viewport_ctx: Option<(&ViewportEngine, ColorRgba)>,
) {
    let Some(first_page) = doc.pages.first() else {
        return;
    };
    let mut text_preview_doc;
    let doc_for_render = if doc.kind == DocumentKind::TextDocument && first_page.texts.is_empty() {
        let preview = doc.text_body.lines().take(8).collect::<Vec<_>>().join("\n");
        if !preview.is_empty() {
            text_preview_doc = doc.clone();
            if let Some(p0) = text_preview_doc.pages.first_mut() {
                p0.texts.push(TextObject {
                    id: ObjectId::new(),
                    rect_pt: [44.0, 48.0, first_page.width_pt - 44.0, first_page.height_pt - 48.0],
                    text: preview,
                    color: ColorRgba::rgb(28, 30, 36),
                    font_size_pt: 14.0,
                    bold: false,
                    ..Default::default()
                });
            }
            &text_preview_doc
        } else {
            doc
        }
    } else {
        doc
    };
    let doc_key = doc_for_render.id.as_str_hyphenated();
    let preset = doc_for_render.reading_colors.preset as u8;

    if let Some((vp, _)) = viewport_ctx {
        for placed in vp.visible_pages(&doc_for_render.pages) {
            if let Some(page) = doc_for_render.pages.get(placed.page_index)
                && let PageBackground::PdfPage {
                    pdf_page_index,
                    rotation_deg,
                } = page.background
            {
                ensure_pdf_backdrop_cached(
                    doc_for_render,
                    &doc_key,
                    pdf_page_index,
                    rotation_deg,
                    page.width_pt,
                    page.height_pt,
                    preset,
                    tile_cache,
                    pdf_backend,
                    open_pdf_handle,
                );
            }
        }
    } else if let Some(p0) = doc_for_render.pages.first()
        && let PageBackground::PdfPage {
            pdf_page_index,
            rotation_deg,
        } = p0.background
        && ensure_pdf_backdrop_cached(
            doc_for_render,
            &doc_key,
            pdf_page_index,
            rotation_deg,
            p0.width_pt,
            p0.height_pt,
            preset,
            tile_cache,
            pdf_backend,
            open_pdf_handle,
        )
        .is_none()
    {
        return;
    }

    let assets_dir = ws.doc_dir(doc.id).join("assets");
    let Ok(mut tc) = tile_cache.lock() else {
        return;
    };
    let mut rgba = if let Some((vp, canvas_bg)) = viewport_ctx {
        render_viewport_cover_thumbnail_with_assets(
            doc_for_render,
            vp,
            &mut tc,
            canvas_bg,
            COVER_THUMB_W,
            COVER_THUMB_H,
            Some(assets_dir.as_path()),
        )
    } else {
        let Some(p0) = doc_for_render.pages.first() else {
            return;
        };
        let Some(bytes) = try_render_cover_thumbnail_with_assets(
            p0,
            &doc_key,
            &mut tc,
            preset,
            COVER_THUMB_W,
            COVER_THUMB_H,
            Some(assets_dir.as_path()),
        ) else {
            return;
        };
        bytes
    };
    drop(tc);

    unpremultiply_rgba_in_place(&mut rgba);

    let mut png_bytes = Vec::with_capacity(32 * 1024);
    if PngEncoder::new(Cursor::new(&mut png_bytes))
        .write_image(
            &rgba,
            COVER_THUMB_W,
            COVER_THUMB_H,
            ExtendedColorType::Rgba8,
        )
        .is_err()
    {
        return;
    }

    let target = ws.cover_thumb_path(doc.id);
    if let Some(parent) = target.parent() {
        let _ = fs::create_dir_all(parent);
    }
    let tmp = target.with_file_name(format!("cover_thumb_v2.{}.png.tmp", uuid::Uuid::new_v4()));
    if fs::write(&tmp, &png_bytes).is_ok()
        && fs::rename(&tmp, &target).is_err()
        && let Err(e) = fs::remove_file(&tmp)
    {
        log::warn!("failed to remove stale cover thumb tmp {:?}: {e}", tmp);
    }
}

/// Captures/renders required PDF backdrops synchronously on the calling thread, then renders,
/// PNG-encodes, and atomically writes `cover_thumb_v2.png` on a background thread without blocking UI
/// or racing against `LruTileCache::invalidate_doc`.
pub(crate) fn spawn_cover_thumbnail_update(
    ws: &MiNoteWorkspace,
    doc: &NoteDocument,
    tile_cache: &Arc<Mutex<LruTileCache>>,
    pdf_backend: &mut AutoPdfBackend,
    open_pdf_handle: Option<PdfHandle>,
    viewport_ctx: Option<(ViewportEngine, ColorRgba)>,
    wakeup: &Arc<AtomicBool>,
) {
    let doc_key = doc.id.as_str_hyphenated();
    let preset = doc.reading_colors.preset as u8;
    let mut snapshot_tiles: Vec<(CachedTileKey, TileEntry)> = Vec::new();
    if let Some((ref vp, _)) = viewport_ctx {
        for placed in vp.visible_pages(&doc.pages) {
            if let Some(page) = doc.pages.get(placed.page_index)
                && let PageBackground::PdfPage {
                    pdf_page_index,
                    rotation_deg,
                } = page.background
                && let Some(item) = ensure_pdf_backdrop_cached(
                    doc,
                    &doc_key,
                    pdf_page_index,
                    rotation_deg,
                    page.width_pt,
                    page.height_pt,
                    preset,
                    tile_cache,
                    pdf_backend,
                    open_pdf_handle,
                )
            {
                snapshot_tiles.push(item);
            }
        }
    } else if let Some(p0) = doc.pages.first()
        && let PageBackground::PdfPage {
            pdf_page_index,
            rotation_deg,
        } = p0.background
    {
        if let Some(item) = ensure_pdf_backdrop_cached(
            doc,
            &doc_key,
            pdf_page_index,
            rotation_deg,
            p0.width_pt,
            p0.height_pt,
            preset,
            tile_cache,
            pdf_backend,
            open_pdf_handle,
        ) {
            snapshot_tiles.push(item);
        } else {
            return;
        }
    }

    let doc_cloned = doc.clone();
    let target = ws.cover_thumb_path(doc.id);
    let assets_dir = ws.doc_dir(doc.id).join("assets");
    let wakeup_bg = Arc::clone(wakeup);

    std::thread::spawn(move || {
        let Some(first_page) = doc_cloned.pages.first() else {
            return;
        };
        let mut text_preview_doc;
        let doc_for_render =
            if doc_cloned.kind == DocumentKind::TextDocument && first_page.texts.is_empty() {
                let preview = doc_cloned
                    .text_body
                    .lines()
                    .take(8)
                    .collect::<Vec<_>>()
                    .join("\n");
                if !preview.is_empty() {
                    text_preview_doc = doc_cloned.clone();
                    if let Some(p0) = text_preview_doc.pages.first_mut() {
                        p0.texts.push(TextObject {
                            id: ObjectId::new(),
                            rect_pt: [
                                44.0,
                                48.0,
                                first_page.width_pt - 44.0,
                                first_page.height_pt - 48.0,
                            ],
                            text: preview,
                            color: ColorRgba::rgb(28, 30, 36),
                            font_size_pt: 14.0,
                            bold: false,
                            ..Default::default()
                        });
                    }
                    &text_preview_doc
                } else {
                    &doc_cloned
                }
            } else {
                &doc_cloned
            };

        let mut local_tc = LruTileCache::new(16 * 1024 * 1024);
        for (k, v) in snapshot_tiles {
            local_tc.insert(k, v);
        }
        let mut rgba = if let Some((ref vp, canvas_bg)) = viewport_ctx {
            render_viewport_cover_thumbnail_with_assets(
                doc_for_render,
                vp,
                &mut local_tc,
                canvas_bg,
                COVER_THUMB_W,
                COVER_THUMB_H,
                Some(assets_dir.as_path()),
            )
        } else {
            let Some(p0) = doc_for_render.pages.first() else {
                return;
            };
            let Some(bytes) = try_render_cover_thumbnail_with_assets(
                p0,
                &doc_key,
                &mut local_tc,
                preset,
                COVER_THUMB_W,
                COVER_THUMB_H,
                Some(assets_dir.as_path()),
            ) else {
                return;
            };
            bytes
        };

        unpremultiply_rgba_in_place(&mut rgba);
        let mut png_bytes = Vec::with_capacity(32 * 1024);
        if PngEncoder::new(Cursor::new(&mut png_bytes))
            .write_image(
                &rgba,
                COVER_THUMB_W,
                COVER_THUMB_H,
                ExtendedColorType::Rgba8,
            )
            .is_err()
        {
            return;
        }
        if let Some(parent) = target.parent() {
            let _ = fs::create_dir_all(parent);
        }
        let tmp =
            target.with_file_name(format!("cover_thumb_v2.{}.png.tmp", uuid::Uuid::new_v4()));
        if fs::write(&tmp, &png_bytes).is_ok() {
            if fs::rename(&tmp, &target).is_ok() {
                wakeup_bg.store(true, Ordering::Release);
            } else if let Err(e) = fs::remove_file(&tmp) {
                log::warn!("failed to remove stale cover thumb tmp {:?}: {e}", tmp);
            }
        }
    });
}

#[allow(clippy::too_many_arguments)]
fn ensure_pdf_backdrop_cached(
    doc: &NoteDocument,
    doc_key: &str,
    pdf_page_index: u32,
    rotation_deg: u16,
    page_w_pt: f32,
    page_h_pt: f32,
    preset: u8,
    tile_cache: &Arc<Mutex<LruTileCache>>,
    pdf_backend: &mut AutoPdfBackend,
    open_pdf_handle: Option<PdfHandle>,
) -> Option<(CachedTileKey, TileEntry)> {
    let rot = rotation_deg % 360;
    let (disp_w_pt, disp_h_pt) =
        minote_core::displayed_dimensions_pt(page_w_pt, page_h_pt, rot);
    let fw = (disp_w_pt.max(1.0) * 0.6).ceil().max(1.0) as u32;
    let fh = (disp_h_pt.max(1.0) * 0.6).ceil().max(1.0) as u32;

    if let Ok(mut tc) = tile_cache.lock()
        && let Some(item) =
            tc.get_nearest_backdrop_entry(doc_key, pdf_page_index, fw, rot, preset, 0)
    {
        return Some(item);
    }

    let (handle, owned) = if let Some(h) = open_pdf_handle {
        (h, false)
    } else if let Some(pdf_path) = &doc.pdf_asset_path {
        let Ok(h) = pdf_backend.open(PdfSource::Path(pdf_path.clone())) else {
            return None;
        };
        (h, true)
    } else {
        return None;
    };

    let req = RenderRequest {
        page: pdf_page_index,
        scale: 0.6,
        tile: None,
        reading_colors: doc.reading_colors,
        revision_tag: 0,
        preview: true,
        rotation_deg: rot,
        target_full_px: Some((fw, fh)),
    };
    let mut out = None;
    if let Ok(res) = pdf_backend.render(handle, req) {
        let key = CachedTileKey {
            doc_key: doc_key.to_string(),
            page_index: pdf_page_index,
            full_w_px: res.width,
            full_h_px: res.height,
            rotation_deg: rot,
            tile: None,
            reading_preset: preset,
            revision_tag: 0,
        };
        let entry = TileEntry {
            width: res.width,
            height: res.height,
            rgba_premul: res.rgba_premul,
            is_preview: res.is_preview,
        };
        if let Ok(mut tc) = tile_cache.lock() {
            tc.insert(key.clone(), entry.clone());
        }
        out = Some((key, entry));
    }
    if owned {
        pdf_backend.close(handle);
    }
    out
}
