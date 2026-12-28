use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::PathBuf;
use std::sync::{Arc, Condvar, Mutex, OnceLock};
use std::time::{Duration, Instant};

use minote_core::{DocId, PageId, Result};
use minote_engine::Stroke;

use crate::atomic::atomic_write_bytes;
use crate::binary_ink::encode_page_ink;
use crate::history::OperationJournal;

/// Completion acknowledgement produced by the background save worker for each persisted job.
#[derive(Clone, Debug)]
pub struct SaveAck {
    pub doc_id: DocId,
    pub save_seq: u64,
    pub result: std::result::Result<HashMap<PageId, u64>, String>,
}

/// Lightweight dirty-page payload queued for asynchronous background persistence.
pub struct BackgroundDocSaveJob {
    pub root_dir: PathBuf,
    pub doc_id: DocId,
    pub save_seq: u64,
    pub checkpoint_seq: u64,
    pub dirty_page_revs: HashMap<PageId, u64>,
    pub dirty_inks: Vec<(PageId, Vec<Stroke>)>,
    pub manifest_bytes: Vec<u8>,
    pub copy_pdf_from: Option<PathBuf>,
}

#[derive(Default)]
struct SaveQueueState {
    jobs: HashMap<DocId, BackgroundDocSaveJob>,
    acks: Vec<SaveAck>,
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

                    let ack = match persist_background_job(&job) {
                        Ok(()) => SaveAck {
                            doc_id: job.doc_id,
                            save_seq: job.save_seq,
                            result: Ok(job.dirty_page_revs),
                        },
                        Err(e) => {
                            let msg = e.to_string();
                            log::error!(
                                "background save failed for doc {} (save_seq={}): {msg}",
                                job.doc_id,
                                job.save_seq
                            );
                            SaveAck {
                                doc_id: job.doc_id,
                                save_seq: job.save_seq,
                                result: Err(msg),
                            }
                        }
                    };

                    if let Ok(mut state) = bg.mu.lock() {
                        state.acks.push(ack);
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

    // 1. Persist dirty .ink files atomically (includes sync_all).
    for (page_id, strokes) in &job.dirty_inks {
        let ink_bytes = encode_page_ink(strokes)?;
        atomic_write_bytes(
            &pages_dir.join(format!("{}.ink", page_id.as_str_hyphenated())),
            &ink_bytes,
        )?;
    }

    // 2. Persist manifest.json atomically (includes sync_all).
    atomic_write_bytes(&doc_dir.join("manifest.json"), &job.manifest_bytes)?;

    // 3. Only after both .ink and manifest.json are durable on disk, truncate journal
    //    entries with op_seq <= checkpoint_seq, keeping newer operations intact.
    OperationJournal::truncate_up_to(
        &doc_dir.join("history").join("operations.log"),
        job.checkpoint_seq,
    )?;
    Ok(())
}

/// Enqueues a dirty-page document save job onto the background writer thread, coalescing any queued
/// job for the same document without dropping previously queued dirty pages or revisions.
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
            for (pid, rev) in prev.dirty_page_revs {
                job.dirty_page_revs.entry(pid).or_insert(rev);
            }
            job.checkpoint_seq = job.checkpoint_seq.max(prev.checkpoint_seq);
            if job.copy_pdf_from.is_none() {
                job.copy_pdf_from = prev.copy_pdf_from;
            }
        }
        state.jobs.insert(job.doc_id, job);
        shared.cvar.notify_all();
    }
}

/// Drains all completed save acknowledgements produced by the background writer thread.
pub fn drain_save_acks() -> Vec<SaveAck> {
    let Some(shared) = SAVE_WORKER.get() else {
        return Vec::new();
    };
    let Ok(mut state) = shared.mu.lock() else {
        return Vec::new();
    };
    std::mem::take(&mut state.acks)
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

/// Blocks until all pending background saves complete, or `timeout` elapses.
/// Returns `true` if all saves completed, `false` on timeout.
pub fn flush_background_saves_timeout(timeout: Duration) -> bool {
    let Some(shared) = SAVE_WORKER.get() else {
        return true;
    };
    let deadline = Instant::now() + timeout;
    let Ok(mut state) = shared.mu.lock() else {
        return false;
    };
    while !state.jobs.is_empty() || state.in_flight {
        let now = Instant::now();
        if now >= deadline {
            return false;
        }
        let remaining = deadline - now;
        let (next_state, wait_res) = match shared.cvar.wait_timeout(state, remaining) {
            Ok(pair) => pair,
            Err(_) => return false,
        };
        state = next_state;
        if wait_res.timed_out() && (!state.jobs.is_empty() || state.in_flight) {
            return false;
        }
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::history::{DocumentCommand, JournalEntryKind};
    use minote_core::{ColorRgba, StrokeId, ToolKind};
    use minote_engine::{NoteDocument, StrokePoint};

    fn make_stroke(x: f32) -> Stroke {
        Stroke::new(
            StrokeId::new(),
            ToolKind::BallpointPen,
            ColorRgba::BLACK,
            2.0,
            vec![
                StrokePoint {
                    x,
                    y: 5.0,
                    pressure: 0.5,
                    tilt_x: 0.0,
                    tilt_y: 0.0,
                    dt_ms: 0,
                },
                StrokePoint {
                    x: x + 10.0,
                    y: 15.0,
                    pressure: 0.6,
                    tilt_x: 0.0,
                    tilt_y: 0.0,
                    dt_ms: 8,
                },
            ],
        )
    }

    static TEST_ACK_LOCK: Mutex<()> = Mutex::new(());

    #[test]
    fn background_save_io_error_emits_err_ack() {
        let _guard = TEST_ACK_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let tmp_file = std::env::temp_dir().join(format!(
            "minote_save_io_err_{}",
            uuid::Uuid::new_v4().simple()
        ));
        // Creating a regular file where a directory is expected forces create_dir_all to fail.
        fs::write(&tmp_file, b"not-a-directory").unwrap();

        let doc_id = DocId::new();
        let page_id = PageId::new();
        let mut revs = HashMap::new();
        revs.insert(page_id, 7);

        enqueue_background_save(BackgroundDocSaveJob {
            root_dir: tmp_file.clone(),
            doc_id,
            save_seq: 9001,
            checkpoint_seq: 0,
            dirty_page_revs: revs,
            dirty_inks: vec![(page_id, vec![make_stroke(1.0)])],
            manifest_bytes: b"{}".to_vec(),
            copy_pdf_from: None,
        });
        assert!(flush_background_saves_timeout(Duration::from_secs(5)));

        let acks = drain_save_acks();
        let ack = acks
            .into_iter()
            .find(|a| a.doc_id == doc_id && a.save_seq == 9001)
            .expect("expected SaveAck for failing save job");
        assert!(ack.result.is_err(), "expected Err SaveAck on IO failure");

        let _ = fs::remove_file(&tmp_file);
    }

    #[test]
    fn background_save_keeps_journal_entries_newer_than_checkpoint() {
        let _guard = TEST_ACK_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let dir = std::env::temp_dir().join(format!(
            "minote_save_ckpt_{}",
            uuid::Uuid::new_v4().simple()
        ));
        fs::create_dir_all(&dir).unwrap();

        let doc = NoteDocument::new_whiteboard("CheckpointTest".into(), None);
        let doc_id = doc.id;
        let page_id = doc.pages[0].id;
        let doc_dir = dir.join("documents").join(doc_id.as_str_hyphenated());
        let jp = doc_dir.join("history").join("operations.log");

        let s0 = make_stroke(1.0);
        let s1 = make_stroke(20.0);

        let seq_t0 = OperationJournal::append_entry(
            &jp,
            JournalEntryKind::Command(Box::new(DocumentCommand::AddStroke {
                page_index: 0,
                stroke: s0.clone(),
            })),
        )
        .unwrap();
        // T1 occurs after T0 snapshot is taken but before T0 finishes persisting.
        let _seq_t1 = OperationJournal::append_entry(
            &jp,
            JournalEntryKind::Command(Box::new(DocumentCommand::AddStroke {
                page_index: 0,
                stroke: s1.clone(),
            })),
        )
        .unwrap();

        let mut revs = HashMap::new();
        revs.insert(page_id, 1);
        enqueue_background_save(BackgroundDocSaveJob {
            root_dir: dir.clone(),
            doc_id,
            save_seq: 42,
            checkpoint_seq: seq_t0,
            dirty_page_revs: revs,
            dirty_inks: vec![(page_id, vec![s0])],
            manifest_bytes: b"{}".to_vec(),
            copy_pdf_from: None,
        });
        assert!(flush_background_saves_timeout(Duration::from_secs(5)));

        let acks = drain_save_acks();
        let ack = acks
            .into_iter()
            .find(|a| a.doc_id == doc_id && a.save_seq == 42)
            .expect("expected SaveAck for checkpoint job");
        assert!(ack.result.is_ok());

        // Journal must still contain T1 (and NOT T0).
        let mut recovered = NoteDocument::new_whiteboard("CheckpointTest".into(), None);
        let replayed = OperationJournal::replay_if_present(&jp, &mut recovered).unwrap();
        assert_eq!(replayed, 1);
        assert_eq!(recovered.pages[0].strokes.len(), 1);
        assert_eq!(recovered.pages[0].strokes[0].id, s1.id);

        let _ = fs::remove_dir_all(&dir);
    }
}
