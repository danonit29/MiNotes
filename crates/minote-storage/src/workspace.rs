use std::collections::{HashMap, HashSet};
use std::fs;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Condvar, Mutex, OnceLock};

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

use minote_core::{
    ColorRgba, DocId, FolderId, MiNoteError, PageId, PenConfig, Result, ThemeMode,
};
use minote_engine::{
    DocumentKind, DocumentSummary, NoteDocument, Page, PageBackground, ShapeObject, Stroke,
    TapeObject, TextObject, ImageObject,
};
use minote_pdf::ReadingColors;

use crate::atomic::atomic_write_bytes;
use crate::binary_ink::{decode_page_ink, encode_page_ink};
use crate::database::LibraryDb;
use crate::history::OperationJournal;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct AppSettings {
    pub theme: ThemeMode,
    pub pen: PenConfig,
    pub pdf_backend: String,
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            theme: ThemeMode::Dark,
            pen: PenConfig::default(),
            pdf_backend: "Auto".to_string(),
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct PageManifest {
    id: PageId,
    width_pt: f32,
    height_pt: f32,
    background: PageBackground,
    shapes: Vec<ShapeObject>,
    texts: Vec<TextObject>,
    images: Vec<ImageObject>,
    tapes: Vec<TapeObject>,
    bookmarked: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct DocumentManifest {
    schema_version: u32,
    id: DocId,
    title: String,
    kind: DocumentKind,
    folder_id: Option<FolderId>,
    cover_color: ColorRgba,
    has_pdf_asset: bool,
    reading_colors: ReadingColors,
    text_body: String,
    created_at: DateTime<Utc>,
    modified_at: DateTime<Utc>,
    pages: Vec<PageManifest>,
}

/// Zstd-packaged `.minote` portable document archive for Windows <-> Android sync.
#[derive(Clone, Debug, Serialize, Deserialize)]
struct MiNoteArchivePayload {
    manifest: DocumentManifest,
    page_inks: Vec<(PageId, Vec<u8>)>,
    pdf_bytes: Option<Vec<u8>>,
    #[serde(default)]
    image_assets: HashMap<String, Vec<u8>>,
}

fn sanitize_rel_asset_path(raw: &str) -> Option<(String, PathBuf)> {
    let normalized = raw.trim().replace('\\', "/");
    if normalized.is_empty() || normalized.starts_with('/') || normalized.contains(':') {
        return None;
    }
    let mut rel_buf = PathBuf::new();
    let mut parts = Vec::new();
    for seg in normalized.split('/') {
        if seg.is_empty() || seg == "." || seg == ".." {
            return None;
        }
        rel_buf.push(seg);
        parts.push(seg);
    }
    if parts.is_empty() {
        return None;
    }
    Some((parts.join("/"), rel_buf))
}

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
    pub fn settings_path(&self) -> PathBuf {
        self.root_dir.join("settings.toml")
    }

    pub fn load_settings(&self) -> AppSettings {
        let path = self.settings_path();
        if let Ok(raw) = fs::read_to_string(&path)
            && let Ok(parsed) = toml::from_str::<AppSettings>(&raw)
        {
            return parsed;
        }
        AppSettings::default()
    }

    pub fn save_settings(&self, settings: &AppSettings) -> Result<()> {
        let toml_str = toml::to_string_pretty(settings)
            .map_err(|e| MiNoteError::Serde(e.to_string()))?;
        atomic_write_bytes(&self.settings_path(), toml_str.as_bytes())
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
        let target_pdf = self.doc_dir(doc.id).join("assets").join("original.pdf");
        let copy_pdf_from = doc
            .pdf_asset_path
            .as_ref()
            .filter(|p| p.exists() && *p != &target_pdf && !target_pdf.exists())
            .cloned();
        let has_pdf_asset = target_pdf.exists() || copy_pdf_from.is_some();
        let dirty_inks = doc
            .pages
            .iter()
            .filter(|p| dirty_page_ids.contains(&p.id))
            .map(|p| (p.id, p.strokes.clone()))
            .collect();
        let manifest_bytes = self.build_manifest_bytes(doc, has_pdf_asset)?;
        Ok(BackgroundDocSaveJob {
            root_dir: self.root_dir.clone(),
            doc_id: doc.id,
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

        // Clear journal after clean atomic checkpoint
        OperationJournal::clear(&self.journal_path(doc.id))?;

        self.update_document_db_summary(doc)?;
        Ok(())
    }

    pub fn load_page_ink(&self, doc_id: DocId, page_id: PageId) -> Result<Vec<minote_engine::Stroke>> {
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

    pub fn export_minote_archive(&self, doc: &NoteDocument, output_path: &Path) -> Result<()> {
        let mut page_manifests = Vec::with_capacity(doc.pages.len());
        let mut page_inks = Vec::with_capacity(doc.pages.len());
        for p in &doc.pages {
            page_inks.push((p.id, encode_page_ink(&p.strokes)?));
            page_manifests.push(PageManifest {
                id: p.id,
                width_pt: p.width_pt,
                height_pt: p.height_pt,
                background: p.background.clone(),
                shapes: p.shapes.clone(),
                texts: p.texts.clone(),
                images: p.images.clone(),
                tapes: p.tapes.clone(),
                bookmarked: p.bookmarked,
            });
        }
        let pdf_bytes = if let Some(p) = &doc.pdf_asset_path
            && p.exists()
        {
            Some(fs::read(p)?)
        } else {
            None
        };
        let doc_dir = self.doc_dir(doc.id);
        let mut image_assets = HashMap::new();
        for p in &doc.pages {
            for img in &p.images {
                let Some((key, rel_buf)) = sanitize_rel_asset_path(&img.asset_rel_path) else {
                    continue;
                };
                if image_assets.contains_key(&key) {
                    continue;
                }
                let candidate = doc_dir.join(&rel_buf);
                let src_path = if candidate.exists() {
                    candidate
                } else {
                    doc_dir.join("assets").join(&rel_buf)
                };
                if src_path.is_file()
                    && let Ok(bytes) = fs::read(&src_path)
                {
                    image_assets.insert(key, bytes);
                }
            }
        }
        let payload = MiNoteArchivePayload {
            manifest: DocumentManifest {
                schema_version: 1,
                id: doc.id,
                title: doc.title.clone(),
                kind: doc.kind,
                folder_id: doc.folder_id,
                cover_color: doc.cover_color,
                has_pdf_asset: pdf_bytes.is_some(),
                reading_colors: doc.reading_colors,
                text_body: doc.text_body.clone(),
                created_at: doc.created_at,
                modified_at: doc.modified_at,
                pages: page_manifests,
            },
            page_inks,
            pdf_bytes,
            image_assets,
        };
        let json_bytes = serde_json::to_vec(&payload).map_err(|e| MiNoteError::Serde(e.to_string()))?;
        let mut compressed = Vec::new();
        let mut encoder = zstd::stream::write::Encoder::new(&mut compressed, 3)?;
        encoder.write_all(&json_bytes)?;
        encoder.finish()?;
        atomic_write_bytes(output_path, &compressed)
    }

    pub fn import_minote_archive(&self, archive_path: &Path, folder_id: Option<FolderId>) -> Result<NoteDocument> {
        let compressed = fs::read(archive_path)?;
        let mut decoder = zstd::stream::read::Decoder::new(compressed.as_slice())?;
        let mut raw = Vec::new();
        decoder.read_to_end(&mut raw)?;
        let payload: MiNoteArchivePayload =
            serde_json::from_slice(&raw).map_err(|e| MiNoteError::Serde(e.to_string()))?;

        let new_id = DocId::new();
        let doc_dir = self.doc_dir(new_id);
        let assets_dir = doc_dir.join("assets");
        fs::create_dir_all(&assets_dir)?;
        let pdf_asset_path = if let Some(bytes) = payload.pdf_bytes {
            let dst = assets_dir.join("original.pdf");
            atomic_write_bytes(&dst, &bytes)?;
            Some(dst)
        } else {
            None
        };
        for (rel_path, bytes) in payload.image_assets {
            let Some((_, rel_buf)) = sanitize_rel_asset_path(&rel_path) else {
                continue;
            };
            let dst = doc_dir.join(rel_buf);
            if let Some(parent) = dst.parent() {
                fs::create_dir_all(parent)?;
            }
            atomic_write_bytes(&dst, &bytes)?;
        }

        let mut pages = Vec::new();
        for (pm, (_, ink_bytes)) in payload.manifest.pages.into_iter().zip(payload.page_inks) {
            let strokes = decode_page_ink(&ink_bytes)?;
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
            page.rebuild_spatial_index();
            pages.push(page);
        }

        let doc = NoteDocument {
            id: new_id,
            title: payload.manifest.title,
            kind: payload.manifest.kind,
            folder_id: folder_id.or(payload.manifest.folder_id),
            cover_color: payload.manifest.cover_color,
            pages,
            pdf_asset_path,
            reading_colors: payload.manifest.reading_colors,
            text_body: payload.manifest.text_body,
            created_at: payload.manifest.created_at,
            modified_at: Utc::now(),
            revisions: Default::default(),
        };
        self.save_document(&doc)?;
        Ok(doc)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use minote_core::{ColorRgba, PaperColor, PaperSize, PaperTemplate, StrokeId, ToolKind};
    use minote_engine::{Stroke, StrokePoint};

    #[test]
    fn workspace_roundtrip_sqlite_journal_and_minote_archive() {
        let dir = std::env::temp_dir().join(format!("minote_storage_test_{}", uuid::Uuid::new_v4().simple()));
        let ws = MiNoteWorkspace::open(dir.clone()).unwrap();
        let mut doc = NoteDocument::new_notebook(
            "Test Notebook".into(),
            PaperSize::A4Portrait,
            PaperTemplate::Grid,
            PaperColor::PureWhite,
            ColorRgba::CRIMSON,
            None,
        );
        doc.pages[0].strokes.push(Stroke::new(
            StrokeId::new(),
            ToolKind::FountainPen,
            ColorRgba::BLUE,
            2.5,
            vec![
                StrokePoint { x: 10.0, y: 20.0, pressure: 0.6, tilt_x: 0.0, tilt_y: 0.0, dt_ms: 0 },
                StrokePoint { x: 40.0, y: 50.0, pressure: 0.8, tilt_x: 0.1, tilt_y: 0.0, dt_ms: 8 },
            ],
        ));
        ws.save_document(&doc).unwrap();

        let loaded = ws.load_document(doc.id).unwrap();
        assert_eq!(loaded.title, "Test Notebook");
        assert_eq!(loaded.pages[0].strokes.len(), 1);

        let docs = ws.db.list_documents(minote_engine::LibraryFilter::AllDocuments, "Test").unwrap();
        assert_eq!(docs.len(), 1);

        let archive = dir.join("export.minote");
        ws.export_minote_archive(&loaded, &archive).unwrap();
        let imported = ws.import_minote_archive(&archive, None).unwrap();
        assert_eq!(imported.pages[0].strokes.len(), 1);

        // Verify .minote archive preserves embedded SVG image assets and rejects path traversal.
        assert!(sanitize_rel_asset_path("../escape.svg").is_none());
        let img_rel = "assets/sticker.svg".to_string();
        let src_asset = ws.doc_dir(doc.id).join("assets").join("sticker.svg");
        std::fs::create_dir_all(src_asset.parent().unwrap()).unwrap();
        std::fs::write(&src_asset, b"<svg xmlns='http://www.w3.org/2000/svg'/>").unwrap();
        let mut doc_with_img = ws.load_document(doc.id).unwrap();
        doc_with_img.pages[0].images.push(ImageObject {
            id: minote_core::ObjectId::new(),
            rect_pt: [10.0, 20.0, 110.0, 120.0],
            asset_rel_path: img_rel.clone(),
            crop_uv: [0.0, 0.0, 1.0, 1.0],
            rotation_rad: 0.0,
        });
        ws.save_document(&doc_with_img).unwrap();
        let archive_img = dir.join("export_img.minote");
        ws.export_minote_archive(&doc_with_img, &archive_img).unwrap();
        let imported_img = ws.import_minote_archive(&archive_img, None).unwrap();
        assert_eq!(imported_img.pages[0].images.len(), 1);
        assert!(ws.doc_dir(imported_img.id).join(&img_rel).is_file());

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn background_dirty_page_save_roundtrip_and_coalesce() {
        let dir = std::env::temp_dir()
            .join(format!("minote_bg_save_test_{}", uuid::Uuid::new_v4().simple()));
        let ws = MiNoteWorkspace::open(dir.clone()).unwrap();
        let mut doc = NoteDocument::new_notebook(
            "MultiPage".into(),
            PaperSize::A4Portrait,
            PaperTemplate::Blank,
            PaperColor::PureWhite,
            ColorRgba::BLACK,
            None,
        );
        doc.pages.push(Page::new_paper(
            PaperSize::A4Portrait,
            PaperTemplate::Blank,
            PaperColor::PureWhite,
        ));
        doc.pages.push(Page::new_paper(
            PaperSize::A4Portrait,
            PaperTemplate::Blank,
            PaperColor::PureWhite,
        ));
        ws.save_document(&doc).unwrap();

        let p2_id = doc.pages[1].id;
        doc.pages[1].strokes.push(Stroke::new(
            StrokeId::new(),
            ToolKind::BallpointPen,
            ColorRgba::CRIMSON,
            2.0,
            vec![
                StrokePoint { x: 5.0, y: 5.0, pressure: 0.5, tilt_x: 0.0, tilt_y: 0.0, dt_ms: 0 },
                StrokePoint { x: 25.0, y: 25.0, pressure: 0.7, tilt_x: 0.0, tilt_y: 0.0, dt_ms: 10 },
            ],
        ));
        doc.modified_at = Utc::now();

        let dirty = HashSet::from([p2_id]);
        let job = ws.prepare_background_save(&doc, &dirty).unwrap();
        assert_eq!(job.dirty_inks.len(), 1);
        assert_eq!(job.dirty_inks[0].0, p2_id);
        enqueue_background_save(job);
        ws.update_document_db_summary(&doc).unwrap();
        flush_background_saves();

        let reloaded = ws.load_document(doc.id).unwrap();
        assert_eq!(reloaded.pages.len(), 3);
        assert_eq!(reloaded.pages[0].strokes.len(), 0);
        assert_eq!(reloaded.pages[1].strokes.len(), 1);
        assert_eq!(reloaded.pages[2].strokes.len(), 0);

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn lazy_document_load_preserves_unhydrated_ink_on_selective_save() {
        let dir = std::env::temp_dir()
            .join(format!("minote_lazy_test_{}", uuid::Uuid::new_v4().simple()));
        let ws = MiNoteWorkspace::open(dir.clone()).unwrap();
        let mut doc = NoteDocument::new_notebook(
            "LazyBook".into(),
            PaperSize::A4Portrait,
            PaperTemplate::Blank,
            PaperColor::PureWhite,
            ColorRgba::BLACK,
            None,
        );
        for _ in 0..3 {
            doc.pages.push(Page::new_paper(
                PaperSize::A4Portrait,
                PaperTemplate::Blank,
                PaperColor::PureWhite,
            ));
        }
        let sample_stroke = Stroke::new(
            StrokeId::new(),
            ToolKind::BallpointPen,
            ColorRgba::CRIMSON,
            2.0,
            vec![
                StrokePoint { x: 10.0, y: 10.0, pressure: 0.6, tilt_x: 0.0, tilt_y: 0.0, dt_ms: 0 },
                StrokePoint { x: 30.0, y: 30.0, pressure: 0.8, tilt_x: 0.0, tilt_y: 0.0, dt_ms: 8 },
            ],
        );
        doc.pages[3].strokes.push(sample_stroke);
        ws.save_document(&doc).unwrap();

        let (mut lazy_doc, unhydrated) = ws.load_document_lazy(doc.id, &[0, 1]).unwrap();
        assert!(unhydrated.contains(&doc.pages[3].id));
        assert_eq!(lazy_doc.pages[3].strokes.len(), 0);

        lazy_doc.title = "LazyBook Renamed".into();
        ws.save_document_selective(&lazy_doc, &unhydrated).unwrap();

        let full_reload = ws.load_document(doc.id).unwrap();
        assert_eq!(full_reload.title, "LazyBook Renamed");
        assert_eq!(full_reload.pages[3].strokes.len(), 1);

        let _ = std::fs::remove_dir_all(&dir);
    }
}
