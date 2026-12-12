use std::fs;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

use minote_core::{
    ColorRgba, DocId, FolderId, MiNoteError, PageId, PenConfig, Result, ThemeMode,
};
use minote_engine::{
    DocumentKind, DocumentSummary, NoteDocument, Page, PageBackground, ShapeObject, TapeObject,
    TextObject, ImageObject,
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

    pub fn save_document(&self, doc: &NoteDocument) -> Result<()> {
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

        let mut page_manifests = Vec::with_capacity(doc.pages.len());
        for p in &doc.pages {
            let ink_bytes = encode_page_ink(&p.strokes)?;
            atomic_write_bytes(
                &pages_dir.join(format!("{}.ink", p.id.as_str_hyphenated())),
                &ink_bytes,
            )?;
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
        let manifest_bytes = serde_json::to_vec_pretty(&manifest)
            .map_err(|e| MiNoteError::Serde(e.to_string()))?;
        atomic_write_bytes(&doc_dir.join("manifest.json"), &manifest_bytes)?;

        // Clear journal after clean atomic checkpoint
        OperationJournal::clear(&self.journal_path(doc.id))?;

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
        self.db.upsert_document(&summary, &searchable)?;
        Ok(())
    }

    pub fn load_document(&self, id: DocId) -> Result<NoteDocument> {
        let doc_dir = self.doc_dir(id);
        let manifest_raw = fs::read(doc_dir.join("manifest.json"))?;
        let manifest: DocumentManifest =
            serde_json::from_slice(&manifest_raw).map_err(|e| MiNoteError::Serde(e.to_string()))?;

        let pages_dir = doc_dir.join("pages");
        let mut pages = Vec::with_capacity(manifest.pages.len());
        for pm in manifest.pages {
            let ink_path = pages_dir.join(format!("{}.ink", pm.id.as_str_hyphenated()));
            let strokes = if ink_path.exists() {
                decode_page_ink(&fs::read(&ink_path)?)?
            } else {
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
            page.rebuild_spatial_index();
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
        Ok(doc)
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

        let _ = std::fs::remove_dir_all(&dir);
    }
}
