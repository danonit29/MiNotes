pub mod backend;
pub mod edit;
pub mod export;
pub mod hayro_backend;
pub mod pool;
pub mod reading;
pub mod system_font;
pub mod text_extract;

pub use backend::{
    OutlineItem, PdfBackend, PdfBackendKind, PdfCapabilities, PdfError, PdfHandle, PdfPageInfo,
    PdfSource, RenderCacheStats, RenderRequest, RenderResult, Tile,
};
pub use edit::LopdfEditor;
pub use edit::sample_pdf::generate_sample_physics_pdf;
pub use export::pdf_export::{
    ExportAnnotationRect, ExportCapsule, ExportImage, ExportPageOverlay, ExportShape,
    ExportShapeKind, ExportShapeStyle, ExportStroke,
};
pub use hayro_backend::{AutoPdfBackend, HayroPdfBackend};
pub use pool::{PdfRenderJobResult, PdfRenderPool};
pub use reading::{
    ReadingColors, ReadingParams, ReadingPreset, apply_reading_colors_to_premul_rgba,
    reading_params,
};
pub use text_extract::{PageText, SearchHit, TextGlyph, extract_page_text};
