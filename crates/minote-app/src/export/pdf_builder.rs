//! Pure document-to-PDF overlay conversion decoupled from OS file dialogs and FFI.

use std::path::Path;

use minote_core::{ColorRgba, ToolKind};
use minote_engine::{
    DocumentKind, NoteDocument, Page, PageBackground, ShapeKind, ShapeStrokeStyle, TextObject,
    build_stroke_segments,
};
use minote_graphics::{
    rasterize_image_object_straight_rgba, rasterize_text_object_straight_rgba,
};
use minote_pdf::{
    ExportCapsule, ExportImage, ExportPageOverlay, ExportShape, ExportShapeKind, ExportShapeStyle,
    ExportStroke,
};

#[must_use]
pub fn compute_whiteboard_export_crop(page: &Page) -> Option<[f32; 4]> {
    let [x0, y0, x1, y1] = page.content_bounds()?;
    let pad = 40.0;
    Some([x0 - pad, y0 - pad, x1 + pad, y1 + pad])
}

#[must_use]
pub fn paginate_text_document_overlays(body: &str) -> Vec<ExportPageOverlay> {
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

/// Converts a `NoteDocument` into vector PDF page overlays plus optional immutable source PDF path.
#[must_use]
pub fn build_pdf_export_plan<'a>(
    doc: &'a NoteDocument,
    assets_dir: &Path,
) -> (Option<&'a Path>, Vec<ExportPageOverlay>) {
    if doc.kind == DocumentKind::TextDocument {
        return (None, paginate_text_document_overlays(&doc.text_body));
    }

    let is_whiteboard = doc.kind == DocumentKind::Whiteboard;
    let overlays = doc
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
                        rasterize_image_object_straight_rgba(Some(assets_dir), img, 300.0)?;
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
}
