//! Static page LRU raster cache and deterministic content hashing for incremental ink updates.

use std::collections::{HashMap, VecDeque};

use tiny_skia::Pixmap;

use minote_core::ObjectId;
use minote_engine::{LassoState, Page, PageBackground, Stroke};
use minote_pdf::SearchHit;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct PageCacheKey {
    pub page_id: u128,
    pub scale_milli: u32,
    pub rotation_deg: u16,
    pub reading_preset: u8,
    pub content_hash: u64,
}

pub(crate) struct CachedPageEntry {
    pub pixmap: Pixmap,
    pub stroke_ids: Vec<u128>,
}

/// LRU raster cache for static page layers (Paper/PDF + Objects + Committed Ink).
/// Supports incremental stroke append so adding a new stroke only draws that single stroke (< 0.3 ms)
/// instead of re-rasterizing paper grids, TrueType glyphs, and hundreds of existing strokes.
/// Bounded by both entry count and total RGBA pixel bytes so zoomed/HiDPI pages never balloon RAM.
pub struct StaticPageCache {
    pub(crate) entries: HashMap<PageCacheKey, CachedPageEntry>,
    order: VecDeque<PageCacheKey>,
    max_entries: usize,
    max_bytes: usize,
    current_bytes: usize,
    pub(crate) frame_pixmap: Option<Pixmap>,
    pub(crate) clipped_scratch: Option<Pixmap>,
}

const DEFAULT_MAX_CACHE_BYTES: usize = 96 * 1024 * 1024;

impl Default for StaticPageCache {
    fn default() -> Self {
        Self::new(10)
    }
}

impl StaticPageCache {
    #[must_use]
    pub fn new(max_entries: usize) -> Self {
        Self::with_limits(max_entries, DEFAULT_MAX_CACHE_BYTES)
    }

    #[must_use]
    pub fn with_limits(max_entries: usize, max_bytes: usize) -> Self {
        Self {
            entries: HashMap::new(),
            order: VecDeque::new(),
            max_entries: max_entries.max(2),
            max_bytes: max_bytes.max(16 * 1024 * 1024),
            current_bytes: 0,
            frame_pixmap: None,
            clipped_scratch: None,
        }
    }

    pub fn clear(&mut self) {
        self.entries.clear();
        self.order.clear();
        self.current_bytes = 0;
    }

    pub fn clear_all_including_frame(&mut self) {
        self.clear();
        self.frame_pixmap = None;
        self.clipped_scratch = None;
    }

    pub(crate) fn get_mut(&mut self, key: &PageCacheKey) -> Option<&mut CachedPageEntry> {
        if self.entries.contains_key(key) {
            if let Some(pos) = self.order.iter().position(|k| k == key) {
                self.order.remove(pos);
                self.order.push_back(*key);
            }
            return self.entries.get_mut(key);
        }
        None
    }

    pub(crate) fn insert(&mut self, key: PageCacheKey, entry: CachedPageEntry) {
        let entry_bytes = entry.pixmap.data().len();
        if let Some(old) = self.entries.remove(&key) {
            self.current_bytes = self.current_bytes.saturating_sub(old.pixmap.data().len());
            self.order.retain(|k| k != &key);
        }
        while (self.entries.len() >= self.max_entries
            || self.current_bytes.saturating_add(entry_bytes) > self.max_bytes)
            && !self.order.is_empty()
        {
            if let Some(oldest) = self.order.pop_front() {
                if let Some(removed) = self.entries.remove(&oldest) {
                    self.current_bytes = self
                        .current_bytes
                        .saturating_sub(removed.pixmap.data().len());
                }
            } else {
                break;
            }
        }
        if entry_bytes <= self.max_bytes {
            self.current_bytes = self.current_bytes.saturating_add(entry_bytes);
            self.order.push_back(key);
            self.entries.insert(key, entry);
        }
    }
}

fn fnv1a_mix(mut h: u64, val: u64) -> u64 {
    h ^= val;
    h.wrapping_mul(1_099_511_628_211)
}

/// Per-stroke signature (id + bounding box) so moved/resized strokes invalidate the incremental page cache.
pub(crate) fn stroke_sig(s: &Stroke) -> u128 {
    let id = s.id.0.as_u128();
    let mut h = fnv1a_mix(14_695_981_039_346_656_037, (id as u64) ^ ((id >> 64) as u64));
    for v in s.bbox {
        h = fnv1a_mix(h, u64::from(v.to_bits()));
    }
    (id & !u128::from(u64::MAX)) | u128::from(h)
}

pub(crate) fn compute_base_content_hash(
    page: &Page,
    lasso: &LassoState,
    search_hits: &[SearchHit],
    pdf_epoch: u64,
    editing_text_id: Option<ObjectId>,
) -> u64 {
    let mut h: u64 = 14_695_981_039_346_656_037;
    h = fnv1a_mix(h, lasso.selected_strokes.len() as u64);
    for id in &lasso.selected_strokes {
        h = fnv1a_mix(h, id.0.as_u128() as u64);
    }
    h = fnv1a_mix(h, page.shapes.len() as u64);
    for sh in &page.shapes {
        h = fnv1a_mix(h, sh.id.0.as_u128() as u64);
        h = fnv1a_mix(h, sh.kind as u64);
        h = fnv1a_mix(h, sh.stroke_style as u64);
        h = fnv1a_mix(h, u64::from(sh.stroke_width_pt.to_bits()));
        h = fnv1a_mix(h, u64::from(sh.rotation_rad.to_bits()));
        for v in sh.rect_pt {
            h = fnv1a_mix(h, u64::from(v.to_bits()));
        }
    }
    h = fnv1a_mix(h, editing_text_id.map_or(0, |id| id.0.as_u128() as u64));
    h = fnv1a_mix(h, page.texts.len() as u64);
    for tx in &page.texts {
        h = fnv1a_mix(h, tx.id.0.as_u128() as u64);
        h = fnv1a_mix(h, tx.text.len() as u64);
        h = fnv1a_mix(h, u64::from(tx.font_size_pt.to_bits()));
        h = fnv1a_mix(h, u64::from(tx.bold));
        h = fnv1a_mix(h, u64::from(tx.italic));
        h = fnv1a_mix(h, tx.align as u64);
        h = fnv1a_mix(h, tx.font_family as u64);
        h = fnv1a_mix(h, u64::from(tx.bullet_list));
        h = fnv1a_mix(h, u64::from(tx.rotation_rad.to_bits()));
        h = fnv1a_mix(
            h,
            u64::from(tx.color.r)
                | (u64::from(tx.color.g) << 8)
                | (u64::from(tx.color.b) << 16)
                | (u64::from(tx.color.a) << 24),
        );
        if let Some(bg) = tx.bg_color {
            h = fnv1a_mix(
                h,
                1 | (u64::from(bg.r) << 8) | (u64::from(bg.g) << 16) | (u64::from(bg.b) << 24),
            );
        }
        for v in tx.rect_pt {
            h = fnv1a_mix(h, u64::from(v.to_bits()));
        }
        h = fnv1a_mix(h, tx.spans.len() as u64);
        for sp in &tx.spans {
            h = fnv1a_mix(h, sp.start as u64);
            h = fnv1a_mix(h, sp.end as u64);
            if let Some(c) = sp.color {
                h = fnv1a_mix(
                    h,
                    u64::from(c.r)
                        | (u64::from(c.g) << 8)
                        | (u64::from(c.b) << 16)
                        | (u64::from(c.a) << 24),
                );
            }
            if let Some(pt) = sp.font_size_pt {
                h = fnv1a_mix(h, u64::from(pt.to_bits()));
            }
            if let Some(b) = sp.bold {
                h = fnv1a_mix(h, 2 + u64::from(b));
            }
            if let Some(it) = sp.italic {
                h = fnv1a_mix(h, 4 + u64::from(it));
            }
            if let Some(f) = sp.font_family {
                h = fnv1a_mix(h, 8 + (f as u64));
            }
        }
    }
    h = fnv1a_mix(h, lasso.selected_shapes.len() as u64);
    for id in &lasso.selected_shapes {
        h = fnv1a_mix(h, id.0.as_u128() as u64);
    }
    h = fnv1a_mix(h, lasso.selected_texts.len() as u64);
    for id in &lasso.selected_texts {
        h = fnv1a_mix(h, id.0.as_u128() as u64);
    }
    h = fnv1a_mix(h, page.images.len() as u64);
    for img in &page.images {
        h = fnv1a_mix(h, img.id.0.as_u128() as u64);
        h = fnv1a_mix(h, img.asset_rel_path.len() as u64);
        h = fnv1a_mix(h, u64::from(img.rotation_rad.to_bits()));
        for v in img.rect_pt {
            h = fnv1a_mix(h, u64::from(v.to_bits()));
        }
        for v in img.crop_uv {
            h = fnv1a_mix(h, u64::from(v.to_bits()));
        }
    }
    h = fnv1a_mix(h, lasso.selected_images.len() as u64);
    for id in &lasso.selected_images {
        h = fnv1a_mix(h, id.0.as_u128() as u64);
    }
    h = fnv1a_mix(h, page.tapes.len() as u64);
    for tp in &page.tapes {
        h = fnv1a_mix(h, tp.id.0.as_u128() as u64);
        h = fnv1a_mix(h, u64::from(tp.revealed));
    }
    if let PageBackground::PdfPage { pdf_page_index, .. } = &page.background {
        h = fnv1a_mix(h, pdf_epoch);
        let hit_cnt = search_hits
            .iter()
            .filter(|hit| hit.page == *pdf_page_index)
            .count() as u64;
        h = fnv1a_mix(h, hit_cnt);
    }
    h
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn evicts_entries_when_byte_budget_exceeded() {
        let mut cache = StaticPageCache::with_limits(16, 16 * 1024 * 1024);
        // 2048x2048 RGBA = 16 MB; max_bytes = 16 MB -> only 1 entry can remain.
        for i in 0_u128..3 {
            let pm = Pixmap::new(2048, 2048).expect("pixmap");
            cache.insert(
                PageCacheKey {
                    page_id: i,
                    scale_milli: 1000,
                    rotation_deg: 0,
                    reading_preset: 0,
                    content_hash: 0,
                },
                CachedPageEntry {
                    pixmap: pm,
                    stroke_ids: Vec::new(),
                },
            );
        }
        assert_eq!(cache.entries.len(), 1);
        assert!(cache.current_bytes <= 16 * 1024 * 1024);
    }
}
