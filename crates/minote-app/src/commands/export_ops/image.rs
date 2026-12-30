use image::{ExtendedColorType, ImageEncoder, codecs::jpeg::JpegEncoder, codecs::png::PngEncoder};
use minote_core::DocId;
use minote_engine::{DocumentKind, Page, PageBackground};
use minote_graphics::{PageExportOptions, render_page_for_export};
use minote_pdf::{PdfBackend, PdfSource, ReadingColors, RenderRequest};
use minote_storage::atomic_write_bytes;

use crate::MiNoteEngineHandle;

use crate::export::pdf_builder::compute_whiteboard_export_crop;
use super::sanitize_export_stem;

pub(super) fn encode_image_bytes(
    w: u32,
    h: u32,
    rgba: &[u8],
    is_jpeg: bool,
) -> Result<Vec<u8>, String> {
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
    pub(in crate::commands) fn export_image(
        &mut self,
        id_str: &str,
        scope: &str,
        format: &str,
        dpi: Option<f32>,
        use_reading_colors: bool,
    ) {
        #[cfg(target_os = "android")]
        {
            let _ = (id_str, scope, format, dpi, use_reading_colors);
            self.set_status("Use export_image_to_path on Android", true);
        }
        #[cfg(not(target_os = "android"))]
        {
            let Ok(uuid) = uuid::Uuid::parse_str(id_str) else {
                return;
            };
            let doc_id = DocId::from_uuid(uuid);
            let is_all = scope.eq_ignore_ascii_case("all");
            let is_jpeg =
                format.eq_ignore_ascii_case("jpg") || format.eq_ignore_ascii_case("jpeg");
            let ext = if is_jpeg { "jpg" } else { "png" };
            let filter_label = if is_jpeg { "JPEG Image" } else { "PNG Image" };
            let (title, page_count, current_page) = if let Some(s) = self.sessions.get(&doc_id) {
                (
                    s.doc.title.clone(),
                    s.doc.pages.len(),
                    s.viewport.current_page,
                )
            } else if let Ok(loaded) = self.workspace.load_document(doc_id) {
                (loaded.title, loaded.pages.len(), 0)
            } else {
                self.set_status("Export failed: document not found", true);
                return;
            };
            if page_count == 0 {
                self.set_status("Export failed: document has no pages", true);
                return;
            }
            let stem = sanitize_export_stem(&title);
            let page_idx = current_page.min(page_count - 1);
            let out_path = if is_all {
                let Some(dir) = self.file_dialog.pick_folder() else {
                    return;
                };
                dir
            } else {
                let default_name = if page_count > 1 {
                    format!("{stem}_page_{:03}.{ext}", page_idx + 1)
                } else {
                    format!("{stem}.{ext}")
                };
                let Some(file) = self
                    .file_dialog
                    .save_file(&default_name, filter_label, &[ext])
                else {
                    return;
                };
                file
            };
            self.export_image_to_path(id_str, &out_path, scope, format, dpi, use_reading_colors);
        }
    }

    pub(in crate::commands) fn export_image_to_path(
        &mut self,
        id_str: &str,
        target_path: &std::path::Path,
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

        if is_all {
            let _ = std::fs::create_dir_all(target_path);
        }
        let target_dir_or_file = (target_path.to_path_buf(), is_all);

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
            let pdf_render = if let PageBackground::PdfPage {
                pdf_page_index,
                rotation_deg,
            } = page.background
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
                            rotation_deg: rotation_deg % 360,
                            target_full_px: None,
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
}
