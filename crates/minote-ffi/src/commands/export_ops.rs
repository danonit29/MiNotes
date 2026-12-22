//! PDF/MiNote export, merge/split, and asynchronous PDF tile polling handlers.

use std::sync::atomic::Ordering;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use image::{ExtendedColorType, ImageEncoder, codecs::jpeg::JpegEncoder, codecs::png::PngEncoder};
use minote_core::{ColorRgba, DocId, ToolKind};
use minote_engine::{
    DocumentKind, Page, PageBackground, ShapeKind, ShapeStrokeStyle, TextObject,
    build_stroke_segments,
};
use minote_graphics::{
    PageExportOptions, rasterize_image_object_straight_rgba, rasterize_text_object_straight_rgba,
    render_page_for_export,
};
use minote_pdf::{
    ExportCapsule, ExportImage, ExportPageOverlay, ExportShape, ExportShapeKind, ExportShapeStyle,
    ExportStroke, LopdfEditor, PdfBackend, PdfSource, ReadingColors, RenderRequest,
};
use minote_storage::{CachedTileKey, TileEntry, atomic_write_bytes};

use crate::MiNoteEngineHandle;

fn sanitize_export_stem(title: &str) -> String {
    let mut base = title.trim();
    loop {
        let mut stripped = false;
        for ext in [".minote", ".pdf", ".png", ".jpg", ".jpeg"] {
            if base.len() >= ext.len()
                && base[base.len() - ext.len()..].eq_ignore_ascii_case(ext)
            {
                base = &base[..base.len() - ext.len()];
                stripped = true;
            }
        }
        if !stripped {
            break;
        }
    }
    let cleaned: String = base
        .chars()
        .map(|c| match c {
            '\\' | '/' | ':' | '*' | '?' | '"' | '<' | '>' | '|' => '_',
            c if c.is_control() => '_',
            other => other,
        })
        .collect();
    let trimmed = cleaned.trim().trim_end_matches('.');
    if trimmed.is_empty() {
        "document".to_string()
    } else {
        trimmed.to_string()
    }
}

fn encode_image_bytes(w: u32, h: u32, rgba: &[u8], is_jpeg: bool) -> Result<Vec<u8>, String> {
    let mut out = Vec::new();
    if is_jpeg {
        let mut rgb = Vec::with_capacity((w as usize) * (h as usize) * 3);
        for px in rgba.as_chunks::<4>().0 {
            let a = f32::from(px[3]) / 255.0;
            let inv = 1.0 - a;
            rgb.push((f32::from(px[0]) * a + 255.0 * inv).round().clamp(0.0, 255.0) as u8);
            rgb.push((f32::from(px[1]) * a + 255.0 * inv).round().clamp(0.0, 255.0) as u8);
            rgb.push((f32::from(px[2]) * a + 255.0 * inv).round().clamp(0.0, 255.0) as u8);
        }
        JpegEncoder::new_with_quality(&mut out, 92)
            .write_image(&rgb, w, h, ExtendedColorType::Rgb8)
            .map_err(|e| e.to_string())?;
    } else {
        PngEncoder::new(&mut out)
            .write_image(rgba, w, h, ExtendedColorType::Rgba8)
            .map_err(|e| e.to_string())?;
    }
    Ok(out)
}

fn paginate_text_document_overlays(body: &str) -> Vec<ExportPageOverlay> {
    const PAGE_W: f32 = 595.0;
    const PAGE_H: f32 = 842.0;
    const MARGIN_X: f32 = 48.0;
    const MARGIN_Y: f32 = 48.0;
    const LINES_PER_PAGE: usize = 40;

    let lines: Vec<&str> = if body.is_empty() {
        vec![""]
    } else {
        body.lines().collect()
    };
    lines
        .chunks(LINES_PER_PAGE)
        .enumerate()
        .map(|(page_index, chunk)| {
            let text = chunk.join("\n");
            let mut images = Vec::new();
            if !text.trim().is_empty() {
                let tx = TextObject {
                    rect_pt: [MARGIN_X, MARGIN_Y, PAGE_W - MARGIN_X, PAGE_H - MARGIN_Y],
                    text,
                    color: ColorRgba::rgb(22, 22, 24),
                    font_size_pt: 12.0,
                    ..Default::default()
                };
                if let Some((width_px, height_px, rect_pt, rgba8)) =
                    rasterize_text_object_straight_rgba(&tx, 200.0)
                {
                    images.push(ExportImage {
                        rect_pt,
                        rotation_rad: 0.0,
                        width_px,
                        height_px,
                        rgba8,
                    });
                }
            }
            ExportPageOverlay {
                page_index,
                is_blank_inserted: true,
                pdf_page_index: None,
                width_pt: PAGE_W,
                height_pt: PAGE_H,
                strokes: Vec::new(),
                highlights: Vec::new(),
                shapes: Vec::new(),
                images,
            }
        })
        .collect()
}

fn compute_whiteboard_export_crop(page: &Page) -> Option<[f32; 4]> {
    let [x0, y0, x1, y1] = page.content_bounds()?;
    let pad = 40.0;
    Some([x0 - pad, y0 - pad, x1 + pad, y1 + pad])
}

fn export_scale_for_page(page: &Page, dpi: f32, crop_bounds_pt: Option<[f32; 4]>) -> f32 {
    const MAX_EDGE: f32 = 4096.0;
    let raw_scale = (dpi / 72.0).clamp(0.5, 8.0);
    let (w_pt, h_pt) = if let Some([x0, y0, x1, y1]) = crop_bounds_pt {
        ((x1 - x0).abs().max(16.0), (y1 - y0).abs().max(16.0))
    } else {
        (page.width_pt.max(16.0), page.height_pt.max(16.0))
    };
    let max_pt = w_pt.max(h_pt);
    if max_pt * raw_scale > MAX_EDGE {
        (MAX_EDGE / max_pt).max(0.25)
    } else {
        raw_scale
    }
}

impl MiNoteEngineHandle {
    pub(super) fn export_pdf(&mut self, id_str: &str) {
        let Ok(uuid) = uuid::Uuid::parse_str(id_str) else {
            return;
        };
        let doc_id = DocId::from_uuid(uuid);
        self.hydrate_all_pages(doc_id);
        let doc = if let Some(s) = self.sessions.get(&doc_id) {
            s.doc.clone()
        } else if let Ok(loaded) = self.workspace.load_document(doc_id) {
            loaded
        } else {
            self.set_status("Export failed: document not found", true);
            return;
        };
        let stem = sanitize_export_stem(&doc.title);
        let default_name = if doc.pdf_asset_path.is_some() {
            format!("{stem}.annotated.pdf")
        } else {
            format!("{stem}.pdf")
        };
        let Some(out_path) = rfd::FileDialog::new()
            .set_file_name(&default_name)
            .add_filter("PDF", &["pdf"])
            .save_file()
        else {
            return;
        };

        let (source_pdf, overlays) = if doc.kind == DocumentKind::TextDocument {
            (None, paginate_text_document_overlays(&doc.text_body))
        } else {
            let assets_dir = self.workspace.doc_dir(doc_id).join("assets");
            let is_whiteboard = doc.kind == DocumentKind::Whiteboard;
            let overlays: Vec<ExportPageOverlay> = doc
                .pages
                .iter()
                .enumerate()
                .map(|(i, p)| {
                    let (offset_x, offset_y, page_w, page_h) = if is_whiteboard {
                        if let Some([x0, y0, x1, y1]) = compute_whiteboard_export_crop(p) {
                            (x0, y0, (x1 - x0).max(16.0), (y1 - y0).max(16.0))
                        } else {
                            (0.0, 0.0, p.width_pt, p.height_pt)
                        }
                    } else {
                        (0.0, 0.0, p.width_pt, p.height_pt)
                    };
                    let mut strokes = Vec::new();
                    for s in &p.strokes {
                        let points: Vec<_> = s
                            .points
                            .iter()
                            .map(|pt| {
                                let mut pp = pt.pos();
                                pp.x -= offset_x;
                                pp.y -= offset_y;
                                pp
                            })
                            .collect();
                        match s.tool {
                            ToolKind::Highlighter => strokes.push(ExportStroke {
                                points,
                                color: s.color,
                                width_pt: s.base_width_pt * 4.2,
                                is_highlighter: true,
                                capsules: Vec::new(),
                            }),
                            ToolKind::BallpointPen => strokes.push(ExportStroke {
                                points,
                                color: s.color,
                                width_pt: s.base_width_pt,
                                is_highlighter: false,
                                capsules: Vec::new(),
                            }),
                            _ => strokes.push(ExportStroke {
                                points,
                                color: s.color,
                                width_pt: s.base_width_pt,
                                is_highlighter: false,
                                capsules: build_stroke_segments(s)
                                    .into_iter()
                                    .map(|seg| {
                                        let mut p0 = seg.p0;
                                        let mut p1 = seg.p1;
                                        p0.x -= offset_x;
                                        p0.y -= offset_y;
                                        p1.x -= offset_x;
                                        p1.y -= offset_y;
                                        ExportCapsule {
                                            p0,
                                            r0: seg.r0,
                                            p1,
                                            r1: seg.r1,
                                        }
                                    })
                                    .collect(),
                            }),
                        }
                    }
                    let shapes = p
                        .shapes
                        .iter()
                        .map(|sh| ExportShape {
                            kind: match sh.kind {
                                ShapeKind::Line => ExportShapeKind::Line,
                                ShapeKind::Arrow => ExportShapeKind::Arrow,
                                ShapeKind::Rectangle => ExportShapeKind::Rectangle,
                                ShapeKind::Ellipse => ExportShapeKind::Ellipse,
                                ShapeKind::Triangle => ExportShapeKind::Triangle,
                                ShapeKind::Diamond => ExportShapeKind::Diamond,
                                ShapeKind::RoundedRectangle => ExportShapeKind::RoundedRectangle,
                                ShapeKind::ElbowArrow => ExportShapeKind::ElbowArrow,
                                ShapeKind::CurvedArrow => ExportShapeKind::CurvedArrow,
                                ShapeKind::CoordSystem2D => ExportShapeKind::CoordSystem2D,
                                ShapeKind::Grid => ExportShapeKind::Grid,
                            },
                            rect_pt: [
                                sh.rect_pt[0] - offset_x,
                                sh.rect_pt[1] - offset_y,
                                sh.rect_pt[2] - offset_x,
                                sh.rect_pt[3] - offset_y,
                            ],
                            color: sh.color,
                            stroke_width_pt: sh.stroke_width_pt,
                            fill_color: sh.fill_color,
                            stroke_style: match sh.stroke_style {
                                ShapeStrokeStyle::Solid => ExportShapeStyle::Solid,
                                ShapeStrokeStyle::Dashed => ExportShapeStyle::Dashed,
                                ShapeStrokeStyle::Dotted => ExportShapeStyle::Dotted,
                            },
                        })
                        .collect();
                    let mut images: Vec<ExportImage> = p
                        .images
                        .iter()
                        .filter_map(|img| {
                            let (width_px, height_px, rgba8) = rasterize_image_object_straight_rgba(
                                Some(assets_dir.as_path()),
                                img,
                                300.0,
                            )?;
                            Some(ExportImage {
                                rect_pt: [
                                    img.rect_pt[0] - offset_x,
                                    img.rect_pt[1] - offset_y,
                                    img.rect_pt[2] - offset_x,
                                    img.rect_pt[3] - offset_y,
                                ],
                                rotation_rad: img.rotation_rad,
                                width_px,
                                height_px,
                                rgba8,
                            })
                        })
                        .collect();
                    for tx in &p.texts {
                        if let Some((width_px, height_px, rect_pt, rgba8)) =
                            rasterize_text_object_straight_rgba(tx, 300.0)
                        {
                            images.push(ExportImage {
                                rect_pt: [
                                    rect_pt[0] - offset_x,
                                    rect_pt[1] - offset_y,
                                    rect_pt[2] - offset_x,
                                    rect_pt[3] - offset_y,
                                ],
                                rotation_rad: tx.rotation_rad,
                                width_px,
                                height_px,
                                rgba8,
                            });
                        }
                    }
                    let pdf_page_index = match p.background {
                        PageBackground::PdfPage { pdf_page_index, .. } => Some(pdf_page_index),
                        PageBackground::Paper { .. } => None,
                    };
                    ExportPageOverlay {
                        page_index: i,
                        is_blank_inserted: pdf_page_index.is_none(),
                        pdf_page_index,
                        width_pt: page_w,
                        height_pt: page_h,
                        strokes,
                        highlights: Vec::new(),
                        shapes,
                        images,
                    }
                })
                .collect();
            (doc.pdf_asset_path.as_deref(), overlays)
        };

        match LopdfEditor::export_annotated_pdf(source_pdf, &overlays, &out_path) {
            Ok(()) => self.set_status(format!("Exported PDF: {}", out_path.display()), false),
            Err(e) => self.set_status(format!("Export failed: {e}"), true),
        }
    }

    pub(super) fn export_minote(&mut self, id_str: &str) {
        let Ok(uuid) = uuid::Uuid::parse_str(id_str) else {
            return;
        };
        let doc_id = DocId::from_uuid(uuid);
        self.hydrate_all_pages(doc_id);
        let doc = if let Some(s) = self.sessions.get(&doc_id) {
            s.doc.clone()
        } else if let Ok(loaded) = self.workspace.load_document(doc_id) {
            loaded
        } else {
            self.set_status("Export failed: document not found", true);
            return;
        };
        let stem = sanitize_export_stem(&doc.title);
        let Some(out_path) = rfd::FileDialog::new()
            .set_file_name(format!("{stem}.minote"))
            .add_filter("MiNotes Package", &["minote"])
            .save_file()
        else {
            return;
        };
        match self.workspace.export_minote_archive(&doc, &out_path) {
            Ok(()) => self.set_status(format!("Exported MiNotes: {}", out_path.display()), false),
            Err(e) => self.set_status(format!("Export error: {e}"), true),
        }
    }

    pub(super) fn export_image(
        &mut self,
        id_str: &str,
        scope: &str,
        format: &str,
        dpi: Option<f32>,
        use_reading_colors: bool,
    ) {
        let Ok(uuid) = uuid::Uuid::parse_str(id_str) else {
            return;
        };
        let doc_id = DocId::from_uuid(uuid);
        let is_all = scope.eq_ignore_ascii_case("all");
        let is_jpeg = format.eq_ignore_ascii_case("jpg") || format.eq_ignore_ascii_case("jpeg");
        let ext = if is_jpeg { "jpg" } else { "png" };
        let filter_label = if is_jpeg { "JPEG Image" } else { "PNG Image" };
        let target_dpi = dpi.unwrap_or(200.0).clamp(72.0, 600.0);

        let (current_page, pdf_handle_existing) = match self.sessions.get(&doc_id) {
            Some(s) => (s.viewport.current_page, s.pdf_handle),
            None => (0, None),
        };
        if is_all {
            self.hydrate_all_pages(doc_id);
        } else {
            self.hydrate_pages_by_indices(doc_id, &[current_page]);
        }

        let doc = if let Some(s) = self.sessions.get(&doc_id) {
            s.doc.clone()
        } else if let Ok(loaded) = self.workspace.load_document(doc_id) {
            loaded
        } else {
            self.set_status("Export failed: document not found", true);
            return;
        };

        if doc.kind == DocumentKind::TextDocument {
            self.set_status("Image export is not available for text documents", true);
            return;
        }
        if doc.pages.is_empty() {
            self.set_status("Export failed: document has no pages", true);
            return;
        }

        let stem = sanitize_export_stem(&doc.title);
        let page_indices: Vec<usize> = if is_all {
            (0..doc.pages.len()).collect()
        } else {
            vec![current_page.min(doc.pages.len() - 1)]
        };

        let target_dir_or_file = if is_all {
            let Some(dir) = rfd::FileDialog::new().pick_folder() else {
                return;
            };
            (dir, true)
        } else {
            let default_name = if doc.pages.len() > 1 {
                format!("{stem}_page_{:03}.{ext}", page_indices[0] + 1)
            } else {
                format!("{stem}.{ext}")
            };
            let Some(file) = rfd::FileDialog::new()
                .set_file_name(&default_name)
                .add_filter(filter_label, &[ext])
                .save_file()
            else {
                return;
            };
            (file, false)
        };

        // Open a temporary PDF handle only when exporting a closed PDF-backed document.
        let mut temp_pdf_handle = None;
        let pdf_handle = if let Some(h) = pdf_handle_existing {
            Some(h)
        } else if let Some(path) = &doc.pdf_asset_path {
            match self.pdf_backend.open(PdfSource::Path(path.clone())) {
                Ok(h) => {
                    temp_pdf_handle = Some(h);
                    Some(h)
                }
                Err(_) => None,
            }
        } else {
            None
        };

        let reading_colors = if use_reading_colors {
            doc.reading_colors
        } else {
            ReadingColors::default()
        };
        let assets_dir = self.workspace.doc_dir(doc_id).join("assets");
        let is_whiteboard = doc.kind == DocumentKind::Whiteboard;
        let mut exported_count = 0usize;
        let mut last_error: Option<String> = None;

        for idx in page_indices {
            let page = &doc.pages[idx];
            let crop_bounds_pt = if is_whiteboard {
                compute_whiteboard_export_crop(page)
            } else {
                None
            };
            let scale = export_scale_for_page(page, target_dpi, crop_bounds_pt);
            let pdf_render = if let PageBackground::PdfPage { pdf_page_index, .. } = page.background
                && let Some(handle) = pdf_handle
            {
                self.pdf_backend
                    .render(
                        handle,
                        RenderRequest {
                            page: pdf_page_index,
                            scale,
                            tile: None,
                            reading_colors,
                            revision_tag: 0,
                            preview: false,
                        },
                    )
                    .ok()
            } else {
                None
            };
            let pdf_backdrop = pdf_render
                .as_ref()
                .map(|r| (r.width, r.height, r.rgba_premul.as_slice()));

            let (w, h, rgba) = render_page_for_export(
                page,
                PageExportOptions {
                    scale,
                    crop_bounds_pt,
                    pdf_backdrop,
                    assets_dir: Some(assets_dir.as_path()),
                    max_edge_px: 4096,
                    include_paper_pattern: true,
                },
            );

            let bytes = match encode_image_bytes(w, h, &rgba, is_jpeg) {
                Ok(b) => b,
                Err(e) => {
                    last_error = Some(e);
                    break;
                }
            };

            let out_path = if target_dir_or_file.1 {
                target_dir_or_file
                    .0
                    .join(format!("{stem}_page_{:03}.{ext}", idx + 1))
            } else {
                target_dir_or_file.0.clone()
            };
            if let Err(e) = atomic_write_bytes(&out_path, &bytes) {
                last_error = Some(e.to_string());
                break;
            }
            exported_count += 1;
        }

        if let Some(h) = temp_pdf_handle {
            self.pdf_backend.close(h);
        }

        if let Some(err) = last_error {
            self.set_status(format!("Export failed: {err}"), true);
        } else if target_dir_or_file.1 {
            self.set_status(
                format!(
                    "Exported {exported_count} {} images to {}",
                    ext.to_uppercase(),
                    target_dir_or_file.0.display()
                ),
                false,
            );
        } else {
            self.set_status(
                format!(
                    "Exported {}: {}",
                    ext.to_uppercase(),
                    target_dir_or_file.0.display()
                ),
                false,
            );
        }
    }

    pub(super) fn merge_pdfs(&mut self) {
        let Some(files) = rfd::FileDialog::new().add_filter("PDF", &["pdf"]).pick_files() else {
            return;
        };
        if files.len() < 2 {
            self.set_status("Select at least 2 PDFs to merge", true);
            return;
        }
        let Some(out) = rfd::FileDialog::new()
            .set_file_name("merged.pdf")
            .add_filter("PDF", &["pdf"])
            .save_file()
        else {
            return;
        };
        let refs: Vec<&std::path::Path> = files.iter().map(|p| p.as_path()).collect();
        match LopdfEditor::merge_pdfs(&refs, &out) {
            Ok(()) => {
                self.set_status(format!("Merged {} PDFs", files.len()), false);
                self.import_pdf_path(&out, None);
            }
            Err(e) => self.set_status(format!("Merge failed: {e}"), true),
        }
    }

    pub(super) fn split_current_pdf(&mut self) {
        let Some(id) = self.active_doc_id else {
            return;
        };
        let Some(s) = self.sessions.get(&id) else {
            return;
        };
        let Some(src) = &s.doc.pdf_asset_path else {
            return;
        };
        let page_num = (s.viewport.current_page as u32) + 1;
        let Some(out) = rfd::FileDialog::new()
            .set_file_name(format!("split_page_{page_num}.pdf"))
            .add_filter("PDF", &["pdf"])
            .save_file()
        else {
            return;
        };
        match LopdfEditor::split_pdf(src, &[page_num], &out) {
            Ok(()) => self.set_status(format!("Extracted page {page_num}"), false),
            Err(e) => self.set_status(format!("Split failed: {e}"), true),
        }
    }

    pub(crate) fn request_visible_pdf_tiles(&mut self) {
        let Some(doc_id) = self.active_doc_id else {
            return;
        };
        self.hydrate_visible_pages(doc_id);
        let Some(session) = self.sessions.get(&doc_id) else {
            return;
        };
        let Some(pdf_path) = &session.doc.pdf_asset_path else {
            return;
        };
        let doc_key = doc_id.as_str_hyphenated();
        let preset = session.doc.reading_colors.preset as u8;
        let reading_colors = session.doc.reading_colors;
        let pdf_path = pdf_path.clone();
        let zoom_active = self
            .last_zoom_at
            .is_some_and(|t| t.elapsed() < Duration::from_millis(110));
        let specs = session.viewport.required_pdf_tiles_with_mode(
            &session.doc.pages,
            self.dpi_scale,
            !zoom_active,
        );
        let has_specs = !specs.is_empty();
        let zoom_gen = (self.active_zoom_gen > 0).then_some(self.active_zoom_gen);
        for spec in specs {
            if zoom_active && spec.tile.is_some() {
                continue;
            }
            let quant = (spec.scale * 100.0).round() as u32;
            let key = CachedTileKey {
                doc_key: doc_key.clone(),
                page_index: spec.pdf_page_index,
                scale_quantized: quant,
                tile: spec.tile,
                reading_preset: preset,
                revision_tag: 0,
            };
            let missing = self
                .tile_cache
                .lock()
                .map_or(true, |mut tc| tc.get(&key).is_none());
            if missing {
                self.pdf_pool.submit_with_zoom_gen(
                    doc_key.clone(),
                    PdfSource::Path(pdf_path.clone()),
                    RenderRequest {
                        page: spec.pdf_page_index,
                        scale: spec.scale,
                        tile: spec.tile,
                        reading_colors,
                        revision_tag: 0,
                        preview: spec.tile.is_none(),
                    },
                    zoom_gen,
                );
            }
        }
        self.pending_high_res_tiles = zoom_active && has_specs;
    }

    pub(crate) fn poll_pdf(&mut self) -> bool {
        let mut changed = false;
        let woken = self.pdf_wakeup.swap(false, Ordering::AcqRel);
        if self.pending_high_res_tiles
            && self
                .last_zoom_at
                .is_some_and(|t| t.elapsed() >= Duration::from_millis(110))
        {
            self.pending_high_res_tiles = false;
            self.request_visible_pdf_tiles();
        }
        while let Some(job) = self.pdf_pool.try_recv() {
            if let Ok(res) = job.result {
                let quant = (res.scale * 100.0).round() as u32;
                let preset = self
                    .active_doc_id
                    .and_then(|id| self.sessions.get(&id))
                    .map_or(0, |s| s.doc.reading_colors.preset as u8);
                let key = CachedTileKey {
                    doc_key: job.doc_key,
                    page_index: res.page,
                    scale_quantized: quant,
                    tile: res.tile,
                    reading_preset: preset,
                    revision_tag: 0,
                };
                if let Ok(mut tc) = self.tile_cache.lock() {
                    tc.insert(
                        key,
                        TileEntry {
                            width: res.width,
                            height: res.height,
                            rgba_premul: res.rgba_premul,
                        },
                    );
                }
                let page_epoch = self.page_pdf_epochs.entry(res.page).or_insert(0);
                *page_epoch = page_epoch.wrapping_add(1);
                changed = true;
            }
        }
        if !self.laser_trail.is_empty() {
            let now_ms = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map_or(0, |d| d.as_millis() as u64);
            let before = self.laser_trail.len();
            self.laser_trail
                .retain(|p| now_ms.saturating_sub(p.created_ms) < 2800);
            let fading = self
                .laser_trail
                .iter()
                .any(|p| now_ms.saturating_sub(p.created_ms) >= 1900);
            if self.laser_trail.len() != before || fading {
                changed = true;
            }
        }
        if changed {
            self.pdf_epoch = self.pdf_epoch.wrapping_add(1);
            self.dirty_canvas = true;
        }
        changed || (self.active_doc_id.is_none() && woken)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sanitize_export_stem_cleans_windows_chars_and_extensions() {
        assert_eq!(sanitize_export_stem("Lecture 01: Intro?.pdf"), "Lecture 01_ Intro_");
        assert_eq!(sanitize_export_stem("My Notes.minote.minote"), "My Notes");
        assert_eq!(sanitize_export_stem("   ...  "), "document");
        assert_eq!(sanitize_export_stem("a/b\\c*d\"e<f>g|h."), "a_b_c_d_e_f_g_h");
    }

    #[test]
    fn encode_image_bytes_writes_valid_png_and_jpeg_headers() {
        let rgba = vec![211, 50, 64, 255, 255, 255, 255, 0, 30, 144, 255, 128, 0, 0, 0, 255];
        let png = encode_image_bytes(2, 2, &rgba, false).expect("png encode");
        assert_eq!(&png[0..8], &[137, 80, 78, 71, 13, 10, 26, 10]);

        let jpg = encode_image_bytes(2, 2, &rgba, true).expect("jpeg encode");
        assert_eq!(&jpg[0..2], &[0xFF, 0xD8]);
    }

    #[test]
    fn paginate_text_document_overlays_splits_long_text() {
        let body = (0..45)
            .map(|i| format!("Dòng tiếng Việt số {i}"))
            .collect::<Vec<_>>()
            .join("\n");
        let overlays = paginate_text_document_overlays(&body);
        assert_eq!(overlays.len(), 2);
        assert_eq!(overlays[0].page_index, 0);
        assert_eq!(overlays[1].page_index, 1);
    }
}
