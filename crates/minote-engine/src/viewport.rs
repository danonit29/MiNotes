use minote_core::{PT_TO_PX_AT_100, PagePoint, PageTransform, ScreenPoint, Tile};
use serde::{Deserialize, Serialize};

use crate::document::Page;

pub const BASE_BACKDROP_SIDE: f32 = 2560.0;
pub const TILE_THRESHOLD_PX: f32 = 2400.0;
pub const TILE_SIZE_PX: u32 = 512;
const PDF_BACKDROP_BUCKETS: &[f32] = &[0.35, 0.5, 0.75, 1.0, 1.25, 1.5, 2.0, 2.5, 3.0, 4.0];

/// Snaps the PDF backdrop scale to discrete quality tiers so continuous zoom reuses cached pages.
#[must_use]
pub fn pdf_backdrop_scale(width_pt: f32, height_pt: f32, target_scale: f32) -> f32 {
    let target_scale = if target_scale.is_finite() { target_scale } else { 1.0 };
    let max_backdrop = (BASE_BACKDROP_SIDE / width_pt.max(height_pt).max(1.0)).max(0.3);
    let desired = target_scale.min(max_backdrop).max(0.3);
    let snapped = PDF_BACKDROP_BUCKETS
        .iter()
        .copied()
        .find(|&b| b + 1e-4 >= desired)
        .unwrap_or(max_backdrop);
    snapped.min(max_backdrop).max(0.3)
}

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
    pub full_w_px: u32,
    pub full_h_px: u32,
    pub rotation_deg: u16,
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
        self.viewport_w = if w.is_finite() { w.max(64.0) } else { 64.0 };
        self.viewport_h = if h.is_finite() { h.max(64.0) } else { 64.0 };
        self.recompute_fit_zoom(pages);
        if let Some((p, frac)) = old_anchor {
            self.jump_to_page_fraction(pages, p, frac);
        }
        let _ = self.layout_pages(pages);
        self.clamp_scroll();
    }

    /// Recomputes fit zoom and recenters scroll within valid document bounds.
    pub fn fit_and_center(&mut self, pages: &[Page]) {
        if self.layout == PageLayoutMode::Infinite {
            self.recompute_fit_zoom(pages);
            return;
        }
        let old_anchor = self.reading_anchor_fraction(pages);
        self.recompute_fit_zoom(pages);
        self.scroll_x = 0.0;
        if let Some((p, frac)) = old_anchor {
            self.jump_to_page_fraction(pages, p, frac);
        } else {
            self.jump_to_page_fraction(pages, self.current_page, 0.0);
        }
        let _ = self.layout_pages(pages);
        self.clamp_scroll();
        self.update_current_page_from_scroll(pages);
    }

    pub fn recompute_fit_zoom(&mut self, pages: &[Page]) {
        if self.layout == PageLayoutMode::Infinite {
            if matches!(
                self.fit,
                ZoomFit::ActualSize | ZoomFit::FitWidth | ZoomFit::FitPage
            ) {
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
                let raw = avail_w / (target_w * PT_TO_PX_AT_100);
                self.zoom = if raw.is_finite() { raw.clamp(0.2, 6.0) } else { 1.0 };
            }
            ZoomFit::FitPage => {
                let zx = avail_w / (pw * PT_TO_PX_AT_100);
                let zy = avail_h / (ph * PT_TO_PX_AT_100);
                let raw = zx.min(zy);
                self.zoom = if raw.is_finite() { raw.clamp(0.2, 6.0) } else { 1.0 };
            }
        }
    }

    #[must_use]
    pub fn effective_page_size(page: &Page) -> (f32, f32) {
        minote_core::displayed_dimensions_pt(page.width_pt, page.height_pt, Self::page_rotation(page))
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
        let fallback_zoom = if self.zoom.is_finite() {
            self.zoom.clamp(min_z, max_z)
        } else {
            1.0
        };
        let new_zoom = if new_zoom.is_finite() {
            new_zoom.clamp(min_z, max_z)
        } else {
            fallback_zoom
        };

        if self.layout == PageLayoutMode::Infinite {
            let old_scale = fallback_zoom * PT_TO_PX_AT_100;
            let new_scale = new_zoom * PT_TO_PX_AT_100;
            let doc_x = self.scroll_x + anchor.x;
            let doc_y = self.scroll_y + anchor.y;
            let ratio = new_scale / old_scale.max(1e-4);

            self.fit = ZoomFit::Custom;
            self.zoom = new_zoom;
            let next_sx = doc_x * ratio - anchor.x;
            let next_sy = doc_y * ratio - anchor.y;
            if next_sx.is_finite() {
                self.scroll_x = next_sx;
            }
            if next_sy.is_finite() {
                self.scroll_y = next_sy;
            }
            let _ = self.layout_pages(pages);
            return;
        }

        // Anchor to actual page coordinates so dynamic centering and fixed page gaps don't drift.
        let page_anchor = self.find_zoom_anchor_page(pages, anchor);
        self.fit = ZoomFit::Custom;
        self.zoom = new_zoom;

        let updated = self.compute_all_placements(pages);
        if let Some((page_idx, page_pt)) = page_anchor
            && let Some(placed) = updated.into_iter().find(|p| p.page_index == page_idx)
        {
            let new_screen = placed.xform.page_to_screen(page_pt);
            let dx = new_screen.x - anchor.x;
            let dy = new_screen.y - anchor.y;
            if dx.is_finite() {
                self.scroll_x += dx;
            }
            if dy.is_finite() {
                self.scroll_y += dy;
            }
        }
        let _ = self.layout_pages(pages);
        self.clamp_scroll();
        self.update_current_page_from_scroll(pages);
    }

    pub fn scroll_by(&mut self, pages: &[Page], dx: f32, dy: f32) {
        let dx = if dx.is_finite() { dx } else { 0.0 };
        let dy = if dy.is_finite() { dy } else { 0.0 };
        if self.layout == PageLayoutMode::Infinite {
            let next_sx = self.scroll_x + dx;
            let next_sy = self.scroll_y + dy;
            self.scroll_x = if next_sx.is_finite() { next_sx } else { 0.0 };
            self.scroll_y = if next_sy.is_finite() { next_sy } else { 0.0 };
            return;
        }
        let _ = self.layout_pages(pages);
        self.scroll_x += dx;
        self.scroll_y += dy;
        self.clamp_scroll();
        self.update_current_page_from_scroll(pages);
    }

    fn clamp_scroll(&mut self) {
        if self.layout == PageLayoutMode::Infinite {
            return;
        }
        let max_x = if self.total_width.is_finite() && self.viewport_w.is_finite() {
            (self.total_width - self.viewport_w).max(0.0)
        } else {
            0.0
        };
        let max_y = if self.total_height.is_finite() && self.viewport_h.is_finite() {
            (self.total_height - self.viewport_h).max(0.0)
        } else {
            0.0
        };
        self.scroll_x = if self.scroll_x.is_finite() {
            self.scroll_x.clamp(0.0, max_x)
        } else {
            0.0
        };
        self.scroll_y = if self.scroll_y.is_finite() {
            self.scroll_y.clamp(0.0, max_y)
        } else {
            0.0
        };
    }

    fn find_zoom_anchor_page(&mut self, pages: &[Page], anchor: ScreenPoint) -> Option<(usize, PagePoint)> {
        let placements = self.compute_all_placements(pages);
        let target = placements
            .iter()
            .find(|p| p.xform.contains_screen_point(anchor))
            .or_else(|| {
                placements.iter().min_by(|a, b| {
                    let da = Self::distance_sq_to_page_rect(a, anchor);
                    let db = Self::distance_sq_to_page_rect(b, anchor);
                    da.total_cmp(&db)
                })
            })?;
        Some((target.page_index, target.xform.screen_to_page(anchor)))
    }

    fn distance_sq_to_page_rect(placed: &PlacedPage, p: ScreenPoint) -> f32 {
        let (w, h) = placed.xform.displayed_size_px();
        let dx = if p.x < placed.xform.origin_x {
            placed.xform.origin_x - p.x
        } else if p.x > placed.xform.origin_x + w {
            p.x - (placed.xform.origin_x + w)
        } else {
            0.0
        };
        let dy = if p.y < placed.xform.origin_y {
            placed.xform.origin_y - p.y
        } else if p.y > placed.xform.origin_y + h {
            p.y - (placed.xform.origin_y + h)
        } else {
            0.0
        };
        dx * dx + dy * dy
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
        let raw_zoom = zx.min(zy);
        let new_zoom = if raw_zoom.is_finite() {
            raw_zoom.clamp(0.05, 4.0)
        } else {
            1.0
        };
        let scale = new_zoom * PT_TO_PX_AT_100;
        let cx = (bounds[0] + bounds[2]) * 0.5;
        let cy = (bounds[1] + bounds[3]) * 0.5;
        self.fit = ZoomFit::Custom;
        self.zoom = new_zoom;
        let next_sx = cx * scale - self.viewport_w * 0.5;
        let next_sy = cy * scale - self.viewport_h * 0.5;
        self.scroll_x = if next_sx.is_finite() { next_sx } else { 0.0 };
        self.scroll_y = if next_sy.is_finite() { next_sy } else { 0.0 };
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
            let frac = if frac.is_finite() { frac.clamp(0.0, 0.95) } else { 0.0 };
            let next_y = (top_in_doc + h * frac - margin).max(0.0);
            self.scroll_y = if next_y.is_finite() { next_y } else { 0.0 };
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
                p.xform.origin_y + h >= -260.0
                    && p.xform.origin_y <= self.viewport_h + 260.0
                    && p.xform.origin_x + w >= -260.0
                    && p.xform.origin_x <= self.viewport_w + 260.0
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
        self.required_pdf_tiles_with_mode(pages, dpi_scale, false)
    }

    /// Computes required PDF backdrops & tiles, optionally snapping the backdrop to exact 1:1
    /// (`target_scale`) once interactive zooming has settled.
    #[must_use]
    pub fn required_pdf_tiles_with_mode(
        &self,
        pages: &[Page],
        dpi_scale: f32,
        exact_backdrop: bool,
    ) -> Vec<TileRequestSpec> {
        let mut specs = Vec::new();
        for placed in self.visible_pages(pages) {
            let Some(page) = pages.get(placed.page_index) else {
                continue;
            };
            let crate::document::PageBackground::PdfPage {
                pdf_page_index,
                rotation_deg,
            } = page.background
            else {
                continue;
            };

            let rot = rotation_deg % 360;
            let (disp_w_pt, disp_h_pt) =
                minote_core::displayed_dimensions_pt(page.width_pt, page.height_pt, rot);
            let target_scale = (placed.xform.scale * dpi_scale).clamp(0.3, 6.0);
            let full_w = disp_w_pt * target_scale;
            let full_h = disp_h_pt * target_scale;

            // Use bucketed tiers while actively zooming, and exact 1:1 when settled below tile threshold.
            let use_exact = exact_backdrop && full_w <= TILE_THRESHOLD_PX && full_h <= TILE_THRESHOLD_PX;
            let backdrop_scale = if use_exact {
                target_scale
            } else {
                pdf_backdrop_scale(disp_w_pt, disp_h_pt, target_scale)
            };
            let backdrop_w_px = (disp_w_pt * backdrop_scale).ceil().max(1.0) as u32;
            let backdrop_h_px = (disp_h_pt * backdrop_scale).ceil().max(1.0) as u32;
            specs.push(TileRequestSpec {
                page_index: placed.page_index,
                pdf_page_index,
                scale: backdrop_scale,
                full_w_px: backdrop_w_px,
                full_h_px: backdrop_h_px,
                rotation_deg: rot,
                tile: None,
            });

            // When zoomed deep (> TILE_THRESHOLD_PX), also request visible 512x512 tiles
            if full_w > TILE_THRESHOLD_PX || full_h > TILE_THRESHOLD_PX {
                let full_w_px = full_w.ceil().max(1.0) as u32;
                let full_h_px = full_h.ceil().max(1.0) as u32;
                let cols = full_w_px.div_ceil(TILE_SIZE_PX);
                let rows = full_h_px.div_ceil(TILE_SIZE_PX);
                for row in 0..rows {
                    for col in 0..cols {
                        let tx = col * TILE_SIZE_PX;
                        let ty = row * TILE_SIZE_PX;
                        let tw = full_w_px.saturating_sub(tx).min(TILE_SIZE_PX);
                        let th = full_h_px.saturating_sub(ty).min(TILE_SIZE_PX);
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
                                full_w_px,
                                full_h_px,
                                rotation_deg: rot,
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

#[cfg(test)]
mod tests {
    use minote_core::{PaperColor, PaperSize, PaperTemplate};

    use super::*;
    use crate::document::PageBackground;

    fn sample_pages(count: usize) -> Vec<Page> {
        (0..count)
            .map(|_| Page::new_paper(PaperSize::A4Portrait, PaperTemplate::Blank, PaperColor::PureWhite))
            .collect()
    }

    #[test]
    fn zoom_preserves_anchor_point_on_deep_and_rotated_page() {
        let mut pages = sample_pages(5);
        pages[2].background = PageBackground::PdfPage {
            pdf_page_index: 2,
            rotation_deg: 90,
        };
        let mut vp = ViewportEngine {
            viewport_w: 1000.0,
            viewport_h: 700.0,
            zoom: 1.6,
            fit: ZoomFit::Custom,
            layout: PageLayoutMode::ContinuousVertical,
            ..ViewportEngine::default()
        };
        let _ = vp.layout_pages(&pages);
        vp.scroll_by(&pages, 200.0, 2200.0);

        let anchor = ScreenPoint { x: 460.0, y: 310.0 };
        let (idx_before, pt_before, _) = vp
            .hit_test_page_with_xform(&pages, anchor)
            .expect("anchor must hit a page");

        vp.zoom_at_screen_point(&pages, 2.5, anchor);

        let placed_after = vp
            .visible_pages(&pages)
            .into_iter()
            .find(|p| p.page_index == idx_before)
            .expect("anchored page must remain visible");
        let screen_after = placed_after.xform.page_to_screen(pt_before);
        assert!(
            (screen_after.x - anchor.x).abs() < 0.05 && (screen_after.y - anchor.y).abs() < 0.05,
            "anchored point drifted: before={anchor:?}, after={screen_after:?}"
        );
    }

    #[test]
    fn zoom_out_clamps_scroll_so_pages_stay_centered_and_visible() {
        let pages = sample_pages(4);
        let mut vp = ViewportEngine {
            viewport_w: 1100.0,
            viewport_h: 720.0,
            zoom: 2.5,
            fit: ZoomFit::Custom,
            layout: PageLayoutMode::ContinuousVertical,
            ..ViewportEngine::default()
        };
        let _ = vp.layout_pages(&pages);
        vp.scroll_by(&pages, 350.0, 4000.0);

        vp.zoom_at_screen_point(&pages, 0.2, ScreenPoint { x: 950.0, y: 600.0 });

        let max_x = (vp.total_width - vp.viewport_w).max(0.0);
        let max_y = (vp.total_height - vp.viewport_h).max(0.0);
        assert!(vp.scroll_x >= 0.0 && vp.scroll_x <= max_x + 1e-3);
        assert!(vp.scroll_y >= 0.0 && vp.scroll_y <= max_y + 1e-3);
        assert!(!vp.visible_pages(&pages).is_empty());
    }

    #[test]
    fn fit_and_center_resets_horizontal_pan_in_single_page() {
        let pages = sample_pages(2);
        let mut vp = ViewportEngine {
            viewport_w: 1100.0,
            viewport_h: 720.0,
            zoom: 3.0,
            fit: ZoomFit::Custom,
            layout: PageLayoutMode::SinglePage,
            ..ViewportEngine::default()
        };
        let _ = vp.layout_pages(&pages);
        vp.scroll_by(&pages, 420.0, 300.0);

        vp.fit = ZoomFit::FitPage;
        vp.fit_and_center(&pages);

        assert!((vp.scroll_x).abs() < 1e-3);
        assert!((vp.scroll_y).abs() < 1e-3);
        assert_eq!(vp.visible_pages(&pages).len(), 1);
    }

    #[test]
    fn pdf_backdrop_scale_snaps_to_buckets_and_caps_by_base_side() {
        let s1 = pdf_backdrop_scale(595.0, 842.0, 1.08);
        let s2 = pdf_backdrop_scale(595.0, 842.0, 1.19);
        assert_eq!(s1, 1.25);
        assert_eq!(s2, 1.25);
        let capped = pdf_backdrop_scale(595.0, 842.0, 5.0);
        assert!((capped - (BASE_BACKDROP_SIDE / 842.0)).abs() < 1e-4);
    }

    #[test]
    fn nan_and_inf_inputs_do_not_corrupt_zoom_or_scroll() {
        let pages = sample_pages(3);
        let mut vp = ViewportEngine {
            viewport_w: 1000.0,
            viewport_h: 700.0,
            zoom: 1.5,
            fit: ZoomFit::Custom,
            layout: PageLayoutMode::ContinuousVertical,
            ..ViewportEngine::default()
        };
        let _ = vp.layout_pages(&pages);

        vp.zoom_at_screen_point(&pages, f32::NAN, ScreenPoint { x: 400.0, y: 300.0 });
        assert!(vp.zoom.is_finite() && (vp.zoom - 1.5).abs() < 1e-4);

        vp.zoom_at_screen_point(&pages, f32::INFINITY, ScreenPoint { x: f32::NAN, y: 300.0 });
        assert!(vp.zoom.is_finite());
        assert!(vp.scroll_x.is_finite() && vp.scroll_y.is_finite());

        vp.scroll_by(&pages, f32::NAN, f32::NEG_INFINITY);
        assert!(vp.scroll_x.is_finite() && vp.scroll_y.is_finite());

        vp.scroll_x = f32::NAN;
        vp.scroll_y = f32::INFINITY;
        vp.clamp_scroll();
        assert_eq!(vp.scroll_x, 0.0);
        assert_eq!(vp.scroll_y, 0.0);
    }

    #[test]
    fn required_pdf_tiles_swaps_dimensions_for_rotated_pages() {
        for rot in [90_u16, 270] {
            let mut page = Page::new_pdf(0, 595.0, 842.0);
            page.background = PageBackground::PdfPage {
                pdf_page_index: 0,
                rotation_deg: rot,
            };
            let pages = vec![page];
            let vp = ViewportEngine {
                viewport_w: 1200.0,
                viewport_h: 900.0,
                zoom: 1.0,
                fit: ZoomFit::Custom,
                layout: PageLayoutMode::SinglePage,
                ..ViewportEngine::default()
            };
            let specs = vp.required_pdf_tiles_with_mode(&pages, 1.0, true);
            assert_eq!(specs.len(), 1);
            let spec = &specs[0];
            assert_eq!(spec.rotation_deg, rot);
            let expected_w = (842.0 * spec.scale).ceil() as u32;
            let expected_h = (595.0 * spec.scale).ceil() as u32;
            assert_eq!(spec.full_w_px, expected_w);
            assert_eq!(spec.full_h_px, expected_h);
            assert!(spec.full_w_px > spec.full_h_px);
        }
    }
}
