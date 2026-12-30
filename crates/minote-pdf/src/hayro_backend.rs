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
    OutlineItem, PdfBackend, PdfBackendKind, PdfCapabilities, PdfError, PdfHandle, PdfPageInfo,
    PdfSource, RenderRequest, RenderResult,
};
use crate::edit::LopdfEditor;
use crate::text_extract::{PageText, SearchHit, extract_page_text};

pub(crate) const MAX_TILE_DIM: u32 = 2048;
pub(crate) const MAX_PAGE_DIM: u32 = 4096;

/// Maximum pixel count allowed for the 2× supersampled intermediate buffer.
#[must_use]
pub fn default_max_supersample_pixels() -> usize {
    #[cfg(target_os = "android")]
    {
        3_500_000
    }
    #[cfg(not(target_os = "android"))]
    {
        8_000_000
    }
}

/// Returns whether a render request should use 2× supersampling before sRGB 2×2 box downscale.
///
/// Applies only to crisp (`!is_preview`) Hayro renders (`supports_native_text_aa == false`)
/// whose doubled dimensions stay within backend limits and `max_supersample_pixels`.
#[must_use]
pub(crate) fn should_supersample_2x(
    is_preview: bool,
    is_tile: bool,
    target_w: u32,
    target_h: u32,
    max_supersample_pixels: usize,
) -> bool {
    if is_preview || target_w == 0 || target_h == 0 {
        return false;
    }
    let max_dim = if is_tile { MAX_TILE_DIM } else { MAX_PAGE_DIM };
    let Some(ss_w) = target_w.checked_mul(2) else {
        return false;
    };
    let Some(ss_h) = target_h.checked_mul(2) else {
        return false;
    };
    if ss_w > max_dim || ss_h > max_dim {
        return false;
    }
    let Some(ss_pixels) = (ss_w as usize).checked_mul(ss_h as usize) else {
        return false;
    };
    ss_pixels <= max_supersample_pixels
}

/// Computes whether `request` will actually trigger 2× supersampling against `pdf`.
#[must_use]
pub(crate) fn request_will_supersample_2x(
    pdf: &Pdf,
    request: &RenderRequest,
    max_supersample_pixels: usize,
) -> bool {
    if request.preview {
        return false;
    }
    if let Some(tile) = request.tile {
        let tw = tile.width.clamp(1, MAX_TILE_DIM);
        let th = tile.height.clamp(1, MAX_TILE_DIM);
        return should_supersample_2x(false, true, tw, th, max_supersample_pixels);
    }
    let (pw_u32, ph_u32) = match request.target_full_px {
        Some((fw, fh)) if fw > 0 && fh > 0 => {
            (fw.clamp(1, MAX_PAGE_DIM), fh.clamp(1, MAX_PAGE_DIM))
        }
        _ => {
            let Some(page) = pdf.pages().get(request.page as usize) else {
                return false;
            };
            let scale = request.scale.clamp(0.05, 12.0);
            let rot = normalize_rotation(request.rotation_deg);
            let (raw_w_pt, raw_h_pt) = page.render_dimensions();
            let (disp_w_pt, disp_h_pt) =
                displayed_dimensions_pt(raw_w_pt.max(1.0), raw_h_pt.max(1.0), rot);
            (
                ((disp_w_pt * scale).ceil() as u32).clamp(1, MAX_PAGE_DIM),
                ((disp_h_pt * scale).ceil() as u32).clamp(1, MAX_PAGE_DIM),
            )
        }
    };
    should_supersample_2x(false, false, pw_u32, ph_u32, max_supersample_pixels)
}

/// Downscales a premultiplied RGBA8 image by 2× using an integer sRGB 2×2 box filter.
///
/// Averages each channel directly in sRGB space (`(a + b + c + d + 2) >> 2`) so thin
/// strokes retain visual weight without linear-light washout or ringing halos.
#[must_use]
pub(crate) fn downscale_2x_srgb_box_premul_rgba(
    src: &[u8],
    src_w: u32,
    src_h: u32,
    dst_w: u32,
    dst_h: u32,
) -> Vec<u8> {
    if src_w == 0 || src_h == 0 || dst_w == 0 || dst_h == 0 {
        return Vec::new();
    }
    let sw = src_w as usize;
    let sh = src_h as usize;
    let dw = dst_w as usize;
    let dh = dst_h as usize;
    let expected = sw.saturating_mul(sh).saturating_mul(4);
    if src.len() < expected {
        return vec![0; dw.saturating_mul(dh).saturating_mul(4)];
    }

    let mut out = vec![0u8; dw.saturating_mul(dh).saturating_mul(4)];
    let max_sx = sw - 1;
    let max_sy = sh - 1;

    for y in 0..dh {
        let sy0 = (y * 2).min(max_sy);
        let sy1 = (sy0 + 1).min(max_sy);
        let row0 = sy0 * sw * 4;
        let row1 = sy1 * sw * 4;
        let out_row = y * dw * 4;

        for x in 0..dw {
            let sx0 = (x * 2).min(max_sx);
            let sx1 = (sx0 + 1).min(max_sx);
            let i00 = row0 + sx0 * 4;
            let i10 = row0 + sx1 * 4;
            let i01 = row1 + sx0 * 4;
            let i11 = row1 + sx1 * 4;
            let oi = out_row + x * 4;

            for c in 0..4 {
                let sum = u16::from(src[i00 + c])
                    + u16::from(src[i10 + c])
                    + u16::from(src[i01 + c])
                    + u16::from(src[i11 + c]);
                out[oi + c] = ((sum + 2) >> 2) as u8;
            }
        }
    }

    out
}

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
    max_supersample_pixels: usize,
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
        let tw_u32 = tile.width.clamp(1, MAX_TILE_DIM);
        let th_u32 = tile.height.clamp(1, MAX_TILE_DIM);
        let supersample = should_supersample_2x(
            request.preview,
            true,
            tw_u32,
            th_u32,
            max_supersample_pixels,
        );
        let render_w = if supersample { tw_u32 * 2 } else { tw_u32 } as u16;
        let render_h = if supersample { th_u32 * 2 } else { th_u32 } as u16;
        let effective_render_cfg = if supersample {
            RenderSettings {
                hinting: false,
                ..*render_cfg
            }
        } else {
            *render_cfg
        };
        let (sx, sy) = match request.target_full_px {
            Some((fw, fh)) if fw > 0 && fh > 0 => (
                f64::from(fw) / f64::from(disp_w_pt),
                f64::from(fh) / f64::from(disp_h_pt),
            ),
            _ => (f64::from(scale), f64::from(scale)),
        };
        let mut ctx = RenderContext::new(render_w, render_h);
        let mut pixmap = Pixmap::new(render_w, render_h);
        let mut resources = Resources::default();
        let base_transform = Affine::translate((-(tile.x as f64), -(tile.y as f64)))
            * Affine::scale_non_uniform(sx, sy)
            * rot_xf;
        let transform = if supersample {
            Affine::scale(2.0) * base_transform
        } else {
            base_transform
        };
        render_into(
            page,
            cache,
            interp,
            &effective_render_cfg,
            &mut ctx,
            transform,
        );
        ctx.flush();
        ctx.render_with(
            &mut pixmap,
            &mut resources,
            RasterizerSettings {
                target_init: TargetInit::Clear(WHITE),
                ..Default::default()
            },
        );
        let (width, height, rgba_premul) = if supersample {
            let downscaled = downscale_2x_srgb_box_premul_rgba(
                pixmap.data_as_u8_slice(),
                u32::from(pixmap.width()),
                u32::from(pixmap.height()),
                tw_u32,
                th_u32,
            );
            (tw_u32, th_u32, downscaled)
        } else {
            (
                u32::from(pixmap.width()),
                u32::from(pixmap.height()),
                pixmap.data_as_u8_slice().to_vec(),
            )
        };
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
        let supersample = should_supersample_2x(
            request.preview,
            false,
            pw_u32,
            ph_u32,
            max_supersample_pixels,
        );
        let render_w = if supersample { pw_u32 * 2 } else { pw_u32 } as u16;
        let render_h = if supersample { ph_u32 * 2 } else { ph_u32 } as u16;
        let effective_render_cfg = if supersample {
            RenderSettings {
                hinting: false,
                ..*render_cfg
            }
        } else {
            *render_cfg
        };
        let sx = f64::from(pw_u32) / f64::from(disp_w_pt);
        let sy = f64::from(ph_u32) / f64::from(disp_h_pt);
        let mut ctx = RenderContext::new(render_w, render_h);
        let mut pixmap = Pixmap::new(render_w, render_h);
        let mut resources = Resources::default();
        let base_transform = Affine::scale_non_uniform(sx, sy) * rot_xf;
        let transform = if supersample {
            Affine::scale(2.0) * base_transform
        } else {
            base_transform
        };
        render_into(
            page,
            cache,
            interp,
            &effective_render_cfg,
            &mut ctx,
            transform,
        );
        ctx.flush();
        ctx.render_with(
            &mut pixmap,
            &mut resources,
            RasterizerSettings {
                target_init: TargetInit::Clear(WHITE),
                ..Default::default()
            },
        );
        let (width, height, rgba_premul) = if supersample {
            let downscaled = downscale_2x_srgb_box_premul_rgba(
                pixmap.data_as_u8_slice(),
                u32::from(pixmap.width()),
                u32::from(pixmap.height()),
                pw_u32,
                ph_u32,
            );
            (pw_u32, ph_u32, downscaled)
        } else {
            (
                u32::from(pixmap.width()),
                u32::from(pixmap.height()),
                pixmap.data_as_u8_slice().to_vec(),
            )
        };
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

    // Strict order: render 2× -> sRGB 2×2 box downscale -> reading colors.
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

    #[test]
    fn downscale_2x_srgb_box_preserves_thin_stroke_weight() {
        // One black pixel + three white pixels in a 2×2 block (premultiplied RGBA8).
        let src = [
            0, 0, 0, 255, // (0,0) black stroke
            255, 255, 255, 255, // (1,0) white
            255, 255, 255, 255, // (0,1) white
            255, 255, 255, 255, // (1,1) white
        ];
        let out = downscale_2x_srgb_box_premul_rgba(&src, 2, 2, 1, 1);
        assert_eq!(out, vec![191, 191, 191, 255]);

        // Odd dimension clamping (3×3 -> 2×2) must not panic and must clamp edges safely.
        let mut odd = vec![255u8; 3 * 3 * 4];
        odd[0..4].copy_from_slice(&[0, 0, 0, 255]);
        let odd_out = downscale_2x_srgb_box_premul_rgba(&odd, 3, 3, 2, 2);
        assert_eq!(odd_out.len(), 2 * 2 * 4);
        assert_eq!(&odd_out[0..4], &[191, 191, 191, 255]);
        assert_eq!(&odd_out[4..8], &[255, 255, 255, 255]);
        assert_eq!(&odd_out[12..16], &[255, 255, 255, 255]);
    }

    #[test]
    fn should_supersample_2x_respects_preview_and_caps() {
        // Preview never supersamples.
        assert!(!should_supersample_2x(true, false, 512, 512, 8_000_000));
        assert!(!should_supersample_2x(true, true, 512, 512, 8_000_000));

        // Backdrop limit: 2× must be <= MAX_PAGE_DIM (4096) and <= max_supersample_pixels.
        assert!(should_supersample_2x(false, false, 2000, 1000, 8_000_000));
        assert!(!should_supersample_2x(false, false, 2000, 1001, 8_000_000));
        assert!(!should_supersample_2x(false, false, 2049, 100, 16_000_000));

        // Tile limit: 2× must be <= MAX_TILE_DIM (2048) and <= max_supersample_pixels.
        assert!(should_supersample_2x(false, true, 1024, 1024, 8_000_000));
        assert!(!should_supersample_2x(false, true, 1025, 100, 8_000_000));

        // Android pixel budget cap (3_500_000).
        assert!(should_supersample_2x(false, false, 1000, 875, 3_500_000));
        assert!(!should_supersample_2x(false, false, 1000, 876, 3_500_000));

        // When 2× falls back to 1× due to pixel cap, is_preview MUST remain false.
        let dir = std::env::temp_dir().join(format!(
            "minote_hayro_ss_fallback_{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let pdf_path = dir.join("sample.pdf");
        generate_sample_physics_pdf(&pdf_path).unwrap();

        let mut backend = HayroPdfBackend::new();
        backend.max_supersample_pixels = 100;
        let handle = backend.open(PdfSource::Path(pdf_path)).unwrap();
        let res = backend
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
        assert_eq!((res.width, res.height), (238, 337));
        assert!(!res.is_preview);

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn hayro_supersample_2x_output_matches_target_1x_dimensions() {
        let dir = std::env::temp_dir().join(format!(
            "minote_hayro_ss_dims_{}",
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

        // Backdrop 2× crisp vs 1× preview.
        let backdrop_ss = backend
            .render(
                handle,
                RenderRequest {
                    page: 0,
                    scale: 0.6,
                    tile: None,
                    reading_colors: ReadingColors::default(),
                    revision_tag: 0,
                    preview: false,
                    rotation_deg: 0,
                    target_full_px: Some((357, 505)),
                },
            )
            .unwrap();
        let backdrop_1x = backend
            .render(
                handle,
                RenderRequest {
                    page: 0,
                    scale: 0.6,
                    tile: None,
                    reading_colors: ReadingColors::default(),
                    revision_tag: 0,
                    preview: true,
                    rotation_deg: 0,
                    target_full_px: Some((357, 505)),
                },
            )
            .unwrap();
        assert_eq!((backdrop_ss.width, backdrop_ss.height), (357, 505));
        assert_eq!(backdrop_ss.rgba_premul.len(), 357 * 505 * 4);
        assert!(!backdrop_ss.is_preview);
        assert!(backdrop_1x.is_preview);
        assert_ne!(backdrop_ss.rgba_premul, backdrop_1x.rgba_premul);

        // Tile 512×512 crisp (2×) vs preview (1×).
        let tile = crate::backend::Tile {
            x: 0,
            y: 0,
            width: 512,
            height: 512,
        };
        let tile_ss = backend
            .render(
                handle,
                RenderRequest {
                    page: 0,
                    scale: 1.5,
                    tile: Some(tile),
                    reading_colors: ReadingColors::default(),
                    revision_tag: 0,
                    preview: false,
                    rotation_deg: 0,
                    target_full_px: Some((893, 1263)),
                },
            )
            .unwrap();
        let tile_1x = backend
            .render(
                handle,
                RenderRequest {
                    page: 0,
                    scale: 1.5,
                    tile: Some(tile),
                    reading_colors: ReadingColors::default(),
                    revision_tag: 0,
                    preview: true,
                    rotation_deg: 0,
                    target_full_px: Some((893, 1263)),
                },
            )
            .unwrap();
        assert_eq!((tile_ss.width, tile_ss.height), (512, 512));
        assert_eq!(tile_ss.rgba_premul.len(), 512 * 512 * 4);
        assert!(!tile_ss.is_preview);
        assert_ne!(tile_ss.rgba_premul, tile_1x.rgba_premul);

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn hayro_supersample_2x_applies_reading_colors_after_downscale() {
        let dir = std::env::temp_dir().join(format!(
            "minote_hayro_ss_colors_{}",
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

        let original = backend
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
        let mut expected_night = original.rgba_premul.clone();
        crate::reading::apply_reading_colors_to_premul_rgba(
            ReadingColors {
                preset: crate::reading::ReadingPreset::NightDark,
            },
            &mut expected_night,
        );

        let night = backend
            .render(
                handle,
                RenderRequest {
                    page: 0,
                    scale: 0.4,
                    tile: None,
                    reading_colors: ReadingColors {
                        preset: crate::reading::ReadingPreset::NightDark,
                    },
                    revision_tag: 0,
                    preview: false,
                    rotation_deg: 0,
                    target_full_px: Some((238, 337)),
                },
            )
            .unwrap();
        assert_eq!((night.width, night.height), (238, 337));
        assert_eq!(night.rgba_premul, expected_night);
        assert_ne!(night.rgba_premul, original.rgba_premul);
        let bg_idx = night.rgba_premul.len() - 4;
        assert_eq!(&night.rgba_premul[bg_idx..], &[28, 30, 34, 255]);
        assert!(
            night
                .rgba_premul
                .as_chunks::<4>()
                .0
                .iter()
                .any(|px| px[0] > 180 && px[1] > 180 && px[2] > 180)
        );

        let mut expected_sepia = original.rgba_premul.clone();
        crate::reading::apply_reading_colors_to_premul_rgba(
            ReadingColors {
                preset: crate::reading::ReadingPreset::Sepia,
            },
            &mut expected_sepia,
        );
        let sepia = backend
            .render(
                handle,
                RenderRequest {
                    page: 0,
                    scale: 0.4,
                    tile: None,
                    reading_colors: ReadingColors {
                        preset: crate::reading::ReadingPreset::Sepia,
                    },
                    revision_tag: 0,
                    preview: false,
                    rotation_deg: 0,
                    target_full_px: Some((238, 337)),
                },
            )
            .unwrap();
        assert_eq!((sepia.width, sepia.height), (238, 337));
        assert_eq!(&sepia.rgba_premul[bg_idx..], &[248, 239, 218, 255]);
        assert_eq!(sepia.rgba_premul, expected_sepia);
        assert_ne!(sepia.rgba_premul, original.rgba_premul);
        assert!(
            sepia
                .rgba_premul
                .as_chunks::<4>()
                .0
                .iter()
                .any(|px| px[0] < 90 && px[1] < 80 && px[2] < 70)
        );

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn auto_pdf_backend_fallback_and_kind_parsing() {
        assert_eq!(PdfBackendKind::from_setting_str("Auto"), PdfBackendKind::Auto);
        assert_eq!(PdfBackendKind::from_setting_str("hayro"), PdfBackendKind::Hayro);
        assert_eq!(PdfBackendKind::from_setting_str("PDFIUM"), PdfBackendKind::Pdfium);
        assert_eq!(
            PdfBackendKind::from_setting_str("native_os"),
            PdfBackendKind::NativeOs
        );
        assert_eq!(
            PdfBackendKind::from_setting_str("unknown"),
            PdfBackendKind::Auto
        );
        assert_eq!(PdfBackendKind::Auto.as_setting_str(), "auto");
        assert_eq!(PdfBackendKind::Hayro.as_setting_str(), "hayro");
        assert_eq!(PdfBackendKind::Pdfium.as_setting_str(), "pdfium");
        assert_eq!(PdfBackendKind::NativeOs.as_setting_str(), "native_os");

        assert_eq!(AutoPdfBackend::available_backends(), vec!["auto", "hayro"]);
        for kind in [
            PdfBackendKind::Auto,
            PdfBackendKind::Hayro,
            PdfBackendKind::Pdfium,
            PdfBackendKind::NativeOs,
        ] {
            let b = AutoPdfBackend::with_kind(kind);
            assert_eq!(b.requested_kind(), kind);
            assert_eq!(b.active_backend_id(), "hayro");
        }
    }
}
