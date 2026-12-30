//! Asynchronous PDF tile scheduling/polling and fading laser trail maintenance.

use std::sync::atomic::Ordering;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use minote_graphics::{CachedTileKey, TileEntry};
use minote_pdf::{PdfSource, RenderRequest};

use crate::MiNoteEngineHandle;

impl MiNoteEngineHandle {
    pub(crate) fn request_visible_pdf_tiles(&mut self) {
        let Some(doc_id) = self.active_doc_id else {
            return;
        };
        self.hydrate_visible_pages(doc_id);
        let Some(session) = self.sessions.get(&doc_id) else {
            return;
        };
        let Some(pdf_path) = &session.doc.pdf_asset_path else {
            return;
        };
        let doc_key = doc_id.as_str_hyphenated();
        let preset = session.doc.reading_colors.preset as u8;
        let reading_colors = session.doc.reading_colors;
        let pdf_path = pdf_path.clone();
        let zoom_active = self
            .last_zoom_at
            .is_some_and(|t| t.elapsed() < Duration::from_millis(110));
        let specs = session.viewport.required_pdf_tiles_with_mode(
            &session.doc.pages,
            self.dpi_scale,
            !zoom_active,
        );
        let has_specs = !specs.is_empty();
        let zoom_gen = (self.active_zoom_gen > 0).then_some(self.active_zoom_gen);
        for spec in specs {
            if zoom_active && spec.tile.is_some() {
                continue;
            }
            let key = CachedTileKey {
                doc_key: doc_key.clone(),
                page_index: spec.pdf_page_index,
                full_w_px: spec.full_w_px,
                full_h_px: spec.full_h_px,
                rotation_deg: spec.rotation_deg,
                tile: spec.tile,
                reading_preset: preset,
                revision_tag: 0,
            };
            let need_render = self.tile_cache.lock().map_or(true, |mut tc| {
                match tc.get(&key) {
                    None => true,
                    Some(entry) => !zoom_active && entry.is_preview,
                }
            });
            if need_render {
                self.pdf_pool.submit_with_zoom_gen(
                    doc_key.clone(),
                    PdfSource::Path(pdf_path.clone()),
                    RenderRequest {
                        page: spec.pdf_page_index,
                        scale: spec.scale,
                        tile: spec.tile,
                        reading_colors,
                        revision_tag: 0,
                        preview: spec.tile.is_none() && zoom_active,
                        rotation_deg: spec.rotation_deg,
                        target_full_px: Some((spec.full_w_px, spec.full_h_px)),
                    },
                    zoom_gen,
                );
            }
        }
        self.pending_high_res_tiles = zoom_active && has_specs;
    }

    pub(crate) fn poll_pdf(&mut self) -> bool {
        let mut changed = false;
        let woken = self.pdf_wakeup.swap(false, Ordering::AcqRel);
        if self.pending_high_res_tiles
            && self
                .last_zoom_at
                .is_some_and(|t| t.elapsed() >= Duration::from_millis(110))
        {
            self.pending_high_res_tiles = false;
            self.request_visible_pdf_tiles();
        }
        while let Some(job) = self.pdf_pool.try_recv() {
            if let Ok(res) = job.result {
                let key = CachedTileKey {
                    doc_key: job.doc_key,
                    page_index: res.page,
                    full_w_px: job.full_w_px,
                    full_h_px: job.full_h_px,
                    rotation_deg: job.rotation_deg,
                    tile: res.tile,
                    reading_preset: job.reading_preset,
                    revision_tag: job.revision_tag,
                };
                let mut inserted = false;
                if let Ok(mut tc) = self.tile_cache.lock() {
                    let skip_overwrite = res.is_preview
                        && tc.get(&key).is_some_and(|existing| !existing.is_preview);
                    if !skip_overwrite {
                        tc.insert(
                            key,
                            TileEntry {
                                width: res.width,
                                height: res.height,
                                rgba_premul: res.rgba_premul,
                                is_preview: res.is_preview,
                            },
                        );
                        inserted = true;
                    }
                }
                if inserted {
                    let page_epoch = self.page_pdf_epochs.entry(res.page).or_insert(0);
                    *page_epoch = page_epoch.wrapping_add(1);
                    changed = true;
                }
            }
        }
        if !self.laser_trail.is_empty() {
            let now_ms = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map_or(0, |d| d.as_millis() as u64);
            let before = self.laser_trail.len();
            self.laser_trail
                .retain(|p| now_ms.saturating_sub(p.created_ms) < 2800);
            let fading = self
                .laser_trail
                .iter()
                .any(|p| now_ms.saturating_sub(p.created_ms) >= 1900);
            if self.laser_trail.len() != before || fading {
                changed = true;
            }
        }
        if changed {
            self.pdf_epoch = self.pdf_epoch.wrapping_add(1);
            self.dirty_canvas = true;
        }
        changed || (self.active_doc_id.is_none() && woken)
    }
}
