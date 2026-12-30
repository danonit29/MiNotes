use std::collections::{HashMap, VecDeque};

use minote_core::Tile;

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct CachedTileKey {
    pub doc_key: String,
    pub page_index: u32,
    pub full_w_px: u32,
    pub full_h_px: u32,
    pub rotation_deg: u16,
    pub tile: Option<Tile>,
    pub reading_preset: u8,
    pub revision_tag: u64,
}

#[derive(Clone, Debug)]
pub struct TileEntry {
    pub width: u32,
    pub height: u32,
    pub rgba_premul: Vec<u8>,
    pub is_preview: bool,
}

/// Memory-bounded LRU cache for rendered PDF backdrops & 512x512 tiles.
pub struct LruTileCache {
    max_bytes: usize,
    current_bytes: usize,
    entries: HashMap<CachedTileKey, TileEntry>,
    order: VecDeque<CachedTileKey>,
}

impl LruTileCache {
    #[must_use]
    pub fn new(max_bytes: usize) -> Self {
        Self {
            max_bytes: max_bytes.max(16 * 1024 * 1024),
            current_bytes: 0,
            entries: HashMap::new(),
            order: VecDeque::new(),
        }
    }

    #[must_use]
    pub fn get(&mut self, key: &CachedTileKey) -> Option<&TileEntry> {
        if self.entries.contains_key(key) {
            self.touch(key);
            return self.entries.get(key);
        }
        None
    }

    fn find_nearest_backdrop_key(
        &self,
        doc_key: &str,
        page_index: u32,
        target_w_px: u32,
        rotation_deg: u16,
        reading_preset: u8,
        revision_tag: u64,
    ) -> Option<CachedTileKey> {
        let rot = rotation_deg % 360;
        self.entries
            .keys()
            .filter(|k| {
                k.tile.is_none()
                    && k.page_index == page_index
                    && k.rotation_deg % 360 == rot
                    && k.reading_preset == reading_preset
                    && k.revision_tag == revision_tag
                    && k.doc_key == doc_key
            })
            .min_by_key(|k| {
                let above = k.full_w_px >= target_w_px;
                let dist = k.full_w_px.abs_diff(target_w_px);
                // Rank widths >= target_w_px ahead of lower-resolution fallbacks.
                (
                    u8::from(!above),
                    if above {
                        dist
                    } else {
                        u32::MAX - k.full_w_px
                    },
                )
            })
            .cloned()
    }

    /// Finds the closest cached full-page backdrop matching `(doc_key, page_index, rotation_deg, reading_preset, revision_tag)`.
    /// Prefers cached widths `>= target_w_px` (closest above) to avoid sudden blur while zooming.
    #[must_use]
    pub fn get_nearest_backdrop(
        &mut self,
        doc_key: &str,
        page_index: u32,
        target_w_px: u32,
        rotation_deg: u16,
        reading_preset: u8,
        revision_tag: u64,
    ) -> Option<&TileEntry> {
        let best_key = self.find_nearest_backdrop_key(
            doc_key,
            page_index,
            target_w_px,
            rotation_deg,
            reading_preset,
            revision_tag,
        )?;
        self.touch(&best_key);
        self.entries.get(&best_key)
    }

    /// Cloned key + entry variant of [`Self::get_nearest_backdrop`] for background cover snapshots.
    #[must_use]
    pub fn get_nearest_backdrop_entry(
        &mut self,
        doc_key: &str,
        page_index: u32,
        target_w_px: u32,
        rotation_deg: u16,
        reading_preset: u8,
        revision_tag: u64,
    ) -> Option<(CachedTileKey, TileEntry)> {
        let best_key = self.find_nearest_backdrop_key(
            doc_key,
            page_index,
            target_w_px,
            rotation_deg,
            reading_preset,
            revision_tag,
        )?;
        self.touch(&best_key);
        let entry = self.entries.get(&best_key)?.clone();
        Some((best_key, entry))
    }

    pub fn insert(&mut self, key: CachedTileKey, entry: TileEntry) {
        let entry_bytes = entry.rgba_premul.len();
        if let Some(old) = self.entries.remove(&key) {
            self.current_bytes = self.current_bytes.saturating_sub(old.rgba_premul.len());
            self.order.retain(|k| k != &key);
        }
        while self.current_bytes + entry_bytes > self.max_bytes {
            let Some(oldest) = self.order.pop_front() else {
                break;
            };
            if let Some(removed) = self.entries.remove(&oldest) {
                self.current_bytes = self.current_bytes.saturating_sub(removed.rgba_premul.len());
            }
        }
        self.current_bytes += entry_bytes;
        self.order.push_back(key.clone());
        self.entries.insert(key, entry);
    }

    pub fn clear(&mut self) {
        self.entries.clear();
        self.order.clear();
        self.current_bytes = 0;
    }

    pub fn invalidate_doc(&mut self, doc_key: &str) {
        let keys: Vec<CachedTileKey> = self
            .entries
            .keys()
            .filter(|k| k.doc_key == doc_key)
            .cloned()
            .collect();
        for k in keys {
            if let Some(old) = self.entries.remove(&k) {
                self.current_bytes = self.current_bytes.saturating_sub(old.rgba_premul.len());
            }
            self.order.retain(|x| x != &k);
        }
    }

    fn touch(&mut self, key: &CachedTileKey) {
        self.order.retain(|k| k != key);
        self.order.push_back(key.clone());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mk_key(full_w_px: u32, rotation_deg: u16, tile: Option<Tile>) -> CachedTileKey {
        CachedTileKey {
            doc_key: "doc-1".to_string(),
            page_index: 0,
            full_w_px,
            full_h_px: full_w_px,
            rotation_deg,
            tile,
            reading_preset: 0,
            revision_tag: 0,
        }
    }

    #[test]
    fn nearest_backdrop_prefers_closest_higher_or_highest_lower() {
        let mut cache = LruTileCache::new(16 * 1024 * 1024);
        cache.insert(
            mk_key(750, 0, None),
            TileEntry {
                width: 1,
                height: 1,
                rgba_premul: vec![75; 4],
                is_preview: false,
            },
        );
        cache.insert(
            mk_key(1500, 0, None),
            TileEntry {
                width: 1,
                height: 1,
                rgba_premul: vec![150; 4],
                is_preview: false,
            },
        );
        cache.insert(
            mk_key(
                2000,
                0,
                Some(Tile {
                    x: 0,
                    y: 0,
                    width: 1,
                    height: 1,
                }),
            ),
            TileEntry {
                width: 1,
                height: 1,
                rgba_premul: vec![200; 4],
                is_preview: false,
            },
        );

        let hit_above = cache
            .get_nearest_backdrop("doc-1", 0, 1200, 0, 0, 0)
            .expect("hit");
        assert_eq!(hit_above.rgba_premul[0], 150);

        let hit_below = cache
            .get_nearest_backdrop("doc-1", 0, 2500, 0, 0, 0)
            .expect("hit");
        assert_eq!(hit_below.rgba_premul[0], 150);
    }

    #[test]
    fn nearest_backdrop_filters_strictly_by_rotation() {
        let mut cache = LruTileCache::new(16 * 1024 * 1024);
        cache.insert(
            mk_key(1000, 0, None),
            TileEntry {
                width: 1,
                height: 1,
                rgba_premul: vec![10; 4],
                is_preview: false,
            },
        );
        cache.insert(
            mk_key(1000, 90, None),
            TileEntry {
                width: 1,
                height: 1,
                rgba_premul: vec![90; 4],
                is_preview: true,
            },
        );

        assert!(cache.get_nearest_backdrop("doc-1", 0, 1000, 180, 0, 0).is_none());
        let hit_90 = cache
            .get_nearest_backdrop("doc-1", 0, 900, 90, 0, 0)
            .expect("90 deg hit");
        assert_eq!(hit_90.rgba_premul[0], 90);
        assert!(hit_90.is_preview);
    }
}
