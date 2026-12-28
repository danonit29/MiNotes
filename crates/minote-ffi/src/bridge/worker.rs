//! Background canvas compositor worker thread so UI frames never block on software rendering.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex};

use minote_core::ColorRgba;
use minote_engine::{LaserTrailPoint, LassoState, NoteDocument, RulerState, ShapeObject, ViewportEngine};
use minote_graphics::{
    CanvasRenderInput, StaticPageCache, render_canvas_cached_with_overscan_into,
};
use minote_pdf::SearchHit;
use minote_storage::LruTileCache;

#[derive(Clone, Copy, Debug)]
pub(crate) struct RenderAnchor {
    pub page_index: u32,
    pub origin_x: f32,
    pub origin_y: f32,
    pub scale: f32,
    pub overscan_x: f32,
    pub overscan_y: f32,
}

pub(crate) struct RenderJob {
    pub generation: u64,
    pub doc: NoteDocument,
    pub doc_key: String,
    pub viewport: ViewportEngine,
    pub laser_trail: Vec<LaserTrailPoint>,
    pub lasso: LassoState,
    pub ruler: RulerState,
    pub search_hits: Vec<SearchHit>,
    pub canvas_bg: ColorRgba,
    pub dpi_scale: f32,
    pub pdf_epoch: u64,
    pub page_pdf_epochs: HashMap<u32, u64>,
    pub anchor: Option<RenderAnchor>,
    pub live_shape: Option<(usize, ShapeObject)>,
    pub editing_text_id: Option<minote_core::ObjectId>,
    pub assets_dir: Option<PathBuf>,
}

pub(crate) struct RenderedFrameResult {
    pub generation: u64,
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
    pub anchor: Option<RenderAnchor>,
}

struct PendingRenderQueue {
    job: Option<RenderJob>,
    shutdown: bool,
}

pub(crate) struct FrameRenderWorker {
    pending: Arc<(Mutex<PendingRenderQueue>, Condvar)>,
    ready: Arc<Mutex<Option<RenderedFrameResult>>>,
    recycle: Arc<Mutex<Option<Vec<u8>>>>,
    has_ready: Arc<AtomicBool>,
    clear_epoch: Arc<AtomicU64>,
    next_generation: u64,
    handle: Option<std::thread::JoinHandle<()>>,
}

#[inline]
fn is_epoch_stale(job_epoch: u64, current_epoch: u64) -> bool {
    current_epoch != job_epoch
}

impl FrameRenderWorker {
    pub fn new(tile_cache: Arc<Mutex<LruTileCache>>) -> Self {
        let pending = Arc::new((
            Mutex::new(PendingRenderQueue {
                job: None,
                shutdown: false,
            }),
            Condvar::new(),
        ));
        let ready = Arc::new(Mutex::new(None::<RenderedFrameResult>));
        let recycle = Arc::new(Mutex::new(None::<Vec<u8>>));
        let has_ready = Arc::new(AtomicBool::new(false));
        let clear_epoch = Arc::new(AtomicU64::new(0));
        let pending_bg = pending.clone();
        let ready_bg = ready.clone();
        let recycle_bg = recycle.clone();
        let has_ready_bg = has_ready.clone();
        let clear_bg = clear_epoch.clone();

        let handle = std::thread::Builder::new()
            .name("minote-render-worker".to_string())
            .spawn(move || {
                let mut page_cache = StaticPageCache::with_limits(12, 192 * 1024 * 1024);
                let mut out_rgba = Vec::new();
                let mut seen_clear_epoch: u64 = 0;
                loop {
                    let job = {
                        let (lock, cvar) = &*pending_bg;
                        let mut guard = match lock.lock() {
                            Ok(g) => g,
                            Err(_) => break,
                        };
                        while guard.job.is_none()
                            && !guard.shutdown
                            && !is_epoch_stale(seen_clear_epoch, clear_bg.load(Ordering::Acquire))
                        {
                            guard = match cvar.wait(guard) {
                                Ok(g) => g,
                                Err(_) => return,
                            };
                        }
                        if guard.shutdown && guard.job.is_none() {
                            break;
                        }
                        guard.job.take()
                    };

                    let current_epoch = clear_bg.load(Ordering::Acquire);
                    if is_epoch_stale(seen_clear_epoch, current_epoch) {
                        seen_clear_epoch = current_epoch;
                        page_cache.clear_all_including_frame();
                        out_rgba = Vec::new();
                    }

                    let Some(job) = job else {
                        continue;
                    };
                    let job_epoch = clear_bg.load(Ordering::Acquire);
                    if out_rgba.capacity() == 0
                        && let Ok(mut rec) = recycle_bg.lock()
                        && let Some(buf) = rec.take()
                    {
                        out_rgba = buf;
                    }
                    let Ok(mut cache_guard) = tile_cache.lock() else {
                        continue;
                    };
                    let mut input = CanvasRenderInput {
                        doc: &job.doc,
                        doc_key: &job.doc_key,
                        viewport: &job.viewport,
                        tile_cache: &mut cache_guard,
                        live_stroke: None,
                        laser_trail: &job.laser_trail,
                        lasso: &job.lasso,
                        ruler: &job.ruler,
                        search_hits: &job.search_hits,
                        cursor: None,
                        canvas_bg: job.canvas_bg,
                        dpi_scale: job.dpi_scale,
                        pdf_epoch: job.pdf_epoch,
                        page_pdf_epochs: Some(&job.page_pdf_epochs),
                        live_shape: job.live_shape.clone(),
                        editing_text_id: job.editing_text_id,
                        assets_dir: job.assets_dir.as_deref(),
                    };
                    let (width, height, used_ox, used_oy) =
                        render_canvas_cached_with_overscan_into(
                            &mut input,
                            &mut page_cache,
                            &mut out_rgba,
                            true,
                            (96.0, 200.0),
                        );
                    drop(cache_guard);

                    let latest_epoch = clear_bg.load(Ordering::Acquire);
                    if is_epoch_stale(job_epoch, latest_epoch) {
                        seen_clear_epoch = latest_epoch;
                        page_cache.clear_all_including_frame();
                        out_rgba = Vec::new();
                        continue;
                    }

                    let anchor = job.anchor.map(|mut a| {
                        a.overscan_x = used_ox;
                        a.overscan_y = used_oy;
                        a
                    });
                    if let Ok(mut rg) = ready_bg.lock() {
                        let locked_epoch = clear_bg.load(Ordering::Acquire);
                        if is_epoch_stale(job_epoch, locked_epoch) {
                            drop(rg);
                            seen_clear_epoch = locked_epoch;
                            page_cache.clear_all_including_frame();
                            out_rgba = Vec::new();
                            continue;
                        }
                        let rgba = std::mem::take(&mut out_rgba);
                        if let Some(prev) = rg.take() {
                            out_rgba = prev.rgba;
                            out_rgba.clear();
                        }
                        *rg = Some(RenderedFrameResult {
                            generation: job.generation,
                            width,
                            height,
                            rgba,
                            anchor,
                        });
                        has_ready_bg.store(true, Ordering::Release);
                    }
                }
            })
            .ok();

        Self {
            pending,
            ready,
            recycle,
            has_ready,
            clear_epoch,
            next_generation: 1,
            handle,
        }
    }

    pub fn submit(&mut self, mut job: RenderJob) -> u64 {
        let generation = self.next_generation;
        self.next_generation = self.next_generation.saturating_add(1);
        job.generation = generation;
        let (lock, cvar) = &*self.pending;
        if let Ok(mut guard) = lock.lock() {
            guard.job = Some(job);
            cvar.notify_one();
        }
        generation
    }

    /// Swaps the latest rendered frame into `target_buf` and recycles the old buffer without reallocation.
    pub fn take_ready_and_swap(
        &self,
        target_buf: &mut Vec<u8>,
    ) -> Option<(u32, u32, u64, Option<RenderAnchor>)> {
        if !self.has_ready.swap(false, Ordering::Acquire) {
            return None;
        }
        let res = self.ready.lock().ok().and_then(|mut g| g.take())?;
        let mut old = std::mem::replace(target_buf, res.rgba);
        if old.capacity() > 0
            && let Ok(mut rec) = self.recycle.lock()
        {
            old.clear();
            *rec = Some(old);
        }
        Some((res.width, res.height, res.generation, res.anchor))
    }

    /// Releases cached page pixmaps and recycled frame buffers (e.g. when returning to Library).
    pub fn clear_caches(&self) {
        self.clear_epoch.fetch_add(1, Ordering::AcqRel);
        self.has_ready.store(false, Ordering::Release);
        if let Ok(mut rg) = self.ready.lock() {
            *rg = None;
        }
        if let Ok(mut rec) = self.recycle.lock() {
            *rec = None;
        }
        let (lock, cvar) = &*self.pending;
        if let Ok(mut guard) = lock.lock() {
            guard.job = None;
            cvar.notify_one();
        }
    }
}

impl Drop for FrameRenderWorker {
    fn drop(&mut self) {
        let (lock, cvar) = &*self.pending;
        if let Ok(mut guard) = lock.lock() {
            guard.shutdown = true;
            cvar.notify_all();
        }
        if let Some(h) = self.handle.take() {
            let _ = h.join();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clear_epoch_detects_stale_frames() {
        assert!(!is_epoch_stale(0, 0));
        assert!(!is_epoch_stale(3, 3));
        assert!(is_epoch_stale(0, 1));
        assert!(is_epoch_stale(2, 5));
    }

    #[test]
    fn clear_caches_increments_epoch_and_clears_ready_frame() {
        let tile_cache = Arc::new(Mutex::new(LruTileCache::new(1024 * 1024)));
        let worker = FrameRenderWorker::new(tile_cache);
        assert_eq!(worker.clear_epoch.load(Ordering::Acquire), 0);

        if let Ok(mut rg) = worker.ready.lock() {
            *rg = Some(RenderedFrameResult {
                generation: 1,
                width: 1,
                height: 1,
                rgba: vec![255, 0, 0, 255],
                anchor: None,
            });
        }
        worker.has_ready.store(true, Ordering::Release);

        worker.clear_caches();
        assert_eq!(worker.clear_epoch.load(Ordering::Acquire), 1);
        assert!(!worker.has_ready.load(Ordering::Acquire));
        let mut buf = Vec::new();
        assert!(worker.take_ready_and_swap(&mut buf).is_none());

        worker.clear_caches();
        assert_eq!(worker.clear_epoch.load(Ordering::Acquire), 2);
    }
}
