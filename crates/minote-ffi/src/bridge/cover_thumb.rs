//! Generation and atomic disk caching of page-1 library cover thumbnails.

use std::fs;
use std::io::Cursor;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use image::{ExtendedColorType, ImageEncoder, codecs::png::PngEncoder};
use minote_core::{ColorRgba, ObjectId};
use minote_engine::{
    DocumentKind, LibraryFilter, NoteDocument, PageBackground, TextObject, ViewportEngine,
};
use minote_graphics::{render_cover_thumbnail_with_assets, render_viewport_cover_thumbnail_with_assets};
use minote_pdf::{AutoPdfBackend, PdfBackend, PdfHandle, PdfSource, RenderRequest};
use minote_storage::{CachedTileKey, LruTileCache, MiNoteWorkspace, TileEntry};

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
                && let PageBackground::PdfPage { pdf_page_index, .. } = page.background
            {
                ensure_pdf_backdrop_cached(
                    doc_for_render,
                    &doc_key,
                    pdf_page_index,
                    preset,
                    tile_cache,
                    pdf_backend,
                    open_pdf_handle,
                );
            }
        }
    } else if let Some(p0) = doc_for_render.pages.first()
        && let PageBackground::PdfPage { pdf_page_index, .. } = p0.background
    {
        ensure_pdf_backdrop_cached(
            doc_for_render,
            &doc_key,
            pdf_page_index,
            preset,
            tile_cache,
            pdf_backend,
            open_pdf_handle,
        );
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
        render_cover_thumbnail_with_assets(
            p0,
            &doc_key,
            &mut tc,
            preset,
            COVER_THUMB_W,
            COVER_THUMB_H,
            Some(assets_dir.as_path()),
        )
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
    let tmp = target.with_extension("png.tmp");
    if fs::write(&tmp, &png_bytes).is_ok() {
        let _ = fs::rename(&tmp, &target);
    }
}

/// Ensures PDF backdrops are warm on the calling thread, then renders, PNG-encodes,
/// and atomically writes `cover_thumb_v2.png` on a background thread without blocking UI.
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
    if viewport_ctx.is_none()
        && let Some(p0) = doc.pages.first()
        && let PageBackground::PdfPage { pdf_page_index, .. } = p0.background
    {
        ensure_pdf_backdrop_cached(
            doc,
            &doc_key,
            pdf_page_index,
            preset,
            tile_cache,
            pdf_backend,
            open_pdf_handle,
        );
    }

    let doc_cloned = doc.clone();
    let target = ws.cover_thumb_path(doc.id);
    let assets_dir = ws.doc_dir(doc.id).join("assets");
    let tile_cache_bg = Arc::clone(tile_cache);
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

        let Ok(mut tc) = tile_cache_bg.lock() else {
            return;
        };
        let mut rgba = if let Some((ref vp, canvas_bg)) = viewport_ctx {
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
            render_cover_thumbnail_with_assets(
                p0,
                &doc_key,
                &mut tc,
                preset,
                COVER_THUMB_W,
                COVER_THUMB_H,
                Some(assets_dir.as_path()),
            )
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
        if let Some(parent) = target.parent() {
            let _ = fs::create_dir_all(parent);
        }
        let tmp = target.with_extension("png.tmp");
        if fs::write(&tmp, &png_bytes).is_ok() && fs::rename(&tmp, &target).is_ok() {
            wakeup_bg.store(true, Ordering::Release);
        }
    });
}

fn ensure_pdf_backdrop_cached(
    doc: &NoteDocument,
    doc_key: &str,
    pdf_page_index: u32,
    preset: u8,
    tile_cache: &Arc<Mutex<LruTileCache>>,
    pdf_backend: &mut AutoPdfBackend,
    open_pdf_handle: Option<PdfHandle>,
) {
    let already_cached = tile_cache.lock().is_ok_and(|mut tc| {
        [60u32, 100, 150].iter().any(|&q| {
            tc.get(&CachedTileKey {
                doc_key: doc_key.to_string(),
                page_index: pdf_page_index,
                scale_quantized: q,
                tile: None,
                reading_preset: preset,
                revision_tag: 0,
            })
            .is_some()
        })
    });
    if already_cached {
        return;
    }

    let (handle, owned) = if let Some(h) = open_pdf_handle {
        (h, false)
    } else if let Some(pdf_path) = &doc.pdf_asset_path {
        let Ok(h) = pdf_backend.open(PdfSource::Path(pdf_path.clone())) else {
            return;
        };
        (h, true)
    } else {
        return;
    };

    let req = RenderRequest {
        page: pdf_page_index,
        scale: 0.6,
        tile: None,
        reading_colors: doc.reading_colors,
        revision_tag: 0,
        preview: true,
    };
    if let Ok(res) = pdf_backend.render(handle, req)
        && let Ok(mut tc) = tile_cache.lock()
    {
        tc.insert(
            CachedTileKey {
                doc_key: doc_key.to_string(),
                page_index: pdf_page_index,
                scale_quantized: 60,
                tile: None,
                reading_preset: preset,
                revision_tag: 0,
            },
            TileEntry {
                width: res.width,
                height: res.height,
                rgba_premul: res.rgba_premul,
            },
        );
    }
    if owned {
        pdf_backend.close(handle);
    }
}

/// Spawns a low-overhead background task to generate missing `cover_thumb.png` files at startup.
pub(crate) fn spawn_missing_cover_thumbs(
    root_dir: PathBuf,
    tile_cache: Arc<Mutex<LruTileCache>>,
    wakeup: Arc<AtomicBool>,
) {
    std::thread::spawn(move || {
        let Ok(ws) = MiNoteWorkspace::open(root_dir) else {
            return;
        };
        let Ok(docs) = ws.db.list_documents(LibraryFilter::AllDocuments, "") else {
            return;
        };
        let mut backend = AutoPdfBackend::new();
        let mut generated_any = false;
        for summary in docs {
            if ws.cover_thumb_path(summary.id).exists() {
                continue;
            }
            if let Ok(doc) = ws.load_document(summary.id) {
                write_cover_thumbnail(&ws, &doc, &tile_cache, &mut backend, None, None);
                generated_any = true;
            }
        }
        if generated_any {
            wakeup.store(true, Ordering::Release);
        }
    });
}
