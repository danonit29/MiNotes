mod render;

use std::collections::{HashMap, VecDeque};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::Arc;

use hayro::hayro_interpret::{InterpreterCache, InterpreterSettings};
use hayro::hayro_syntax::Pdf;
use hayro::{RenderCache, RenderSettings};
use memmap2::Mmap;

use crate::backend::{
    OutlineItem, PdfBackend, PdfBackendKind, PdfCapabilities, PdfError, PdfHandle, PdfPageInfo,
    PdfSource, RenderRequest, RenderResult,
};
use crate::edit::LopdfEditor;
use crate::text_extract::{PageText, SearchHit, extract_page_text, extract_page_text_with_cache};

pub use render::{
    default_max_supersample_pixels,
};
pub(crate) use render::{
    MAX_PAGE_DIM, MAX_TILE_DIM, WorkerHayroDoc, default_interpreter_settings,
    default_render_settings, normalize_rotation, render_page_with_cache_unchecked,
    request_will_supersample_2x,
};
use render::load_backing;
#[cfg(test)]
use render::{downscale_2x_srgb_box_premul_rgba, should_supersample_2x};

enum BackingData {
    Mmap(Mmap),
    Owned(Arc<[u8]>),
}

impl AsRef<[u8]> for BackingData {
    fn as_ref(&self) -> &[u8] {
        match self {
            Self::Mmap(m) => m.as_ref(),
            Self::Owned(b) => b.as_ref(),
        }
    }
}

const MAX_CACHED_TEXT_PAGES: usize = 32;

struct OpenPdf {
    backing: Arc<BackingData>,
    pdf: Pdf,
    text_cache: HashMap<u32, PageText>,
    text_order: VecDeque<u32>,
    outline_cache: Option<Vec<OutlineItem>>,
}

pub struct HayroPdfBackend {
    next_id: u64,
    docs: HashMap<PdfHandle, OpenPdf>,
    interpreter_settings: InterpreterSettings,
    render_settings: RenderSettings,
    max_supersample_pixels: usize,
}

impl HayroPdfBackend {
    #[must_use]
    pub fn new() -> Self {
        Self {
            next_id: 1,
            docs: HashMap::new(),
            interpreter_settings: default_interpreter_settings(),
            render_settings: default_render_settings(),
            max_supersample_pixels: default_max_supersample_pixels(),
        }
    }
}

impl Default for HayroPdfBackend {
    fn default() -> Self {
        Self::new()
    }
}

impl PdfBackend for HayroPdfBackend {
    fn name(&self) -> &'static str {
        "Hayro Pure-Rust (MiPDF Core)"
    }

    fn capabilities(&self) -> PdfCapabilities {
        PdfCapabilities {
            backend_id: "hayro",
            supports_tiles: true,
            supports_text_extraction: true,
            supports_outline: true,
            supports_reading_colors: true,
            supports_hinting: true,
            supports_native_text_aa: false,
            requires_global_lock: false,
            max_tile_dim: MAX_TILE_DIM,
            max_page_dim: MAX_PAGE_DIM,
        }
    }

    fn open(&mut self, source: PdfSource) -> Result<PdfHandle, PdfError> {
        let backing = load_backing(source)?;

        let pdf = Pdf::new(backing.clone())
            .map_err(|e| PdfError::Parse(format!("{e:?}")))?;

        let handle = PdfHandle(self.next_id);
        self.next_id = self.next_id.saturating_add(1);
        self.docs.insert(
            handle,
            OpenPdf {
                backing,
                pdf,
                text_cache: HashMap::new(),
                text_order: VecDeque::new(),
                outline_cache: None,
            },
        );
        Ok(handle)
    }

    fn page_count(&mut self, document: PdfHandle) -> Result<u32, PdfError> {
        let doc = self.docs.get(&document).ok_or(PdfError::InvalidHandle)?;
        Ok(doc.pdf.pages().len() as u32)
    }

    fn page_info(&mut self, document: PdfHandle, index: u32) -> Result<PdfPageInfo, PdfError> {
        let doc = self.docs.get(&document).ok_or(PdfError::InvalidHandle)?;
        let page = doc
            .pdf
            .pages()
            .nth(index as usize)
            .ok_or(PdfError::PageOutOfBounds(index))?;
        let (w, h) = page.render_dimensions();
        let rotation_deg = match page.rotation() {
            hayro::hayro_syntax::page::Rotation::None => 0,
            hayro::hayro_syntax::page::Rotation::Horizontal => 90,
            hayro::hayro_syntax::page::Rotation::Flipped => 180,
            hayro::hayro_syntax::page::Rotation::FlippedHorizontal => 270,
        };
        Ok(PdfPageInfo {
            index,
            width_pt: w.max(1.0),
            height_pt: h.max(1.0),
            rotation_deg,
        })
    }

    fn outline(&mut self, document: PdfHandle) -> Result<Vec<OutlineItem>, PdfError> {
        let doc = self.docs.get_mut(&document).ok_or(PdfError::InvalidHandle)?;
        if let Some(cached) = &doc.outline_cache {
            return Ok(cached.clone());
        }
        let parsed = LopdfEditor::read_outline_from_bytes(doc.backing.as_ref().as_ref())
            .unwrap_or_default();
        doc.outline_cache = Some(parsed.clone());
        Ok(parsed)
    }

    fn page_text(&mut self, document: PdfHandle, index: u32) -> Result<PageText, PdfError> {
        let doc = self.docs.get_mut(&document).ok_or(PdfError::InvalidHandle)?;
        if let Some(cached) = doc.text_cache.get(&index) {
            doc.text_order.retain(|p| *p != index);
            doc.text_order.push_back(index);
            return Ok(cached.clone());
        }
        let page = doc
            .pdf
            .pages()
            .nth(index as usize)
            .ok_or(PdfError::PageOutOfBounds(index))?;
        let text = catch_unwind(AssertUnwindSafe(|| extract_page_text(&page)))
            .map_err(|_| PdfError::Render(format!("panic extracting text on page {}", index + 1)))?;
        while doc.text_cache.len() >= MAX_CACHED_TEXT_PAGES {
            if let Some(oldest) = doc.text_order.pop_front() {
                doc.text_cache.remove(&oldest);
            } else {
                break;
            }
        }
        doc.text_order.push_back(index);
        doc.text_cache.insert(index, text.clone());
        Ok(text)
    }

    fn search(
        &mut self,
        document: PdfHandle,
        query: &str,
        case_sensitive: bool,
    ) -> Result<Vec<SearchHit>, PdfError> {
        let doc = self.docs.get_mut(&document).ok_or(PdfError::InvalidHandle)?;
        let pages = doc.pdf.pages();
        let interp_cache = InterpreterCache::new();
        let mut all_hits = Vec::new();
        for (idx, page) in pages.enumerate() {
            let p = idx as u32;
            let page_text = if let Some(cached) = doc.text_cache.get(&p) {
                doc.text_order.retain(|q| *q != p);
                doc.text_order.push_back(p);
                cached
            } else {
                let extracted = catch_unwind(AssertUnwindSafe(|| {
                    extract_page_text_with_cache(&page, &interp_cache)
                }))
                .map_err(|_| PdfError::Render(format!("panic extracting text on page {}", p + 1)))?;
                while doc.text_cache.len() >= MAX_CACHED_TEXT_PAGES {
                    if let Some(oldest) = doc.text_order.pop_front() {
                        doc.text_cache.remove(&oldest);
                    } else {
                        break;
                    }
                }
                doc.text_order.push_back(p);
                doc.text_cache.entry(p).or_insert(extracted)
            };
            for (snippet, rects) in page_text.find(query, case_sensitive) {
                all_hits.push(SearchHit {
                    page: p,
                    snippet,
                    rects,
                });
            }
        }
        Ok(all_hits)
    }

    fn render(&mut self, document: PdfHandle, request: RenderRequest) -> Result<RenderResult, PdfError> {
        let doc = self.docs.get(&document).ok_or(PdfError::InvalidHandle)?;
        let interp = &self.interpreter_settings;
        let render_cfg = &self.render_settings;
        let max_ss_px = self.max_supersample_pixels;

        catch_unwind(AssertUnwindSafe(|| {
            let cache = RenderCache::new();
            render_page_with_cache_unchecked(
                &doc.pdf,
                &cache,
                interp,
                render_cfg,
                max_ss_px,
                &request,
            )
        }))
        .map_err(|_| PdfError::Render(format!("panic rendering page {}", request.page + 1)))?
    }

    fn close(&mut self, document: PdfHandle) {
        self.docs.remove(&document);
    }
}

/// Auto-selecting PDF backend that prefers Hayro and can host native OS fallbacks cleanly.
pub struct AutoPdfBackend {
    requested_kind: PdfBackendKind,
    active_backend_id: &'static str,
    primary: HayroPdfBackend,
}

impl AutoPdfBackend {
    #[must_use]
    pub fn new() -> Self {
        Self::with_kind(PdfBackendKind::Auto)
    }

    #[must_use]
    pub fn with_kind(kind: PdfBackendKind) -> Self {
        let primary = HayroPdfBackend::new();
        let active_backend_id = match kind {
            PdfBackendKind::Auto | PdfBackendKind::Hayro => primary.capabilities().backend_id,
            PdfBackendKind::Pdfium => {
                log::warn!(
                    "PDF backend 'pdfium' is not compiled in this build; falling back to 'hayro'"
                );
                primary.capabilities().backend_id
            }
            PdfBackendKind::NativeOs => {
                log::warn!(
                    "PDF backend 'native_os' is not compiled in this build; falling back to 'hayro'"
                );
                primary.capabilities().backend_id
            }
        };
        Self {
            requested_kind: kind,
            active_backend_id,
            primary,
        }
    }

    #[must_use]
    pub fn requested_kind(&self) -> PdfBackendKind {
        self.requested_kind
    }

    #[must_use]
    pub fn active_backend_id(&self) -> &'static str {
        self.active_backend_id
    }

    #[must_use]
    pub fn available_backends() -> Vec<&'static str> {
        vec!["auto", "hayro"]
    }
}

impl Default for AutoPdfBackend {
    fn default() -> Self {
        Self::new()
    }
}

impl PdfBackend for AutoPdfBackend {
    fn name(&self) -> &'static str {
        self.primary.name()
    }

    fn capabilities(&self) -> PdfCapabilities {
        self.primary.capabilities()
    }

    fn open(&mut self, source: PdfSource) -> Result<PdfHandle, PdfError> {
        self.primary.open(source)
    }

    fn page_count(&mut self, document: PdfHandle) -> Result<u32, PdfError> {
        self.primary.page_count(document)
    }

    fn page_info(&mut self, document: PdfHandle, index: u32) -> Result<PdfPageInfo, PdfError> {
        self.primary.page_info(document, index)
    }

    fn outline(&mut self, document: PdfHandle) -> Result<Vec<OutlineItem>, PdfError> {
        self.primary.outline(document)
    }

    fn page_text(&mut self, document: PdfHandle, index: u32) -> Result<PageText, PdfError> {
        self.primary.page_text(document, index)
    }

    fn search(
        &mut self,
        document: PdfHandle,
        query: &str,
        case_sensitive: bool,
    ) -> Result<Vec<SearchHit>, PdfError> {
        self.primary.search(document, query, case_sensitive)
    }

    fn render(&mut self, document: PdfHandle, request: RenderRequest) -> Result<RenderResult, PdfError> {
        self.primary.render(document, request)
    }

    fn close(&mut self, document: PdfHandle) {
        self.primary.close(document);
    }
}


#[cfg(test)]
mod tests;
