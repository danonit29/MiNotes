pub mod color;
pub mod coordinates;
pub mod error;
pub mod ids;
pub mod pen;
pub mod reading;
pub mod revision;
pub mod theme;
pub mod tools;

pub use color::ColorRgba;
pub use coordinates::{
    DevicePoint, DocPoint, PT_TO_PX_AT_100, PagePoint, PageTransform, ScreenPoint, Tile,
    ViewportPoint, displayed_dimensions_pt, transform_page_to_screen, transform_screen_to_page,
};
pub use error::{MiNoteError, Result};
pub use ids::{DocId, FolderId, LayerId, ObjectId, PageId, StrokeId};
pub use pen::{
    PenBackendMode, PenConfig, PenEvent, PenInputProvider, PenSample, PlatformCapabilities,
    PointerKind, PressureCurve, monotonic_us,
};
pub use reading::{ReadingColors, ReadingPreset};
pub use revision::PageRevisions;
pub use theme::{ThemeMode, ThemeTokens};
pub use tools::{PaperColor, PaperSize, PaperTemplate, ToolKind};
