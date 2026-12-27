//! Spatial index, lasso selection/transforms, and partial stroke eraser.

mod eraser;
mod lasso;
mod spatial_index;

pub use eraser::erase_partial_stroke;
pub use lasso::{
    LassoState, RotateHandleSide, is_outer_corner_rotate_hit, lasso_rotate_handle_pos,
    nearest_side_to_point, normalized_rect, point_hits_image, point_hits_shape, point_hits_tape,
    point_hits_text, point_in_polygon, recolor_strokes, resolve_lasso_rotate_handle,
    rotate_handle_side_by_angle, rotate_images_around, rotate_shapes_around, rotate_texts_around,
    rotated_rect_bounds, scale_images_in_box, scale_shapes_in_box, scale_strokes_anisotropic,
    scale_rotate_strokes, scale_tapes_in_box, scale_texts_in_box, side_midpoint_and_handle,
    translate_images, translate_shapes, translate_strokes, translate_tapes, translate_texts,
};
pub use spatial_index::{IndexedStroke, StrokeSpatialIndex};
#[cfg(test)]
mod tests {
    use super::*;
    use minote_core::{ColorRgba, ObjectId, PagePoint, StrokeId};
    use crate::document::{ShapeKind, ShapeObject};
    use crate::ink::{Stroke, StrokePoint};
    use minote_core::ToolKind;

    #[test]
    fn partial_eraser_splits_stroke_and_updates_rtree() {
        let pts: Vec<StrokePoint> = (0..10)
            .map(|i| StrokePoint {
                x: i as f32 * 10.0,
                y: 50.0,
                pressure: 0.7,
                tilt_x: 0.0,
                tilt_y: 0.0,
                dt_ms: i as u16 * 5,
            })
            .collect();
        let s = Stroke::new(
            StrokeId::new(),
            ToolKind::BallpointPen,
            ColorRgba::BLACK,
            2.0,
            pts,
        );
        let (changed, parts) = erase_partial_stroke(&s, PagePoint::new(45.0, 50.0), 12.0);
        assert!(changed);
        assert_eq!(parts.len(), 2);

        let idx = StrokeSpatialIndex::build(&parts);
        assert_eq!(idx.query_rect(0.0, 40.0, 35.0, 60.0).len(), 1);
    }

    fn mk_shape(kind: ShapeKind, rect: [f32; 4]) -> ShapeObject {
        ShapeObject {
            id: ObjectId::new(),
            kind,
            rect_pt: rect,
            color: ColorRgba::BLACK,
            stroke_width_pt: 2.0,
            fill_color: None,
            stroke_style: crate::document::ShapeStrokeStyle::Solid,
            ..Default::default()
        }
    }

    #[test]
    fn lasso_taps_selects_and_transforms_shapes() {
        let axes = mk_shape(ShapeKind::CoordSystem2D, [100.0, 100.0, 300.0, 260.0]);
        let grid = mk_shape(ShapeKind::Grid, [400.0, 100.0, 520.0, 200.0]);
        let rect = mk_shape(ShapeKind::Rectangle, [100.0, 400.0, 200.0, 460.0]);
        assert!(point_hits_shape(PagePoint::new(200.0, 100.0), &axes, 8.0));
        assert!(!point_hits_shape(PagePoint::new(150.0, 130.0), &axes, 8.0));
        assert!(point_hits_shape(PagePoint::new(450.0, 150.0), &grid, 8.0));
        assert!(!point_hits_shape(PagePoint::new(150.0, 430.0), &rect, 8.0));
        assert!(point_hits_shape(PagePoint::new(100.0, 430.0), &rect, 8.0));

        let mut shapes = vec![axes.clone(), grid.clone(), rect.clone()];
        let idx = StrokeSpatialIndex::default();
        let mut lasso = LassoState {
            polygon: vec![PagePoint::new(200.0, 101.0)],
            ..Default::default()
        };
        lasso.select_on_page(2, &[], &idx, &shapes, &[]);
        assert_eq!(lasso.selected_shapes, vec![axes.id]);
        assert_eq!(lasso.page_index, Some(2));
        assert_eq!(lasso.selected_bounds, Some([100.0, 100.0, 300.0, 260.0]));

        translate_shapes(&mut shapes, &lasso.selected_shapes, 10.0, -5.0);
        assert_eq!(shapes[0].rect_pt, [110.0, 95.0, 310.0, 255.0]);
        scale_shapes_in_box(
            &mut shapes,
            &lasso.selected_shapes,
            PagePoint::new(110.0, 95.0),
            2.0,
            0.5,
        );
        assert_eq!(shapes[0].rect_pt, [110.0, 95.0, 510.0, 175.0]);
        assert_eq!(shapes[1].rect_pt, grid.rect_pt);

        let mut region = LassoState {
            polygon: vec![
                PagePoint::new(80.0, 380.0),
                PagePoint::new(260.0, 380.0),
                PagePoint::new(260.0, 480.0),
                PagePoint::new(80.0, 480.0),
            ],
            ..Default::default()
        };
        region.select_on_page(0, &[], &idx, &shapes, &[]);
        assert_eq!(region.selected_shapes, vec![rect.id]);
        region.clear();
        assert!(!region.has_selection());
    }

    #[test]
    fn lasso_select_translate_scale_rotate_image() {
        let mut images = vec![crate::document::ImageObject {
            id: ObjectId::new(),
            rect_pt: [50.0, 80.0, 250.0, 180.0],
            asset_rel_path: "assets/diagram.svg".into(),
            crop_uv: [0.0, 0.0, 1.0, 1.0],
            rotation_rad: 0.0,
        }];
        let idx = StrokeSpatialIndex::build(&[]);
        let mut lasso = LassoState {
            polygon: vec![PagePoint::new(100.0, 120.0)],
            ..Default::default()
        };
        lasso.select_on_page_with_images(0, &[], &idx, &[], &[], &images);
        assert_eq!(lasso.selected_images, vec![images[0].id]);
        assert_eq!(lasso.selected_bounds, Some([50.0, 80.0, 250.0, 180.0]));

        translate_images(&mut images, &lasso.selected_images, 20.0, 10.0);
        assert_eq!(images[0].rect_pt, [70.0, 90.0, 270.0, 190.0]);
        scale_images_in_box(
            &mut images,
            &lasso.selected_images,
            PagePoint::new(70.0, 90.0),
            1.5,
            2.0,
        );
        assert_eq!(images[0].rect_pt, [70.0, 90.0, 370.0, 290.0]);
        rotate_images_around(
            &mut images,
            &lasso.selected_images,
            PagePoint::new(220.0, 190.0),
            std::f32::consts::FRAC_PI_2,
        );
        assert!((images[0].rotation_rad - std::f32::consts::FRAC_PI_2).abs() < 1e-4);
    }
}
