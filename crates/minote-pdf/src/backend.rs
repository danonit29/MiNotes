use std::path::PathBuf;
use std::sync::Arc;

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::reading::ReadingColors;
use crate::text_extract::{PageText, SearchHit};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct PdfHandle(pub u64);

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PdfBackendKind {
    #[default]
    Auto,
    Hayro,
    Pdfium,
    NativeOs,
}

impl PdfBackendKind {
    #[must_use]
    pub fn from_setting_str(s: &str) -> Self {
        match s.trim().to_ascii_lowercase().as_str() {
            "hayro" => Self::Hayro,
            "pdfium" => Self::Pdfium,
            "native_os" | "nativeos" | "native" => Self::NativeOs,
            _ => Self::Auto,
        }
    }

    #[must_use]
    pub fn as_setting_str(&self) -> &'static str {
        match self {
            Self::Auto => "auto",
            Self::Hayro => "hayro",
            Self::Pdfium => "pdfium",
            Self::NativeOs => "native_os",
        }
    }
}

#[derive(Clone, Debug)]
pub enum PdfSource {
    Path(PathBuf),
    Bytes(Arc<[u8]>),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PdfCapabilities {
    pub backend_id: &'static str,
    pub supports_tiles: bool,
    pub supports_text_extraction: bool,
    pub supports_outline: bool,
    pub supports_reading_colors: bool,
    pub supports_hinting: bool,
    pub supports_native_text_aa: bool,
    pub requires_global_lock: bool,
    pub max_tile_dim: u32,
    pub max_page_dim: u32,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct RenderCacheStats {
    pub pages: usize,
    pub renders: usize,
    pub resets: u64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PdfPageInfo {
    pub index: u32,
    pub width_pt: f32,
    pub height_pt: f32,
    pub rotation_deg: u16,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct OutlineItem {
    pub title: String,
    pub page_index: Option<u32>,
    pub children: Vec<OutlineItem>,
}

pub use minote_core::Tile;

#[derive(Clone, Debug)]
pub struct RenderRequest {
    pub page: u32,
    /// Pixels per PDF point (e.g., zoom * 96 / 72 * dpi_scale).
    pub scale: f32,
    pub tile: Option<Tile>,
    pub reading_colors: ReadingColors,
    pub revision_tag: u64,
    pub preview: bool,
    /// Additional clockwise view rotation in degrees (0, 90, 180, 270).
    pub rotation_deg: u16,
    /// Exact full-page pixel grid `(width, height)` matching compositor coordinates.
    pub target_full_px: Option<(u32, u32)>,
}

#[derive(Clone, Debug)]
pub struct RenderResult {
    pub page: u32,
    pub width: u32,
    pub height: u32,
    /// Premultiplied RGBA8 buffer ready for `tiny-skia` / GPU upload / Slint.
    pub rgba_premul: Vec<u8>,
    pub tile: Option<Tile>,
    pub scale: f32,
    pub revision_tag: u64,
    pub is_preview: bool,
}

#[derive(Debug, Error)]
pub enum PdfError {
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
    #[error("Invalid PDF handle")]
    InvalidHandle,
    #[error("Page {0} out of bounds")]
    PageOutOfBounds(u32),
    #[error("Failed to parse PDF: {0}")]
    Parse(String),
    #[error("PDF render panicked or failed: {0}")]
    Render(String),
    #[error("PDF edit failed: {0}")]
    Edit(String),
}

/// Unified PDF Backend interface: allows swapping or combining Hayro & Native OS adapters.
pub trait PdfBackend: Send {
    fn name(&self) -> &'static str;
    fn capabilities(&self) -> PdfCapabilities;
    fn open(&mut self, source: PdfSource) -> Result<PdfHandle, PdfError>;
    fn page_count(&mut self, document: PdfHandle) -> Result<u32, PdfError>;
    fn page_info(&mut self, document: PdfHandle, index: u32) -> Result<PdfPageInfo, PdfError>;
    fn outline(&mut self, document: PdfHandle) -> Result<Vec<OutlineItem>, PdfError>;
    fn page_text(&mut self, document: PdfHandle, index: u32) -> Result<PageText, PdfError>;
    fn search(
        &mut self,
        document: PdfHandle,
        query: &str,
        case_sensitive: bool,
    ) -> Result<Vec<SearchHit>, PdfError>;
    fn render(&mut self, document: PdfHandle, request: RenderRequest) -> Result<RenderResult, PdfError>;
    fn close(&mut self, document: PdfHandle);
}
