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
use minote_core::displayed_dimensions_pt;

use crate::backend::{
    OutlineItem, PdfBackend, PdfCapabilities, PdfError, PdfHandle, PdfPageInfo, PdfSource,
    RenderRequest, RenderResult,
};
use crate::edit::LopdfEditor;
use crate::text_extract::{PageText, SearchHit, extract_page_text};

pub(crate) const MAX_TILE_DIM: u32 = 2048;
pub(crate) const MAX_PAGE_DIM: u32 = 4096;

#[must_use]
pub(crate) fn normalize_rotation(rotation_deg: u16) -> u16 {
    match rotation_deg % 360 {
        90 => 90,
        180 => 180,
        270 => 270,
        _ => 0,
    }
}

fn rotation_affine(w_pt: f64, h_pt: f64, rotation_deg: u16) -> Affine {
    match normalize_rotation(rotation_deg) {
        90 => Affine::new([0.0, 1.0, -1.0, 0.0, h_pt, 0.0]),
        180 => Affine::new([-1.0, 0.0, 0.0, -1.0, w_pt, h_pt]),
        270 => Affine::new([0.0, -1.0, 1.0, 0.0, 0.0, w_pt]),
        _ => Affine::IDENTITY,
    }
}

fn load_backing(source: PdfSource) -> Result<Arc<BackingData>, PdfError> {
    match source {
        PdfSource::Path(path) => {
            let file = File::open(&path)?;
            #[allow(unsafe_code)]
            // SAFETY: The PDF file is opened read-only and immutable for the lifetime of the
            // memory mapping in MiNote's read-only PDF layer; original.pdf is never modified in-place.
            let mmap = unsafe { Mmap::map(&file)? };
            Ok(Arc::new(BackingData::Mmap(mmap)))
        }
        PdfSource::Bytes(bytes) => Ok(Arc::new(BackingData::Owned(bytes))),
    }
}

pub(crate) fn default_interpreter_settings() -> InterpreterSettings {
    InterpreterSettings {
        font_resolver: Arc::new(crate::system_font::resolve_font),
        ..Default::default()
    }
}

pub(crate) fn default_render_settings() -> RenderSettings {
    RenderSettings::default()
}

pub(crate) struct WorkerHayroDoc {
    _backing: Arc<BackingData>,
    pdf: Pdf,
}

impl WorkerHayroDoc {
    pub(crate) fn open(source: PdfSource) -> Result<Self, PdfError> {
        let backing = load_backing(source)?;
        let pdf = Pdf::new(backing.clone()).map_err(|e| PdfError::Parse(format!("{e:?}")))?;
        Ok(Self {
            _backing: backing,
            pdf,
        })
    }

    pub(crate) fn pdf(&self) -> &Pdf {
        &self.pdf
    }
}

pub(crate) fn render_page_with_cache_unchecked<'a>(
    pdf: &'a Pdf,
    cache: &RenderCache<'a>,
    interp: &InterpreterSettings,
    render_cfg: &RenderSettings,
    request: &RenderRequest,
) -> Result<RenderResult, PdfError> {
    let page = pdf
        .pages()
        .get(request.page as usize)
        .ok_or(PdfError::PageOutOfBounds(request.page))?;

    let scale = request.scale.clamp(0.05, 12.0);
    let rot = normalize_rotation(request.rotation_deg);
    let (raw_w_pt, raw_h_pt) = page.render_dimensions();
    let raw_w_pt = raw_w_pt.max(1.0);
    let raw_h_pt = raw_h_pt.max(1.0);
    let (disp_w_pt, disp_h_pt) = displayed_dimensions_pt(raw_w_pt, raw_h_pt, rot);
    let rot_xf = rotation_affine(f64::from(raw_w_pt), f64::from(raw_h_pt), rot)
        * page.initial_transform(true).to_kurbo();

    let mut result = if let Some(tile) = request.tile {
        let tw = tile.width.clamp(1, MAX_TILE_DIM) as u16;
        let th = tile.height.clamp(1, MAX_TILE_DIM) as u16;
        let (sx, sy) = match request.target_full_px {
            Some((fw, fh)) if fw > 0 && fh > 0 => (
                f64::from(fw) / f64::from(disp_w_pt),
                f64::from(fh) / f64::from(disp_h_pt),
            ),
            _ => (f64::from(scale), f64::from(scale)),
        };
        let mut ctx = RenderContext::new(tw, th);
        let mut pixmap = Pixmap::new(tw, th);
        let mut resources = Resources::default();
        let transform = Affine::translate((-(tile.x as f64), -(tile.y as f64)))
            * Affine::scale_non_uniform(sx, sy)
            * rot_xf;
        render_into(page, cache, interp, render_cfg, &mut ctx, transform);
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
            is_preview: request.preview,
        }
    } else {
        // Match compositor's `dw.ceil()` / `target_full_px` grid exactly (avoid 1–2px float drift).
        let (pw_u32, ph_u32) = match request.target_full_px {
            Some((fw, fh)) if fw > 0 && fh > 0 => {
                (fw.clamp(1, MAX_PAGE_DIM), fh.clamp(1, MAX_PAGE_DIM))
            }
            _ => (
                ((disp_w_pt * scale).ceil() as u32).clamp(1, MAX_PAGE_DIM),
                ((disp_h_pt * scale).ceil() as u32).clamp(1, MAX_PAGE_DIM),
            ),
        };
        let pw = pw_u32 as u16;
        let ph = ph_u32 as u16;
        let sx = f64::from(pw_u32) / f64::from(disp_w_pt);
        let sy = f64::from(ph_u32) / f64::from(disp_h_pt);
        let mut ctx = RenderContext::new(pw, ph);
        let mut pixmap = Pixmap::new(pw, ph);
        let mut resources = Resources::default();
        let transform = Affine::scale_non_uniform(sx, sy) * rot_xf;
        render_into(page, cache, interp, render_cfg, &mut ctx, transform);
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
            is_preview: request.preview,
        }
    };

    crate::reading::apply_reading_colors_to_premul_rgba(
        request.reading_colors,
        &mut result.rgba_premul,
    );
    Ok(result)
}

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
        Self {
            next_id: 1,
            docs: HashMap::new(),
            interpreter_settings: default_interpreter_settings(),
            render_settings: default_render_settings(),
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
        let interp = &self.interpreter_settings;
        let render_cfg = &self.render_settings;

        catch_unwind(AssertUnwindSafe(|| {
            let cache = RenderCache::new();
            render_page_with_cache_unchecked(&doc.pdf, &cache, interp, render_cfg, &request)
        }))
        .map_err(|_| PdfError::Render(format!("panic rendering page {}", request.page + 1)))?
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::edit::sample_pdf::generate_sample_physics_pdf;
    use crate::reading::ReadingColors;

    #[test]
    fn render_rotations_swap_dimensions_and_change_pixels() {
        let dir = std::env::temp_dir().join(format!(
            "minote_hayro_rot_test_{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let pdf_path = dir.join("sample.pdf");
        generate_sample_physics_pdf(&pdf_path).unwrap();

        let mut backend = HayroPdfBackend::new();
        let handle = backend.open(PdfSource::Path(pdf_path)).unwrap();
        let info = backend.page_info(handle, 0).unwrap();

        let caps = backend.capabilities();
        assert_eq!(caps.backend_id, "hayro");
        assert!(caps.supports_hinting);
        assert!(!caps.supports_native_text_aa);
        assert!(!caps.requires_global_lock);
        assert_eq!(caps.max_tile_dim, 2048);
        assert_eq!(caps.max_page_dim, 4096);

        let r0 = backend
            .render(
                handle,
                RenderRequest {
                    page: 0,
                    scale: 0.4,
                    tile: None,
                    reading_colors: ReadingColors::default(),
                    revision_tag: 0,
                    preview: false,
                    rotation_deg: 0,
                    target_full_px: Some((238, 337)),
                },
            )
            .unwrap();
        assert_eq!((r0.width, r0.height), (238, 337));
        assert!(!r0.is_preview);

        let r90 = backend
            .render(
                handle,
                RenderRequest {
                    page: 0,
                    scale: 0.4,
                    tile: None,
                    reading_colors: ReadingColors::default(),
                    revision_tag: 0,
                    preview: true,
                    rotation_deg: 90,
                    target_full_px: Some((337, 238)),
                },
            )
            .unwrap();
        assert_eq!((r90.width, r90.height), (337, 238));
        assert!(r90.is_preview);

        let r270 = backend
            .render(
                handle,
                RenderRequest {
                    page: 0,
                    scale: 0.4,
                    tile: None,
                    reading_colors: ReadingColors::default(),
                    revision_tag: 0,
                    preview: false,
                    rotation_deg: 270,
                    target_full_px: None,
                },
            )
            .unwrap();
        let expected_w = (info.height_pt * 0.4).ceil() as u32;
        let expected_h = (info.width_pt * 0.4).ceil() as u32;
        assert_eq!((r270.width, r270.height), (expected_w, expected_h));

        assert_ne!(r0.rgba_premul, r90.rgba_premul);
        assert_ne!(r90.rgba_premul, r270.rgba_premul);

        let _ = std::fs::remove_dir_all(&dir);
    }
}
