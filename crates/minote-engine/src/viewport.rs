use minote_core::{PagePoint, ScreenPoint, PT_TO_PX_AT_100, PageTransform};
use minote_pdf::Tile;
use serde::{Deserialize, Serialize};

use crate::document::Page;

pub const BASE_BACKDROP_SIDE: f32 = 2560.0;
pub const TILE_THRESHOLD_PX: f32 = 2400.0;
pub const TILE_SIZE_PX: u32 = 512;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum PageLayoutMode {
    #[default]
    ContinuousVertical,
    SinglePage,
    TwoPageSpread,
    Infinite,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum ZoomFit {
    Custom,
    #[default]
    FitWidth,
    FitPage,
    ActualSize,
}

#[derive(Clone, Debug)]
pub struct PlacedPage {
    pub page_index: usize,
    pub xform: PageTransform,
}

#[derive(Clone, Debug)]
pub struct TileRequestSpec {
    pub page_index: usize,
    pub pdf_page_index: u32,
    pub scale: f32,
    pub tile: Option<Tile>,
}

#[derive(Clone, Debug)]
pub struct ViewportEngine {
    pub viewport_w: f32,
    pub viewport_h: f32,
    pub scroll_x: f32,
    pub scroll_y: f32,
    pub zoom: f32,
    pub fit: ZoomFit,
    pub layout: PageLayoutMode,
    pub show_gaps: bool,
    pub current_page: usize,
    pub total_height: f32,
    pub total_width: f32,
    back_history: Vec<usize>,
    forward_history: Vec<usize>,
}

impl Default for ViewportEngine {
    fn default() -> Self {
        Self {
            viewport_w: 1100.0,
            viewport_h: 720.0,
            scroll_x: 0.0,
            scroll_y: 0.0,
            zoom: 1.0,
            fit: ZoomFit::FitWidth,
            layout: PageLayoutMode::ContinuousVertical,
            show_gaps: true,
            current_page: 0,
            total_height: 900.0,
            total_width: 1100.0,
            back_history: Vec::new(),
            forward_history: Vec::new(),
        }
    }
}

impl ViewportEngine {
    pub fn set_viewport_size(&mut self, pages: &[Page], w: f32, h: f32) {
        let old_anchor = self.reading_anchor_fraction(pages);
        self.viewport_w = w.max(64.0);
        self.viewport_h = h.max(64.0);
        self.recompute_fit_zoom(pages);
        if let Some((p, frac)) = old_anchor {
            self.jump_to_page_fraction(pages, p, frac);
        }
    }

    pub fn recompute_fit_zoom(&mut self, pages: &[Page]) {
        if self.layout == PageLayoutMode::Infinite {
            if matches!(self.fit, ZoomFit::ActualSize | ZoomFit::FitWidth | ZoomFit::FitPage) {
                self.zoom = 1.0;
            }
            return;
        }
        let Some(page) = pages.get(self.current_page).or_else(|| pages.first()) else {
            return;
        };
        let (pw, ph) = Self::effective_page_size(page);
        let pad = if self.show_gaps { 56.0 } else { 12.0 };
        let avail_w = (self.viewport_w - pad).max(120.0);
        let avail_h = (self.viewport_h - pad).max(120.0);

        match self.fit {
            ZoomFit::Custom => {}
            ZoomFit::ActualSize => self.zoom = 1.0,
            ZoomFit::FitWidth => {
                let target_w = if self.layout == PageLayoutMode::TwoPageSpread && pages.len() > 1 {
                    pw * 2.0 + 18.0
                } else {
                    pw
                };
                self.zoom = (avail_w / (target_w * PT_TO_PX_AT_100)).clamp(0.2, 6.0);
            }
            ZoomFit::FitPage => {
                let zx = avail_w / (pw * PT_TO_PX_AT_100);
                let zy = avail_h / (ph * PT_TO_PX_AT_100);
                self.zoom = zx.min(zy).clamp(0.2, 6.0);
            }
        }
    }

    #[must_use]
    pub fn effective_page_size(page: &Page) -> (f32, f32) {
        match page.background {
            crate::document::PageBackground::PdfPage { rotation_deg, .. }
                if rotation_deg % 180 == 90 =>
            {
                (page.height_pt, page.width_pt)
            }
            _ => (page.width_pt, page.height_pt),
        }
    }

    #[must_use]
    pub fn page_rotation(page: &Page) -> u16 {
        match page.background {
            crate::document::PageBackground::PdfPage { rotation_deg, .. } => rotation_deg,
            _ => 0,
        }
    }

    pub fn zoom_at_screen_point(&mut self, pages: &[Page], new_zoom: f32, anchor: ScreenPoint) {
        let (min_z, max_z) = if self.layout == PageLayoutMode::Infinite {
            (0.05, 10.0)
        } else {
            (0.2, 8.0)
        };
        let new_zoom = new_zoom.clamp(min_z, max_z);
        let old_scale = self.zoom * PT_TO_PX_AT_100;
        let new_scale = new_zoom * PT_TO_PX_AT_100;
        let doc_x = self.scroll_x + anchor.x;
        let doc_y = self.scroll_y + anchor.y;
        let ratio = new_scale / old_scale.max(1e-4);

        self.fit = ZoomFit::Custom;
        self.zoom = new_zoom;
        if self.layout == PageLayoutMode::Infinite {
            self.scroll_x = doc_x * ratio - anchor.x;
            self.scroll_y = doc_y * ratio - anchor.y;
        } else {
            self.scroll_x = (doc_x * ratio - anchor.x).max(-self.viewport_w * 0.25);
            self.scroll_y = (doc_y * ratio - anchor.y).max(0.0);
        }
        let _ = self.layout_pages(pages);
    }

    pub fn scroll_by(&mut self, pages: &[Page], dx: f32, dy: f32) {
        if self.layout == PageLayoutMode::Infinite {
            self.scroll_x += dx;
            self.scroll_y += dy;
            return;
        }
        let _ = self.layout_pages(pages);
        let max_y = (self.total_height - self.viewport_h).max(0.0);
        let max_x = (self.total_width - self.viewport_w).max(0.0);
        self.scroll_x = (self.scroll_x + dx).clamp(0.0, max_x);
        self.scroll_y = (self.scroll_y + dy).clamp(0.0, max_y);
        self.update_current_page_from_scroll(pages);
    }

    /// Centers the Infinite Board camera at world origin `(0, 0)` with 100% zoom.
    pub fn reset_origin(&mut self) {
        self.fit = ZoomFit::ActualSize;
        self.zoom = 1.0;
        self.scroll_x = -self.viewport_w * 0.5;
        self.scroll_y = -self.viewport_h * 0.5;
    }

    /// Fits the Infinite Board camera to show the given world bounds `[min_x, min_y, max_x, max_y]`.
    pub fn fit_world_bounds(&mut self, bounds: [f32; 4]) {
        let bw = (bounds[2] - bounds[0]).max(40.0);
        let bh = (bounds[3] - bounds[1]).max(40.0);
        let pad = 64.0;
        let avail_w = (self.viewport_w - pad).max(120.0);
        let avail_h = (self.viewport_h - pad).max(120.0);
        let zx = avail_w / (bw * PT_TO_PX_AT_100);
        let zy = avail_h / (bh * PT_TO_PX_AT_100);
        let new_zoom = zx.min(zy).clamp(0.05, 4.0);
        let scale = new_zoom * PT_TO_PX_AT_100;
        let cx = (bounds[0] + bounds[2]) * 0.5;
        let cy = (bounds[1] + bounds[3]) * 0.5;
        self.fit = ZoomFit::Custom;
        self.zoom = new_zoom;
        self.scroll_x = cx * scale - self.viewport_w * 0.5;
        self.scroll_y = cy * scale - self.viewport_h * 0.5;
    }

    pub fn go_to_page(&mut self, pages: &[Page], target: usize, record_history: bool) {
        if pages.is_empty() {
            return;
        }
        let target = target.min(pages.len() - 1);
        if record_history && target != self.current_page {
            self.back_history.push(self.current_page);
            if self.back_history.len() > 200 {
                self.back_history.remove(0);
            }
            self.forward_history.clear();
        }
        self.current_page = target;
        self.jump_to_page_fraction(pages, target, 0.0);
    }

    pub fn navigate_back(&mut self, pages: &[Page]) -> bool {
        let Some(prev) = self.back_history.pop() else {
            return false;
        };
        self.forward_history.push(self.current_page);
        self.current_page = prev.min(pages.len().saturating_sub(1));
        self.jump_to_page_fraction(pages, self.current_page, 0.0);
        true
    }

    pub fn navigate_forward(&mut self, pages: &[Page]) -> bool {
        let Some(next) = self.forward_history.pop() else {
            return false;
        };
        self.back_history.push(self.current_page);
        self.current_page = next.min(pages.len().saturating_sub(1));
        self.jump_to_page_fraction(pages, self.current_page, 0.0);
        true
    }

    fn jump_to_page_fraction(&mut self, pages: &[Page], target: usize, frac: f32) {
        let all = self.compute_all_placements(pages);
        if let Some(p) = all.into_iter().find(|p| p.page_index == target) {
            let (_, h) = p.xform.displayed_size_px();
            let top_in_doc = p.xform.origin_y + self.scroll_y;
            let margin = if self.show_gaps { 24.0 } else { 0.0 };
            self.scroll_y = (top_in_doc + h * frac.clamp(0.0, 0.95) - margin).max(0.0);
        }
    }

    fn reading_anchor_fraction(&self, pages: &[Page]) -> Option<(usize, f32)> {
        let visible = self.visible_pages(pages);
        let top_y = 14.0;
        let first = visible
            .iter()
            .find(|p| p.xform.origin_y + p.xform.displayed_size_px().1 > top_y)
            .or_else(|| visible.first())?;
        let (_, h) = first.xform.displayed_size_px();
        let frac = ((top_y - first.xform.origin_y) / h.max(1.0)).clamp(0.0, 1.0);
        Some((first.page_index, frac))
    }

    fn update_current_page_from_scroll(&mut self, pages: &[Page]) {
        let visible = self.visible_pages(pages);
        let mid_y = self.viewport_h * 0.35;
        if let Some(p) = visible
            .iter()
            .find(|p| p.xform.origin_y <= mid_y && p.xform.origin_y + p.xform.displayed_size_px().1 >= mid_y)
            .or_else(|| visible.first())
        {
            self.current_page = p.page_index;
        }
    }

    fn compute_all_placements(&mut self, pages: &[Page]) -> Vec<PlacedPage> {
        let scale = self.zoom * PT_TO_PX_AT_100;
        let gap_y = if self.show_gaps { 22.0 } else { 0.0 };
        let gap_x = if self.show_gaps { 18.0 } else { 0.0 };
        let top_margin = if self.show_gaps { 24.0 } else { 0.0 };
        let mut out = Vec::new();

        match self.layout {
            PageLayoutMode::Infinite => {
                if let Some(page) = pages.first() {
                    out.push(PlacedPage {
                        page_index: 0,
                        xform: PageTransform {
                            origin_x: -self.scroll_x,
                            origin_y: -self.scroll_y,
                            scale,
                            width_pt: page.width_pt,
                            height_pt: page.height_pt,
                            rotation_deg: 0,
                        },
                    });
                }
            }
            PageLayoutMode::SinglePage => {
                let idx = self.current_page.min(pages.len().saturating_sub(1));
                if let Some(page) = pages.get(idx) {
                    let (pw, ph) = Self::effective_page_size(page);
                    let dw = pw * scale;
                    let dh = ph * scale;
                    let ox = ((self.viewport_w - dw) * 0.5).max(16.0) - self.scroll_x;
                    let oy = ((self.viewport_h - dh) * 0.5).max(top_margin) - self.scroll_y;
                    self.total_width = dw + 32.0;
                    self.total_height = dh + top_margin * 2.0;
                    out.push(PlacedPage {
                        page_index: idx,
                        xform: PageTransform {
                            origin_x: ox,
                            origin_y: oy,
                            scale,
                            width_pt: page.width_pt,
                            height_pt: page.height_pt,
                            rotation_deg: Self::page_rotation(page),
                        },
                    });
                }
            }
            PageLayoutMode::TwoPageSpread => {
                let mut cur_y = top_margin;
                let mut max_w = self.viewport_w;
                let mut i = 0;
                while i < pages.len() {
                    let p_left = &pages[i];
                    let (lw, lh) = Self::effective_page_size(p_left);
                    let dlw = lw * scale;
                    let dlh = lh * scale;

                    if i + 1 < pages.len() {
                        let p_right = &pages[i + 1];
                        let (rw, rh) = Self::effective_page_size(p_right);
                        let drw = rw * scale;
                        let drh = rh * scale;
                        let row_w = dlw + gap_x + drw;
                        let row_h = dlh.max(drh);
                        max_w = max_w.max(row_w + 32.0);
                        let start_x = ((self.viewport_w - row_w) * 0.5).max(16.0) - self.scroll_x;
                        out.push(PlacedPage {
                            page_index: i,
                            xform: PageTransform {
                                origin_x: start_x,
                                origin_y: cur_y - self.scroll_y,
                                scale,
                                width_pt: p_left.width_pt,
                                height_pt: p_left.height_pt,
                                rotation_deg: Self::page_rotation(p_left),
                            },
                        });
                        out.push(PlacedPage {
                            page_index: i + 1,
                            xform: PageTransform {
                                origin_x: start_x + dlw + gap_x,
                                origin_y: cur_y - self.scroll_y,
                                scale,
                                width_pt: p_right.width_pt,
                                height_pt: p_right.height_pt,
                                rotation_deg: Self::page_rotation(p_right),
                            },
                        });
                        cur_y += row_h + gap_y;
                        i += 2;
                    } else {
                        let start_x = ((self.viewport_w - dlw) * 0.5).max(16.0) - self.scroll_x;
                        out.push(PlacedPage {
                            page_index: i,
                            xform: PageTransform {
                                origin_x: start_x,
                                origin_y: cur_y - self.scroll_y,
                                scale,
                                width_pt: p_left.width_pt,
                                height_pt: p_left.height_pt,
                                rotation_deg: Self::page_rotation(p_left),
                            },
                        });
                        cur_y += dlh + gap_y;
                        i += 1;
                    }
                }
                self.total_width = max_w;
                self.total_height = cur_y + top_margin;
            }
            PageLayoutMode::ContinuousVertical => {
                let mut cur_y = top_margin;
                let mut max_w = self.viewport_w;
                for (i, page) in pages.iter().enumerate() {
                    let (pw, ph) = Self::effective_page_size(page);
                    let dw = pw * scale;
                    let dh = ph * scale;
                    max_w = max_w.max(dw + 32.0);
                    let ox = ((self.viewport_w - dw) * 0.5).max(16.0) - self.scroll_x;
                    out.push(PlacedPage {
                        page_index: i,
                        xform: PageTransform {
                            origin_x: ox,
                            origin_y: cur_y - self.scroll_y,
                            scale,
                            width_pt: page.width_pt,
                            height_pt: page.height_pt,
                            rotation_deg: Self::page_rotation(page),
                        },
                    });
                    cur_y += dh + gap_y;
                }
                self.total_width = max_w;
                self.total_height = cur_y + top_margin;
            }
        }

        out
    }

    pub fn layout_pages(&mut self, pages: &[Page]) -> Vec<PlacedPage> {
        self.compute_all_placements(pages)
    }

    /// Virtualized visible pages only (no widget/memory allocated for offscreen pages in 1000+ page PDFs).
    #[must_use]
    pub fn visible_pages(&self, pages: &[Page]) -> Vec<PlacedPage> {
        let mut cloned = self.clone();
        let all = cloned.compute_all_placements(pages);
        if self.layout == PageLayoutMode::Infinite {
            return all;
        }
        all.into_iter()
            .filter(|p| {
                let (w, h) = p.xform.displayed_size_px();
                p.xform.origin_y + h >= -120.0
                    && p.xform.origin_y <= self.viewport_h + 120.0
                    && p.xform.origin_x + w >= -120.0
                    && p.xform.origin_x <= self.viewport_w + 120.0
            })
            .collect()
    }

    /// Maps screen coordinates to `(page_index, PagePoint, PageTransform)` without heap allocation.
    #[must_use]
    pub fn hit_test_page_with_xform(
        &self,
        pages: &[Page],
        screen: ScreenPoint,
    ) -> Option<(usize, PagePoint, PageTransform)> {
        if pages.is_empty() {
            return None;
        }
        let scale = self.zoom * PT_TO_PX_AT_100;
        let gap_y = if self.show_gaps { 22.0 } else { 0.0 };
        let gap_x = if self.show_gaps { 18.0 } else { 0.0 };
        let top_margin = if self.show_gaps { 24.0 } else { 0.0 };

        match self.layout {
            PageLayoutMode::Infinite => {
                let page = &pages[0];
                let xform = PageTransform {
                    origin_x: -self.scroll_x,
                    origin_y: -self.scroll_y,
                    scale,
                    width_pt: page.width_pt,
                    height_pt: page.height_pt,
                    rotation_deg: 0,
                };
                Some((0, xform.screen_to_page(screen), xform))
            }
            PageLayoutMode::SinglePage => {
                let idx = self.current_page.min(pages.len().saturating_sub(1));
                let page = &pages[idx];
                let (pw, ph) = Self::effective_page_size(page);
                let dw = pw * scale;
                let dh = ph * scale;
                let ox = ((self.viewport_w - dw) * 0.5).max(16.0) - self.scroll_x;
                let oy = ((self.viewport_h - dh) * 0.5).max(top_margin) - self.scroll_y;
                let xform = PageTransform {
                    origin_x: ox,
                    origin_y: oy,
                    scale,
                    width_pt: page.width_pt,
                    height_pt: page.height_pt,
                    rotation_deg: Self::page_rotation(page),
                };
                if xform.contains_screen_point(screen) {
                    return Some((idx, xform.screen_to_page(screen), xform));
                }
                None
            }
            PageLayoutMode::ContinuousVertical => {
                let mut cur_y = top_margin;
                for (i, page) in pages.iter().enumerate() {
                    let (pw, ph) = Self::effective_page_size(page);
                    let dw = pw * scale;
                    let dh = ph * scale;
                    let oy = cur_y - self.scroll_y;
                    if oy > screen.y {
                        break;
                    }
                    if oy + dh >= screen.y {
                        let ox = ((self.viewport_w - dw) * 0.5).max(16.0) - self.scroll_x;
                        let xform = PageTransform {
                            origin_x: ox,
                            origin_y: oy,
                            scale,
                            width_pt: page.width_pt,
                            height_pt: page.height_pt,
                            rotation_deg: Self::page_rotation(page),
                        };
                        if xform.contains_screen_point(screen) {
                            return Some((i, xform.screen_to_page(screen), xform));
                        }
                    }
                    cur_y += dh + gap_y;
                }
                None
            }
            PageLayoutMode::TwoPageSpread => {
                let mut cur_y = top_margin;
                let mut i = 0;
                while i < pages.len() {
                    let p_left = &pages[i];
                    let (lw, lh) = Self::effective_page_size(p_left);
                    let dlw = lw * scale;
                    let dlh = lh * scale;
                    let oy = cur_y - self.scroll_y;
                    if oy > screen.y {
                        break;
                    }
                    if i + 1 < pages.len() {
                        let p_right = &pages[i + 1];
                        let (rw, rh) = Self::effective_page_size(p_right);
                        let drw = rw * scale;
                        let drh = rh * scale;
                        let row_w = dlw + gap_x + drw;
                        let row_h = dlh.max(drh);
                        if oy + row_h >= screen.y {
                            let start_x = ((self.viewport_w - row_w) * 0.5).max(16.0) - self.scroll_x;
                            let xl = PageTransform {
                                origin_x: start_x,
                                origin_y: oy,
                                scale,
                                width_pt: p_left.width_pt,
                                height_pt: p_left.height_pt,
                                rotation_deg: Self::page_rotation(p_left),
                            };
                            if xl.contains_screen_point(screen) {
                                return Some((i, xl.screen_to_page(screen), xl));
                            }
                            let xr = PageTransform {
                                origin_x: start_x + dlw + gap_x,
                                origin_y: oy,
                                scale,
                                width_pt: p_right.width_pt,
                                height_pt: p_right.height_pt,
                                rotation_deg: Self::page_rotation(p_right),
                            };
                            if xr.contains_screen_point(screen) {
                                return Some((i + 1, xr.screen_to_page(screen), xr));
                            }
                        }
                        cur_y += row_h + gap_y;
                        i += 2;
                    } else {
                        if oy + dlh >= screen.y {
                            let start_x = ((self.viewport_w - dlw) * 0.5).max(16.0) - self.scroll_x;
                            let xl = PageTransform {
                                origin_x: start_x,
                                origin_y: oy,
                                scale,
                                width_pt: p_left.width_pt,
                                height_pt: p_left.height_pt,
                                rotation_deg: Self::page_rotation(p_left),
                            };
                            if xl.contains_screen_point(screen) {
                                return Some((i, xl.screen_to_page(screen), xl));
                            }
                        }
                        cur_y += dlh + gap_y;
                        i += 1;
                    }
                }
                None
            }
        }
    }

    /// Maps screen coordinates to `(page_index, PagePoint)`.
    #[must_use]
    pub fn hit_test_page(&self, pages: &[Page], screen: ScreenPoint) -> Option<(usize, PagePoint)> {
        self.hit_test_page_with_xform(pages, screen)
            .map(|(idx, pt, _)| (idx, pt))
    }

    /// Computes required backdrop & 512x512 high-DPI tiles for visible PDF pages.
    #[must_use]
    pub fn required_pdf_tiles(&self, pages: &[Page], dpi_scale: f32) -> Vec<TileRequestSpec> {
        let mut specs = Vec::new();
        for placed in self.visible_pages(pages) {
            let Some(page) = pages.get(placed.page_index) else {
                continue;
            };
            let crate::document::PageBackground::PdfPage { pdf_page_index, .. } = page.background
            else {
                continue;
            };

            let target_scale = (placed.xform.scale * dpi_scale).clamp(0.3, 6.0);
            let full_w = page.width_pt * target_scale;
            let full_h = page.height_pt * target_scale;

            // Always request a crisp backdrop capped at BASE_BACKDROP_SIDE
            let backdrop_scale = (BASE_BACKDROP_SIDE / page.width_pt.max(page.height_pt))
                .min(target_scale)
                .max(0.6);
            specs.push(TileRequestSpec {
                page_index: placed.page_index,
                pdf_page_index,
                scale: backdrop_scale,
                tile: None,
            });

            // When zoomed deep (> 4096px), also request visible 512x512 tiles
            if full_w > TILE_THRESHOLD_PX || full_h > TILE_THRESHOLD_PX {
                let cols = (full_w.ceil() as u32).div_ceil(TILE_SIZE_PX);
                let rows = (full_h.ceil() as u32).div_ceil(TILE_SIZE_PX);
                for row in 0..rows {
                    for col in 0..cols {
                        let tx = col * TILE_SIZE_PX;
                        let ty = row * TILE_SIZE_PX;
                        let tw = (full_w.ceil() as u32).saturating_sub(tx).min(TILE_SIZE_PX);
                        let th = (full_h.ceil() as u32).saturating_sub(ty).min(TILE_SIZE_PX);
                        if tw == 0 || th == 0 {
                            continue;
                        }
                        let screen_x0 = placed.xform.origin_x + (tx as f32 / dpi_scale);
                        let screen_y0 = placed.xform.origin_y + (ty as f32 / dpi_scale);
                        let screen_x1 = screen_x0 + (tw as f32 / dpi_scale);
                        let screen_y1 = screen_y0 + (th as f32 / dpi_scale);
                        if screen_x1 >= 0.0
                            && screen_y1 >= 0.0
                            && screen_x0 <= self.viewport_w
                            && screen_y0 <= self.viewport_h
                        {
                            specs.push(TileRequestSpec {
                                page_index: placed.page_index,
                                pdf_page_index,
                                scale: target_scale,
                                tile: Some(Tile {
                                    x: tx,
                                    y: ty,
                                    width: tw,
                                    height: th,
                                }),
                            });
                        }
                    }
                }
            }
        }
        specs
    }
}
