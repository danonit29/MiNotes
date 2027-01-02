use std::fs::File;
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

use super::BackingData;
use crate::backend::{PdfError, PdfSource, RenderRequest, RenderResult};

pub(crate) const MAX_TILE_DIM: u32 = 2048;
pub(crate) const MAX_PAGE_DIM: u32 = 4096;

/// Maximum pixel count allowed for the 2Ã— supersampled intermediate buffer.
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

/// Returns whether a render request should use 2Ã— supersampling before sRGB 2Ã—2 box downscale.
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

/// Computes whether `request` will actually trigger 2Ã— supersampling against `pdf`.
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
            let Some(page) = pdf.pages().nth(request.page as usize) else {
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

/// Downscales a premultiplied RGBA8 image by 2Ã— using an integer sRGB 2Ã—2 box filter.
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

pub(super) fn load_backing(source: PdfSource) -> Result<Arc<BackingData>, PdfError> {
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
        .nth(request.page as usize)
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
            &page,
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
        // Match compositor's `dw.ceil()` / `target_full_px` grid exactly (avoid 1â€“2px float drift).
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
            &page,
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

    // Strict order: render 2Ã— -> sRGB 2Ã—2 box downscale -> reading colors.
    crate::reading::apply_reading_colors_to_premul_rgba(
        request.reading_colors,
        &mut result.rgba_premul,
    );
    Ok(result)
}

