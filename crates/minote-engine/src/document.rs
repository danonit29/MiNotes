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

    // Header highlight + title
    page.shapes.push(ShapeObject {
        id: ObjectId::new(),
        kind: ShapeKind::Rectangle,
        rect_pt: [180.0, 44.0, 640.0, 88.0],
        color: ColorRgba::new(211, 50, 64, 55),
        stroke_width_pt: 0.0,
        fill_color: Some(ColorRgba::new(249, 223, 226, 180)),
    });
    page.texts.push(TextObject {
        id: ObjectId::new(),
        rect_pt: [200.0, 52.0, 620.0, 84.0],
        text: "Chapter 1. Limits and Continuity".to_string(),
        color: ColorRgba::BLACK,
        font_size_pt: 22.0,
        bold: true,
    });

    // Definition box
    page.shapes.push(ShapeObject {
        id: ObjectId::new(),
        kind: ShapeKind::Rectangle,
        rect_pt: [56.0, 140.0, 405.0, 250.0],
        color: ColorRgba::new(211, 50, 64, 180),
        stroke_width_pt: 1.5,
        fill_color: Some(ColorRgba::new(253, 240, 242, 170)),
    });
    page.texts.push(TextObject {
        id: ObjectId::new(),
        rect_pt: [72.0, 154.0, 390.0, 240.0],
        text: "Definition: lim(x->a) f(x) = L iff for every eps > 0,\nthere exists delta > 0 such that |f(x) - L| < eps."
            .to_string(),
        color: ColorRgba::rgb(40, 40, 48),
        font_size_pt: 12.5,
        bold: false,
    });

    // Axes for cubic function y = x^3 - 3x
    page.shapes.push(ShapeObject {
        id: ObjectId::new(),
        kind: ShapeKind::Line,
        rect_pt: [480.0, 350.0, 770.0, 350.0],
        color: ColorRgba::rgb(40, 42, 48),
        stroke_width_pt: 1.6,
        fill_color: None,
    });
    page.shapes.push(ShapeObject {
        id: ObjectId::new(),
        kind: ShapeKind::Line,
        rect_pt: [625.0, 220.0, 625.0, 480.0],
        color: ColorRgba::rgb(40, 42, 48),
        stroke_width_pt: 1.6,
        fill_color: None,
    });
    page.texts.push(TextObject {
        id: ObjectId::new(),
        rect_pt: [480.0, 178.0, 720.0, 210.0],
        text: "3. Graph of y = x^3 - 3x".to_string(),
        color: ColorRgba::BLUE,
        font_size_pt: 15.0,
        bold: true,
    });

    // Vector ink curve for y = x^3 - 3x
    let mut curve_pts = Vec::new();
    for i in 0..=60 {
        let t = -2.05 + (4.1 * i as f32 / 60.0);
        let y_val = t.powi(3) - 3.0 * t;
        let px = 625.0 + t * 55.0;
        let py = 350.0 - y_val * 32.0;
        let pressure = 0.45 + 0.45 * ((i as f32 / 60.0) * std::f32::consts::PI).sin();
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
        3.0,
        curve_pts,
    ));

    // Sample revision tape for active recall
    page.tapes.push(TapeObject {
        id: ObjectId::new(),
        rect_pt: [56.0, 310.0, 260.0, 344.0],
        color: ColorRgba::rgb(211, 50, 64),
        revealed: false,
    });
    page.texts.push(TextObject {
        id: ObjectId::new(),
        rect_pt: [64.0, 315.0, 255.0, 340.0],
        text: "Answer: lim(x->2) = 4 (Click Tape!)".to_string(),
        color: ColorRgba::BLACK,
        font_size_pt: 12.0,
        bold: true,
    });

    page.rebuild_spatial_index();
    doc.pages = vec![
        page,
        Page::new_paper(
            PaperSize::A4Landscape,
            PaperTemplate::Ruled,
            PaperColor::WarmCream,
        ),
    ];
    doc
}
