use minote_core::{ColorRgba, DocId, ToolKind};
use minote_engine::{
    DocumentKind, Page, PageBackground, ShapeKind, ShapeStrokeStyle, TextObject,
    build_stroke_segments,
};
use minote_graphics::{
    rasterize_image_object_straight_rgba, rasterize_text_object_straight_rgba,
};
use minote_pdf::{
    ExportCapsule, ExportImage, ExportPageOverlay, ExportShape, ExportShapeKind, ExportShapeStyle,
    ExportStroke, LopdfEditor,
};

use crate::MiNoteEngineHandle;

#[cfg(not(target_os = "android"))]
use super::sanitize_export_stem;

pub(super) fn compute_whiteboard_export_crop(page: &Page) -> Option<[f32; 4]> {
    let [x0, y0, x1, y1] = page.content_bounds()?;
    let pad = 40.0;
    Some([x0 - pad, y0 - pad, x1 + pad, y1 + pad])
}

pub(super) fn paginate_text_document_overlays(body: &str) -> Vec<ExportPageOverlay> {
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
                rotation_deg: 0,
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

impl MiNoteEngineHandle {
    pub(in crate::commands) fn export_pdf(&mut self, id_str: &str) {
        #[cfg(target_os = "android")]
        {
            let _ = id_str;
            self.set_status("Use export_pdf_to_path on Android", true);
        }
        #[cfg(not(target_os = "android"))]
        {
            let Ok(uuid) = uuid::Uuid::parse_str(id_str) else {
                return;
            };
            let doc_id = DocId::from_uuid(uuid);
            let (title, has_pdf) = if let Some(s) = self.sessions.get(&doc_id) {
                (s.doc.title.clone(), s.doc.pdf_asset_path.is_some())
            } else if let Ok(loaded) = self.workspace.load_document(doc_id) {
                (loaded.title, loaded.pdf_asset_path.is_some())
            } else {
                self.set_status("Export failed: document not found", true);
                return;
            };
            let stem = sanitize_export_stem(&title);
            let default_name = if has_pdf {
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
            self.export_pdf_to_path(id_str, &out_path);
        }
    }

    pub(in crate::commands) fn export_pdf_to_path(
        &mut self,
        id_str: &str,
        out_path: &std::path::Path,
    ) {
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
                            let (width_px, height_px, rgba8) =
                                rasterize_image_object_straight_rgba(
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
                    let (pdf_page_index, rotation_deg) = match p.background {
                        PageBackground::PdfPage {
                            pdf_page_index,
                            rotation_deg,
                        } => (Some(pdf_page_index), i32::from(rotation_deg)),
                        PageBackground::Paper { .. } => (None, 0),
                    };
                    ExportPageOverlay {
                        page_index: i,
                        is_blank_inserted: pdf_page_index.is_none(),
                        pdf_page_index,
                        rotation_deg,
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

        match LopdfEditor::export_annotated_pdf(source_pdf, &overlays, out_path) {
            Ok(()) => self.set_status(format!("Exported PDF: {}", out_path.display()), false),
            Err(e) => self.set_status(format!("Export failed: {e}"), true),
        }
    }
}
