use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;

use crossbeam_channel::{Receiver, Sender, unbounded};

use crate::backend::{PdfBackend, PdfError, PdfHandle, PdfSource, RenderRequest, RenderResult, Tile};
use crate::hayro_backend::AutoPdfBackend;

const MAX_OPEN_PDFS_PER_WORKER: usize = 2;

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
struct PendingJobKey {
    doc_key: String,
    page: u32,
    scale_quantized: u32,
    tile: Option<Tile>,
    reading_preset: u8,
    revision_tag: u64,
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

fn make_pending_key(doc_key: &str, request: &RenderRequest) -> PendingJobKey {
    PendingJobKey {
        doc_key: doc_key.to_string(),
        page: request.page,
        scale_quantized: (request.scale * 100.0).round() as u32,
        tile: request.tile,
        reading_preset: request.reading_colors.preset as u8,
        revision_tag: request.revision_tag,
    }
}

#[derive(Clone, Debug)]
pub struct PdfRenderJobResult {
    pub doc_key: String,
    pub reading_preset: u8,
    pub revision_tag: u64,
    pub result: Result<RenderResult, String>,
}

struct WorkerOpenDoc {
    handle: PdfHandle,
    opened_doc_gen: u64,
    last_seq: u64,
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
    backend: &mut AutoPdfBackend,
    open_handles: &mut HashMap<String, WorkerOpenDoc>,
    closed_gen: &Arc<Mutex<HashMap<String, u64>>>,
) {
    let Ok(closed) = closed_gen.lock() else {
        return;
    };
    open_handles.retain(|k, v| {
        if let Some(&cgen) = closed.get(k)
            && v.opened_doc_gen < cgen
        {
            backend.close(v.handle);
            false
        } else {
            true
        }
    });
}

impl PdfRenderPool {
    #[must_use]
    pub fn new(worker_count: usize, wake_cb: impl Fn() + Send + Sync + 'static) -> Self {
        let count = worker_count.clamp(1, 4);
        let (tx, job_rx) = unbounded::<PoolMsg>();
        let (res_tx, rx) = unbounded::<PdfRenderJobResult>();
        let generation = Arc::new(AtomicU64::new(1));
        let latest_zoom_gen = Arc::new(AtomicU64::new(0));
        let closed_gen = Arc::new(Mutex::new(HashMap::<String, u64>::new()));
        let pending_keys = Arc::new(Mutex::new(HashMap::<PendingJobKey, u64>::new()));
        let wake = Arc::new(wake_cb);
        let mut workers = Vec::with_capacity(count);

        for idx in 0..count {
            let job_rx = job_rx.clone();
            let res_tx = res_tx.clone();
            let current_gen = generation.clone();
            let current_zoom_gen = latest_zoom_gen.clone();
            let closed_map = closed_gen.clone();
            let pending_map = pending_keys.clone();
            let wake = wake.clone();
            let handle = std::thread::Builder::new()
                .name(format!("minote-pdf-worker-{idx}"))
                .spawn(move || {
                    let mut backend = AutoPdfBackend::new();
                    let mut open_handles: HashMap<String, WorkerOpenDoc> = HashMap::new();
                    let mut seq: u64 = 0;
                    while let Ok(msg) = job_rx.recv() {
                        match msg {
                            PoolMsg::Shutdown => break,
                            PoolMsg::PruneClosed => {
                                prune_closed_docs(&mut backend, &mut open_handles, &closed_map);
                            }
                            PoolMsg::Render {
                                doc_key,
                                source,
                                request,
                                generation,
                                doc_gen,
                                zoom_gen,
                            } => {
                                let _pending_guard = PendingJobGuard {
                                    pending: pending_map.clone(),
                                    key: Some(make_pending_key(&doc_key, &request)),
                                    zoom_gen: zoom_gen.unwrap_or(0),
                                };
                                prune_closed_docs(&mut backend, &mut open_handles, &closed_map);
                                if generation < current_gen.load(Ordering::Relaxed) {
                                    continue;
                                }
                                if is_doc_closed(&closed_map, &doc_key, doc_gen) {
                                    continue;
                                }
                                if let Some(zg) = zoom_gen
                                    && zg < current_zoom_gen.load(Ordering::Relaxed)
                                {
                                    continue;
                                }
                                seq = seq.saturating_add(1);
                                let handle = if let Some(entry) = open_handles.get_mut(&doc_key) {
                                    entry.last_seq = seq;
                                    Ok(entry.handle)
                                } else {
                                    while open_handles.len() >= MAX_OPEN_PDFS_PER_WORKER {
                                        let Some(lru_key) = open_handles
                                            .iter()
                                            .min_by_key(|(_, v)| v.last_seq)
                                            .map(|(k, _)| k.clone())
                                        else {
                                            break;
                                        };
                                        if let Some(removed) = open_handles.remove(&lru_key) {
                                            backend.close(removed.handle);
                                        }
                                    }
                                    match backend.open(source) {
                                        Ok(h) => {
                                            open_handles.insert(
                                                doc_key.clone(),
                                                WorkerOpenDoc {
                                                    handle: h,
                                                    opened_doc_gen: doc_gen,
                                                    last_seq: seq,
                                                },
                                            );
                                            Ok(h)
                                        }
                                        Err(e) => Err(e),
                                    }
                                };
                                let reading_preset = request.reading_colors.preset as u8;
                                let revision_tag = request.revision_tag;
                                let result = match handle {
                                    Ok(h) => backend
                                        .render(h, request)
                                        .map_err(|e: PdfError| e.to_string()),
                                    Err(e) => Err(e.to_string()),
                                };
                                let _ = res_tx.send(PdfRenderJobResult {
                                    doc_key,
                                    reading_preset,
                                    revision_tag,
                                    result,
                                });
                                wake();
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

    fn sample_key() -> PendingJobKey {
        PendingJobKey {
            doc_key: "doc-a".to_string(),
            page: 0,
            scale_quantized: 100,
            tile: None,
            reading_preset: 0,
            revision_tag: 0,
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
        let key = sample_key();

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
}
