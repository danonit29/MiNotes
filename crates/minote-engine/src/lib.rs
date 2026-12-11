pub mod brush;
pub mod document;
pub mod ink;
pub mod library;
pub mod selection;
pub mod smart_shape;
pub mod viewport;

pub use ink_stroke_modeler_rs;
pub use brush::{
    StrokeContour, StrokeSegment, TaperProfile, build_stroke_contour, build_stroke_segments,
    width_for_point,
};
pub use document::{
    ImageObject, NoteDocument, Page, PageBackground, ShapeKind, ShapeObject, TapeObject,
    TextObject, DocumentKind, create_sample_calculus_notebook,
};
pub use ink::{
    LaserTrailPoint, LiveStrokeState, OneEuroFilter, Stroke, StrokeBuilder, StrokePoint,
    catmull_rom_resample,
};
pub use library::{DocumentSummary, FolderItem, LibraryFilter};
pub use selection::{LassoState, RulerState, StrokeSpatialIndex, erase_partial_stroke};
pub use smart_shape::recognize_smart_shape;
pub use viewport::{PageLayoutMode, PlacedPage, TileRequestSpec, ViewportEngine, ZoomFit};
