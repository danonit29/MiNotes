use std::collections::HashMap;

/// Tracks document-level and per-page revisions (adapted from MiPDF PageRevisions).
#[derive(Clone, Debug, Default)]
pub struct PageRevisions {
    base: u64,
    bumps: HashMap<usize, u64>,
}

impl PageRevisions {
    pub fn bump_all(&mut self) {
        self.base = self.base.wrapping_add(1);
    }

    pub fn bump(&mut self, page: usize) {
        let entry = self.bumps.entry(page).or_insert(0);
        *entry = entry.wrapping_add(1);
    }

    #[must_use]
    pub fn of(&self, page: usize) -> (u64, u64) {
        (self.base, self.bumps.get(&page).copied().unwrap_or(0))
    }

    #[must_use]
    pub fn tag_for(&self, page: usize) -> u64 {
        let (base, p) = self.of(page);
        (base << 32) ^ p
    }
}
