//! Pure helpers for drag-to-size shapes and lasso move / resize / delete on strokes, shapes and texts.

use minote_core::{ColorRgba, ObjectId, PagePoint, PageTransform};
use minote_engine::{
    ImageObject, LassoState, Page, ShapeKind, ShapeObject, ShapeStrokeStyle, Stroke, TapeObject,
    TextObject, is_outer_corner_rotate_hit, normalized_rect, point_hits_shape,
    resolve_lasso_rotate_handle, rotate_images_around, rotate_shapes_around, rotate_texts_around,
    scale_images_in_box, scale_rotate_strokes, scale_shapes_in_box, scale_strokes_anisotropic,
    scale_tapes_in_box, scale_texts_in_box, translate_images, translate_shapes, translate_strokes,
    translate_tapes, translate_texts,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum LassoDragMode {
    Move,
    Resize,
    Rotate,
}

/// A live lasso drag. `before_*` hold the whole page state for one atomic undo step.
pub(crate) struct ActiveLassoTransform {
    pub mode: LassoDragMode,
    pub page_index: usize,
    pub start_pt: PagePoint,
    pub start_angle_rad: f32,
    pub last_delta_rad: f32,
    pub initial_bounds: [f32; 4],
    pub before_strokes: Vec<Stroke>,
    pub before_shapes: Vec<ShapeObject>,
    pub before_texts: Vec<TextObject>,
    pub before_images: Vec<ImageObject>,
    pub before_tapes: Vec<TapeObject>,
    pub changed: bool,
}

pub(crate) struct SelectedContent {
    pub strokes: Vec<Stroke>,
    pub shapes: Vec<ShapeObject>,
    pub texts: Vec<TextObject>,
    pub images: Vec<ImageObject>,
    pub tapes: Vec<TapeObject>,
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
        ..Default::default()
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

/// Starts a move (inside box), resize (bottom-right handle), or rotate (flexible handle / outer corner) drag.
pub(crate) fn begin_lasso_transform(
    lasso: &mut LassoState,
    page: &Page,
    page_index: usize,
    pt: PagePoint,
    xf: &PageTransform,
    viewport_w: f32,
    viewport_h: f32,
) -> Option<ActiveLassoTransform> {
    if !lasso.has_selection() || lasso.page_index != Some(page_index) {
        return None;
    }
    let sb = lasso.selected_bounds?;
    let hit_tol = 15.0 / xf.scale.max(0.25);
    let (resolved_side, _, rot_pos) =
        resolve_lasso_rotate_handle(sb, lasso.rotate_side, xf, viewport_w, viewport_h, 1.0);
    let on_rotate = ((pt.x - rot_pos.x).powi(2) + (pt.y - rot_pos.y).powi(2)).sqrt() <= hit_tol;
    let on_resize = ((pt.x - sb[2]).powi(2) + (pt.y - sb[3]).powi(2)).sqrt() <= hit_tol;
    let on_corner_rot = !on_resize && is_outer_corner_rotate_hit(sb, pt, xf.scale);
    let pad = 6.0 / xf.scale.max(0.25);
    let inside = pt.x >= sb[0] - pad && pt.x <= sb[2] + pad && pt.y >= sb[1] - pad && pt.y <= sb[3] + pad;
    if !on_rotate && !on_corner_rot && !on_resize && !inside {
        return None;
    }
    if on_rotate {
        lasso.rotate_side = resolved_side;
    } else if on_corner_rot {
        lasso.rotate_side = minote_engine::nearest_side_to_point(sb, pt);
    }
    let pivot = PagePoint::new((sb[0] + sb[2]) * 0.5, (sb[1] + sb[3]) * 0.5);
    let mode = if on_rotate || on_corner_rot {
        LassoDragMode::Rotate
    } else if on_resize {
        LassoDragMode::Resize
    } else {
        LassoDragMode::Move
    };
    Some(ActiveLassoTransform {
        mode,
        page_index,
        start_pt: pt,
        start_angle_rad: (pt.y - pivot.y).atan2(pt.x - pivot.x),
        last_delta_rad: 0.0,
        initial_bounds: sb,
        before_strokes: page.strokes.clone(),
        before_shapes: page.shapes.clone(),
        before_texts: page.texts.clone(),
        before_images: page.images.clone(),
        before_tapes: page.tapes.clone(),
        changed: false,
    })
}

fn snap_rotation_angle(delta_rad: f32) -> f32 {
    let deg = delta_rad.to_degrees();
    let nearest_45 = (deg / 45.0).round() * 45.0;
    if (deg - nearest_45).abs() <= 3.5 {
        nearest_45.to_radians()
    } else {
        delta_rad
    }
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
    page.images.clone_from(&tf.before_images);
    page.tapes.clone_from(&tf.before_tapes);
    let ib = tf.initial_bounds;
    match tf.mode {
        LassoDragMode::Move => {
            lasso.preview_box = None;
            let (dx, dy) = (pt.x - tf.start_pt.x, pt.y - tf.start_pt.y);
            translate_strokes(&mut page.strokes, &lasso.selected_strokes, dx, dy);
            translate_shapes(&mut page.shapes, &lasso.selected_shapes, dx, dy);
            translate_texts(&mut page.texts, &lasso.selected_texts, dx, dy);
            translate_images(&mut page.images, &lasso.selected_images, dx, dy);
            translate_tapes(&mut page.tapes, &lasso.selected_tapes, dx, dy);
        }
        LassoDragMode::Resize => {
            lasso.preview_box = None;
            let pivot = PagePoint::new(ib[0], ib[1]);
            let sx = ((pt.x - pivot.x) / (ib[2] - pivot.x).max(8.0)).clamp(0.2, 6.0);
            let sy = ((pt.y - pivot.y) / (ib[3] - pivot.y).max(8.0)).clamp(0.2, 6.0);
            scale_strokes_anisotropic(&mut page.strokes, &lasso.selected_strokes, pivot, sx, sy);
            scale_shapes_in_box(&mut page.shapes, &lasso.selected_shapes, pivot, sx, sy);
            scale_texts_in_box(&mut page.texts, &lasso.selected_texts, pivot, sx, sy);
            scale_images_in_box(&mut page.images, &lasso.selected_images, pivot, sx, sy);
            scale_tapes_in_box(&mut page.tapes, &lasso.selected_tapes, pivot, sx, sy);
        }
        LassoDragMode::Rotate => {
            let pivot = PagePoint::new((ib[0] + ib[2]) * 0.5, (ib[1] + ib[3]) * 0.5);
            let cur_ang = (pt.y - pivot.y).atan2(pt.x - pivot.x);
            let mut delta = cur_ang - tf.start_angle_rad;
            while delta > std::f32::consts::PI {
                delta -= std::f32::consts::TAU;
            }
            while delta < -std::f32::consts::PI {
                delta += std::f32::consts::TAU;
            }
            let snapped = snap_rotation_angle(delta);
            tf.last_delta_rad = snapped;
            scale_rotate_strokes(&mut page.strokes, &lasso.selected_strokes, pivot, 1.0, snapped);
            rotate_shapes_around(&mut page.shapes, &lasso.selected_shapes, pivot, snapped);
            rotate_texts_around(&mut page.texts, &lasso.selected_texts, pivot, snapped);
            rotate_images_around(&mut page.images, &lasso.selected_images, pivot, snapped);
            lasso.preview_box = Some([
                pivot.x,
                pivot.y,
                ((ib[2] - ib[0]) * 0.5).max(4.0),
                ((ib[3] - ib[1]) * 0.5).max(4.0),
                snapped,
            ]);
        }
    }
    page.rebuild_spatial_index();
    lasso.recompute_bounds_with_all(
        &page.strokes,
        &page.shapes,
        &page.texts,
        &page.images,
        &page.tapes,
    );
    tf.changed = true;
}

/// Extracts only the lasso-selected strokes, shapes, texts, and images for delta undo/redo commands.
pub(crate) fn selected_content(lasso: &LassoState, page: &Page) -> SelectedContent {
    SelectedContent {
        strokes: page
            .strokes
            .iter()
            .filter(|s| lasso.selected_strokes.contains(&s.id))
            .cloned()
            .collect(),
        shapes: page
            .shapes
            .iter()
            .filter(|s| lasso.selected_shapes.contains(&s.id))
            .cloned()
            .collect(),
        texts: page
            .texts
            .iter()
            .filter(|t| lasso.selected_texts.contains(&t.id))
            .cloned()
            .collect(),
        images: page
            .images
            .iter()
            .filter(|img| lasso.selected_images.contains(&img.id))
            .cloned()
            .collect(),
        tapes: page
            .tapes
            .iter()
            .filter(|tp| lasso.selected_tapes.contains(&tp.id))
            .cloned()
            .collect(),
    }
}

/// Page content after removing the current lasso selection.
#[cfg(test)]
pub(crate) fn content_without_selection(lasso: &LassoState, page: &Page) -> SelectedContent {
    SelectedContent {
        strokes: page
            .strokes
            .iter()
            .filter(|s| !lasso.selected_strokes.contains(&s.id))
            .cloned()
            .collect(),
        shapes: page
            .shapes
            .iter()
            .filter(|s| !lasso.selected_shapes.contains(&s.id))
            .cloned()
            .collect(),
        texts: page
            .texts
            .iter()
            .filter(|t| !lasso.selected_texts.contains(&t.id))
            .cloned()
            .collect(),
        images: page
            .images
            .iter()
            .filter(|img| !lasso.selected_images.contains(&img.id))
            .cloned()
            .collect(),
        tapes: page
            .tapes
            .iter()
            .filter(|tp| !lasso.selected_tapes.contains(&tp.id))
            .cloned()
            .collect(),
    }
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
        lasso.recompute_bounds_with_images(&page.strokes, &page.shapes, &page.texts, &page.images);
        let xf = PageTransform {
            origin_x: 0.0,
            origin_y: 0.0,
            scale: 1.0,
            width_pt: 595.0,
            height_pt: 842.0,
            rotation_deg: 0,
        };
        let mut tf = begin_lasso_transform(&mut lasso, &page, 0, PagePoint::new(150.0, 130.0), &xf, 1024.0, 720.0)
            .expect("inside selection");
        assert_eq!(tf.mode, LassoDragMode::Move);

        apply_lasso_transform(&mut tf, &mut lasso, &mut page, PagePoint::new(170.0, 140.0));
        apply_lasso_transform(&mut tf, &mut lasso, &mut page, PagePoint::new(160.0, 150.0));
        assert_eq!(page.shapes[0].rect_pt, [110.0, 120.0, 210.0, 180.0]);

        let handle = begin_lasso_transform(&mut lasso, &page, 0, PagePoint::new(210.0, 180.0), &xf, 1024.0, 720.0)
            .expect("handle hit");
        assert_eq!(handle.mode, LassoDragMode::Resize);

        assert_eq!(lasso.rotate_side, minote_engine::RotateHandleSide::Right);
        let (_, _, rot_pt) =
            resolve_lasso_rotate_handle(lasso.selected_bounds.unwrap(), lasso.rotate_side, &xf, 1024.0, 720.0, 1.0);
        let mut rot_tf = begin_lasso_transform(&mut lasso, &page, 0, rot_pt, &xf, 1024.0, 720.0)
            .expect("rotate handle hit");
        assert_eq!(rot_tf.mode, LassoDragMode::Rotate);
        // Drag 90 deg clockwise (right -> bottom of pivot)
        let pivot_y = (lasso.selected_bounds.unwrap()[1] + lasso.selected_bounds.unwrap()[3]) * 0.5;
        let pivot_x = (lasso.selected_bounds.unwrap()[0] + lasso.selected_bounds.unwrap()[2]) * 0.5;
        apply_lasso_transform(&mut rot_tf, &mut lasso, &mut page, PagePoint::new(pivot_x, pivot_y + 40.0));
        assert!((page.shapes[0].rotation_rad - std::f32::consts::FRAC_PI_2).abs() < 0.05);

        // Outer top-left corner outside current bounds also triggers Rotate
        let cur_sb = lasso.selected_bounds.unwrap();
        let corner_tf = begin_lasso_transform(
            &mut lasso,
            &page,
            0,
            PagePoint::new(cur_sb[0] - 8.0, cur_sb[1] - 8.0),
            &xf,
            1024.0,
            720.0,
        )
        .expect("outer corner rotate hit");
        assert_eq!(corner_tf.mode, LassoDragMode::Rotate);

        // Near top edge (<54px): Top handle avoids toolbar by falling back to Right; near right edge: Right flips to Left
        let (resolved_near_top, _, _) = resolve_lasso_rotate_handle(
            [100.0, 20.0, 200.0, 90.0],
            minote_engine::RotateHandleSide::Top,
            &xf,
            1024.0,
            720.0,
            1.0,
        );
        assert_eq!(resolved_near_top, minote_engine::RotateHandleSide::Right);
        let (resolved_near_right, _, _) = resolve_lasso_rotate_handle(
            [920.0, 100.0, 1015.0, 200.0],
            minote_engine::RotateHandleSide::Right,
            &xf,
            1024.0,
            720.0,
            1.0,
        );
        assert_eq!(resolved_near_right, minote_engine::RotateHandleSide::Left);

        assert!(begin_lasso_transform(&mut lasso, &page, 0, PagePoint::new(600.0, 600.0), &xf, 1024.0, 720.0).is_none());
        assert!(begin_lasso_transform(&mut lasso, &page, 1, PagePoint::new(150.0, 150.0), &xf, 1024.0, 720.0).is_none());

        let remaining = content_without_selection(&lasso, &page);
        assert!(remaining.shapes.is_empty());
    }
}
