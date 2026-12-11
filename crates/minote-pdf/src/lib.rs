pub mod backend;
pub mod edit_lopdf;
pub mod hayro_backend;
pub mod pdf_export;
pub mod pool;
pub mod reading;
pub mod sample_pdf;
pub mod system_font;
pub mod text_extract;

pub use backend::{
    OutlineItem, PdfBackend, PdfCapabilities, PdfError, PdfHandle, PdfPageInfo, PdfSource,
    RenderRequest, RenderResult, Tile,
};
pub use edit_lopdf::LopdfEditor;
pub use hayro_backend::{AutoPdfBackend, HayroPdfBackend};
pub use pdf_export::{
    ExportAnnotationRect, ExportCapsule, ExportPageOverlay, ExportShape, ExportShapeKind,
    ExportStroke,
};
pub use pool::{PdfRenderJobResult, PdfRenderPool};
pub use reading::{ReadingColors, ReadingParams, ReadingPreset};
pub use sample_pdf::generate_sample_physics_pdf;
pub use text_extract::{PageText, SearchHit, TextGlyph, extract_page_text};
