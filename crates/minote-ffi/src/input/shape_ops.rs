//! Pure helpers for drag-to-size shapes and lasso move / resize / delete on strokes, shapes and texts.

use minote_core::{ColorRgba, ObjectId, PagePoint};
use minote_engine::{
    LassoState, Page, ShapeKind, ShapeObject, ShapeStrokeStyle, Stroke, TextObject, normalized_rect,
    point_hits_shape, scale_shapes_in_box, scale_strokes_anisotropic, scale_texts_in_box,
    translate_shapes, translate_strokes, translate_texts,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum LassoDragMode {
    Move,
    Resize,
}

/// A live lasso drag. `before_*` hold the whole page state for one atomic undo step.
pub(crate) struct ActiveLassoTransform {
    pub mode: LassoDragMode,
    pub page_index: usize,
    pub start_pt: PagePoint,
    pub initial_bounds: [f32; 4],
    pub before_strokes: Vec<Stroke>,
    pub before_shapes: Vec<ShapeObject>,
    pub before_texts: Vec<TextObject>,
    pub changed: bool,
}

pub(crate) fn shape_kind_from_str(kind: &str) -> ShapeKind {
    match kind {
        "line" => ShapeKind::Line,
        "arrow" => ShapeKind::Arrow,
        "ellipse" => ShapeKind::Ellipse,
        "triangle" => ShapeKind::Triangle,
        "diamond" => ShapeKind::Diamond,
        "rounded_rect" => ShapeKind::RoundedRectangle,
        "elbow_arrow" => ShapeKind::ElbowArrow,
        "curved_arrow" => ShapeKind::CurvedArrow,
        "coord_2d" => ShapeKind::CoordSystem2D,
        "grid" => ShapeKind::Grid,
        _ => ShapeKind::Rectangle,
    }
}

pub(crate) fn shape_kind_to_str(kind: ShapeKind) -> &'static str {
    match kind {
        ShapeKind::Line => "line",
        ShapeKind::Arrow => "arrow",
        ShapeKind::Rectangle => "rectangle",
        ShapeKind::Ellipse => "ellipse",
        ShapeKind::Triangle => "triangle",
        ShapeKind::Diamond => "diamond",
        ShapeKind::RoundedRectangle => "rounded_rect",
        ShapeKind::ElbowArrow => "elbow_arrow",
        ShapeKind::CurvedArrow => "curved_arrow",
        ShapeKind::CoordSystem2D => "coord_2d",
        ShapeKind::Grid => "grid",
    }
}

/// Builds the shape produced by a drag from `p0` to `p1`; a near-zero drag yields a sensible default size.
pub(crate) fn build_drag_shape(
    kind: ShapeKind,
    p0: PagePoint,
    p1: PagePoint,
    color: ColorRgba,
    stroke_width_pt: f32,
    fill_enabled: bool,
    stroke_style: ShapeStrokeStyle,
) -> ShapeObject {
    let dist = ((p1.x - p0.x).powi(2) + (p1.y - p0.y).powi(2)).sqrt();
    let directional = matches!(
        kind,
        ShapeKind::Line | ShapeKind::Arrow | ShapeKind::ElbowArrow | ShapeKind::CurvedArrow
    );
    let rect_pt = if dist < 6.0 {
        if directional {
            [p0.x, p0.y, p0.x + 120.0, p0.y + 40.0]
        } else {
            [p0.x - 90.0, p0.y - 70.0, p0.x + 90.0, p0.y + 70.0]
        }
    } else if directional {
        [p0.x, p0.y, p1.x, p1.y]
    } else {
        [p0.x.min(p1.x), p0.y.min(p1.y), p0.x.max(p1.x), p0.y.max(p1.y)]
    };
    let closed = matches!(
        kind,
        ShapeKind::Rectangle
            | ShapeKind::RoundedRectangle
            | ShapeKind::Ellipse
            | ShapeKind::Triangle
            | ShapeKind::Diamond
    );
    ShapeObject {
        id: ObjectId::new(),
        kind,
        rect_pt,
        color,
        stroke_width_pt: stroke_width_pt.clamp(1.0, 8.0),
        fill_color: (fill_enabled && closed).then_some(ColorRgba::new(color.r, color.g, color.b, 56)),
        stroke_style,
    }
}

/// Eraser hit test: like a normal hit, but a grid block is only erased by touching its border so that
/// erasing handwriting written on top of a grid never wipes the whole grid.
pub(crate) fn eraser_hits_shape(pt: PagePoint, shape: &ShapeObject, radius: f32) -> bool {
    if shape.kind == ShapeKind::Grid {
        let r = normalized_rect(shape.rect_pt);
        let inside_outer =
            pt.x >= r[0] - radius && pt.x <= r[2] + radius && pt.y >= r[1] - radius && pt.y <= r[3] + radius;
        let inside_inner =
            pt.x > r[0] + radius && pt.x < r[2] - radius && pt.y > r[1] + radius && pt.y < r[3] - radius;
        return inside_outer && !inside_inner;
    }
    point_hits_shape(pt, shape, radius)
}

/// Starts a move (inside the selection box) or resize (bottom-right handle) drag if `pt` hits the selection.
pub(crate) fn begin_lasso_transform(
    lasso: &LassoState,
    page: &Page,
    page_index: usize,
    pt: PagePoint,
) -> Option<ActiveLassoTransform> {
    if !lasso.has_selection() || lasso.page_index != Some(page_index) {
        return None;
    }
    let sb = lasso.selected_bounds?;
    let on_handle = ((pt.x - sb[2]).powi(2) + (pt.y - sb[3]).powi(2)).sqrt() <= 12.0;
    let inside = pt.x >= sb[0] - 6.0 && pt.x <= sb[2] + 6.0 && pt.y >= sb[1] - 6.0 && pt.y <= sb[3] + 6.0;
    if !on_handle && !inside {
        return None;
    }
    Some(ActiveLassoTransform {
        mode: if on_handle {
            LassoDragMode::Resize
        } else {
            LassoDragMode::Move
        },
        page_index,
        start_pt: pt,
        initial_bounds: sb,
        before_strokes: page.strokes.clone(),
        before_shapes: page.shapes.clone(),
        before_texts: page.texts.clone(),
        changed: false,
    })
}

/// Re-applies the drag from the pristine `before_*` snapshot so repeated pointer moves never accumulate error.
pub(crate) fn apply_lasso_transform(
    tf: &mut ActiveLassoTransform,
    lasso: &mut LassoState,
    page: &mut Page,
    pt: PagePoint,
) {
    page.strokes.clone_from(&tf.before_strokes);
    page.shapes.clone_from(&tf.before_shapes);
    page.texts.clone_from(&tf.before_texts);
    let ib = tf.initial_bounds;
    match tf.mode {
        LassoDragMode::Move => {
            let (dx, dy) = (pt.x - tf.start_pt.x, pt.y - tf.start_pt.y);
            translate_strokes(&mut page.strokes, &lasso.selected_strokes, dx, dy);
            translate_shapes(&mut page.shapes, &lasso.selected_shapes, dx, dy);
            translate_texts(&mut page.texts, &lasso.selected_texts, dx, dy);
        }
        LassoDragMode::Resize => {
            let pivot = PagePoint::new(ib[0], ib[1]);
            let sx = ((pt.x - pivot.x) / (ib[2] - pivot.x).max(8.0)).clamp(0.2, 6.0);
            let sy = ((pt.y - pivot.y) / (ib[3] - pivot.y).max(8.0)).clamp(0.2, 6.0);
            scale_strokes_anisotropic(&mut page.strokes, &lasso.selected_strokes, pivot, sx, sy);
            scale_shapes_in_box(&mut page.shapes, &lasso.selected_shapes, pivot, sx, sy);
            scale_texts_in_box(&mut page.texts, &lasso.selected_texts, pivot, sx, sy);
        }
    }
    page.rebuild_spatial_index();
    lasso.recompute_bounds(&page.strokes, &page.shapes, &page.texts);
    tf.changed = true;
}

/// Extracts only the lasso-selected strokes, shapes, and texts for delta undo/redo commands.
pub(crate) fn selected_content(
    lasso: &LassoState,
    page: &Page,
) -> (Vec<Stroke>, Vec<ShapeObject>, Vec<TextObject>) {
    (
        page.strokes
            .iter()
            .filter(|s| lasso.selected_strokes.contains(&s.id))
            .cloned()
            .collect(),
        page.shapes
            .iter()
            .filter(|s| lasso.selected_shapes.contains(&s.id))
            .cloned()
            .collect(),
        page.texts
            .iter()
            .filter(|t| lasso.selected_texts.contains(&t.id))
            .cloned()
            .collect(),
    )
}

/// Page content after removing the current lasso selection: `(strokes, shapes, texts)`.
#[cfg(test)]
pub(crate) fn content_without_selection(
    lasso: &LassoState,
    page: &Page,
) -> (Vec<Stroke>, Vec<ShapeObject>, Vec<TextObject>) {
    (
        page.strokes
            .iter()
            .filter(|s| !lasso.selected_strokes.contains(&s.id))
            .cloned()
            .collect(),
        page.shapes
            .iter()
            .filter(|s| !lasso.selected_shapes.contains(&s.id))
            .cloned()
            .collect(),
        page.texts
            .iter()
            .filter(|t| !lasso.selected_texts.contains(&t.id))
            .cloned()
            .collect(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use minote_core::{PaperColor, PaperSize, PaperTemplate};

    fn test_page() -> Page {
        let mut page = Page::new_paper(PaperSize::A4Portrait, PaperTemplate::Grid, PaperColor::PureWhite);
        page.shapes.push(build_drag_shape(
            ShapeKind::Rectangle,
            PagePoint::new(100.0, 100.0),
            PagePoint::new(200.0, 160.0),
            ColorRgba::BLACK,
            2.0,
            false,
            ShapeStrokeStyle::Solid,
        ));
        page
    }

    #[test]
    fn tiny_drag_makes_default_sized_shape_and_real_drag_keeps_bounds() {
        let tiny = build_drag_shape(
            ShapeKind::Grid,
            PagePoint::new(300.0, 300.0),
            PagePoint::new(301.0, 301.0),
            ColorRgba::BLACK,
            2.0,
            false,
            ShapeStrokeStyle::Solid,
        );
        assert_eq!(tiny.rect_pt, [210.0, 230.0, 390.0, 370.0]);
        let drag = build_drag_shape(
            ShapeKind::Rectangle,
            PagePoint::new(200.0, 160.0),
            PagePoint::new(100.0, 100.0),
            ColorRgba::BLACK,
            2.0,
            true,
            ShapeStrokeStyle::Solid,
        );
        assert_eq!(drag.rect_pt, [100.0, 100.0, 200.0, 160.0]);
        assert!(drag.fill_color.is_some());
        let arrow = build_drag_shape(
            ShapeKind::Arrow,
            PagePoint::new(200.0, 160.0),
            PagePoint::new(100.0, 100.0),
            ColorRgba::BLACK,
            2.0,
            true,
            ShapeStrokeStyle::Solid,
        );
        assert_eq!(arrow.rect_pt, [200.0, 160.0, 100.0, 100.0]);
        assert!(arrow.fill_color.is_none());
    }

    #[test]
    fn lasso_move_and_resize_are_idempotent_from_snapshot() {
        let mut page = test_page();
        let mut lasso = LassoState::default();
        lasso.selected_shapes.push(page.shapes[0].id);
        lasso.page_index = Some(0);
        lasso.recompute_bounds(&page.strokes, &page.shapes, &page.texts);
        let mut tf =
            begin_lasso_transform(&lasso, &page, 0, PagePoint::new(150.0, 130.0)).expect("inside selection");
        assert_eq!(tf.mode, LassoDragMode::Move);

        apply_lasso_transform(&mut tf, &mut lasso, &mut page, PagePoint::new(170.0, 140.0));
        apply_lasso_transform(&mut tf, &mut lasso, &mut page, PagePoint::new(160.0, 150.0));
        assert_eq!(page.shapes[0].rect_pt, [110.0, 120.0, 210.0, 180.0]);

        let handle =
            begin_lasso_transform(&lasso, &page, 0, PagePoint::new(210.0, 180.0)).expect("handle hit");
        assert_eq!(handle.mode, LassoDragMode::Resize);
        assert!(begin_lasso_transform(&lasso, &page, 0, PagePoint::new(600.0, 600.0)).is_none());
        assert!(begin_lasso_transform(&lasso, &page, 1, PagePoint::new(150.0, 150.0)).is_none());

        let (_, shapes, _) = content_without_selection(&lasso, &page);
        assert!(shapes.is_empty());
    }
}
