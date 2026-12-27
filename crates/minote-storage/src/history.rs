use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::{OnceLock, mpsc};

use serde::{Deserialize, Serialize};

use minote_core::{MiNoteError, Result, StrokeId};
use minote_engine::{ImageObject, NoteDocument, Page, ShapeObject, Stroke, TapeObject, TextObject};

#[derive(Clone, Debug, Serialize, Deserialize)]
pub enum DocumentCommand {
    AddStroke {
        page_index: usize,
        stroke: Stroke,
    },
    RemoveStroke {
        page_index: usize,
        stroke: Stroke,
    },
    ReplacePageStrokes {
        page_index: usize,
        before: Vec<Stroke>,
        after: Vec<Stroke>,
    },
    AddShape {
        page_index: usize,
        shape: ShapeObject,
    },
    AddText {
        page_index: usize,
        text: TextObject,
    },
    AddImage {
        page_index: usize,
        image: ImageObject,
    },
    AddTape {
        page_index: usize,
        tape: TapeObject,
    },
    RemoveTape {
        page_index: usize,
        tape: TapeObject,
    },
    ToggleTape {
        page_index: usize,
        tape_id: minote_core::ObjectId,
        new_revealed: bool,
    },
    ReplacePageTapes {
        page_index: usize,
        before: Vec<TapeObject>,
        after: Vec<TapeObject>,
    },
    InsertPage {
        page_index: usize,
        page: Page,
    },
    DeletePage {
        page_index: usize,
        page: Page,
    },
    RotatePdfPage {
        page_index: usize,
        old_deg: u16,
        new_deg: u16,
    },
    /// Atomic edit of strokes + shapes + texts + images on one page (lasso move/resize/delete, shape erase).
    ReplacePageContent {
        page_index: usize,
        before_strokes: Vec<Stroke>,
        after_strokes: Vec<Stroke>,
        before_shapes: Vec<ShapeObject>,
        after_shapes: Vec<ShapeObject>,
        before_texts: Vec<TextObject>,
        after_texts: Vec<TextObject>,
        #[serde(default)]
        before_images: Vec<ImageObject>,
        #[serde(default)]
        after_images: Vec<ImageObject>,
    },
    /// Memory-efficient delta edit of strokes + shapes + texts + images + tapes on one page.
    PatchPageContent {
        page_index: usize,
        removed_strokes: Vec<Stroke>,
        added_strokes: Vec<Stroke>,
        removed_shapes: Vec<ShapeObject>,
        added_shapes: Vec<ShapeObject>,
        removed_texts: Vec<TextObject>,
        added_texts: Vec<TextObject>,
        #[serde(default)]
        removed_images: Vec<ImageObject>,
        #[serde(default)]
        added_images: Vec<ImageObject>,
        #[serde(default)]
        removed_tapes: Vec<TapeObject>,
        #[serde(default)]
        added_tapes: Vec<TapeObject>,
    },
}

impl DocumentCommand {
    pub fn apply(&self, doc: &mut NoteDocument) {
        match self {
            Self::AddStroke { page_index, stroke } => {
                if let Some(p) = doc.pages.get_mut(*page_index) {
                    p.strokes.push(stroke.clone());
                    p.spatial_index.insert_stroke(stroke);
                    doc.revisions.bump(*page_index);
                }
            }
            Self::RemoveStroke { page_index, stroke } => {
                if let Some(p) = doc.pages.get_mut(*page_index) {
                    p.strokes.retain(|s| s.id != stroke.id);
                    p.rebuild_spatial_index();
                    doc.revisions.bump(*page_index);
                }
            }
            Self::ReplacePageStrokes {
                page_index, after, ..
            } => {
                if let Some(p) = doc.pages.get_mut(*page_index) {
                    p.strokes = after.clone();
                    p.rebuild_spatial_index();
                    doc.revisions.bump(*page_index);
                }
            }
            Self::AddShape { page_index, shape } => {
                if let Some(p) = doc.pages.get_mut(*page_index) {
                    p.shapes.push(shape.clone());
                    doc.revisions.bump(*page_index);
                }
            }
            Self::AddText { page_index, text } => {
                if let Some(p) = doc.pages.get_mut(*page_index) {
                    p.texts.push(text.clone());
                    doc.revisions.bump(*page_index);
                }
            }
            Self::AddImage { page_index, image } => {
                if let Some(p) = doc.pages.get_mut(*page_index) {
                    p.images.push(image.clone());
                    doc.revisions.bump(*page_index);
                }
            }
            Self::AddTape { page_index, tape } => {
                if let Some(p) = doc.pages.get_mut(*page_index) {
                    p.tapes.push(tape.clone());
                    doc.revisions.bump(*page_index);
                }
            }
            Self::RemoveTape { page_index, tape } => {
                if let Some(p) = doc.pages.get_mut(*page_index) {
                    p.tapes.retain(|t| t.id != tape.id);
                    doc.revisions.bump(*page_index);
                }
            }
            Self::ToggleTape {
                page_index,
                tape_id,
                new_revealed,
            } => {
                if let Some(p) = doc.pages.get_mut(*page_index)
                    && let Some(t) = p.tapes.iter_mut().find(|t| t.id == *tape_id)
                {
                    t.revealed = *new_revealed;
                    doc.revisions.bump(*page_index);
                }
            }
            Self::ReplacePageTapes {
                page_index, after, ..
            } => {
                if let Some(p) = doc.pages.get_mut(*page_index) {
                    p.tapes = after.clone();
                    doc.revisions.bump(*page_index);
                }
            }
            Self::InsertPage { page_index, page } => {
                let idx = (*page_index).min(doc.pages.len());
                doc.pages.insert(idx, page.clone());
                doc.revisions.bump_all();
            }
            Self::DeletePage { page_index, .. } => {
                if doc.pages.len() > 1 && *page_index < doc.pages.len() {
                    doc.pages.remove(*page_index);
                    doc.revisions.bump_all();
                }
            }
            Self::RotatePdfPage {
                page_index, new_deg, ..
            } => {
                if let Some(p) = doc.pages.get_mut(*page_index)
                    && let minote_engine::PageBackground::PdfPage { rotation_deg, .. } = &mut p.background
                {
                    *rotation_deg = *new_deg;
                    doc.revisions.bump(*page_index);
                }
            }
            Self::ReplacePageContent {
                page_index,
                after_strokes,
                after_shapes,
                after_texts,
                after_images,
                ..
            } => {
                if let Some(p) = doc.pages.get_mut(*page_index) {
                    p.strokes = after_strokes.clone();
                    p.shapes = after_shapes.clone();
                    p.texts = after_texts.clone();
                    p.images = after_images.clone();
                    p.rebuild_spatial_index();
                    doc.revisions.bump(*page_index);
                }
            }
            Self::PatchPageContent {
                page_index,
                removed_strokes,
                added_strokes,
                removed_shapes,
                added_shapes,
                removed_texts,
                added_texts,
                removed_images,
                added_images,
                removed_tapes,
                added_tapes,
            } => {
                if let Some(p) = doc.pages.get_mut(*page_index) {
                    if !removed_strokes.is_empty() {
                        p.strokes
                            .retain(|s| !removed_strokes.iter().any(|r| r.id == s.id));
                    }
                    p.strokes.extend(added_strokes.iter().cloned());
                    if !removed_shapes.is_empty() {
                        p.shapes
                            .retain(|sh| !removed_shapes.iter().any(|r| r.id == sh.id));
                    }
                    p.shapes.extend(added_shapes.iter().cloned());
                    if !removed_texts.is_empty() {
                        p.texts
                            .retain(|tx| !removed_texts.iter().any(|r| r.id == tx.id));
                    }
                    p.texts.extend(added_texts.iter().cloned());
                    if !removed_images.is_empty() {
                        p.images
                            .retain(|img| !removed_images.iter().any(|r| r.id == img.id));
                    }
                    p.images.extend(added_images.iter().cloned());
                    if !removed_tapes.is_empty() {
                        p.tapes
                            .retain(|tp| !removed_tapes.iter().any(|r| r.id == tp.id));
                    }
                    p.tapes.extend(added_tapes.iter().cloned());
                    p.rebuild_spatial_index();
                    doc.revisions.bump(*page_index);
                }
            }
        }
    }

    pub fn revert(&self, doc: &mut NoteDocument) {
        match self {
            Self::AddStroke { page_index, stroke } => {
                Self::RemoveStroke {
                    page_index: *page_index,
                    stroke: stroke.clone(),
                }
                .apply(doc);
            }
            Self::RemoveStroke { page_index, stroke } => {
                Self::AddStroke {
                    page_index: *page_index,
                    stroke: stroke.clone(),
                }
                .apply(doc);
            }
            Self::ReplacePageStrokes {
                page_index, before, ..
            } => {
                if let Some(p) = doc.pages.get_mut(*page_index) {
                    p.strokes = before.clone();
                    p.rebuild_spatial_index();
                    doc.revisions.bump(*page_index);
                }
            }
            Self::AddShape { page_index, shape } => {
                if let Some(p) = doc.pages.get_mut(*page_index) {
                    p.shapes.retain(|s| s.id != shape.id);
                    doc.revisions.bump(*page_index);
                }
            }
            Self::AddText { page_index, text } => {
                if let Some(p) = doc.pages.get_mut(*page_index) {
                    p.texts.retain(|t| t.id != text.id);
                    doc.revisions.bump(*page_index);
                }
            }
            Self::AddImage { page_index, image } => {
                if let Some(p) = doc.pages.get_mut(*page_index) {
                    p.images.retain(|img| img.id != image.id);
                    doc.revisions.bump(*page_index);
                }
            }
            Self::AddTape { page_index, tape } => {
                if let Some(p) = doc.pages.get_mut(*page_index) {
                    p.tapes.retain(|t| t.id != tape.id);
                    doc.revisions.bump(*page_index);
                }
            }
            Self::RemoveTape { page_index, tape } => {
                if let Some(p) = doc.pages.get_mut(*page_index) {
                    p.tapes.push(tape.clone());
                    doc.revisions.bump(*page_index);
                }
            }
            Self::ToggleTape {
                page_index,
                tape_id,
                new_revealed,
            } => {
                Self::ToggleTape {
                    page_index: *page_index,
                    tape_id: *tape_id,
                    new_revealed: !*new_revealed,
                }
                .apply(doc);
            }
            Self::ReplacePageTapes {
                page_index, before, ..
            } => {
                if let Some(p) = doc.pages.get_mut(*page_index) {
                    p.tapes = before.clone();
                    doc.revisions.bump(*page_index);
                }
            }
            Self::InsertPage { page_index, .. } => {
                if doc.pages.len() > 1 && *page_index < doc.pages.len() {
                    doc.pages.remove(*page_index);
                    doc.revisions.bump_all();
                }
            }
            Self::DeletePage { page_index, page } => {
                let idx = (*page_index).min(doc.pages.len());
                doc.pages.insert(idx, page.clone());
                doc.revisions.bump_all();
            }
            Self::RotatePdfPage {
                page_index, old_deg, ..
            } => {
                if let Some(p) = doc.pages.get_mut(*page_index)
                    && let minote_engine::PageBackground::PdfPage { rotation_deg, .. } = &mut p.background
                {
                    *rotation_deg = *old_deg;
                    doc.revisions.bump(*page_index);
                }
            }
            Self::ReplacePageContent {
                page_index,
                before_strokes,
                before_shapes,
                before_texts,
                before_images,
                ..
            } => {
                if let Some(p) = doc.pages.get_mut(*page_index) {
                    p.strokes = before_strokes.clone();
                    p.shapes = before_shapes.clone();
                    p.texts = before_texts.clone();
                    p.images = before_images.clone();
                    p.rebuild_spatial_index();
                    doc.revisions.bump(*page_index);
                }
            }
            Self::PatchPageContent {
                page_index,
                removed_strokes,
                added_strokes,
                removed_shapes,
                added_shapes,
                removed_texts,
                added_texts,
                removed_images,
                added_images,
                removed_tapes,
                added_tapes,
            } => {
                if let Some(p) = doc.pages.get_mut(*page_index) {
                    if !added_strokes.is_empty() {
                        p.strokes
                            .retain(|s| !added_strokes.iter().any(|a| a.id == s.id));
                    }
                    p.strokes.extend(removed_strokes.iter().cloned());
                    if !added_shapes.is_empty() {
                        p.shapes
                            .retain(|sh| !added_shapes.iter().any(|a| a.id == sh.id));
                    }
                    p.shapes.extend(removed_shapes.iter().cloned());
                    if !added_texts.is_empty() {
                        p.texts
                            .retain(|tx| !added_texts.iter().any(|a| a.id == tx.id));
                    }
                    p.texts.extend(removed_texts.iter().cloned());
                    if !added_images.is_empty() {
                        p.images
                            .retain(|img| !added_images.iter().any(|a| a.id == img.id));
                    }
                    p.images.extend(removed_images.iter().cloned());
                    if !added_tapes.is_empty() {
                        p.tapes
                            .retain(|tp| !added_tapes.iter().any(|a| a.id == tp.id));
                    }
                    p.tapes.extend(removed_tapes.iter().cloned());
                    p.rebuild_spatial_index();
                    doc.revisions.bump(*page_index);
                }
            }
        }
    }
}

enum JournalJob {
    Append(PathBuf, Box<DocumentCommand>),
    Clear(PathBuf),
    Flush(mpsc::Sender<()>),
}

static JOURNAL_TX: OnceLock<mpsc::Sender<JournalJob>> = OnceLock::new();

fn journal_worker() -> &'static mpsc::Sender<JournalJob> {
    JOURNAL_TX.get_or_init(|| {
        let (tx, rx) = mpsc::channel::<JournalJob>();
        std::thread::Builder::new()
            .name("minote-journal".to_string())
            .spawn(move || {
                while let Ok(job) = rx.recv() {
                    match job {
                        JournalJob::Append(path, cmd) => {
                            let _ = OperationJournal::append_sync(&path, &cmd);
                        }
                        JournalJob::Clear(path) => {
                            if path.exists() {
                                let _ = fs::remove_file(&path);
                            }
                        }
                        JournalJob::Flush(done) => {
                            let _ = done.send(());
                        }
                    }
                }
            })
            .ok();
        tx
    })
}

pub struct OperationJournal;

impl OperationJournal {
    pub fn append(journal_path: &Path, cmd: &DocumentCommand) -> Result<()> {
        let _ = journal_worker().send(JournalJob::Append(
            journal_path.to_path_buf(),
            Box::new(cmd.clone()),
        ));
        Ok(())
    }

    fn append_sync(journal_path: &Path, cmd: &DocumentCommand) -> Result<()> {
        if let Some(parent) = journal_path.parent() {
            fs::create_dir_all(parent)?;
        }
        let line = serde_json::to_string(cmd).map_err(|e| MiNoteError::Serde(e.to_string()))?;
        let mut f = OpenOptions::new().create(true).append(true).open(journal_path)?;
        writeln!(f, "{line}")?;
        f.flush()?;
        Ok(())
    }

    pub fn flush_pending() {
        if let Some(tx) = JOURNAL_TX.get() {
            let (done_tx, done_rx) = mpsc::channel();
            if tx.send(JournalJob::Flush(done_tx)).is_ok() {
                let _ = done_rx.recv();
            }
        }
    }

    pub fn replay_if_present(journal_path: &Path, doc: &mut NoteDocument) -> Result<usize> {
        Self::flush_pending();
        if !journal_path.exists() {
            return Ok(0);
        }
        let raw = fs::read_to_string(journal_path)?;
        let mut replayed = 0;
        for line in raw.lines() {
            let trimmed = line.trim();
            if trimmed.is_empty() {
                continue;
            }
            if let Ok(cmd) = serde_json::from_str::<DocumentCommand>(trimmed) {
                cmd.apply(doc);
                replayed += 1;
            }
        }
        Ok(replayed)
    }

    pub fn clear(journal_path: &Path) -> Result<()> {
        if JOURNAL_TX.get().is_some() {
            let _ = journal_worker().send(JournalJob::Clear(journal_path.to_path_buf()));
            Self::flush_pending();
        } else if journal_path.exists() {
            fs::remove_file(journal_path)?;
        }
        Ok(())
    }
}

#[derive(Default)]
pub struct HistoryManager {
    undo_stack: Vec<DocumentCommand>,
    redo_stack: Vec<DocumentCommand>,
}

impl HistoryManager {
    #[must_use]
    pub fn can_undo(&self) -> bool {
        !self.undo_stack.is_empty()
    }

    #[must_use]
    pub fn can_redo(&self) -> bool {
        !self.redo_stack.is_empty()
    }

    pub fn execute(&mut self, cmd: DocumentCommand, doc: &mut NoteDocument, journal_path: Option<&Path>) {
        cmd.apply(doc);
        if let Some(jp) = journal_path {
            let _ = OperationJournal::append(jp, &cmd);
        }
        self.undo_stack.push(cmd);
        self.redo_stack.clear();
        if self.undo_stack.len() > 256 {
            self.undo_stack.remove(0);
        }
    }

    pub fn undo(&mut self, doc: &mut NoteDocument) -> bool {
        let Some(cmd) = self.undo_stack.pop() else {
            return false;
        };
        cmd.revert(doc);
        self.redo_stack.push(cmd);
        true
    }

    pub fn redo(&mut self, doc: &mut NoteDocument) -> bool {
        let Some(cmd) = self.redo_stack.pop() else {
            return false;
        };
        cmd.apply(doc);
        self.undo_stack.push(cmd);
        true
    }

    pub fn clear(&mut self) {
        self.undo_stack.clear();
        self.redo_stack.clear();
    }
}

#[allow(dead_code)]
fn _keep_stroke_id_used(_: StrokeId) {}
