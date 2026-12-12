//! Generation and atomic disk caching of page-1 library cover thumbnails.

use std::fs;
use std::io::Cursor;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use image::{ExtendedColorType, ImageEncoder, codecs::png::PngEncoder};
use minote_core::{ColorRgba, ObjectId};
use minote_engine::{DocumentKind, LibraryFilter, NoteDocument, PageBackground, TextObject};
use minote_graphics::render_cover_thumbnail;
use minote_pdf::{AutoPdfBackend, PdfBackend, PdfHandle, PdfSource, RenderRequest};
use minote_storage::{CachedTileKey, LruTileCache, MiNoteWorkspace, TileEntry};

use super::snapshot::unpremultiply_rgba_in_place;

const COVER_THUMB_W: u32 = 240;
const COVER_THUMB_H: u32 = 320;

/// Renders page 0 of `doc` and atomically writes `cover_thumb.png` into its document folder.
pub(crate) fn write_cover_thumbnail(
    ws: &MiNoteWorkspace,
    doc: &NoteDocument,
    tile_cache: &Arc<Mutex<LruTileCache>>,
    pdf_backend: &mut AutoPdfBackend,
    open_pdf_handle: Option<PdfHandle>,
) {
    let Some(first_page) = doc.pages.first() else {
        return;
    };
    let mut text_preview_page;
    let page0 = if doc.kind == DocumentKind::TextDocument && first_page.texts.is_empty() {
        text_preview_page = first_page.clone();
        let preview = doc.text_body.lines().take(8).collect::<Vec<_>>().join("\n");
        if !preview.is_empty() {
            text_preview_page.texts.push(TextObject {
                id: ObjectId::new(),
                rect_pt: [44.0, 48.0, first_page.width_pt - 44.0, first_page.height_pt - 48.0],
                text: preview,
                color: ColorRgba::rgb(28, 30, 36),
                font_size_pt: 14.0,
                bold: false,
            });
        }
        &text_preview_page
    } else {
        first_page
    };
    let doc_key = doc.id.as_str_hyphenated();
    let preset = doc.reading_colors.preset as u8;

    if let PageBackground::PdfPage { pdf_page_index, .. } = page0.background {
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

    let Ok(mut tc) = tile_cache.lock() else {
        return;
    };
    let mut rgba = render_cover_thumbnail(
        page0,
        &doc_key,
        &mut tc,
        preset,
        COVER_THUMB_W,
        COVER_THUMB_H,
    );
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
                write_cover_thumbnail(&ws, &doc, &tile_cache, &mut backend, None);
                generated_any = true;
            }
        }
        if generated_any {
            wakeup.store(true, Ordering::Release);
        }
    });
}
