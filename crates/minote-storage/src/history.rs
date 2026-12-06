use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::Path;

use serde::{Deserialize, Serialize};

use minote_core::{MiNoteError, Result, StrokeId};
use minote_engine::{
    NoteDocument, Page, ShapeObject, Stroke, TapeObject, TextObject,
};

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
    AddTape {
        page_index: usize,
        tape: TapeObject,
    },
    ToggleTape {
        page_index: usize,
        tape_id: minote_core::ObjectId,
        new_revealed: bool,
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
}

impl DocumentCommand {
    pub fn apply(&self, doc: &mut NoteDocument) {
        match self {
            Self::AddStroke { page_index, stroke } => {
                if let Some(p) = doc.pages.get_mut(*page_index) {
                    p.strokes.push(stroke.clone());
                    p.rebuild_spatial_index();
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
            Self::AddTape { page_index, tape } => {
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
                if let Some(p) = doc.pages.get_mut(*page_index)
                    && let Some(t) = p.tapes.iter_mut().find(|t| t.id == *tape_id)
                {
                    t.revealed = *new_revealed;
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
                page_index,
                new_deg,
                ..
            } => {
                if let Some(p) = doc.pages.get_mut(*page_index)
                    && let minote_engine::PageBackground::PdfPage { rotation_deg, .. } =
                        &mut p.background
                {
                    *rotation_deg = *new_deg;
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
            Self::AddTape { page_index, tape } => {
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
                Self::ToggleTape {
                    page_index: *page_index,
                    tape_id: *tape_id,
                    new_revealed: !*new_revealed,
                }
                .apply(doc);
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
                page_index,
                old_deg,
                ..
            } => {
                if let Some(p) = doc.pages.get_mut(*page_index)
                    && let minote_engine::PageBackground::PdfPage { rotation_deg, .. } =
                        &mut p.background
                {
                    *rotation_deg = *old_deg;
                    doc.revisions.bump(*page_index);
                }
            }
        }
    }
}

pub struct OperationJournal;

impl OperationJournal {
    pub fn append(journal_path: &Path, cmd: &DocumentCommand) -> Result<()> {
        if let Some(parent) = journal_path.parent() {
            fs::create_dir_all(parent)?;
        }
        let line = serde_json::to_string(cmd).map_err(|e| MiNoteError::Serde(e.to_string()))?;
        let mut f = OpenOptions::new()
            .create(true)
            .append(true)
            .open(journal_path)?;
        writeln!(f, "{line}")?;
        f.flush()?;
        Ok(())
    }

    pub fn replay_if_present(journal_path: &Path, doc: &mut NoteDocument) -> Result<usize> {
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
        if journal_path.exists() {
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

    pub fn execute(
        &mut self,
        cmd: DocumentCommand,
        doc: &mut NoteDocument,
        journal_path: Option<&Path>,
    ) {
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
