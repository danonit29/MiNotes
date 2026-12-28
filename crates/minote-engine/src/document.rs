use std::path::PathBuf;

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

use minote_core::{
    ColorRgba, DocId, FolderId, ObjectId, PageId, PageRevisions, PaperColor, PaperSize,
    PaperTemplate,
};
use minote_pdf::ReadingColors;

use crate::ink::Stroke;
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

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum ShapeStrokeStyle {
    #[default]
    Solid,
    Dashed,
    Dotted,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ShapeObject {
    pub id: ObjectId,
    pub kind: ShapeKind,
    pub rect_pt: [f32; 4],
    pub color: ColorRgba,
    pub stroke_width_pt: f32,
    pub fill_color: Option<ColorRgba>,
    #[serde(default)]
    pub stroke_style: ShapeStrokeStyle,
    #[serde(default)]
    pub rotation_rad: f32,
}

impl Default for ShapeObject {
    fn default() -> Self {
        Self {
            id: ObjectId::new(),
            kind: ShapeKind::Rectangle,
            rect_pt: [0.0, 0.0, 0.0, 0.0],
            color: ColorRgba::BLACK,
            stroke_width_pt: 2.0,
            fill_color: None,
            stroke_style: ShapeStrokeStyle::Solid,
            rotation_rad: 0.0,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum TextAlign {
    #[default]
    Left,
    Center,
    Right,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum TextFontFamily {
    #[default]
    Sans,
    Handwriting,
    Serif,
    Mono,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TextRun {
    /// Inclusive UTF-16 code-unit start index within `TextObject.text`.
    pub start: usize,
    /// Exclusive UTF-16 code-unit end index within `TextObject.text`.
    pub end: usize,
    #[serde(default)]
    pub color: Option<ColorRgba>,
    #[serde(default)]
    pub font_size_pt: Option<f32>,
    #[serde(default)]
    pub bold: Option<bool>,
    #[serde(default)]
    pub italic: Option<bool>,
    #[serde(default)]
    pub font_family: Option<TextFontFamily>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TextObject {
    pub id: ObjectId,
    pub rect_pt: [f32; 4],
    pub text: String,
    pub color: ColorRgba,
    pub font_size_pt: f32,
    pub bold: bool,
    #[serde(default)]
    pub italic: bool,
    #[serde(default)]
    pub align: TextAlign,
    #[serde(default)]
    pub font_family: TextFontFamily,
    #[serde(default)]
    pub bg_color: Option<ColorRgba>,
    #[serde(default)]
    pub border_color: Option<ColorRgba>,
    #[serde(default)]
    pub bullet_list: bool,
    #[serde(default)]
    pub rotation_rad: f32,
    #[serde(default)]
    pub spans: Vec<TextRun>,
}

impl Default for TextObject {
    fn default() -> Self {
        Self {
            id: ObjectId::new(),
            rect_pt: [0.0, 0.0, 260.0, 44.0],
            text: String::new(),
            color: ColorRgba::BLACK,
            font_size_pt: 16.0,
            bold: false,
            italic: false,
            align: TextAlign::Left,
            font_family: TextFontFamily::Sans,
            bg_color: None,
            border_color: None,
            bullet_list: false,
            rotation_rad: 0.0,
            spans: Vec::new(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ImageObject {
    pub id: ObjectId,
    pub rect_pt: [f32; 4],
    pub asset_rel_path: String,
    pub crop_uv: [f32; 4],
    #[serde(default)]
    pub rotation_rad: f32,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TapeObject {
    pub id: ObjectId,
    pub rect_pt: [f32; 4],
    pub color: ColorRgba,
    pub revealed: bool,
}

/// Tracks the in-memory hydration state of a page's `.ink` payload.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum PageLoadState {
    /// Page metadata is in memory; `.ink` has not been read from disk yet.
    #[default]
    Unloaded,
    /// Page `.ink` was successfully loaded from disk (or page was created in memory).
    Loaded,
    /// Reading/decoding `.ink` failed; never overwrite this page's `.ink` file on save.
    Failed,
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
