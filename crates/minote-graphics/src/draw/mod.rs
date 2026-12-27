//! Ink, geometric shape, and interactive overlay drawing modules.

mod image_draw;
mod overlay_draw;
mod shape_draw;
mod stroke_draw;

pub use image_draw::{probe_image_natural_size, rasterize_image_object_straight_rgba};
pub(crate) use image_draw::premul_to_straight_rgba;
pub(crate) use overlay_draw::{
    draw_laser_trail, draw_lasso_polygon, draw_overlay_cursor, draw_ruler, draw_selection_box,
};
pub(crate) use shape_draw::{draw_page_objects, draw_page_tapes, draw_shape_object};
pub(crate) use stroke_draw::{draw_live_stroke, draw_strokes_layered, draw_vector_stroke};
