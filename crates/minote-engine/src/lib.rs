pub mod brush;
pub mod document;
pub mod ink;
pub mod library;
pub mod ruler;
pub mod sample_doc;
pub mod selection;
pub mod smart_shape;
pub mod smart_stroke;
pub mod viewport;

pub use brush::{
    BrushTipSpec, StrokeAaMesh, StrokeAaVertex, StrokeContour, StrokeSegment, TaperProfile,
    build_chisel_highlighter_contour, build_stroke_aa_mesh, build_stroke_contour,
    build_stroke_segments, compute_stroke_radii, width_for_point,
};
pub use document::{
    DocumentKind, ImageObject, NoteDocument, Page, PageBackground, ShapeKind, ShapeObject,
    ShapeStrokeStyle, TapeObject, TextAlign, TextFontFamily, TextObject, TextRun,
};
pub use ink::{
    LaserTrailPoint, LiveStrokeState, MAX_UPSAMPLE_DIVISIONS, ModeledStrokePoint, OneEuroFilter,
    RawStrokeSample, SlidingWindowConfig, SlidingWindowModeler, Stroke, StrokeBuilder, StrokePoint,
    catmull_rom_resample, prediction_fade_opacity,
};
pub use ink_stroke_modeler_rs;
pub use library::{DocumentSummary, FolderItem, LibraryFilter};
pub use ruler::RulerState;
pub use sample_doc::create_sample_calculus_notebook;
pub use selection::{
    LassoState, RotateHandleSide, StrokeSpatialIndex, erase_partial_stroke,
    is_outer_corner_rotate_hit, lasso_rotate_handle_pos, nearest_side_to_point, normalized_rect,
    point_hits_image, point_hits_shape, point_hits_tape, point_hits_text,
    resolve_lasso_rotate_handle, rotate_handle_side_by_angle, rotate_images_around,
    rotate_shapes_around, rotate_texts_around, scale_images_in_box, scale_shapes_in_box,
    scale_strokes_anisotropic, scale_rotate_strokes, scale_tapes_in_box, scale_texts_in_box,
    side_midpoint_and_handle, translate_images, translate_shapes, translate_strokes,
    translate_tapes, translate_texts,
};
pub use smart_shape::recognize_smart_shape;
pub use smart_stroke::SmartStrokeMode;
pub use viewport::{PageLayoutMode, PlacedPage, TileRequestSpec, ViewportEngine, ZoomFit};
