use std::collections::{HashMap, HashSet};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::Duration;

use crossbeam_channel::{Receiver, RecvTimeoutError, Sender, unbounded};
use hayro::RenderCache;

use crate::backend::{
    PdfBackend, PdfBackendKind, PdfSource, RenderCacheStats, RenderRequest, RenderResult, Tile,
};
use crate::hayro_backend::{
    AutoPdfBackend, WorkerHayroDoc, default_interpreter_settings, default_max_supersample_pixels,
    default_render_settings, normalize_rotation, render_page_with_cache_unchecked,
    request_will_supersample_2x,
};

const MAX_OPEN_PDFS_PER_WORKER: usize = 2;

#[cfg(not(target_os = "android"))]
const MAX_CACHE_PAGES: usize = 12;
#[cfg(not(target_os = "android"))]
const MAX_CACHE_RENDERS: usize = 128;
#[cfg(not(target_os = "android"))]
const MAX_CACHE_SCALES: usize = 6;
#[cfg(not(target_os = "android"))]
const CACHE_IDLE_TTL: Duration = Duration::from_secs(15);

#[cfg(target_os = "android")]
const MAX_CACHE_PAGES: usize = 4;
#[cfg(target_os = "android")]
const MAX_CACHE_RENDERS: usize = 48;
#[cfg(target_os = "android")]
const MAX_CACHE_SCALES: usize = 3;
#[cfg(target_os = "android")]
const CACHE_IDLE_TTL: Duration = Duration::from_secs(8);

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
struct PendingJobKey {
    doc_key: String,
    page: u32,
    full_w_px: u32,
    full_h_px: u32,
    rotation_deg: u16,
    tile: Option<Tile>,
    reading_preset: u8,
    revision_tag: u64,
    preview: bool,
}

struct PendingJobGuard {
    pending: Arc<Mutex<HashMap<PendingJobKey, u64>>>,
    key: Option<PendingJobKey>,
    zoom_gen: u64,
}

impl Drop for PendingJobGuard {
    fn drop(&mut self) {
        if let Some(key) = self.key.take() {
            remove_pending_if_matching(&self.pending, &key, self.zoom_gen);
        }
    }
}

fn try_register_pending(
    pending: &Arc<Mutex<HashMap<PendingJobKey, u64>>>,
    key: &PendingJobKey,
    zoom_gen: u64,
) -> bool {
    let Ok(mut map) = pending.lock() else {
        return true;
    };
    match map.get(key) {
        Some(&existing_zg) if zoom_gen <= existing_zg => false,
        _ => {
            map.insert(key.clone(), zoom_gen);
            true
        }
    }
}

fn remove_pending_if_matching(
    pending: &Arc<Mutex<HashMap<PendingJobKey, u64>>>,
    key: &PendingJobKey,
    zoom_gen: u64,
) {
    if let Ok(mut map) = pending.lock()
        && map.get(key).copied() == Some(zoom_gen)
    {
        map.remove(key);
    }
}

fn is_doc_closed(
    closed_gen: &Arc<Mutex<HashMap<String, u64>>>,
    doc_key: &str,
    doc_gen: u64,
) -> bool {
    let Ok(closed) = closed_gen.lock() else {
        return false;
    };
    closed.get(doc_key).is_some_and(|&cgen| doc_gen < cgen)
}

fn request_dims_key(request: &RenderRequest) -> (u32, u32) {
    match request.target_full_px {
        Some((w, h)) if w > 0 && h > 0 => (w, h),
        _ => {
            let s = (request.scale.max(0.0) * 100.0).round() as u32;
            (s, s)
        }
    }
}

fn make_pending_key(doc_key: &str, request: &RenderRequest) -> PendingJobKey {
    let (full_w_px, full_h_px) = request_dims_key(request);
    PendingJobKey {
        doc_key: doc_key.to_string(),
        page: request.page,
        full_w_px,
        full_h_px,
        rotation_deg: normalize_rotation(request.rotation_deg),
        tile: request.tile,
        reading_preset: request.reading_colors.preset as u8,
        revision_tag: request.revision_tag,
        preview: request.preview,
    }
}

#[derive(Clone, Debug)]
pub struct PdfRenderJobResult {
    pub doc_key: String,
    pub reading_preset: u8,
    pub revision_tag: u64,
    pub full_w_px: u32,
    pub full_h_px: u32,
    pub rotation_deg: u16,
    pub is_preview: bool,
    pub result: Result<RenderResult, String>,
}

struct WorkerOpenDoc {
    doc: WorkerHayroDoc,
    opened_doc_gen: u64,
    last_seq: u64,
}

struct RenderJob {
    doc_key: String,
    request: RenderRequest,
    generation: u64,
    doc_gen: u64,
    zoom_gen: Option<u64>,
}

enum PoolMsg {
    Render {
        doc_key: String,
        source: PdfSource,
        request: RenderRequest,
        generation: u64,
        doc_gen: u64,
        zoom_gen: Option<u64>,
    },
    PruneClosed,
    Shutdown,
}

enum SessionExit {
    Idle,
    Panicked,
    Shutdown,
    SwitchDoc(Box<PoolMsg>),
}

/// Multi-worker background PDF rasterization pool (prevents UI & Ink blocking).
pub struct PdfRenderPool {
    tx: Sender<PoolMsg>,
    rx: Receiver<PdfRenderJobResult>,
    generation: Arc<AtomicU64>,
    latest_zoom_gen: Arc<AtomicU64>,
    closed_gen: Arc<Mutex<HashMap<String, u64>>>,
    pending_keys: Arc<Mutex<HashMap<PendingJobKey, u64>>>,
    workers: Vec<JoinHandle<()>>,
}

fn prune_closed_docs(
    open_docs: &mut HashMap<String, WorkerOpenDoc>,
    closed_gen: &Arc<Mutex<HashMap<String, u64>>>,
) {
    let Ok(closed) = closed_gen.lock() else {
        return;
    };
    open_docs.retain(|k, v| {
        if let Some(&cgen) = closed.get(k)
            && v.opened_doc_gen < cgen
        {
            false
        } else {
            true
        }
    });
}

#[allow(clippy::too_many_arguments)]
fn run_doc_session<'a>(
    pdf: &'a hayro::hayro_syntax::Pdf,
    active_doc_key: &str,
    active_doc_gen: u64,
    mut session_gen: u64,
    first_job: RenderJob,
    job_rx: &Receiver<PoolMsg>,
    res_tx: &Sender<PdfRenderJobResult>,
    current_gen: &Arc<AtomicU64>,
    current_zoom_gen: &Arc<AtomicU64>,
    closed_map: &Arc<Mutex<HashMap<String, u64>>>,
    pending_map: &Arc<Mutex<HashMap<PendingJobKey, u64>>>,
    #[cfg(target_os = "android")] supersample_gate: &Arc<Mutex<()>>,
    interp_settings: &hayro::hayro_interpret::InterpreterSettings,
    render_settings: &hayro::RenderSettings,
    wake: &Arc<dyn Fn() + Send + Sync + 'static>,
) -> SessionExit {
    let mut cache = RenderCache::new();
    let mut cached_pages: HashSet<u32> = HashSet::new();
    let mut cached_scales: HashSet<(u32, bool)> = HashSet::new();
    let mut stats = RenderCacheStats::default();
    let mut next_job = Some(first_job);
    let max_supersample_pixels = default_max_supersample_pixels();

    loop {
        let job = if let Some(j) = next_job.take() {
            j
        } else {
            match job_rx.recv_timeout(CACHE_IDLE_TTL) {
                Ok(PoolMsg::Shutdown) | Err(RecvTimeoutError::Disconnected) => {
                    return SessionExit::Shutdown;
                }
                Ok(PoolMsg::PruneClosed) => {
                    if is_doc_closed(closed_map, active_doc_key, active_doc_gen) {
                        return SessionExit::Idle;
                    }
                    continue;
                }
                Ok(msg @ PoolMsg::Render { .. }) => {
                    let matches_active = matches!(
                        &msg,
                        PoolMsg::Render { doc_key, doc_gen, .. }
                            if doc_key == active_doc_key && *doc_gen == active_doc_gen
                    );
                    if !matches_active {
                        return SessionExit::SwitchDoc(Box::new(msg));
                    }
                    if let PoolMsg::Render {
                        doc_key,
                        request,
                        generation,
                        doc_gen,
                        zoom_gen,
                        ..
                    } = msg
                    {
                        RenderJob {
                            doc_key,
                            request,
                            generation,
                            doc_gen,
                            zoom_gen,
                        }
                    } else {
                        continue;
                    }
                }
                Err(RecvTimeoutError::Timeout) => {
                    return SessionExit::Idle;
                }
            }
        };

        let _pending_guard = PendingJobGuard {
            pending: pending_map.clone(),
            key: Some(make_pending_key(&job.doc_key, &job.request)),
            zoom_gen: job.zoom_gen.unwrap_or(0),
        };
        let live_gen = current_gen.load(Ordering::Relaxed);
        if job.generation < live_gen {
            return SessionExit::Idle;
        }
        if is_doc_closed(closed_map, &job.doc_key, job.doc_gen) {
            return SessionExit::Idle;
        }
        if let Some(zg) = job.zoom_gen
            && zg < current_zoom_gen.load(Ordering::Relaxed)
        {
            continue;
        }

        let scale_q = (job.request.scale.max(0.0) * 100.0).round() as u32;
        let supersampled = catch_unwind(AssertUnwindSafe(|| {
            request_will_supersample_2x(pdf, &job.request, max_supersample_pixels)
        }))
        .unwrap_or(false);
        let scale_key = (scale_q, supersampled);
        let generation_bumped = job.generation > session_gen;
        let hits_cap = (cached_pages.len() >= MAX_CACHE_PAGES
            && !cached_pages.contains(&job.request.page))
            || stats.renders >= MAX_CACHE_RENDERS
            || (cached_scales.len() >= MAX_CACHE_SCALES && !cached_scales.contains(&scale_key));
        if generation_bumped || hits_cap {
            cache = RenderCache::new();
            cached_pages.clear();
            cached_scales.clear();
            stats.renders = 0;
            stats.pages = 0;
            stats.resets = stats.resets.saturating_add(1);
            session_gen = job.generation;
        }

        let reading_preset = job.request.reading_colors.preset as u8;
        let revision_tag = job.request.revision_tag;
        let rotation_deg = normalize_rotation(job.request.rotation_deg);
        let is_preview = job.request.preview;
        let req_target = job.request.target_full_px;
        let page_num = job.request.page;

        let render_attempt = {
            #[cfg(target_os = "android")]
            let _ss_guard = if supersampled {
                Some(supersample_gate.lock().unwrap_or_else(|e| e.into_inner()))
            } else {
                None
            };
            catch_unwind(AssertUnwindSafe(|| {
                render_page_with_cache_unchecked(
                    pdf,
                    &cache,
                    interp_settings,
                    render_settings,
                    max_supersample_pixels,
                    &job.request,
                )
            }))
        };

        let panicked = render_attempt.is_err();
        let (full_w_px, full_h_px, result) = match render_attempt {
            Ok(Ok(res)) => {
                cached_pages.insert(page_num);
                cached_scales.insert(scale_key);
                stats.pages = cached_pages.len();
                stats.renders = stats.renders.saturating_add(1);
                let (fw, fh) = match req_target {
                    Some((w, h)) if w > 0 && h > 0 => (w, h),
                    _ => (res.width, res.height),
                };
                (fw, fh, Ok(res))
            }
            Ok(Err(e)) => {
                let (fw, fh) = req_target.unwrap_or((0, 0));
                (fw, fh, Err(e.to_string()))
            }
            Err(_) => {
                let (fw, fh) = req_target.unwrap_or((0, 0));
                (fw, fh, Err(format!("panic rendering page {}", page_num + 1)))
            }
        };

        let _ = res_tx.send(PdfRenderJobResult {
            doc_key: job.doc_key,
            reading_preset,
            revision_tag,
            full_w_px,
            full_h_px,
            rotation_deg,
            is_preview,
            result,
        });
        wake();

        if panicked {
            return SessionExit::Panicked;
        }
    }
}

impl PdfRenderPool {
    #[must_use]
    pub fn new(worker_count: usize, wake_cb: impl Fn() + Send + Sync + 'static) -> Self {
        Self::new_with_kind(worker_count, PdfBackendKind::Auto, wake_cb)
    }

    #[must_use]
    pub fn new_with_kind(
        worker_count: usize,
        kind: PdfBackendKind,
        wake_cb: impl Fn() + Send + Sync + 'static,
    ) -> Self {
        let caps = AutoPdfBackend::with_kind(kind).capabilities();
        let count = if caps.requires_global_lock {
            1
        } else {
            worker_count.clamp(1, 4)
        };
        let (tx, job_rx) = unbounded::<PoolMsg>();
        let (res_tx, rx) = unbounded::<PdfRenderJobResult>();
        let generation = Arc::new(AtomicU64::new(1));
        let latest_zoom_gen = Arc::new(AtomicU64::new(0));
        let closed_gen = Arc::new(Mutex::new(HashMap::<String, u64>::new()));
        let pending_keys = Arc::new(Mutex::new(HashMap::<PendingJobKey, u64>::new()));
        #[cfg(target_os = "android")]
        let supersample_gate = Arc::new(Mutex::new(()));
        let wake: Arc<dyn Fn() + Send + Sync + 'static> = Arc::new(wake_cb);
        let mut workers = Vec::with_capacity(count);

        for idx in 0..count {
            let job_rx = job_rx.clone();
            let res_tx = res_tx.clone();
            let current_gen = generation.clone();
            let current_zoom_gen = latest_zoom_gen.clone();
            let closed_map = closed_gen.clone();
            let pending_map = pending_keys.clone();
            #[cfg(target_os = "android")]
            let supersample_gate = supersample_gate.clone();
            let wake = wake.clone();
            let handle = std::thread::Builder::new()
                .name(format!("minote-pdf-worker-{idx}"))
                .spawn(move || {
                    let interp_settings = default_interpreter_settings();
                    let render_settings = default_render_settings();
                    let mut open_docs: HashMap<String, WorkerOpenDoc> = HashMap::new();
                    let mut seq: u64 = 0;
                    let mut carried_msg: Option<PoolMsg> = None;

                    loop {
                        let msg = if let Some(m) = carried_msg.take() {
                            m
                        } else {
                            let Ok(m) = job_rx.recv() else {
                                break;
                            };
                            m
                        };
                        match msg {
                            PoolMsg::Shutdown => break,
                            PoolMsg::PruneClosed => {
                                prune_closed_docs(&mut open_docs, &closed_map);
                            }
                            PoolMsg::Render {
                                doc_key,
                                source,
                                request,
                                generation,
                                doc_gen,
                                zoom_gen,
                            } => {
                                prune_closed_docs(&mut open_docs, &closed_map);
                                if generation < current_gen.load(Ordering::Relaxed)
                                    || is_doc_closed(&closed_map, &doc_key, doc_gen)
                                {
                                    let _guard = PendingJobGuard {
                                        pending: pending_map.clone(),
                                        key: Some(make_pending_key(&doc_key, &request)),
                                        zoom_gen: zoom_gen.unwrap_or(0),
                                    };
                                    continue;
                                }
                                if let Some(zg) = zoom_gen
                                    && zg < current_zoom_gen.load(Ordering::Relaxed)
                                {
                                    let _guard = PendingJobGuard {
                                        pending: pending_map.clone(),
                                        key: Some(make_pending_key(&doc_key, &request)),
                                        zoom_gen: zg,
                                    };
                                    continue;
                                }

                                seq = seq.saturating_add(1);
                                let open_ok = if let Some(entry) = open_docs.get_mut(&doc_key) {
                                    entry.last_seq = seq;
                                    Ok(())
                                } else {
                                    while open_docs.len() >= MAX_OPEN_PDFS_PER_WORKER {
                                        let Some(lru_key) = open_docs
                                            .iter()
                                            .min_by_key(|(_, v)| v.last_seq)
                                            .map(|(k, _)| k.clone())
                                        else {
                                            break;
                                        };
                                        open_docs.remove(&lru_key);
                                    }
                                    match WorkerHayroDoc::open(source) {
                                        Ok(doc) => {
                                            open_docs.insert(
                                                doc_key.clone(),
                                                WorkerOpenDoc {
                                                    doc,
                                                    opened_doc_gen: doc_gen,
                                                    last_seq: seq,
                                                },
                                            );
                                            Ok(())
                                        }
                                        Err(e) => Err(e),
                                    }
                                };

                                if let Err(e) = open_ok {
                                    let _guard = PendingJobGuard {
                                        pending: pending_map.clone(),
                                        key: Some(make_pending_key(&doc_key, &request)),
                                        zoom_gen: zoom_gen.unwrap_or(0),
                                    };
                                    let (fw, fh) = request.target_full_px.unwrap_or((0, 0));
                                    let _ = res_tx.send(PdfRenderJobResult {
                                        doc_key,
                                        reading_preset: request.reading_colors.preset as u8,
                                        revision_tag: request.revision_tag,
                                        full_w_px: fw,
                                        full_h_px: fh,
                                        rotation_deg: normalize_rotation(request.rotation_deg),
                                        is_preview: request.preview,
                                        result: Err(e.to_string()),
                                    });
                                    wake();
                                    continue;
                                }

                                let Some(entry) = open_docs.get(&doc_key) else {
                                    continue;
                                };
                                let first_job = RenderJob {
                                    doc_key: doc_key.clone(),
                                    request,
                                    generation,
                                    doc_gen,
                                    zoom_gen,
                                };
                                match run_doc_session(
                                    entry.doc.pdf(),
                                    &doc_key,
                                    doc_gen,
                                    generation,
                                    first_job,
                                    &job_rx,
                                    &res_tx,
                                    &current_gen,
                                    &current_zoom_gen,
                                    &closed_map,
                                    &pending_map,
                                    #[cfg(target_os = "android")]
                                    &supersample_gate,
                                    &interp_settings,
                                    &render_settings,
                                    &wake,
                                ) {
                                    SessionExit::Idle => {
                                        prune_closed_docs(&mut open_docs, &closed_map);
                                    }
                                    SessionExit::Panicked => {
                                        open_docs.remove(&doc_key);
                                    }
                                    SessionExit::Shutdown => break,
                                    SessionExit::SwitchDoc(next) => {
                                        carried_msg = Some(*next);
                                    }
                                }
                            }
                        }
                    }
                });
            if let Ok(h) = handle {
                workers.push(h);
            }
        }

        Self {
            tx,
            rx,
            generation,
            latest_zoom_gen,
            closed_gen,
            pending_keys,
            workers,
        }
    }

    pub fn bump_generation(&self) -> u64 {
        self.generation.fetch_add(1, Ordering::Relaxed) + 1
    }

    /// Marks earlier zoom-triggered PDF renders as stale without cancelling background thumbnails.
    pub fn bump_zoom_generation(&self) -> u64 {
        self.latest_zoom_gen.fetch_add(1, Ordering::Relaxed) + 1
    }

    /// Marks `doc_key` as closed so worker threads drop its `Mmap` and parsed PDF tree
    /// without invalidating queued jobs belonging to other open documents.
    pub fn close_doc(&self, doc_key: &str) {
        if let Ok(mut map) = self.closed_gen.lock() {
            map.entry(doc_key.to_string())
                .and_modify(|g| *g = g.saturating_add(1))
                .or_insert(1);
        }
        for _ in 0..self.workers.len() {
            let _ = self.tx.send(PoolMsg::PruneClosed);
        }
    }

    pub fn submit(&self, doc_key: String, source: PdfSource, request: RenderRequest) {
        self.submit_with_zoom_gen(doc_key, source, request, None);
    }

    /// Enqueues a PDF render job unless an identical or newer zoom generation for the key is already pending.
    pub fn submit_with_zoom_gen(
        &self,
        doc_key: String,
        source: PdfSource,
        request: RenderRequest,
        zoom_gen: Option<u64>,
    ) {
        let pending_key = make_pending_key(&doc_key, &request);
        let incoming_zg = zoom_gen.unwrap_or(0);
        if !try_register_pending(&self.pending_keys, &pending_key, incoming_zg) {
            return;
        }
        let generation_val = self.generation.load(Ordering::Relaxed);
        let doc_gen = self
            .closed_gen
            .lock()
            .ok()
            .and_then(|map| map.get(&doc_key).copied())
            .unwrap_or(0);
        if self
            .tx
            .send(PoolMsg::Render {
                doc_key,
                source,
                request,
                generation: generation_val,
                doc_gen,
                zoom_gen,
            })
            .is_err()
        {
            remove_pending_if_matching(&self.pending_keys, &pending_key, incoming_zg);
        }
    }

    #[must_use]
    pub fn try_recv(&self) -> Option<PdfRenderJobResult> {
        self.rx.try_recv().ok()
    }
}

impl Drop for PdfRenderPool {
    fn drop(&mut self) {
        for _ in 0..self.workers.len() {
            let _ = self.tx.send(PoolMsg::Shutdown);
        }
        for h in self.workers.drain(..) {
            let _ = h.join();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::reading::ReadingColors;

    fn sample_key(preview: bool, rotation_deg: u16) -> PendingJobKey {
        PendingJobKey {
            doc_key: "doc-a".to_string(),
            page: 0,
            full_w_px: 800,
            full_h_px: 1132,
            rotation_deg,
            tile: None,
            reading_preset: 0,
            revision_tag: 0,
            preview,
        }
    }

    #[test]
    fn close_doc_only_invalidates_target_doc_not_global_gen() {
        let pool = PdfRenderPool::new(1, || {});
        let gen_before = pool.generation.load(Ordering::Relaxed);

        pool.close_doc("doc-a");

        assert_eq!(pool.generation.load(Ordering::Relaxed), gen_before);
        assert!(is_doc_closed(&pool.closed_gen, "doc-a", 0));
        assert!(!is_doc_closed(&pool.closed_gen, "doc-a", 1));
        assert!(!is_doc_closed(&pool.closed_gen, "doc-b", 0));
    }

    #[test]
    fn pending_keys_allows_newer_zoom_gen_and_dedups_older_or_equal() {
        let pending = Arc::new(Mutex::new(HashMap::new()));
        let key = sample_key(false, 0);

        assert!(try_register_pending(&pending, &key, 0));
        assert!(!try_register_pending(&pending, &key, 0));
        assert!(try_register_pending(&pending, &key, 10));
        assert!(!try_register_pending(&pending, &key, 10));
        assert!(!try_register_pending(&pending, &key, 9));
        assert!(try_register_pending(&pending, &key, 11));

        remove_pending_if_matching(&pending, &key, 10);
        assert_eq!(pending.lock().unwrap().get(&key).copied(), Some(11));

        remove_pending_if_matching(&pending, &key, 11);
        assert!(pending.lock().unwrap().get(&key).is_none());
    }

    #[test]
    fn pending_keys_distinguish_preview_and_rotation() {
        let pending = Arc::new(Mutex::new(HashMap::new()));
        let preview_key = make_pending_key(
            "doc-a",
            &RenderRequest {
                page: 0,
                scale: 1.0,
                tile: None,
                reading_colors: ReadingColors::default(),
                revision_tag: 0,
                preview: true,
                rotation_deg: 0,
                target_full_px: Some((800, 1132)),
            },
        );
        let crisp_key = make_pending_key(
            "doc-a",
            &RenderRequest {
                page: 0,
                scale: 1.0,
                tile: None,
                reading_colors: ReadingColors::default(),
                revision_tag: 0,
                preview: false,
                rotation_deg: 0,
                target_full_px: Some((800, 1132)),
            },
        );
        let rotated_key = sample_key(false, 90);

        assert!(try_register_pending(&pending, &preview_key, 1));
        assert!(try_register_pending(&pending, &crisp_key, 1));
        assert!(try_register_pending(&pending, &rotated_key, 1));
        assert_eq!(pending.lock().unwrap().len(), 3);
    }
}
