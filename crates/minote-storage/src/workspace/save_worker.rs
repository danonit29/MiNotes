use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::PathBuf;
use std::sync::{Arc, Condvar, Mutex, OnceLock};

use minote_core::{DocId, PageId, Result};
use minote_engine::Stroke;

use crate::atomic::atomic_write_bytes;
use crate::binary_ink::encode_page_ink;
use crate::history::OperationJournal;

/// Lightweight dirty-page payload queued for asynchronous background persistence.
pub struct BackgroundDocSaveJob {
    pub root_dir: PathBuf,
    pub doc_id: DocId,
    pub dirty_inks: Vec<(PageId, Vec<Stroke>)>,
    pub manifest_bytes: Vec<u8>,
    pub copy_pdf_from: Option<PathBuf>,
}

#[derive(Default)]
struct SaveQueueState {
    jobs: HashMap<DocId, BackgroundDocSaveJob>,
    in_flight: bool,
}

struct SaveWorkerShared {
    mu: Mutex<SaveQueueState>,
    cvar: Condvar,
}

static SAVE_WORKER: OnceLock<Arc<SaveWorkerShared>> = OnceLock::new();

fn save_worker_shared() -> &'static Arc<SaveWorkerShared> {
    SAVE_WORKER.get_or_init(|| {
        let shared = Arc::new(SaveWorkerShared {
            mu: Mutex::new(SaveQueueState::default()),
            cvar: Condvar::new(),
        });
        let bg = shared.clone();
        let _ = std::thread::Builder::new()
            .name("minote-save-worker".to_string())
            .spawn(move || {
                loop {
                    let job = {
                        let Ok(mut state) = bg.mu.lock() else {
                            break;
                        };
                        while state.jobs.is_empty() {
                            state = match bg.cvar.wait(state) {
                                Ok(s) => s,
                                Err(_) => return,
                            };
                        }
                        let Some(next_id) = state.jobs.keys().next().copied() else {
                            continue;
                        };
                        let Some(job) = state.jobs.remove(&next_id) else {
                            continue;
                        };
                        state.in_flight = true;
                        job
                    };

                    let _ = persist_background_job(&job);

                    if let Ok(mut state) = bg.mu.lock() {
                        state.in_flight = false;
                        if state.jobs.is_empty() {
                            bg.cvar.notify_all();
                        }
                    }
                }
            });
        shared
    })
}

fn persist_background_job(job: &BackgroundDocSaveJob) -> Result<()> {
    let doc_dir = job.root_dir.join("documents").join(job.doc_id.as_str_hyphenated());
    let pages_dir = doc_dir.join("pages");
    let assets_dir = doc_dir.join("assets");
    fs::create_dir_all(&pages_dir)?;
    fs::create_dir_all(&assets_dir)?;

    let target_pdf = assets_dir.join("original.pdf");
    if let Some(src_pdf) = &job.copy_pdf_from
        && src_pdf.exists()
        && src_pdf != &target_pdf
        && !target_pdf.exists()
    {
        fs::copy(src_pdf, &target_pdf)?;
    }

    for (page_id, strokes) in &job.dirty_inks {
        let ink_bytes = encode_page_ink(strokes)?;
        atomic_write_bytes(
            &pages_dir.join(format!("{}.ink", page_id.as_str_hyphenated())),
            &ink_bytes,
        )?;
    }

    atomic_write_bytes(&doc_dir.join("manifest.json"), &job.manifest_bytes)?;
    OperationJournal::clear(&doc_dir.join("history").join("operations.log"))?;
    Ok(())
}

/// Enqueues a dirty-page document save job onto the background writer thread, coalescing any queued
/// job for the same document without dropping previously queued dirty pages.
pub fn enqueue_background_save(mut job: BackgroundDocSaveJob) {
    let shared = save_worker_shared();
    if let Ok(mut state) = shared.mu.lock() {
        if let Some(prev) = state.jobs.remove(&job.doc_id) {
            let new_ids: HashSet<PageId> = job.dirty_inks.iter().map(|(pid, _)| *pid).collect();
            for (pid, strokes) in prev.dirty_inks {
                if !new_ids.contains(&pid) {
                    job.dirty_inks.push((pid, strokes));
                }
            }
            if job.copy_pdf_from.is_none() {
                job.copy_pdf_from = prev.copy_pdf_from;
            }
        }
        state.jobs.insert(job.doc_id, job);
        shared.cvar.notify_all();
    }
}

/// Blocks until all pending asynchronous document save jobs finish writing to disk.
pub fn flush_background_saves() {
    let Some(shared) = SAVE_WORKER.get() else {
        return;
    };
    if let Ok(mut state) = shared.mu.lock() {
        while !state.jobs.is_empty() || state.in_flight {
            state = match shared.cvar.wait(state) {
                Ok(s) => s,
                Err(_) => break,
            };
        }
    }
}
