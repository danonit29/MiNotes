use std::collections::{HashMap, HashSet};
use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::time::Duration;

use chrono::Utc;
use serde::{Deserialize, Serialize};

use minote_core::{DocId, FolderId, MiNoteError, PageId, Result};
use minote_engine::{NoteDocument, Page};

use crate::atomic::atomic_write_bytes;
use crate::binary_ink::{decode_page_ink, encode_page_ink};

use super::{DocumentManifest, MiNoteWorkspace, PageManifest};

/// Maximum compressed `.minote` archive file size accepted before streaming decode.
const MAX_ARCHIVE_FILE_BYTES: u64 = if cfg!(target_os = "android") {
    128 * 1024 * 1024
} else {
    256 * 1024 * 1024
};

/// Maximum decompressed JSON payload size allowed during `.minote` import (guards against
/// zstd decompression bombs / OOM). Note that `pdf_bytes: Option<Vec<u8>>` serialized as a
/// JSON byte array expands binary PDFs by roughly 3.6-4x, so desktop allows 512 MiB and
/// Android allows 192 MiB.
const MAX_DECOMPRESSED_BYTES: u64 = if cfg!(target_os = "android") {
    192 * 1024 * 1024
} else {
    512 * 1024 * 1024
};

/// Maximum number of image assets allowed in a single `.minote` archive.
const MAX_IMAGE_ASSETS: usize = 512;

const ALLOWED_IMAGE_EXTS: &[&str] = &["png", "jpg", "jpeg", "webp", "gif", "bmp", "svg", "svgz"];
const BLOCKED_ASSET_NAMES: &[&str] = &["original.pdf", "manifest.json", "operations.log"];
const WINDOWS_RESERVED_DEVICES: &[&str] = &[
    "con", "prn", "aux", "nul", "com1", "com2", "com3", "com4", "com5", "com6", "com7", "com8",
    "com9", "lpt1", "lpt2", "lpt3", "lpt4", "lpt5", "lpt6", "lpt7", "lpt8", "lpt9",
];

struct StagingDirGuard {
    path: PathBuf,
    active: bool,
}

impl StagingDirGuard {
    fn new(path: PathBuf) -> Self {
        Self { path, active: true }
    }

    fn disarm(&mut self) {
        self.active = false;
    }
}

impl Drop for StagingDirGuard {
    fn drop(&mut self) {
        if self.active
            && self.path.exists()
            && let Err(err) = fs::remove_dir_all(&self.path)
        {
            log::warn!(
                "Failed to clean up staging directory {}: {err}",
                self.path.display()
            );
        }
    }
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

/// Validates and normalizes an archive image asset path into `assets/<filename>`.
/// Rejects path traversal, separators inside the filename, drive prefixes, null bytes,
/// control characters, Windows forbidden characters, trailing spaces/dots, hidden files,
/// Windows reserved device names, system files, and non-image extensions.
pub(super) fn sanitize_rel_asset_path(raw: &str) -> Option<(String, PathBuf)> {
    if raw.contains('\0')
        || raw.chars().any(|c| {
            c.is_control() || matches!(c, '<' | '>' | '"' | '|' | '?' | '*')
        })
        || raw.ends_with(' ')
        || raw.ends_with('.')
    {
        return None;
    }
    let trimmed = raw.trim();
    if trimmed.is_empty()
        || trimmed.starts_with('/')
        || trimmed.contains('\\')
        || trimmed.contains(':')
    {
        return None;
    }
    let filename = trimmed.strip_prefix("assets/").unwrap_or(trimmed);
    if filename.is_empty()
        || filename == "."
        || filename == ".."
        || filename.starts_with('.')
        || filename.ends_with(' ')
        || filename.ends_with('.')
        || filename.contains('/')
        || filename.contains('\\')
    {
        return None;
    }
    let lower = filename.to_ascii_lowercase();
    if BLOCKED_ASSET_NAMES.contains(&lower.as_str()) {
        return None;
    }
    let stem = lower.split('.').next().unwrap_or("");
    if WINDOWS_RESERVED_DEVICES.contains(&stem) {
        return None;
    }
    let ext = filename
        .rsplit_once('.')
        .map(|(_, e)| e.to_ascii_lowercase())?;
    if !ALLOWED_IMAGE_EXTS.contains(&ext.as_str()) {
        return None;
    }
    Some((
        format!("assets/{filename}"),
        PathBuf::from("assets").join(filename),
    ))
}

fn rename_dir_with_retry(src: &Path, dst: &Path) -> io::Result<()> {
    const MAX_RETRIES: u32 = 3;
    const RETRY_DELAY: Duration = Duration::from_millis(40);
    let mut attempt = 0;
    loop {
        match fs::rename(src, dst) {
            Ok(()) => return Ok(()),
            Err(err) => {
                let is_transient = err.kind() == io::ErrorKind::PermissionDenied
                    || (cfg!(windows) && matches!(err.raw_os_error(), Some(5) | Some(32)));
                if !is_transient || attempt >= MAX_RETRIES {
                    return Err(err);
                }
                attempt += 1;
                std::thread::sleep(RETRY_DELAY);
            }
        }
    }
}

fn read_archive_payload_bounded(
    archive_path: &Path,
    max_file_bytes: u64,
    max_decompressed_bytes: u64,
) -> Result<Vec<u8>> {
    let file = File::open(archive_path)?;
    let file_len = file.metadata()?.len();
    if file_len > max_file_bytes {
        return Err(MiNoteError::Storage(format!(
            "Archive file size ({file_len} bytes) exceeds maximum allowed ({max_file_bytes} bytes)"
        )));
    }
    let decoder = zstd::stream::read::Decoder::new(file)?;
    let mut raw = Vec::new();
    decoder
        .take(max_decompressed_bytes + 1)
        .read_to_end(&mut raw)?;
    if (raw.len() as u64) > max_decompressed_bytes {
        return Err(MiNoteError::Storage(format!(
            "Decompressed .minote archive exceeds maximum allowed size ({max_decompressed_bytes} bytes)"
        )));
    }
    Ok(raw)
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
        let raw = read_archive_payload_bounded(
            archive_path,
            MAX_ARCHIVE_FILE_BYTES,
            MAX_DECOMPRESSED_BYTES,
        )?;
        let payload: MiNoteArchivePayload =
            serde_json::from_slice(&raw).map_err(|e| MiNoteError::Serde(e.to_string()))?;

        if payload.image_assets.len() > MAX_IMAGE_ASSETS {
            return Err(MiNoteError::Storage(format!(
                "Archive image asset count ({}) exceeds maximum allowed ({MAX_IMAGE_ASSETS})",
                payload.image_assets.len()
            )));
        }

        // Validate and detect normalized key collisions before writing staging files.
        let mut seen_asset_keys = HashSet::with_capacity(payload.image_assets.len());
        let mut validated_assets = Vec::with_capacity(payload.image_assets.len());
        for (rel_path, bytes) in payload.image_assets {
            let Some((normalized_key, rel_buf)) = sanitize_rel_asset_path(&rel_path) else {
                log::warn!("Rejected unsafe image asset path in .minote archive: {rel_path}");
                continue;
            };
            if !seen_asset_keys.insert(normalized_key.to_ascii_lowercase()) {
                return Err(MiNoteError::Storage(format!(
                    "Duplicate normalized image asset key in .minote archive: {normalized_key}"
                )));
            }
            validated_assets.push((rel_buf, bytes));
        }

        // Index page inks strictly by PageId and reject duplicate entries.
        let mut ink_map = HashMap::with_capacity(payload.page_inks.len());
        for (page_id, ink_bytes) in payload.page_inks {
            if ink_map.insert(page_id, ink_bytes).is_some() {
                return Err(MiNoteError::Storage(
                    "Duplicate page ID in .minote archive".to_string(),
                ));
            }
        }

        let mut pages = Vec::with_capacity(payload.manifest.pages.len());
        for pm in payload.manifest.pages {
            let strokes = match ink_map.remove(&pm.id) {
                Some(ink_bytes) => decode_page_ink(&ink_bytes)?,
                None => {
                    log::warn!(
                        "Missing page ink for page {} in .minote archive; defaulting to empty strokes",
                        pm.id.as_str_hyphenated()
                    );
                    Vec::new()
                }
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

        let new_id = DocId::new();
        let doc_dir = self.doc_dir(new_id);
        let staging_dir = doc_dir.with_file_name(format!(
            ".{}.staging-{}",
            new_id.as_str_hyphenated(),
            uuid::Uuid::new_v4().simple()
        ));
        let mut staging_guard = StagingDirGuard::new(staging_dir.clone());
        let staging_pages_dir = staging_dir.join("pages");
        let staging_assets_dir = staging_dir.join("assets");
        fs::create_dir_all(&staging_pages_dir)?;
        fs::create_dir_all(&staging_assets_dir)?;

        let has_pdf_asset = payload.pdf_bytes.is_some();
        let pdf_asset_path = if let Some(bytes) = payload.pdf_bytes {
            atomic_write_bytes(&staging_assets_dir.join("original.pdf"), &bytes)?;
            Some(doc_dir.join("assets").join("original.pdf"))
        } else {
            None
        };

        for (rel_buf, bytes) in validated_assets {
            let dst = staging_dir.join(&rel_buf);
            atomic_write_bytes(&dst, &bytes)?;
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

        for p in &doc.pages {
            let ink_bytes = encode_page_ink(&p.strokes)?;
            atomic_write_bytes(
                &staging_pages_dir.join(format!("{}.ink", p.id.as_str_hyphenated())),
                &ink_bytes,
            )?;
        }
        let manifest_bytes = self.build_manifest_bytes(&doc, has_pdf_asset)?;
        atomic_write_bytes(&staging_dir.join("manifest.json"), &manifest_bytes)?;

        rename_dir_with_retry(&staging_dir, &doc_dir)?;
        staging_guard.disarm();

        self.update_document_db_summary(&doc)?;
        Ok(doc)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use minote_core::{ColorRgba, PaperColor, PaperSize, PaperTemplate, StrokeId, ToolKind};
    use minote_engine::{Stroke, StrokePoint};

    fn make_temp_dir(prefix: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("{prefix}_{}", uuid::Uuid::new_v4().simple()));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn write_zstd_payload(path: &Path, json_bytes: &[u8]) {
        let mut compressed = Vec::new();
        let mut encoder = zstd::stream::write::Encoder::new(&mut compressed, 3).unwrap();
        encoder.write_all(json_bytes).unwrap();
        encoder.finish().unwrap();
        atomic_write_bytes(path, &compressed).unwrap();
    }

    fn make_stroke(x: f32) -> Stroke {
        Stroke::new(
            StrokeId::new(),
            ToolKind::FountainPen,
            ColorRgba::BLACK,
            2.0,
            vec![StrokePoint {
                x,
                y: 10.0,
                pressure: 0.5,
                tilt_x: 0.0,
                tilt_y: 0.0,
                dt_ms: 0,
            }],
        )
    }

    fn make_two_page_payload() -> (MiNoteArchivePayload, PageId, PageId) {
        let mut doc = NoteDocument::new_notebook(
            "ArchiveTest".into(),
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
        doc.pages[0].strokes.push(make_stroke(11.0));
        doc.pages[1].strokes.push(make_stroke(22.0));
        doc.pages[1].strokes.push(make_stroke(33.0));

        let p0_id = doc.pages[0].id;
        let p1_id = doc.pages[1].id;
        let page_manifests = doc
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
        let page_inks = vec![
            (p0_id, encode_page_ink(&doc.pages[0].strokes).unwrap()),
            (p1_id, encode_page_ink(&doc.pages[1].strokes).unwrap()),
        ];
        let payload = MiNoteArchivePayload {
            manifest: DocumentManifest {
                schema_version: 1,
                id: doc.id,
                title: doc.title,
                kind: doc.kind,
                folder_id: doc.folder_id,
                cover_color: doc.cover_color,
                has_pdf_asset: false,
                reading_colors: doc.reading_colors,
                text_body: doc.text_body,
                created_at: doc.created_at,
                modified_at: doc.modified_at,
                pages: page_manifests,
            },
            page_inks,
            pdf_bytes: None,
            image_assets: HashMap::new(),
        };
        (payload, p0_id, p1_id)
    }

    #[test]
    fn zstd_bomb_exceeding_cap_returns_err() {
        let dir = make_temp_dir("minote_archive_bomb");
        let bomb_path = dir.join("bomb.minote");
        let big = vec![b'A'; 1024 * 1024];
        write_zstd_payload(&bomb_path, &big);

        let err = read_archive_payload_bounded(&bomb_path, 1024 * 1024, 64 * 1024);
        assert!(err.is_err());

        let file_cap_err = read_archive_payload_bounded(&bomb_path, 1, 10 * 1024 * 1024);
        assert!(file_cap_err.is_err());

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn import_matches_page_inks_by_page_id_and_rejects_duplicates() {
        let dir = make_temp_dir("minote_archive_page_ids");
        let ws = MiNoteWorkspace::open(dir.clone()).unwrap();

        // Reversed page_inks order must still attach each ink blob to its matching PageId.
        let (mut payload, p0_id, p1_id) = make_two_page_payload();
        payload.page_inks.reverse();
        let reversed_path = dir.join("reversed.minote");
        write_zstd_payload(&reversed_path, &serde_json::to_vec(&payload).unwrap());
        let imported = ws.import_minote_archive(&reversed_path, None).unwrap();
        assert_eq!(imported.pages[0].id, p0_id);
        assert_eq!(imported.pages[0].strokes.len(), 1);
        assert_eq!(imported.pages[0].strokes[0].points[0].x, 11.0);
        assert_eq!(imported.pages[1].id, p1_id);
        assert_eq!(imported.pages[1].strokes.len(), 2);
        assert_eq!(imported.pages[1].strokes[0].points[0].x, 22.0);

        // Duplicate PageId must return Err.
        let (mut dup_payload, dup_p0, _) = make_two_page_payload();
        dup_payload.page_inks[1].0 = dup_p0;
        let dup_path = dir.join("dup.minote");
        write_zstd_payload(&dup_path, &serde_json::to_vec(&dup_payload).unwrap());
        assert!(ws.import_minote_archive(&dup_path, None).is_err());

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn sanitize_blocks_unsafe_paths_and_normalizes_legacy_image() {
        for bad in [
            "history/operations.log",
            "assets/original.pdf",
            "evil.exe",
            "CON.png",
            "con.tar.png",
            "LPT1.jpg",
            "../x.png",
            "assets/../x.png",
            "assets/sub/x.png",
            ".hidden.png",
            "assets/.hidden.png",
            "/abs.png",
            "C:\\evil.png",
            "manifest.json",
            "operations.log",
            "img.png\0.txt",
            "img<.png",
            "img>.png",
            "img\".png",
            "img|.png",
            "img?.png",
            "img*.png",
            "img\n.png",
            "img\r.png",
            "img\x07.png",
            "img.png ",
            "img.png.",
            "assets/img.png ",
            "assets/img.png.",
        ] {
            assert!(
                sanitize_rel_asset_path(bad).is_none(),
                "expected reject for {bad:?}"
            );
        }

        let (key, rel_buf) = sanitize_rel_asset_path("img.png").unwrap();
        assert_eq!(key, "assets/img.png");
        assert_eq!(rel_buf, PathBuf::from("assets").join("img.png"));

        let (key2, rel_buf2) = sanitize_rel_asset_path("assets/photo.JPEG").unwrap();
        assert_eq!(key2, "assets/photo.JPEG");
        assert_eq!(rel_buf2, PathBuf::from("assets").join("photo.JPEG"));
    }

    #[test]
    fn import_rejects_unsafe_assets_and_places_legacy_img_in_assets() {
        let dir = make_temp_dir("minote_archive_assets");
        let ws = MiNoteWorkspace::open(dir.clone()).unwrap();
        let (mut payload, _, _) = make_two_page_payload();
        payload
            .image_assets
            .insert("history/operations.log".into(), b"bad".to_vec());
        payload
            .image_assets
            .insert("assets/original.pdf".into(), b"bad".to_vec());
        payload
            .image_assets
            .insert("evil.exe".into(), b"bad".to_vec());
        payload
            .image_assets
            .insert("CON.png".into(), b"bad".to_vec());
        payload
            .image_assets
            .insert("../x.png".into(), b"bad".to_vec());
        payload
            .image_assets
            .insert("img.png".into(), b"pngdata".to_vec());

        let archive_path = dir.join("assets.minote");
        write_zstd_payload(&archive_path, &serde_json::to_vec(&payload).unwrap());
        let imported = ws.import_minote_archive(&archive_path, None).unwrap();
        let doc_dir = ws.doc_dir(imported.id);

        assert_eq!(
            fs::read(doc_dir.join("assets").join("img.png")).unwrap(),
            b"pngdata"
        );
        assert!(!doc_dir.join("history").join("operations.log").exists());
        assert!(!doc_dir.join("assets").join("original.pdf").exists());
        assert!(!doc_dir.join("assets").join("evil.exe").exists());
        assert!(!doc_dir.join("assets").join("CON.png").exists());
        assert!(!doc_dir.join("..").join("x.png").exists());

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn import_rejects_too_many_image_assets() {
        let dir = make_temp_dir("minote_archive_max_assets");
        let ws = MiNoteWorkspace::open(dir.clone()).unwrap();
        let (mut payload, _, _) = make_two_page_payload();
        for i in 0..=MAX_IMAGE_ASSETS {
            payload
                .image_assets
                .insert(format!("img_{i}.png"), vec![1u8]);
        }

        let archive_path = dir.join("too_many_assets.minote");
        write_zstd_payload(&archive_path, &serde_json::to_vec(&payload).unwrap());
        let err = ws.import_minote_archive(&archive_path, None);
        assert!(err.is_err());

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn import_rejects_normalized_asset_key_collision() {
        let dir = make_temp_dir("minote_archive_collision");
        let ws = MiNoteWorkspace::open(dir.clone()).unwrap();
        let (mut payload, _, _) = make_two_page_payload();
        payload
            .image_assets
            .insert("img.png".into(), b"legacy".to_vec());
        payload
            .image_assets
            .insert("assets/img.png".into(), b"canonical".to_vec());

        let archive_path = dir.join("collision.minote");
        write_zstd_payload(&archive_path, &serde_json::to_vec(&payload).unwrap());
        let err = ws.import_minote_archive(&archive_path, None);
        assert!(err.is_err());

        let _ = fs::remove_dir_all(&dir);
    }
}
