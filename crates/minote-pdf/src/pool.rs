use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use std::thread::JoinHandle;

use crossbeam_channel::{Receiver, Sender, unbounded};

use crate::backend::{PdfBackend, PdfError, PdfSource, RenderRequest, RenderResult};
use crate::hayro_backend::AutoPdfBackend;

#[derive(Clone, Debug)]
pub struct PdfRenderJobResult {
    pub doc_key: String,
    pub result: Result<RenderResult, String>,
}

enum PoolMsg {
    Render {
        doc_key: String,
        source: PdfSource,
        request: RenderRequest,
        generation: u64,
    },
    Shutdown,
}

/// Multi-worker background PDF rasterization pool (prevents UI & Ink blocking).
pub struct PdfRenderPool {
    tx: Sender<PoolMsg>,
    rx: Receiver<PdfRenderJobResult>,
    generation: Arc<AtomicU64>,
    workers: Vec<JoinHandle<()>>,
}

impl PdfRenderPool {
    #[must_use]
    pub fn new(worker_count: usize, wake_cb: impl Fn() + Send + Sync + 'static) -> Self {
        let count = worker_count.clamp(1, 4);
        let (tx, job_rx) = unbounded::<PoolMsg>();
        let (res_tx, rx) = unbounded::<PdfRenderJobResult>();
        let generation = Arc::new(AtomicU64::new(1));
        let wake = Arc::new(wake_cb);
        let mut workers = Vec::with_capacity(count);

        for idx in 0..count {
            let job_rx = job_rx.clone();
            let res_tx = res_tx.clone();
            let current_gen = generation.clone();
            let wake = wake.clone();
            let handle = std::thread::Builder::new()
                .name(format!("minote-pdf-worker-{idx}"))
                .spawn(move || {
                    let mut backend = AutoPdfBackend::new();
                    let mut open_handles = HashMap::new();
                    while let Ok(msg) = job_rx.recv() {
                        match msg {
                            PoolMsg::Shutdown => break,
                            PoolMsg::Render {
                                doc_key,
                                source,
                                request,
                                generation,
                            } => {
                                if generation < current_gen.load(Ordering::Relaxed) {
                                    continue;
                                }
                                let handle = match open_handles.get(&doc_key).copied() {
                                    Some(h) => Ok(h),
                                    None => match backend.open(source) {
                                        Ok(h) => {
                                            open_handles.insert(doc_key.clone(), h);
                                            Ok(h)
                                        }
                                        Err(e) => Err(e),
                                    },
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
            workers,
        }
    }

    pub fn bump_generation(&self) -> u64 {
        self.generation.fetch_add(1, Ordering::Relaxed) + 1
    }

    pub fn submit(&self, doc_key: String, source: PdfSource, request: RenderRequest) {
        let generation_val = self.generation.load(Ordering::Relaxed);
        let _ = self.tx.send(PoolMsg::Render {
            doc_key,
            source,
            request,
            generation: generation_val,
        });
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
