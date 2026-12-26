use std::collections::HashMap;
use std::fs;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

use chrono::Utc;
use serde::{Deserialize, Serialize};

use minote_core::{DocId, FolderId, MiNoteError, PageId, Result};
use minote_engine::{NoteDocument, Page};

use crate::atomic::atomic_write_bytes;
use crate::binary_ink::{decode_page_ink, encode_page_ink};

use super::{DocumentManifest, MiNoteWorkspace, PageManifest};

/// Zstd-packaged `.minote` portable document archive for Windows <-> Android sync.
#[derive(Clone, Debug, Serialize, Deserialize)]
struct MiNoteArchivePayload {
    manifest: DocumentManifest,
    page_inks: Vec<(PageId, Vec<u8>)>,
    pdf_bytes: Option<Vec<u8>>,
    #[serde(default)]
    image_assets: HashMap<String, Vec<u8>>,
}

pub(super) fn sanitize_rel_asset_path(raw: &str) -> Option<(String, PathBuf)> {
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

impl MiNoteWorkspace {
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
        let json_bytes =
            serde_json::to_vec(&payload).map_err(|e| MiNoteError::Serde(e.to_string()))?;
        let mut compressed = Vec::new();
        let mut encoder = zstd::stream::write::Encoder::new(&mut compressed, 3)?;
        encoder.write_all(&json_bytes)?;
        encoder.finish()?;
        atomic_write_bytes(output_path, &compressed)
    }

    pub fn import_minote_archive(
        &self,
        archive_path: &Path,
        folder_id: Option<FolderId>,
    ) -> Result<NoteDocument> {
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
