//! Sample notebook generator for first-run seeded workspace data.

use minote_core::{
    ColorRgba, FolderId, ObjectId, PaperColor, PaperSize, PaperTemplate, StrokeId, ToolKind,
};

use crate::document::{NoteDocument, Page, ShapeKind, ShapeObject, ShapeStrokeStyle, TextObject};
use crate::ink::{Stroke, StrokePoint};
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
        stroke_style: ShapeStrokeStyle::Solid,
        fill_color: Some(ColorRgba::new(249, 220, 226, 210)),
        ..Default::default()
    });
    page.texts.push(TextObject {
        id: ObjectId::new(),
        rect_pt: [192.0, 32.0, 654.0, 64.0],
        text: "Chapter 1. Limits and Continuity".to_string(),
        color: ColorRgba::rgb(24, 24, 28),
        font_size_pt: 21.0,
        bold: true,
        ..Default::default()
    });

    // Center column divider line
    page.shapes.push(ShapeObject {
        id: ObjectId::new(),
        kind: ShapeKind::Line,
        rect_pt: [436.0, 92.0, 436.0, 560.0],
        color: ColorRgba::rgb(138, 152, 198),
        stroke_width_pt: 1.0,
        stroke_style: ShapeStrokeStyle::Solid,
        fill_color: None,
        ..Default::default()
    });

    // Left column: Section 1 highlight + heading
    page.shapes.push(ShapeObject {
        id: ObjectId::new(),
        kind: ShapeKind::Rectangle,
        rect_pt: [52.0, 92.0, 272.0, 120.0],
        color: ColorRgba::TRANSPARENT,
        stroke_width_pt: 0.0,
        stroke_style: ShapeStrokeStyle::Solid,
        fill_color: Some(ColorRgba::new(212, 229, 252, 215)),
        ..Default::default()
    });
    page.texts.push(TextObject {
        id: ObjectId::new(),
        rect_pt: [60.0, 95.0, 268.0, 118.0],
        text: "1. Limit of a function".to_string(),
        color: ColorRgba::rgb(26, 62, 138),
        font_size_pt: 14.5,
        bold: true,
        ..Default::default()
    });

    // Definition box
    page.shapes.push(ShapeObject {
        id: ObjectId::new(),
        kind: ShapeKind::Rectangle,
        rect_pt: [54.0, 134.0, 408.0, 248.0],
        color: ColorRgba::new(220, 135, 148, 220),
        stroke_width_pt: 1.2,
        stroke_style: ShapeStrokeStyle::Solid,
        fill_color: Some(ColorRgba::new(253, 240, 243, 195)),
        ..Default::default()
    });
    page.texts.push(TextObject {
        id: ObjectId::new(),
        rect_pt: [68.0, 145.0, 165.0, 170.0],
        text: "Definition.".to_string(),
        color: ColorRgba::rgb(208, 45, 58),
        font_size_pt: 13.0,
        bold: true,
        ..Default::default()
    });
    page.texts.push(TextObject {
        id: ObjectId::new(),
        rect_pt: [156.0, 145.0, 398.0, 172.0],
        text: "lim(x->a) f(x) = L   if for every e > 0,".to_string(),
        color: ColorRgba::rgb(28, 30, 36),
        font_size_pt: 12.5,
        bold: false,
        ..Default::default()
    });
    page.texts.push(TextObject {
        id: ObjectId::new(),
        rect_pt: [68.0, 176.0, 398.0, 242.0],
        text: "there exists d > 0 such that\n  0 < |x - a| < d  =>  |f(x) - L| < e.".to_string(),
        color: ColorRgba::rgb(28, 30, 36),
        font_size_pt: 12.5,
        bold: false,
        ..Default::default()
    });

    // Example & Solution
    page.shapes.push(ShapeObject {
        id: ObjectId::new(),
        kind: ShapeKind::Rectangle,
        rect_pt: [52.0, 280.0, 144.0, 308.0],
        color: ColorRgba::TRANSPARENT,
        stroke_width_pt: 0.0,
        stroke_style: ShapeStrokeStyle::Solid,
        fill_color: Some(ColorRgba::new(212, 229, 252, 215)),
        ..Default::default()
    });
    page.texts.push(TextObject {
        id: ObjectId::new(),
        rect_pt: [58.0, 283.0, 412.0, 312.0],
        text: "Example.   Evaluate  lim(x->2)  (x^2 - 4) / (x - 2).".to_string(),
        color: ColorRgba::rgb(26, 62, 138),
        font_size_pt: 13.0,
        bold: true,
        ..Default::default()
    });
    page.texts.push(TextObject {
        id: ObjectId::new(),
        rect_pt: [58.0, 330.0, 150.0, 354.0],
        text: "Solution.".to_string(),
        color: ColorRgba::rgb(211, 50, 64),
        font_size_pt: 13.0,
        bold: true,
        ..Default::default()
    });
    page.texts.push(TextObject {
        id: ObjectId::new(),
        rect_pt: [62.0, 366.0, 430.0, 442.0],
        text: "lim(x->2) (x^2-4)/(x-2) = lim(x->2) (x-2)(x+2)/(x-2)\n                                 = lim(x->2) (x + 2)".to_string(),
        color: ColorRgba::rgb(28, 30, 36),
        font_size_pt: 11.2,
        bold: false,
        ..Default::default()
    });
    page.shapes.push(ShapeObject {
        id: ObjectId::new(),
        kind: ShapeKind::Rectangle,
        rect_pt: [216.0, 444.0, 244.0, 470.0],
        color: ColorRgba::TRANSPARENT,
        stroke_width_pt: 0.0,
        stroke_style: ShapeStrokeStyle::Solid,
        fill_color: Some(ColorRgba::new(249, 216, 222, 220)),
        ..Default::default()
    });
    page.texts.push(TextObject {
        id: ObjectId::new(),
        rect_pt: [188.0, 445.0, 270.0, 470.0],
        text: "=  4.".to_string(),
        color: ColorRgba::rgb(28, 30, 36),
        font_size_pt: 14.0,
        bold: true,
        ..Default::default()
    });

    // Right column: Section 2 Continuity
    page.shapes.push(ShapeObject {
        id: ObjectId::new(),
        kind: ShapeKind::Rectangle,
        rect_pt: [454.0, 92.0, 608.0, 120.0],
        color: ColorRgba::TRANSPARENT,
        stroke_width_pt: 0.0,
        stroke_style: ShapeStrokeStyle::Solid,
        fill_color: Some(ColorRgba::new(212, 229, 252, 215)),
        ..Default::default()
    });
    page.texts.push(TextObject {
        id: ObjectId::new(),
        rect_pt: [462.0, 95.0, 620.0, 118.0],
        text: "2. Continuity".to_string(),
        color: ColorRgba::rgb(26, 62, 138),
        font_size_pt: 14.5,
        bold: true,
        ..Default::default()
    });
    page.texts.push(TextObject {
        id: ObjectId::new(),
        rect_pt: [464.0, 132.0, 795.0, 160.0],
        text: "A function f is continuous at a  if".to_string(),
        color: ColorRgba::rgb(28, 30, 36),
        font_size_pt: 12.5,
        bold: false,
        ..Default::default()
    });
    page.shapes.push(ShapeObject {
        id: ObjectId::new(),
        kind: ShapeKind::Rectangle,
        rect_pt: [484.0, 162.0, 672.0, 194.0],
        color: ColorRgba::TRANSPARENT,
        stroke_width_pt: 0.0,
        stroke_style: ShapeStrokeStyle::Solid,
        fill_color: Some(ColorRgba::new(254, 243, 199, 220)),
        ..Default::default()
    });
    page.texts.push(TextObject {
        id: ObjectId::new(),
        rect_pt: [494.0, 166.0, 668.0, 192.0],
        text: "lim(x->a) f(x) = f(a).".to_string(),
        color: ColorRgba::rgb(28, 30, 36),
        font_size_pt: 13.0,
        bold: true,
        ..Default::default()
    });

    // Right column: Section 3 Graph of a function
    page.shapes.push(ShapeObject {
        id: ObjectId::new(),
        kind: ShapeKind::Rectangle,
        rect_pt: [454.0, 214.0, 694.0, 242.0],
        color: ColorRgba::TRANSPARENT,
        stroke_width_pt: 0.0,
        stroke_style: ShapeStrokeStyle::Solid,
        fill_color: Some(ColorRgba::new(212, 229, 252, 215)),
        ..Default::default()
    });
    page.texts.push(TextObject {
        id: ObjectId::new(),
        rect_pt: [462.0, 217.0, 710.0, 240.0],
        text: "3. Graph of a function".to_string(),
        color: ColorRgba::rgb(26, 62, 138),
        font_size_pt: 14.5,
        bold: true,
        ..Default::default()
    });

    // Coordinate axes with arrowheads
    page.shapes.push(ShapeObject {
        id: ObjectId::new(),
        kind: ShapeKind::Arrow,
        rect_pt: [488.0, 354.0, 774.0, 354.0],
        color: ColorRgba::rgb(35, 38, 44),
        stroke_width_pt: 1.5,
        stroke_style: ShapeStrokeStyle::Solid,
        fill_color: None,
        ..Default::default()
    });
    page.shapes.push(ShapeObject {
        id: ObjectId::new(),
        kind: ShapeKind::Arrow,
        rect_pt: [626.0, 448.0, 626.0, 252.0],
        color: ColorRgba::rgb(35, 38, 44),
        stroke_width_pt: 1.5,
        stroke_style: ShapeStrokeStyle::Solid,
        fill_color: None,
        ..Default::default()
    });
    page.texts.push(TextObject {
        id: ObjectId::new(),
        rect_pt: [634.0, 250.0, 654.0, 272.0],
        text: "y".to_string(),
        color: ColorRgba::rgb(28, 30, 36),
        font_size_pt: 12.5,
        bold: true,
        ..Default::default()
    });
    page.texts.push(TextObject {
        id: ObjectId::new(),
        rect_pt: [780.0, 344.0, 800.0, 366.0],
        text: "x".to_string(),
        color: ColorRgba::rgb(28, 30, 36),
        font_size_pt: 12.5,
        bold: true,
        ..Default::default()
    });
    page.texts.push(TextObject {
        id: ObjectId::new(),
        rect_pt: [534.0, 358.0, 562.0, 378.0],
        text: "-1".to_string(),
        color: ColorRgba::rgb(48, 50, 58),
        font_size_pt: 10.5,
        bold: false,
        ..Default::default()
    });
    page.texts.push(TextObject {
        id: ObjectId::new(),
        rect_pt: [610.0, 358.0, 624.0, 378.0],
        text: "0".to_string(),
        color: ColorRgba::rgb(48, 50, 58),
        font_size_pt: 10.5,
        bold: false,
        ..Default::default()
    });
    page.texts.push(TextObject {
        id: ObjectId::new(),
        rect_pt: [704.0, 358.0, 722.0, 378.0],
        text: "1".to_string(),
        color: ColorRgba::rgb(48, 50, 58),
        font_size_pt: 10.5,
        bold: false,
        ..Default::default()
    });

    // Label callout y = x^3 - 3x
    page.shapes.push(ShapeObject {
        id: ObjectId::new(),
        kind: ShapeKind::Rectangle,
        rect_pt: [684.0, 258.0, 796.0, 286.0],
        color: ColorRgba::CRIMSON,
        stroke_width_pt: 1.2,
        stroke_style: ShapeStrokeStyle::Solid,
        fill_color: Some(ColorRgba::new(253, 240, 243, 220)),
        ..Default::default()
    });
    page.texts.push(TextObject {
        id: ObjectId::new(),
        rect_pt: [692.0, 261.0, 792.0, 284.0],
        text: "y = x^3 - 3x".to_string(),
        color: ColorRgba::CRIMSON,
        font_size_pt: 12.0,
        bold: true,
        ..Default::default()
    });
    page.shapes.push(ShapeObject {
        id: ObjectId::new(),
        kind: ShapeKind::Line,
        rect_pt: [722.0, 286.0, 711.5, 326.2],
        color: ColorRgba::CRIMSON,
        stroke_width_pt: 1.2,
        stroke_style: ShapeStrokeStyle::Solid,
        fill_color: None,
        ..Default::default()
    });

    // Red intercept dots
    for cx in [548.0_f32, 704.0_f32] {
        page.shapes.push(ShapeObject {
            id: ObjectId::new(),
            kind: ShapeKind::Ellipse,
            rect_pt: [cx - 3.5, 354.0 - 3.5, cx + 3.5, 354.0 + 3.5],
            color: ColorRgba::CRIMSON,
            stroke_width_pt: 1.0,
            stroke_style: ShapeStrokeStyle::Solid,
        fill_color: Some(ColorRgba::CRIMSON),
        ..Default::default()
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
        stroke_style: ShapeStrokeStyle::Solid,
        fill_color: Some(ColorRgba::new(253, 240, 243, 195)),
        ..Default::default()
    });
    page.texts.push(TextObject {
        id: ObjectId::new(),
        rect_pt: [474.0, 480.0, 784.0, 532.0],
        text: "* Local maximum at x = -1 : f(-1) = 2\n* Local minimum at x = 1 : f(1) = -2".to_string(),
        color: ColorRgba::rgb(28, 30, 36),
        font_size_pt: 11.5,
        bold: false,
        ..Default::default()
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
        ..Default::default()
    });

    let mut page3 = Page::new_paper(PaperSize::A4Landscape, PaperTemplate::Grid, PaperColor::PureWhite);
    page3.texts.push(TextObject {
        id: ObjectId::new(),
        rect_pt: [64.0, 48.0, 600.0, 88.0],
        text: "1.3 Intermediate Value Theorem".to_string(),
        color: ColorRgba::rgb(26, 62, 138),
        font_size_pt: 16.0,
        bold: true,
        ..Default::default()
    });

    let mut page4 = Page::new_paper(PaperSize::A4Landscape, PaperTemplate::Ruled, PaperColor::PureWhite);
    page4.texts.push(TextObject {
        id: ObjectId::new(),
        rect_pt: [64.0, 48.0, 600.0, 88.0],
        text: "1.4 Derivatives & Tangent Slopes".to_string(),
        color: ColorRgba::CRIMSON,
        font_size_pt: 16.0,
        bold: true,
        ..Default::default()
    });

    let page5 = Page::new_paper(PaperSize::A4Landscape, PaperTemplate::Grid, PaperColor::PureWhite);

    doc.pages = vec![page, page2, page3, page4, page5];
    doc
}
