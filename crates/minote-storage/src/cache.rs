use std::collections::{HashMap, VecDeque};

use minote_pdf::Tile;

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct CachedTileKey {
    pub doc_key: String,
    pub page_index: u32,
    pub scale_quantized: u32,
    pub tile: Option<Tile>,
    pub reading_preset: u8,
    pub revision_tag: u64,
}

#[derive(Clone, Debug)]
pub struct TileEntry {
    pub width: u32,
    pub height: u32,
    pub rgba_premul: Vec<u8>,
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
