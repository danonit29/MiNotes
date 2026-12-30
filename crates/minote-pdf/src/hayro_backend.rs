use std::collections::{HashMap, VecDeque};
use std::fs::File;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::Arc;

use hayro::hayro_interpret::InterpreterSettings;
use hayro::hayro_interpret::util::TransformExt;
use hayro::hayro_syntax::Pdf;
use hayro::kurbo::Affine;
use hayro::vello_cpu::color::palette::css::WHITE;
use hayro::vello_cpu::{Pixmap, RasterizerSettings, RenderContext, Resources, TargetInit};
use hayro::{RenderCache, RenderSettings, render_into};
use memmap2::Mmap;

use crate::backend::{
    OutlineItem, PdfBackend, PdfCapabilities, PdfError, PdfHandle, PdfPageInfo, PdfSource,
    RenderRequest, RenderResult,
};
use crate::edit::LopdfEditor;
use crate::text_extract::{PageText, SearchHit, extract_page_text};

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
}

impl HayroPdfBackend {
    #[must_use]
    pub fn new() -> Self {
        let interpreter_settings = InterpreterSettings {
            font_resolver: Arc::new(crate::system_font::resolve_font),
            ..Default::default()
        };
        Self {
            next_id: 1,
            docs: HashMap::new(),
            interpreter_settings,
            render_settings: RenderSettings::default(),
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
            supports_tiles: true,
            supports_text_extraction: true,
            supports_outline: true,
            supports_reading_colors: true,
        }
    }

    fn open(&mut self, source: PdfSource) -> Result<PdfHandle, PdfError> {
        let backing: Arc<BackingData> = match source {
            PdfSource::Path(path) => {
                let file = File::open(&path)?;
                #[allow(unsafe_code)]
                // SAFETY: The PDF file is opened read-only and immutable for the lifetime of the
                // memory mapping in MiNote's read-only PDF layer; original.pdf is never modified in-place.
                let mmap = unsafe { Mmap::map(&file)? };
                Arc::new(BackingData::Mmap(mmap))
            }
            PdfSource::Bytes(bytes) => Arc::new(BackingData::Owned(bytes)),
        };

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
            .get(index as usize)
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
            .get(index as usize)
            .ok_or(PdfError::PageOutOfBounds(index))?;
        let text = catch_unwind(AssertUnwindSafe(|| extract_page_text(page)))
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
        let doc = self.docs.get(&document).ok_or(PdfError::InvalidHandle)?;
        let pages = doc.pdf.pages();
        let mut all_hits = Vec::new();
        for (idx, page) in pages.iter().enumerate() {
            let p = idx as u32;
            let extracted;
            let page_text = if let Some(cached) = doc.text_cache.get(&p) {
                cached
            } else {
                extracted = catch_unwind(AssertUnwindSafe(|| extract_page_text(page)))
                    .map_err(|_| PdfError::Render(format!("panic extracting text on page {}", p + 1)))?;
                &extracted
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
        let page = doc
            .pdf
            .pages()
            .get(request.page as usize)
            .ok_or(PdfError::PageOutOfBounds(request.page))?;

        let scale = request.scale.clamp(0.05, 12.0);
        let interp = &self.interpreter_settings;
        let render_cfg = &self.render_settings;

        let mut result = catch_unwind(AssertUnwindSafe(|| {
            let cache = RenderCache::new();
            if let Some(tile) = request.tile {
                let tw = tile.width.clamp(1, 2048) as u16;
                let th = tile.height.clamp(1, 2048) as u16;
                let mut ctx = RenderContext::new(tw, th);
                let mut pixmap = Pixmap::new(tw, th);
                let mut resources = Resources::default();
                let transform = Affine::translate((-(tile.x as f64), -(tile.y as f64)))
                    * Affine::scale_non_uniform(f64::from(scale), f64::from(scale))
                    * page.initial_transform(true).to_kurbo();
                render_into(page, &cache, interp, render_cfg, &mut ctx, transform);
                ctx.flush();
                ctx.render_with(
                    &mut pixmap,
                    &mut resources,
                    RasterizerSettings {
                        target_init: TargetInit::Clear(WHITE),
                        ..Default::default()
                    },
                );
                let width = u32::from(pixmap.width());
                let height = u32::from(pixmap.height());
                let rgba_premul = pixmap.data_as_u8_slice().to_vec();
                RenderResult {
                    page: request.page,
                    width,
                    height,
                    rgba_premul,
                    tile: Some(tile),
                    scale,
                    revision_tag: request.revision_tag,
                }
            } else {
                // Match compositor's `dw.ceil()` pixel grid exactly (avoid `hayro::render` flooring by 1px).
                let (w_pt, h_pt) = page.render_dimensions();
                let pw = ((w_pt.max(1.0) * scale).ceil() as u32).clamp(1, 4096) as u16;
                let ph = ((h_pt.max(1.0) * scale).ceil() as u32).clamp(1, 4096) as u16;
                let mut ctx = RenderContext::new(pw, ph);
                let mut pixmap = Pixmap::new(pw, ph);
                let mut resources = Resources::default();
                let transform = Affine::scale_non_uniform(f64::from(scale), f64::from(scale))
                    * page.initial_transform(true).to_kurbo();
                render_into(page, &cache, interp, render_cfg, &mut ctx, transform);
                ctx.flush();
                ctx.render_with(
                    &mut pixmap,
                    &mut resources,
                    RasterizerSettings {
                        target_init: TargetInit::Clear(WHITE),
                        ..Default::default()
                    },
                );
                let width = u32::from(pixmap.width());
                let height = u32::from(pixmap.height());
                let rgba_premul = pixmap.data_as_u8_slice().to_vec();
                RenderResult {
                    page: request.page,
                    width,
                    height,
                    rgba_premul,
                    tile: None,
                    scale,
                    revision_tag: request.revision_tag,
                }
            }
        }))
        .map_err(|_| PdfError::Render(format!("panic rendering page {}", request.page + 1)))?;

        crate::reading::apply_reading_colors_to_premul_rgba(
            request.reading_colors,
            &mut result.rgba_premul,
        );
        Ok(result)
    }

    fn close(&mut self, document: PdfHandle) {
        self.docs.remove(&document);
    }
}

/// Auto-selecting PDF backend that prefers Hayro and can host native OS fallbacks cleanly.
pub struct AutoPdfBackend {
    primary: HayroPdfBackend,
}

impl AutoPdfBackend {
    #[must_use]
    pub fn new() -> Self {
        Self {
            primary: HayroPdfBackend::new(),
        }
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
