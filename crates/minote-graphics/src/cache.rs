//! Static page LRU raster cache and deterministic content hashing for incremental ink updates.

use std::collections::{HashMap, VecDeque};

use tiny_skia::Pixmap;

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
pub struct StaticPageCache {
    pub(crate) entries: HashMap<PageCacheKey, CachedPageEntry>,
    order: VecDeque<PageCacheKey>,
    max_entries: usize,
    pub(crate) frame_pixmap: Option<Pixmap>,
}

impl Default for StaticPageCache {
    fn default() -> Self {
        Self::new(16)
    }
}

impl StaticPageCache {
    #[must_use]
    pub fn new(max_entries: usize) -> Self {
        Self {
            entries: HashMap::new(),
            order: VecDeque::new(),
            max_entries: max_entries.max(4),
            frame_pixmap: None,
        }
    }

    pub fn clear(&mut self) {
        self.entries.clear();
        self.order.clear();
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
        if !self.entries.contains_key(&key) {
            while self.entries.len() >= self.max_entries {
                if let Some(oldest) = self.order.pop_front() {
                    self.entries.remove(&oldest);
                } else {
                    break;
                }
            }
            self.order.push_back(key);
        }
        self.entries.insert(key, entry);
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
        h = fnv1a_mix(h, u64::from(sh.stroke_width_pt.to_bits()));
        for v in sh.rect_pt {
            h = fnv1a_mix(h, u64::from(v.to_bits()));
        }
    }
    h = fnv1a_mix(h, page.texts.len() as u64);
    for tx in &page.texts {
        h = fnv1a_mix(h, tx.id.0.as_u128() as u64);
        h = fnv1a_mix(h, tx.text.len() as u64);
        for v in tx.rect_pt {
            h = fnv1a_mix(h, u64::from(v.to_bits()));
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
