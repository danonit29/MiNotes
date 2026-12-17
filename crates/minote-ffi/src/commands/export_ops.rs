//! PDF/MiNote export, merge/split, and asynchronous PDF tile polling handlers.

use std::sync::atomic::Ordering;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use minote_core::{DocId, ToolKind};
use minote_engine::{PageBackground, ShapeKind, ShapeStrokeStyle, build_stroke_segments};
use minote_graphics::{
    rasterize_image_object_straight_rgba, rasterize_text_object_straight_rgba,
};
use minote_pdf::{
    ExportCapsule, ExportImage, ExportPageOverlay, ExportShape, ExportShapeKind, ExportShapeStyle,
    ExportStroke, LopdfEditor, PdfSource, RenderRequest,
};
use minote_storage::{CachedTileKey, TileEntry};

use crate::MiNoteEngineHandle;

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
            return;
        };
        let default_name = format!("{}.annotated.pdf", doc.title.trim_end_matches(".pdf"));
        let Some(out_path) = rfd::FileDialog::new()
            .set_file_name(&default_name)
            .add_filter("PDF", &["pdf"])
            .save_file()
        else {
            return;
        };
        let assets_dir = self.workspace.doc_dir(doc_id).join("assets");
        let overlays: Vec<ExportPageOverlay> = doc
            .pages
            .iter()
            .enumerate()
            .map(|(i, p)| {
                let mut strokes = Vec::new();
                for s in &p.strokes {
                    let points: Vec<_> = s.points.iter().map(|pt| pt.pos()).collect();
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
                                .map(|seg| ExportCapsule {
                                    p0: seg.p0,
                                    r0: seg.r0,
                                    p1: seg.p1,
                                    r1: seg.r1,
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
                        rect_pt: sh.rect_pt,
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
                            rect_pt: img.rect_pt,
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
                            rect_pt,
                            rotation_rad: tx.rotation_rad,
                            width_px,
                            height_px,
                            rgba8,
                        });
                    }
                }
                ExportPageOverlay {
                    page_index: i,
                    is_blank_inserted: matches!(p.background, PageBackground::Paper { .. }),
                    width_pt: p.width_pt,
                    height_pt: p.height_pt,
                    strokes,
                    highlights: Vec::new(),
                    shapes,
                    images,
                }
            })
            .collect();

        match LopdfEditor::export_annotated_pdf(doc.pdf_asset_path.as_deref(), &overlays, &out_path) {
            Ok(()) => self.status_message = format!("Exported PDF: {}", out_path.display()),
            Err(e) => self.status_message = format!("Export failed: {e}"),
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
            return;
        };
        let Some(out_path) = rfd::FileDialog::new()
            .set_file_name(format!("{}.minote", doc.title))
            .add_filter("MiNotes Package", &["minote"])
            .save_file()
        else {
            return;
        };
        match self.workspace.export_minote_archive(&doc, &out_path) {
            Ok(()) => self.status_message = format!("Saved {}", out_path.display()),
            Err(e) => self.status_message = format!("Export error: {e}"),
        }
    }

    pub(super) fn merge_pdfs(&mut self) {
        let Some(files) = rfd::FileDialog::new().add_filter("PDF", &["pdf"]).pick_files() else {
            return;
        };
        if files.len() < 2 {
            self.status_message = "Select at least 2 PDFs to merge".into();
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
                self.status_message = format!("Merged {} PDFs", files.len());
                self.import_pdf_path(&out, None);
            }
            Err(e) => self.status_message = format!("Merge failed: {e}"),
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
            Ok(()) => self.status_message = format!("Extracted page {page_num}"),
            Err(e) => self.status_message = format!("Split failed: {e}"),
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
