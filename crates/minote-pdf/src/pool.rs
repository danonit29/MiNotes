use std::collections::{HashMap, HashSet};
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
    pending: Arc<Mutex<HashSet<PendingJobKey>>>,
    key: Option<PendingJobKey>,
}

impl Drop for PendingJobGuard {
    fn drop(&mut self) {
        if let Some(key) = self.key.take()
            && let Ok(mut set) = self.pending.lock()
        {
            set.remove(&key);
        }
    }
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
    pub result: Result<RenderResult, String>,
}

struct WorkerOpenDoc {
    handle: PdfHandle,
    opened_gen: u64,
    last_seq: u64,
}

enum PoolMsg {
    Render {
        doc_key: String,
        source: PdfSource,
        request: RenderRequest,
        generation: u64,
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
    pending_keys: Arc<Mutex<HashSet<PendingJobKey>>>,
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
            && v.opened_gen <= cgen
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
        let pending_keys = Arc::new(Mutex::new(HashSet::<PendingJobKey>::new()));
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
                                zoom_gen,
                            } => {
                                let _pending_guard = PendingJobGuard {
                                    pending: pending_map.clone(),
                                    key: Some(make_pending_key(&doc_key, &request)),
                                };
                                prune_closed_docs(&mut backend, &mut open_handles, &closed_map);
                                if generation < current_gen.load(Ordering::Relaxed) {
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
                                                    opened_gen: generation,
                                                    last_seq: seq,
                                                },
                                            );
                                            Ok(h)
                                        }
                                        Err(e) => Err(e),
                                    }
                                };
                                let result = match handle {
                                    Ok(h) => backend
                                        .render(h, request)
                                        .map_err(|e: PdfError| e.to_string()),
                                    Err(e) => Err(e.to_string()),
                                };
                                let _ = res_tx.send(PdfRenderJobResult { doc_key, result });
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

    /// Marks `doc_key` as closed so worker threads drop its `Mmap` and parsed PDF tree.
    pub fn close_doc(&self, doc_key: &str) {
        let gen_val = self.bump_generation();
        if let Ok(mut map) = self.closed_gen.lock() {
            if map.len() > 256 {
                map.clear();
            }
            map.insert(doc_key.to_string(), gen_val);
        }
        for _ in 0..self.workers.len() {
            let _ = self.tx.send(PoolMsg::PruneClosed);
        }
    }

    pub fn submit(&self, doc_key: String, source: PdfSource, request: RenderRequest) {
        self.submit_with_zoom_gen(doc_key, source, request, None);
    }

    /// Enqueues a PDF render job unless an identical key is already pending, tagging optional zoom gen.
    pub fn submit_with_zoom_gen(
        &self,
        doc_key: String,
        source: PdfSource,
        request: RenderRequest,
        zoom_gen: Option<u64>,
    ) {
        let pending_key = make_pending_key(&doc_key, &request);
        if let Ok(mut set) = self.pending_keys.lock()
            && !set.insert(pending_key.clone())
        {
            return;
        }
        let generation_val = self.generation.load(Ordering::Relaxed);
        if self
            .tx
            .send(PoolMsg::Render {
                doc_key,
                source,
                request,
                generation: generation_val,
                zoom_gen,
            })
            .is_err()
            && let Ok(mut set) = self.pending_keys.lock()
        {
            set.remove(&pending_key);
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
