//! Behavioral brush curves, chisel-tip modeling, contour extrusion, and AA mesh generation.

mod behaviors;
mod extruder;

pub use behaviors::{BrushTipSpec, TaperProfile, compute_stroke_radii, width_for_point};
pub use extruder::{
    StrokeAaMesh, StrokeAaVertex, StrokeContour, StrokeSegment, build_chisel_highlighter_contour,
    build_stroke_aa_mesh, build_stroke_contour, build_stroke_segments,
};
