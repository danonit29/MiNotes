mod archive;
mod save_worker;
mod settings;

#[cfg(test)]
mod tests;

use std::collections::HashSet;
use std::fs;
use std::path::PathBuf;

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

use minote_core::{ColorRgba, DocId, FolderId, MiNoteError, PageId, Result};
use minote_engine::{
    DocumentKind, DocumentSummary, ImageObject, NoteDocument, Page, PageBackground, ShapeObject,
    TapeObject, TextObject,
};
use minote_pdf::ReadingColors;

use crate::atomic::atomic_write_bytes;
use crate::binary_ink::{decode_page_ink, encode_page_ink};
use crate::database::LibraryDb;
use crate::history::OperationJournal;

pub use save_worker::{
    BackgroundDocSaveJob, SaveAck, drain_save_acks, enqueue_background_save,
    flush_background_saves, flush_background_saves_timeout,
};
pub use settings::AppSettings;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub(super) struct PageManifest {
    pub(super) id: PageId,
    pub(super) width_pt: f32,
    pub(super) height_pt: f32,
    pub(super) background: PageBackground,
    pub(super) shapes: Vec<ShapeObject>,
    pub(super) texts: Vec<TextObject>,
    pub(super) images: Vec<ImageObject>,
    pub(super) tapes: Vec<TapeObject>,
    pub(super) bookmarked: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub(super) struct DocumentManifest {
    pub(super) schema_version: u32,
    pub(super) id: DocId,
    pub(super) title: String,
    pub(super) kind: DocumentKind,
    pub(super) folder_id: Option<FolderId>,
    pub(super) cover_color: ColorRgba,
    pub(super) has_pdf_asset: bool,
    pub(super) reading_colors: ReadingColors,
    pub(super) text_body: String,
    pub(super) created_at: DateTime<Utc>,
    pub(super) modified_at: DateTime<Utc>,
    pub(super) pages: Vec<PageManifest>,
}

pub struct MiNoteWorkspace {
    pub root_dir: PathBuf,
    pub db: LibraryDb,
}

impl MiNoteWorkspace {
    pub fn open(root_dir: PathBuf) -> Result<Self> {
        fs::create_dir_all(root_dir.join("documents"))?;
        fs::create_dir_all(root_dir.join("cache"))?;
        fs::create_dir_all(root_dir.join("recovery"))?;
        fs::create_dir_all(root_dir.join("backups"))?;
        let db = LibraryDb::open(&root_dir.join("library.db"))?;
        Ok(Self { root_dir, db })
    }

    #[must_use]
    pub fn doc_dir(&self, id: DocId) -> PathBuf {
        self.root_dir.join("documents").join(id.as_str_hyphenated())
    }

    #[must_use]
    pub fn cover_thumb_path(&self, id: DocId) -> PathBuf {
        self.doc_dir(id).join("cover_thumb_v2.png")
    }

    #[must_use]
    pub fn journal_path(&self, id: DocId) -> PathBuf {
        self.doc_dir(id).join("history").join("operations.log")
    }

    fn build_manifest_bytes(&self, doc: &NoteDocument, has_pdf_asset: bool) -> Result<Vec<u8>> {
        let page_manifests: Vec<PageManifest> = doc
            .pages
            .iter()
            .map(|p| PageManifest {
                id: p.id,
                width_pt: p.width_pt,
                height_pt: p.height_pt,
                background: p.background.clone(),
                shapes: p.shapes.clone(),
                texts: p.texts.clone(),
                images: p.images.clone(),
                tapes: p.tapes.clone(),
                bookmarked: p.bookmarked,
            })
            .collect();
        let manifest = DocumentManifest {
            schema_version: 1,
            id: doc.id,
            title: doc.title.clone(),
            kind: doc.kind,
            folder_id: doc.folder_id,
            cover_color: doc.cover_color,
            has_pdf_asset,
            reading_colors: doc.reading_colors,
            text_body: doc.text_body.clone(),
            created_at: doc.created_at,
            modified_at: doc.modified_at,
            pages: page_manifests,
        };
        serde_json::to_vec_pretty(&manifest).map_err(|e| MiNoteError::Serde(e.to_string()))
    }

    /// Updates SQLite `documents` and `search_index` FTS5 metadata without writing page ink files.
    pub fn update_document_db_summary(&self, doc: &NoteDocument) -> Result<()> {
        let mut searchable = String::new();
        if !doc.text_body.is_empty() {
            searchable.push_str(&doc.text_body);
            searchable.push(' ');
        }
        for p in &doc.pages {
            for t in &p.texts {
                searchable.push_str(&t.text);
                searchable.push(' ');
            }
        }
        let summary = DocumentSummary {
            id: doc.id,
            title: doc.title.clone(),
            kind: doc.kind,
            folder_id: doc.folder_id,
            cover_color: doc.cover_color,
            page_count: doc.pages.len(),
            is_favorite: false,
            is_trashed: false,
            updated_at: doc.modified_at,
        };
        self.db.upsert_document(&summary, &searchable)
    }

    /// Snapshots only the `dirty_page_ids` strokes + manifest metadata for non-blocking background save.
    pub fn prepare_background_save(
        &self,
        doc: &NoteDocument,
        dirty_page_ids: &HashSet<PageId>,
    ) -> Result<BackgroundDocSaveJob> {
        self.prepare_background_save_with_meta(
            doc,
            dirty_page_ids,
            0,
            OperationJournal::current_op_seq(),
        )
    }

    /// Snapshots dirty pages + revision metadata + `checkpoint_seq` for acknowledged background persistence.
    pub fn prepare_background_save_with_meta(
        &self,
        doc: &NoteDocument,
        dirty_page_ids: &HashSet<PageId>,
        save_seq: u64,
        checkpoint_seq: u64,
    ) -> Result<BackgroundDocSaveJob> {
        let target_pdf = self.doc_dir(doc.id).join("assets").join("original.pdf");
        let copy_pdf_from = doc
            .pdf_asset_path
            .as_ref()
            .filter(|p| p.exists() && *p != &target_pdf && !target_pdf.exists())
            .cloned();
        let has_pdf_asset = target_pdf.exists() || copy_pdf_from.is_some();
        let mut dirty_inks = Vec::new();
        let mut dirty_page_revs = std::collections::HashMap::new();
        for (idx, p) in doc.pages.iter().enumerate() {
            if dirty_page_ids.contains(&p.id) {
                dirty_inks.push((p.id, p.strokes.clone()));
                dirty_page_revs.insert(p.id, doc.revisions.tag_for(idx));
            }
        }
        let manifest_bytes = self.build_manifest_bytes(doc, has_pdf_asset)?;
        Ok(BackgroundDocSaveJob {
            root_dir: self.root_dir.clone(),
            doc_id: doc.id,
            save_seq,
            checkpoint_seq,
            dirty_page_revs,
            dirty_inks,
            manifest_bytes,
            copy_pdf_from,
        })
    }

    pub fn save_document(&self, doc: &NoteDocument) -> Result<()> {
        self.save_document_selective(doc, &HashSet::new())
    }

    /// Saves document metadata, database summary, and `.ink` files except pages in `skip_ink_page_ids`
    /// (used to avoid overwriting untouched unhydrated pages on disk).
    pub fn save_document_selective(
        &self,
        doc: &NoteDocument,
        skip_ink_page_ids: &HashSet<PageId>,
    ) -> Result<()> {
        let doc_dir = self.doc_dir(doc.id);
        let pages_dir = doc_dir.join("pages");
        let assets_dir = doc_dir.join("assets");
        fs::create_dir_all(&pages_dir)?;
        fs::create_dir_all(&assets_dir)?;

        let checkpoint_seq = OperationJournal::current_op_seq();
        let target_pdf = assets_dir.join("original.pdf");
        let mut has_pdf_asset = target_pdf.exists();
        if let Some(src_pdf) = &doc.pdf_asset_path
            && src_pdf.exists()
            && src_pdf != &target_pdf
        {
            fs::copy(src_pdf, &target_pdf)?;
            has_pdf_asset = true;
        }

        for p in &doc.pages {
            if skip_ink_page_ids.contains(&p.id) {
                continue;
            }
            let ink_bytes = encode_page_ink(&p.strokes)?;
            atomic_write_bytes(
                &pages_dir.join(format!("{}.ink", p.id.as_str_hyphenated())),
                &ink_bytes,
            )?;
        }

        let manifest_bytes = self.build_manifest_bytes(doc, has_pdf_asset)?;
        atomic_write_bytes(&doc_dir.join("manifest.json"), &manifest_bytes)?;

        // Truncate only journal entries covered by this atomic checkpoint.
        OperationJournal::truncate_up_to(&self.journal_path(doc.id), checkpoint_seq)?;

        self.update_document_db_summary(doc)?;
        Ok(())
    }

    pub fn load_page_ink(
        &self,
        doc_id: DocId,
        page_id: PageId,
    ) -> Result<Vec<minote_engine::Stroke>> {
        let ink_path = self
            .doc_dir(doc_id)
            .join("pages")
            .join(format!("{}.ink", page_id.as_str_hyphenated()));
        match fs::read(&ink_path) {
            Ok(bytes) => decode_page_ink(&bytes),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Vec::new()),
            Err(e) => Err(MiNoteError::Io(e)),
        }
    }

    pub fn load_document(&self, id: DocId) -> Result<NoteDocument> {
        let (doc, _) = self.load_document_with_scope(id, None)?;
        Ok(doc)
    }

    /// Loads document metadata immediately while hydrating `.ink` + R-Tree only for `initial_pages`.
    /// Falls back to full hydration when a crash-recovery journal is present.
    pub fn load_document_lazy(
        &self,
        id: DocId,
        initial_pages: &[usize],
    ) -> Result<(NoteDocument, HashSet<PageId>)> {
        if self.journal_path(id).exists() {
            let (doc, _) = self.load_document_with_scope(id, None)?;
            return Ok((doc, HashSet::new()));
        }
        self.load_document_with_scope(id, Some(initial_pages))
    }

    fn load_document_with_scope(
        &self,
        id: DocId,
        initial_pages: Option<&[usize]>,
    ) -> Result<(NoteDocument, HashSet<PageId>)> {
        let doc_dir = self.doc_dir(id);
        let manifest_raw = fs::read(doc_dir.join("manifest.json"))?;
        let manifest: DocumentManifest =
            serde_json::from_slice(&manifest_raw).map_err(|e| MiNoteError::Serde(e.to_string()))?;

        let pages_dir = doc_dir.join("pages");
        let mut pages = Vec::with_capacity(manifest.pages.len());
        let mut unhydrated_ids = HashSet::new();
        for (idx, pm) in manifest.pages.into_iter().enumerate() {
            let should_load = initial_pages.is_none_or(|list| list.contains(&idx));
            let strokes = if should_load {
                let ink_path = pages_dir.join(format!("{}.ink", pm.id.as_str_hyphenated()));
                match fs::read(&ink_path) {
                    Ok(bytes) => decode_page_ink(&bytes)?,
                    Err(e) if e.kind() == std::io::ErrorKind::NotFound => Vec::new(),
                    Err(e) => return Err(MiNoteError::Io(e)),
                }
            } else {
                unhydrated_ids.insert(pm.id);
                Vec::new()
            };
            let mut page = Page {
                id: pm.id,
                width_pt: pm.width_pt,
                height_pt: pm.height_pt,
                background: pm.background,
                strokes,
                shapes: pm.shapes,
                texts: pm.texts,
                images: pm.images,
                tapes: pm.tapes,
                bookmarked: pm.bookmarked,
                spatial_index: Default::default(),
            };
            if !page.strokes.is_empty() {
                page.rebuild_spatial_index();
            }
            pages.push(page);
        }

        let pdf_path = doc_dir.join("assets").join("original.pdf");
        let pdf_asset_path = (manifest.has_pdf_asset && pdf_path.exists()).then_some(pdf_path);

        let mut doc = NoteDocument {
            id: manifest.id,
            title: manifest.title,
            kind: manifest.kind,
            folder_id: manifest.folder_id,
            cover_color: manifest.cover_color,
            pages,
            pdf_asset_path,
            reading_colors: manifest.reading_colors,
            text_body: manifest.text_body,
            created_at: manifest.created_at,
            modified_at: manifest.modified_at,
            revisions: Default::default(),
        };

        // Crash recovery replay if an uncommitted journal exists
        let replayed = OperationJournal::replay_if_present(&self.journal_path(id), &mut doc)?;
        if replayed > 0 {
            log::info!("Recovered {replayed} pending journal operations for doc {}", doc.id);
        }
        Ok((doc, unhydrated_ids))
    }
}
