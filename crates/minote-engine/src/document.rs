use std::path::PathBuf;

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

use minote_core::{
    ColorRgba, DocId, FolderId, ObjectId, PageId, PageRevisions, PaperColor, PaperSize,
    PaperTemplate, StrokeId, ToolKind,
};
use minote_pdf::ReadingColors;

use crate::ink::{Stroke, StrokePoint};
use crate::selection::StrokeSpatialIndex;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum DocumentKind {
    #[default]
    Notebook,
    PdfDocument,
    Whiteboard,
    TextDocument,
    QuickNote,
    ImageAnnotation,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum PageBackground {
    Paper {
        template: PaperTemplate,
        color: PaperColor,
        spacing_pt: f32,
    },
    PdfPage {
        pdf_page_index: u32,
        rotation_deg: u16,
    },
}

impl Default for PageBackground {
    fn default() -> Self {
        Self::Paper {
            template: PaperTemplate::Grid,
            color: PaperColor::PureWhite,
            spacing_pt: 22.0,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum ShapeKind {
    Line,
    Rectangle,
    Ellipse,
    Triangle,
    Arrow,
    CoordSystem2D,
    Grid,
    Diamond,
    RoundedRectangle,
    ElbowArrow,
    CurvedArrow,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ShapeObject {
    pub id: ObjectId,
    pub kind: ShapeKind,
    pub rect_pt: [f32; 4],
    pub color: ColorRgba,
    pub stroke_width_pt: f32,
    pub fill_color: Option<ColorRgba>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TextObject {
    pub id: ObjectId,
    pub rect_pt: [f32; 4],
    pub text: String,
    pub color: ColorRgba,
    pub font_size_pt: f32,
    pub bold: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ImageObject {
    pub id: ObjectId,
    pub rect_pt: [f32; 4],
    pub asset_rel_path: String,
    pub crop_uv: [f32; 4],
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TapeObject {
    pub id: ObjectId,
    pub rect_pt: [f32; 4],
    pub color: ColorRgba,
    pub revealed: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Page {
    pub id: PageId,
    pub width_pt: f32,
    pub height_pt: f32,
    pub background: PageBackground,
    pub strokes: Vec<Stroke>,
    pub shapes: Vec<ShapeObject>,
    pub texts: Vec<TextObject>,
    pub images: Vec<ImageObject>,
    pub tapes: Vec<TapeObject>,
    pub bookmarked: bool,
    #[serde(skip)]
    pub spatial_index: StrokeSpatialIndex,
}

impl Page {
    #[must_use]
    pub fn new_paper(size: PaperSize, template: PaperTemplate, color: PaperColor) -> Self {
        let (width_pt, height_pt) = size.dimensions_pt();
        let mut p = Self {
            id: PageId::new(),
            width_pt,
            height_pt,
            background: PageBackground::Paper {
                template,
                color,
                spacing_pt: 22.0,
            },
            strokes: Vec::new(),
            shapes: Vec::new(),
            texts: Vec::new(),
            images: Vec::new(),
            tapes: Vec::new(),
            bookmarked: false,
            spatial_index: StrokeSpatialIndex::default(),
        };
        p.rebuild_spatial_index();
        p
    }

    #[must_use]
    pub fn new_pdf(pdf_page_index: u32, width_pt: f32, height_pt: f32) -> Self {
        Self {
            id: PageId::new(),
            width_pt: width_pt.max(100.0),
            height_pt: height_pt.max(100.0),
            background: PageBackground::PdfPage {
                pdf_page_index,
                rotation_deg: 0,
            },
            strokes: Vec::new(),
            shapes: Vec::new(),
            texts: Vec::new(),
            images: Vec::new(),
            tapes: Vec::new(),
            bookmarked: false,
            spatial_index: StrokeSpatialIndex::default(),
        }
    }

    pub fn rebuild_spatial_index(&mut self) {
        self.spatial_index = StrokeSpatialIndex::build(&self.strokes);
    }

    /// Computes axis-aligned bounding box `[min_x, min_y, max_x, max_y]` in page/world points
    /// covering all committed strokes, shapes, texts, images, and tapes.
    #[must_use]
    pub fn content_bounds(&self) -> Option<[f32; 4]> {
        let mut min_x = f32::INFINITY;
        let mut min_y = f32::INFINITY;
        let mut max_x = f32::NEG_INFINITY;
        let mut max_y = f32::NEG_INFINITY;
        let mut has_any = false;

        let mut expand = |x0: f32, y0: f32, x1: f32, y1: f32| {
            min_x = min_x.min(x0.min(x1));
            min_y = min_y.min(y0.min(y1));
            max_x = max_x.max(x0.max(x1));
            max_y = max_y.max(y0.max(y1));
            has_any = true;
        };

        for s in &self.strokes {
            let pad = s.base_width_pt * 0.6;
            expand(s.bbox[0] - pad, s.bbox[1] - pad, s.bbox[2] + pad, s.bbox[3] + pad);
        }
        for sh in &self.shapes {
            let pad = sh.stroke_width_pt * 0.6;
            expand(
                sh.rect_pt[0] - pad,
                sh.rect_pt[1] - pad,
                sh.rect_pt[2] + pad,
                sh.rect_pt[3] + pad,
            );
        }
        for tx in &self.texts {
            expand(tx.rect_pt[0], tx.rect_pt[1], tx.rect_pt[2], tx.rect_pt[3]);
        }
        for im in &self.images {
            expand(im.rect_pt[0], im.rect_pt[1], im.rect_pt[2], im.rect_pt[3]);
        }
        for tp in &self.tapes {
            expand(tp.rect_pt[0], tp.rect_pt[1], tp.rect_pt[2], tp.rect_pt[3]);
        }

        has_any.then_some([min_x, min_y, max_x, max_y])
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct NoteDocument {
    pub id: DocId,
    pub title: String,
    pub kind: DocumentKind,
    pub folder_id: Option<FolderId>,
    pub cover_color: ColorRgba,
    pub pages: Vec<Page>,
    pub pdf_asset_path: Option<PathBuf>,
    pub reading_colors: ReadingColors,
    pub text_body: String,
    pub created_at: DateTime<Utc>,
    pub modified_at: DateTime<Utc>,
    #[serde(skip)]
    pub revisions: PageRevisions,
}

impl NoteDocument {
    #[must_use]
    pub fn new_notebook(
        title: String,
        size: PaperSize,
        template: PaperTemplate,
        color: PaperColor,
        cover_color: ColorRgba,
        folder_id: Option<FolderId>,
    ) -> Self {
        let now = Utc::now();
        Self {
            id: DocId::new(),
            title,
            kind: DocumentKind::Notebook,
            folder_id,
            cover_color,
            pages: vec![Page::new_paper(size, template, color)],
            pdf_asset_path: None,
            reading_colors: ReadingColors::default(),
            text_body: String::new(),
            created_at: now,
            modified_at: now,
            revisions: PageRevisions::default(),
        }
    }

    #[must_use]
    pub fn new_whiteboard(title: String, folder_id: Option<FolderId>) -> Self {
        let now = Utc::now();
        let page = Page::new_paper(
            PaperSize::Custom {
                width_pt: 2400.0,
                height_pt: 1800.0,
            },
            PaperTemplate::DotGrid,
            PaperColor::PureWhite,
        );
        Self {
            id: DocId::new(),
            title,
            kind: DocumentKind::Whiteboard,
            folder_id,
            cover_color: ColorRgba::rgb(34, 139, 94),
            pages: vec![page],
            pdf_asset_path: None,
            reading_colors: ReadingColors::default(),
            text_body: String::new(),
            created_at: now,
            modified_at: now,
            revisions: PageRevisions::default(),
        }
    }

    #[must_use]
    pub fn new_text_document(title: String, folder_id: Option<FolderId>) -> Self {
        let now = Utc::now();
        Self {
            id: DocId::new(),
            title,
            kind: DocumentKind::TextDocument,
            folder_id,
            cover_color: ColorRgba::rgb(96, 108, 180),
            pages: vec![Page::new_paper(
                PaperSize::A4Portrait,
                PaperTemplate::Blank,
                PaperColor::PureWhite,
            )],
            pdf_asset_path: None,
            reading_colors: ReadingColors::default(),
            text_body: String::from("# Notes\n\nStart typing Vietnamese or English notes here..."),
            created_at: now,
            modified_at: now,
            revisions: PageRevisions::default(),
        }
    }
}

/// Builds a rich sample Notebook matching the user's "Calculus Notes" mockup.
#[must_use]
pub fn create_sample_calculus_notebook(folder_id: Option<FolderId>) -> NoteDocument {
    let mut doc = NoteDocument::new_notebook(
        "Calculus Notes".to_string(),
        PaperSize::A4Landscape,
        PaperTemplate::Grid,
        PaperColor::PureWhite,
        ColorRgba::CRIMSON,
        folder_id,
    );

    let mut page = Page::new_paper(
        PaperSize::A4Landscape,
        PaperTemplate::Grid,
        PaperColor::PureWhite,
    );

    // Chapter banner highlight + handwritten title
    page.shapes.push(ShapeObject {
        id: ObjectId::new(),
        kind: ShapeKind::Rectangle,
        rect_pt: [176.0, 26.0, 666.0, 68.0],
        color: ColorRgba::new(249, 223, 226, 0),
        stroke_width_pt: 0.0,
        fill_color: Some(ColorRgba::new(249, 220, 226, 210)),
    });
    page.texts.push(TextObject {
        id: ObjectId::new(),
        rect_pt: [192.0, 32.0, 654.0, 64.0],
        text: "Chapter 1. Limits and Continuity".to_string(),
        color: ColorRgba::rgb(24, 24, 28),
        font_size_pt: 21.0,
        bold: true,
    });

    // Center column divider line
    page.shapes.push(ShapeObject {
        id: ObjectId::new(),
        kind: ShapeKind::Line,
        rect_pt: [436.0, 92.0, 436.0, 560.0],
        color: ColorRgba::rgb(138, 152, 198),
        stroke_width_pt: 1.0,
        fill_color: None,
    });

    // Left column: Section 1 highlight + heading
    page.shapes.push(ShapeObject {
        id: ObjectId::new(),
        kind: ShapeKind::Rectangle,
        rect_pt: [52.0, 92.0, 272.0, 120.0],
        color: ColorRgba::TRANSPARENT,
        stroke_width_pt: 0.0,
        fill_color: Some(ColorRgba::new(212, 229, 252, 215)),
    });
    page.texts.push(TextObject {
        id: ObjectId::new(),
        rect_pt: [60.0, 95.0, 268.0, 118.0],
        text: "1. Limit of a function".to_string(),
        color: ColorRgba::rgb(26, 62, 138),
        font_size_pt: 14.5,
        bold: true,
    });

    // Definition box
    page.shapes.push(ShapeObject {
        id: ObjectId::new(),
        kind: ShapeKind::Rectangle,
        rect_pt: [54.0, 134.0, 408.0, 248.0],
        color: ColorRgba::new(220, 135, 148, 220),
        stroke_width_pt: 1.2,
        fill_color: Some(ColorRgba::new(253, 240, 243, 195)),
    });
    page.texts.push(TextObject {
        id: ObjectId::new(),
        rect_pt: [68.0, 145.0, 165.0, 170.0],
        text: "Definition.".to_string(),
        color: ColorRgba::rgb(208, 45, 58),
        font_size_pt: 13.0,
        bold: true,
    });
    page.texts.push(TextObject {
        id: ObjectId::new(),
        rect_pt: [156.0, 145.0, 398.0, 172.0],
        text: "lim(x->a) f(x) = L   if for every e > 0,".to_string(),
        color: ColorRgba::rgb(28, 30, 36),
        font_size_pt: 12.5,
        bold: false,
    });
    page.texts.push(TextObject {
        id: ObjectId::new(),
        rect_pt: [68.0, 176.0, 398.0, 242.0],
        text: "there exists d > 0 such that\n  0 < |x - a| < d  =>  |f(x) - L| < e.".to_string(),
        color: ColorRgba::rgb(28, 30, 36),
        font_size_pt: 12.5,
        bold: false,
    });

    // Example & Solution
    page.shapes.push(ShapeObject {
        id: ObjectId::new(),
        kind: ShapeKind::Rectangle,
        rect_pt: [52.0, 280.0, 144.0, 308.0],
        color: ColorRgba::TRANSPARENT,
        stroke_width_pt: 0.0,
        fill_color: Some(ColorRgba::new(212, 229, 252, 215)),
    });
    page.texts.push(TextObject {
        id: ObjectId::new(),
        rect_pt: [58.0, 283.0, 412.0, 312.0],
        text: "Example.   Evaluate  lim(x->2)  (x^2 - 4) / (x - 2).".to_string(),
        color: ColorRgba::rgb(26, 62, 138),
        font_size_pt: 13.0,
        bold: true,
    });
    page.texts.push(TextObject {
        id: ObjectId::new(),
        rect_pt: [58.0, 330.0, 150.0, 354.0],
        text: "Solution.".to_string(),
        color: ColorRgba::rgb(211, 50, 64),
        font_size_pt: 13.0,
        bold: true,
    });
    page.texts.push(TextObject {
        id: ObjectId::new(),
        rect_pt: [62.0, 366.0, 430.0, 442.0],
        text: "lim(x->2) (x^2-4)/(x-2) = lim(x->2) (x-2)(x+2)/(x-2)\n                                 = lim(x->2) (x + 2)".to_string(),
        color: ColorRgba::rgb(28, 30, 36),
        font_size_pt: 11.2,
        bold: false,
    });
    page.shapes.push(ShapeObject {
        id: ObjectId::new(),
        kind: ShapeKind::Rectangle,
        rect_pt: [216.0, 444.0, 244.0, 470.0],
        color: ColorRgba::TRANSPARENT,
        stroke_width_pt: 0.0,
        fill_color: Some(ColorRgba::new(249, 216, 222, 220)),
    });
    page.texts.push(TextObject {
        id: ObjectId::new(),
        rect_pt: [188.0, 445.0, 270.0, 470.0],
        text: "=  4.".to_string(),
        color: ColorRgba::rgb(28, 30, 36),
        font_size_pt: 14.0,
        bold: true,
    });

    // Right column: Section 2 Continuity
    page.shapes.push(ShapeObject {
        id: ObjectId::new(),
        kind: ShapeKind::Rectangle,
        rect_pt: [454.0, 92.0, 608.0, 120.0],
        color: ColorRgba::TRANSPARENT,
        stroke_width_pt: 0.0,
        fill_color: Some(ColorRgba::new(212, 229, 252, 215)),
    });
    page.texts.push(TextObject {
        id: ObjectId::new(),
        rect_pt: [462.0, 95.0, 620.0, 118.0],
        text: "2. Continuity".to_string(),
        color: ColorRgba::rgb(26, 62, 138),
        font_size_pt: 14.5,
        bold: true,
    });
    page.texts.push(TextObject {
        id: ObjectId::new(),
        rect_pt: [464.0, 132.0, 795.0, 160.0],
        text: "A function f is continuous at a  if".to_string(),
        color: ColorRgba::rgb(28, 30, 36),
        font_size_pt: 12.5,
        bold: false,
    });
    page.shapes.push(ShapeObject {
        id: ObjectId::new(),
        kind: ShapeKind::Rectangle,
        rect_pt: [484.0, 162.0, 672.0, 194.0],
        color: ColorRgba::TRANSPARENT,
        stroke_width_pt: 0.0,
        fill_color: Some(ColorRgba::new(254, 243, 199, 220)),
    });
    page.texts.push(TextObject {
        id: ObjectId::new(),
        rect_pt: [494.0, 166.0, 668.0, 192.0],
        text: "lim(x->a) f(x) = f(a).".to_string(),
        color: ColorRgba::rgb(28, 30, 36),
        font_size_pt: 13.0,
        bold: true,
    });

    // Right column: Section 3 Graph of a function
    page.shapes.push(ShapeObject {
        id: ObjectId::new(),
        kind: ShapeKind::Rectangle,
        rect_pt: [454.0, 214.0, 694.0, 242.0],
        color: ColorRgba::TRANSPARENT,
        stroke_width_pt: 0.0,
        fill_color: Some(ColorRgba::new(212, 229, 252, 215)),
    });
    page.texts.push(TextObject {
        id: ObjectId::new(),
        rect_pt: [462.0, 217.0, 710.0, 240.0],
        text: "3. Graph of a function".to_string(),
        color: ColorRgba::rgb(26, 62, 138),
        font_size_pt: 14.5,
        bold: true,
    });

    // Coordinate axes with arrowheads
    page.shapes.push(ShapeObject {
        id: ObjectId::new(),
        kind: ShapeKind::Arrow,
        rect_pt: [488.0, 354.0, 774.0, 354.0],
        color: ColorRgba::rgb(35, 38, 44),
        stroke_width_pt: 1.5,
        fill_color: None,
    });
    page.shapes.push(ShapeObject {
        id: ObjectId::new(),
        kind: ShapeKind::Arrow,
        rect_pt: [626.0, 448.0, 626.0, 252.0],
        color: ColorRgba::rgb(35, 38, 44),
        stroke_width_pt: 1.5,
        fill_color: None,
    });
    page.texts.push(TextObject {
        id: ObjectId::new(),
        rect_pt: [634.0, 250.0, 654.0, 272.0],
        text: "y".to_string(),
        color: ColorRgba::rgb(28, 30, 36),
        font_size_pt: 12.5,
        bold: true,
    });
    page.texts.push(TextObject {
        id: ObjectId::new(),
        rect_pt: [780.0, 344.0, 800.0, 366.0],
        text: "x".to_string(),
        color: ColorRgba::rgb(28, 30, 36),
        font_size_pt: 12.5,
        bold: true,
    });
    page.texts.push(TextObject {
        id: ObjectId::new(),
        rect_pt: [534.0, 358.0, 562.0, 378.0],
        text: "-1".to_string(),
        color: ColorRgba::rgb(48, 50, 58),
        font_size_pt: 10.5,
        bold: false,
    });
    page.texts.push(TextObject {
        id: ObjectId::new(),
        rect_pt: [610.0, 358.0, 624.0, 378.0],
        text: "0".to_string(),
        color: ColorRgba::rgb(48, 50, 58),
        font_size_pt: 10.5,
        bold: false,
    });
    page.texts.push(TextObject {
        id: ObjectId::new(),
        rect_pt: [704.0, 358.0, 722.0, 378.0],
        text: "1".to_string(),
        color: ColorRgba::rgb(48, 50, 58),
        font_size_pt: 10.5,
        bold: false,
    });

    // Label callout y = x^3 - 3x
    page.shapes.push(ShapeObject {
        id: ObjectId::new(),
        kind: ShapeKind::Rectangle,
        rect_pt: [684.0, 258.0, 796.0, 286.0],
        color: ColorRgba::CRIMSON,
        stroke_width_pt: 1.2,
        fill_color: Some(ColorRgba::new(253, 240, 243, 220)),
    });
    page.texts.push(TextObject {
        id: ObjectId::new(),
        rect_pt: [692.0, 261.0, 792.0, 284.0],
        text: "y = x^3 - 3x".to_string(),
        color: ColorRgba::CRIMSON,
        font_size_pt: 12.0,
        bold: true,
    });
    page.shapes.push(ShapeObject {
        id: ObjectId::new(),
        kind: ShapeKind::Line,
        rect_pt: [722.0, 286.0, 711.5, 326.2],
        color: ColorRgba::CRIMSON,
        stroke_width_pt: 1.2,
        fill_color: None,
    });

    // Red intercept dots
    for cx in [548.0_f32, 704.0_f32] {
        page.shapes.push(ShapeObject {
            id: ObjectId::new(),
            kind: ShapeKind::Ellipse,
            rect_pt: [cx - 3.5, 354.0 - 3.5, cx + 3.5, 354.0 + 3.5],
            color: ColorRgba::CRIMSON,
            stroke_width_pt: 1.0,
            fill_color: Some(ColorRgba::CRIMSON),
        });
    }

    // Vector ink curve for y = x^3 - 3x
    let mut curve_pts = Vec::new();
    for i in 0..=64 {
        let t = -2.02 + (4.04 * i as f32 / 64.0);
        let y_val = t.powi(3) - 3.0 * t;
        let px = 626.0 + t * 45.0;
        let py = 354.0 - y_val * 24.0;
        let pressure = 0.48 + 0.42 * ((i as f32 / 64.0) * std::f32::consts::PI).sin();
        curve_pts.push(StrokePoint {
            x: px,
            y: py,
            pressure,
            tilt_x: 0.0,
            tilt_y: 0.0,
            dt_ms: i as u16 * 8,
        });
    }
    page.strokes.push(Stroke::new(
        StrokeId::new(),
        ToolKind::FountainPen,
        ColorRgba::CRIMSON,
        2.6,
        curve_pts,
    ));

    // Local extrema summary box
    page.shapes.push(ShapeObject {
        id: ObjectId::new(),
        kind: ShapeKind::Rectangle,
        rect_pt: [460.0, 472.0, 792.0, 538.0],
        color: ColorRgba::new(220, 135, 148, 220),
        stroke_width_pt: 1.2,
        fill_color: Some(ColorRgba::new(253, 240, 243, 195)),
    });
    page.texts.push(TextObject {
        id: ObjectId::new(),
        rect_pt: [474.0, 480.0, 784.0, 532.0],
        text: "* Local maximum at x = -1 : f(-1) = 2\n* Local minimum at x = 1 : f(1) = -2".to_string(),
        color: ColorRgba::rgb(28, 30, 36),
        font_size_pt: 11.5,
        bold: false,
    });

    page.rebuild_spatial_index();

    let mut page2 = Page::new_paper(PaperSize::A4Landscape, PaperTemplate::Grid, PaperColor::PureWhite);
    page2.texts.push(TextObject {
        id: ObjectId::new(),
        rect_pt: [64.0, 48.0, 600.0, 88.0],
        text: "1.2 Infinite Limits & Asymptotes".to_string(),
        color: ColorRgba::rgb(26, 62, 138),
        font_size_pt: 16.0,
        bold: true,
    });

    let mut page3 = Page::new_paper(PaperSize::A4Landscape, PaperTemplate::Grid, PaperColor::PureWhite);
    page3.texts.push(TextObject {
        id: ObjectId::new(),
        rect_pt: [64.0, 48.0, 600.0, 88.0],
        text: "1.3 Intermediate Value Theorem".to_string(),
        color: ColorRgba::rgb(26, 62, 138),
        font_size_pt: 16.0,
        bold: true,
    });

    let mut page4 = Page::new_paper(PaperSize::A4Landscape, PaperTemplate::Ruled, PaperColor::PureWhite);
    page4.texts.push(TextObject {
        id: ObjectId::new(),
        rect_pt: [64.0, 48.0, 600.0, 88.0],
        text: "1.4 Derivatives & Tangent Slopes".to_string(),
        color: ColorRgba::CRIMSON,
        font_size_pt: 16.0,
        bold: true,
    });

    let page5 = Page::new_paper(PaperSize::A4Landscape, PaperTemplate::Grid, PaperColor::PureWhite);

    doc.pages = vec![page, page2, page3, page4, page5];
    doc
}
