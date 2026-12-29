use std::path::Path;

use chrono::{DateTime, Utc};
use rusqlite::{Connection, OptionalExtension, params};

use minote_core::{ColorRgba, DocId, FolderId, MiNoteError, Result};
use minote_engine::{DocumentKind, DocumentSummary, FolderItem, LibraryFilter};

#[derive(Clone, Copy, Debug)]
pub struct ReadingPosition {
    pub page_index: usize,
    pub zoom: f32,
    pub scroll_y: f32,
}

pub struct LibraryDb {
    conn: Connection,
}

impl LibraryDb {
    pub fn open(db_path: &Path) -> Result<Self> {
        if let Some(parent) = db_path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let conn = Connection::open(db_path).map_err(|e| MiNoteError::Storage(e.to_string()))?;
        conn.execute_batch(
            "PRAGMA journal_mode = WAL;
             PRAGMA synchronous = NORMAL;
             PRAGMA foreign_keys = ON;
             PRAGMA wal_autocheckpoint = 500;",
        )
        .map_err(|e| MiNoteError::Storage(e.to_string()))?;
        let db = Self { conn };
        db.migrate()?;
        Ok(db)
    }

    pub fn checkpoint_wal(&self) -> Result<()> {
        self.conn
            .execute_batch("PRAGMA wal_checkpoint(TRUNCATE);")
            .map_err(|e| MiNoteError::Storage(e.to_string()))?;
        Ok(())
    }

    fn migrate(&self) -> Result<()> {
        self.conn
            .execute_batch(
                "CREATE TABLE IF NOT EXISTS schema_migrations (
                    version INTEGER PRIMARY KEY,
                    applied_at TEXT NOT NULL
                );
                CREATE TABLE IF NOT EXISTS folders (
                    id TEXT PRIMARY KEY,
                    name TEXT NOT NULL,
                    parent_id TEXT,
                    created_at TEXT NOT NULL
                );
                CREATE TABLE IF NOT EXISTS documents (
                    id TEXT PRIMARY KEY,
                    title TEXT NOT NULL,
                    kind TEXT NOT NULL,
                    folder_id TEXT,
                    cover_r INTEGER NOT NULL,
                    cover_g INTEGER NOT NULL,
                    cover_b INTEGER NOT NULL,
                    page_count INTEGER NOT NULL,
                    created_at TEXT NOT NULL,
                    updated_at TEXT NOT NULL
                );
                CREATE TABLE IF NOT EXISTS favorites (
                    doc_id TEXT PRIMARY KEY
                );
                CREATE TABLE IF NOT EXISTS recent_documents (
                    doc_id TEXT PRIMARY KEY,
                    opened_at TEXT NOT NULL
                );
                CREATE TABLE IF NOT EXISTS trash (
                    doc_id TEXT PRIMARY KEY,
                    trashed_at TEXT NOT NULL
                );
                CREATE TABLE IF NOT EXISTS document_metadata (
                    doc_id TEXT NOT NULL,
                    key TEXT NOT NULL,
                    value TEXT NOT NULL,
                    PRIMARY KEY (doc_id, key)
                );
                CREATE TABLE IF NOT EXISTS reading_positions (
                    doc_id TEXT PRIMARY KEY,
                    page_index INTEGER NOT NULL,
                    zoom REAL NOT NULL,
                    scroll_y REAL NOT NULL
                );
                CREATE TABLE IF NOT EXISTS assets (
                    id TEXT PRIMARY KEY,
                    doc_id TEXT NOT NULL,
                    rel_path TEXT NOT NULL,
                    mime_type TEXT NOT NULL
                );
                CREATE VIRTUAL TABLE IF NOT EXISTS search_index USING fts5(
                    doc_id UNINDEXED,
                    title,
                    content
                );",
            )
            .map_err(|e| MiNoteError::Storage(e.to_string()))?;

        let existing: Option<i64> = self
            .conn
            .query_row("SELECT version FROM schema_migrations WHERE version = 1", [], |r| r.get(0))
            .optional()
            .map_err(|e| MiNoteError::Storage(e.to_string()))?;
        if existing.is_none() {
            self.conn
                .execute(
                    "INSERT INTO schema_migrations (version, applied_at) VALUES (1, ?1)",
                    params![Utc::now().to_rfc3339()],
                )
                .map_err(|e| MiNoteError::Storage(e.to_string()))?;
        }
        // Idempotent migration for per-folder custom colors and favorite flag
        for col in [
            "ALTER TABLE folders ADD COLUMN color_r INTEGER NOT NULL DEFAULT 245",
            "ALTER TABLE folders ADD COLUMN color_g INTEGER NOT NULL DEFAULT 194",
            "ALTER TABLE folders ADD COLUMN color_b INTEGER NOT NULL DEFAULT 66",
            "ALTER TABLE folders ADD COLUMN is_favorite INTEGER NOT NULL DEFAULT 0",
        ] {
            let _ = self.conn.execute(col, []);
        }
        Ok(())
    }

    pub fn upsert_folder(&self, folder: &FolderItem) -> Result<()> {
        self.conn
            .execute(
                "INSERT INTO folders (id, name, parent_id, color_r, color_g, color_b, is_favorite, created_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)
                 ON CONFLICT(id) DO UPDATE SET
                    name = excluded.name,
                    parent_id = excluded.parent_id,
                    color_r = excluded.color_r,
                    color_g = excluded.color_g,
                    color_b = excluded.color_b,
                    is_favorite = excluded.is_favorite",
                params![
                    folder.id.as_str_hyphenated(),
                    folder.name,
                    folder.parent_id.map(|p| p.as_str_hyphenated()),
                    i64::from(folder.color.r),
                    i64::from(folder.color.g),
                    i64::from(folder.color.b),
                    i64::from(folder.is_favorite),
                    Utc::now().to_rfc3339(),
                ],
            )
            .map_err(|e| MiNoteError::Storage(e.to_string()))?;
        Ok(())
    }

    pub fn set_folder_color(&self, folder_id: FolderId, color: ColorRgba) -> Result<()> {
        self.conn
            .execute(
                "UPDATE folders SET color_r = ?2, color_g = ?3, color_b = ?4 WHERE id = ?1",
                params![
                    folder_id.as_str_hyphenated(),
                    i64::from(color.r),
                    i64::from(color.g),
                    i64::from(color.b),
                ],
            )
            .map_err(|e| MiNoteError::Storage(e.to_string()))?;
        Ok(())
    }

    pub fn set_folder_favorite(&self, folder_id: FolderId, fav: bool) -> Result<()> {
        self.conn
            .execute(
                "UPDATE folders SET is_favorite = ?2 WHERE id = ?1",
                params![folder_id.as_str_hyphenated(), i64::from(fav)],
            )
            .map_err(|e| MiNoteError::Storage(e.to_string()))?;
        Ok(())
    }

    pub fn rename_folder(&self, folder_id: FolderId, new_name: &str) -> Result<()> {
        self.conn
            .execute(
                "UPDATE folders SET name = ?2 WHERE id = ?1",
                params![folder_id.as_str_hyphenated(), new_name],
            )
            .map_err(|e| MiNoteError::Storage(e.to_string()))?;
        Ok(())
    }

    pub fn delete_folder(&self, folder_id: FolderId) -> Result<()> {
        let id = folder_id.as_str_hyphenated();
        let tx = self
            .conn
            .unchecked_transaction()
            .map_err(|e| MiNoteError::Storage(e.to_string()))?;
        tx.execute("UPDATE documents SET folder_id = NULL WHERE folder_id = ?1", params![id])
            .map_err(|e| MiNoteError::Storage(e.to_string()))?;
        tx.execute("DELETE FROM folders WHERE id = ?1", params![id])
            .map_err(|e| MiNoteError::Storage(e.to_string()))?;
        tx.commit().map_err(|e| MiNoteError::Storage(e.to_string()))?;
        Ok(())
    }

    pub fn list_folders(&self) -> Result<Vec<FolderItem>> {
        let mut stmt = self
            .conn
            .prepare(
                "SELECT f.id, f.name, f.parent_id, f.color_r, f.color_g, f.color_b, f.is_favorite,
                    (SELECT COUNT(*) FROM documents d LEFT JOIN trash t ON d.id = t.doc_id
                     WHERE d.folder_id = f.id AND t.doc_id IS NULL) as cnt
                 FROM folders f ORDER BY f.name ASC",
            )
            .map_err(|e| MiNoteError::Storage(e.to_string()))?;

        let rows = stmt
            .query_map([], |row| {
                let id_str: String = row.get(0)?;
                let name: String = row.get(1)?;
                let parent_str: Option<String> = row.get(2)?;
                let r: i64 = row.get(3)?;
                let g: i64 = row.get(4)?;
                let b: i64 = row.get(5)?;
                let is_fav: i64 = row.get(6)?;
                let cnt: i64 = row.get(7)?;
                let id = uuid::Uuid::parse_str(&id_str)
                    .map(FolderId::from_uuid)
                    .unwrap_or_default();
                let parent_id = parent_str
                    .and_then(|s| uuid::Uuid::parse_str(&s).ok())
                    .map(FolderId::from_uuid);
                Ok(FolderItem {
                    id,
                    name,
                    parent_id,
                    item_count: cnt.max(0) as usize,
                    color: ColorRgba::rgb(
                        r.clamp(0, 255) as u8,
                        g.clamp(0, 255) as u8,
                        b.clamp(0, 255) as u8,
                    ),
                    is_favorite: is_fav != 0,
                })
            })
            .map_err(|e| MiNoteError::Storage(e.to_string()))?;

        let mut out = Vec::new();
        for r in rows {
            out.push(r.map_err(|e| MiNoteError::Storage(e.to_string()))?);
        }
        Ok(out)
    }

    pub fn upsert_document(&self, summary: &DocumentSummary, searchable_text: &str) -> Result<()> {
        let kind_str = kind_to_str(summary.kind);
        let doc_id_str = summary.id.as_str_hyphenated();
        let tx = self
            .conn
            .unchecked_transaction()
            .map_err(|e| MiNoteError::Storage(e.to_string()))?;
        tx.execute(
            "INSERT INTO documents (id, title, kind, folder_id, cover_r, cover_g, cover_b, page_count, created_at, updated_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)
                 ON CONFLICT(id) DO UPDATE SET
                    title = excluded.title,
                    kind = excluded.kind,
                    folder_id = excluded.folder_id,
                    cover_r = excluded.cover_r,
                    cover_g = excluded.cover_g,
                    cover_b = excluded.cover_b,
                    page_count = excluded.page_count,
                    updated_at = excluded.updated_at",
            params![
                doc_id_str,
                summary.title,
                kind_str,
                summary.folder_id.map(|f| f.as_str_hyphenated()),
                i64::from(summary.cover_color.r),
                i64::from(summary.cover_color.g),
                i64::from(summary.cover_color.b),
                summary.page_count as i64,
                summary.updated_at.to_rfc3339(),
                summary.updated_at.to_rfc3339(),
            ],
        )
        .map_err(|e| MiNoteError::Storage(e.to_string()))?;

        tx.execute("DELETE FROM search_index WHERE doc_id = ?1", params![doc_id_str])
            .map_err(|e| MiNoteError::Storage(e.to_string()))?;
        tx.execute(
            "INSERT INTO search_index (doc_id, title, content) VALUES (?1, ?2, ?3)",
            params![doc_id_str, summary.title, searchable_text],
        )
        .map_err(|e| MiNoteError::Storage(e.to_string()))?;
        tx.commit().map_err(|e| MiNoteError::Storage(e.to_string()))?;
        Ok(())
    }

    pub fn list_documents(&self, filter: LibraryFilter, query: &str) -> Result<Vec<DocumentSummary>> {
        let q_trim = query.trim();
        let matched_ids: Option<Vec<String>> = if q_trim.is_empty() {
            None
        } else {
            let escaped = q_trim
                .to_lowercase()
                .replace('\\', "\\\\")
                .replace('%', "\\%")
                .replace('_', "\\_");
            let pattern = format!("%{escaped}%");
            let mut stmt = self
                .conn
                .prepare(
                    "SELECT doc_id FROM search_index WHERE lower(title) LIKE ?1 ESCAPE '\\' OR lower(content) LIKE ?1 ESCAPE '\\'",
                )
                .map_err(|e| MiNoteError::Storage(e.to_string()))?;
            let ids = stmt
                .query_map(params![pattern], |r| r.get::<_, String>(0))
                .map_err(|e| MiNoteError::Storage(e.to_string()))?
                .filter_map(std::result::Result::ok)
                .collect();
            Some(ids)
        };

        let mut stmt = self
            .conn
            .prepare(
                "SELECT d.id, d.title, d.kind, d.folder_id, d.cover_r, d.cover_g, d.cover_b,
                        d.page_count, d.updated_at,
                        (f.doc_id IS NOT NULL) as is_fav,
                        (t.doc_id IS NOT NULL) as is_trash
                 FROM documents d
                 LEFT JOIN favorites f ON d.id = f.doc_id
                 LEFT JOIN trash t ON d.id = t.doc_id
                 ORDER BY d.updated_at DESC",
            )
            .map_err(|e| MiNoteError::Storage(e.to_string()))?;

        let rows = stmt
            .query_map([], |row| {
                let id_str: String = row.get(0)?;
                let title: String = row.get(1)?;
                let kind_str: String = row.get(2)?;
                let folder_str: Option<String> = row.get(3)?;
                let r: i64 = row.get(4)?;
                let g: i64 = row.get(5)?;
                let b: i64 = row.get(6)?;
                let page_count: i64 = row.get(7)?;
                let updated_str: String = row.get(8)?;
                let is_favorite: bool = row.get(9)?;
                let is_trashed: bool = row.get(10)?;

                let id = uuid::Uuid::parse_str(&id_str)
                    .map(DocId::from_uuid)
                    .unwrap_or_default();
                let folder_id = folder_str
                    .and_then(|s| uuid::Uuid::parse_str(&s).ok())
                    .map(FolderId::from_uuid);
                let updated_at = DateTime::parse_from_rfc3339(&updated_str)
                    .map(|dt| dt.with_timezone(&Utc))
                    .unwrap_or_else(|_| Utc::now());

                Ok(DocumentSummary {
                    id,
                    title,
                    kind: str_to_kind(&kind_str),
                    folder_id,
                    cover_color: ColorRgba::rgb(
                        r.clamp(0, 255) as u8,
                        g.clamp(0, 255) as u8,
                        b.clamp(0, 255) as u8,
                    ),
                    page_count: page_count.max(1) as usize,
                    is_favorite,
                    is_trashed,
                    updated_at,
                })
            })
            .map_err(|e| MiNoteError::Storage(e.to_string()))?;

        let mut list = Vec::new();
        for row in rows {
            let item = row.map_err(|e| MiNoteError::Storage(e.to_string()))?;
            if let Some(ids) = &matched_ids
                && !ids.contains(&item.id.as_str_hyphenated())
            {
                continue;
            }
            let keep = match filter {
                LibraryFilter::AllDocuments => !item.is_trashed,
                LibraryFilter::Favorites => !item.is_trashed && item.is_favorite,
                LibraryFilter::Trash => item.is_trashed,
                LibraryFilter::Folder(fid) => !item.is_trashed && item.folder_id == Some(fid),
            };
            if keep {
                list.push(item);
            }
        }
        Ok(list)
    }

    pub fn set_favorite(&self, doc_id: DocId, fav: bool) -> Result<()> {
        let id = doc_id.as_str_hyphenated();
        if fav {
            self.conn
                .execute("INSERT OR IGNORE INTO favorites (doc_id) VALUES (?1)", params![id])
        } else {
            self.conn
                .execute("DELETE FROM favorites WHERE doc_id = ?1", params![id])
        }
        .map_err(|e| MiNoteError::Storage(e.to_string()))?;
        Ok(())
    }

    pub fn set_trashed(&self, doc_id: DocId, trashed: bool) -> Result<()> {
        let id = doc_id.as_str_hyphenated();
        if trashed {
            self.conn.execute(
                "INSERT OR REPLACE INTO trash (doc_id, trashed_at) VALUES (?1, ?2)",
                params![id, Utc::now().to_rfc3339()],
            )
        } else {
            self.conn
                .execute("DELETE FROM trash WHERE doc_id = ?1", params![id])
        }
        .map_err(|e| MiNoteError::Storage(e.to_string()))?;
        Ok(())
    }

    pub fn delete_permanently(&self, doc_id: DocId) -> Result<()> {
        let id = doc_id.as_str_hyphenated();
        let tx = self
            .conn
            .unchecked_transaction()
            .map_err(|e| MiNoteError::Storage(e.to_string()))?;
        for sql in [
            "DELETE FROM favorites WHERE doc_id = ?1",
            "DELETE FROM trash WHERE doc_id = ?1",
            "DELETE FROM recent_documents WHERE doc_id = ?1",
            "DELETE FROM reading_positions WHERE doc_id = ?1",
            "DELETE FROM document_metadata WHERE doc_id = ?1",
            "DELETE FROM assets WHERE doc_id = ?1",
            "DELETE FROM search_index WHERE doc_id = ?1",
            "DELETE FROM documents WHERE id = ?1",
        ] {
            tx.execute(sql, params![id])
                .map_err(|e| MiNoteError::Storage(e.to_string()))?;
        }
        tx.commit().map_err(|e| MiNoteError::Storage(e.to_string()))?;
        Ok(())
    }

    pub fn rename_document(&self, doc_id: DocId, new_title: &str) -> Result<()> {
        let id = doc_id.as_str_hyphenated();
        self.conn
            .execute(
                "UPDATE documents SET title = ?2, updated_at = ?3 WHERE id = ?1",
                params![id, new_title, Utc::now().to_rfc3339()],
            )
            .map_err(|e| MiNoteError::Storage(e.to_string()))?;
        self.conn
            .execute("UPDATE search_index SET title = ?2 WHERE doc_id = ?1", params![id, new_title])
            .map_err(|e| MiNoteError::Storage(e.to_string()))?;
        Ok(())
    }

    pub fn set_folder(&self, doc_id: DocId, folder_id: Option<FolderId>) -> Result<()> {
        let id = doc_id.as_str_hyphenated();
        let fid = folder_id.map(|f| f.as_str_hyphenated());
        self.conn
            .execute(
                "UPDATE documents SET folder_id = ?2, updated_at = ?3 WHERE id = ?1",
                params![id, fid, Utc::now().to_rfc3339()],
            )
            .map_err(|e| MiNoteError::Storage(e.to_string()))?;
        Ok(())
    }

    pub fn save_reading_position(&self, doc_id: DocId, pos: ReadingPosition) -> Result<()> {
        let id = doc_id.as_str_hyphenated();
        self.conn
            .execute(
                "INSERT INTO reading_positions (doc_id, page_index, zoom, scroll_y)
                 VALUES (?1, ?2, ?3, ?4)
                 ON CONFLICT(doc_id) DO UPDATE SET
                    page_index = excluded.page_index,
                    zoom = excluded.zoom,
                    scroll_y = excluded.scroll_y",
                params![id, pos.page_index as i64, f64::from(pos.zoom), f64::from(pos.scroll_y)],
            )
            .map_err(|e| MiNoteError::Storage(e.to_string()))?;
        self.conn
            .execute(
                "INSERT OR REPLACE INTO recent_documents (doc_id, opened_at) VALUES (?1, ?2)",
                params![id, Utc::now().to_rfc3339()],
            )
            .map_err(|e| MiNoteError::Storage(e.to_string()))?;
        Ok(())
    }

    pub fn load_reading_position(&self, doc_id: DocId) -> Result<Option<ReadingPosition>> {
        let id = doc_id.as_str_hyphenated();
        let res = self
            .conn
            .query_row(
                "SELECT page_index, zoom, scroll_y FROM reading_positions WHERE doc_id = ?1",
                params![id],
                |r| {
                    let page_index: i64 = r.get(0)?;
                    let zoom: f64 = r.get(1)?;
                    let scroll_y: f64 = r.get(2)?;
                    Ok(ReadingPosition {
                        page_index: page_index.max(0) as usize,
                        zoom: zoom as f32,
                        scroll_y: scroll_y as f32,
                    })
                },
            )
            .optional()
            .map_err(|e| MiNoteError::Storage(e.to_string()))?;
        Ok(res)
    }
}

fn kind_to_str(kind: DocumentKind) -> &'static str {
    match kind {
        DocumentKind::Notebook => "notebook",
        DocumentKind::PdfDocument => "pdf",
        DocumentKind::Whiteboard => "whiteboard",
        DocumentKind::TextDocument => "text",
        DocumentKind::QuickNote => "quick_note",
        DocumentKind::ImageAnnotation => "image",
    }
}

fn str_to_kind(s: &str) -> DocumentKind {
    match s {
        "pdf" => DocumentKind::PdfDocument,
        "whiteboard" => DocumentKind::Whiteboard,
        "text" => DocumentKind::TextDocument,
        "quick_note" => DocumentKind::QuickNote,
        "image" => DocumentKind::ImageAnnotation,
        _ => DocumentKind::Notebook,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_db_path(name: &str) -> std::path::PathBuf {
        std::env::temp_dir().join(format!("minote_{name}_{}.sqlite", uuid::Uuid::new_v4()))
    }

    #[test]
    fn delete_folder_and_like_escape_percent() {
        let path = temp_db_path("db_tx_like");
        let db = LibraryDb::open(&path).expect("open db");

        let folder = FolderItem {
            id: FolderId::new(),
            name: "Work".to_string(),
            parent_id: None,
            item_count: 0,
            color: ColorRgba::rgb(245, 194, 66),
            is_favorite: false,
        };
        db.upsert_folder(&folder).expect("upsert folder");

        let doc_pct = DocumentSummary {
            id: DocId::new(),
            title: "100% done".to_string(),
            kind: DocumentKind::Notebook,
            folder_id: Some(folder.id),
            cover_color: ColorRgba::rgb(10, 20, 30),
            page_count: 1,
            is_favorite: false,
            is_trashed: false,
            updated_at: Utc::now(),
        };
        let doc_plain = DocumentSummary {
            id: DocId::new(),
            title: "Plain note".to_string(),
            kind: DocumentKind::Notebook,
            folder_id: None,
            cover_color: ColorRgba::rgb(40, 50, 60),
            page_count: 1,
            is_favorite: false,
            is_trashed: false,
            updated_at: Utc::now(),
        };
        db.upsert_document(&doc_pct, "progress 100%").expect("upsert pct");
        db.upsert_document(&doc_plain, "no wildcard here").expect("upsert plain");

        let matched = db
            .list_documents(LibraryFilter::AllDocuments, "%")
            .expect("list %");
        assert_eq!(matched.len(), 1);
        assert_eq!(matched[0].id, doc_pct.id);

        db.delete_folder(folder.id).expect("delete folder");
        assert!(db.list_folders().expect("list folders").is_empty());
        let after = db
            .list_documents(LibraryFilter::AllDocuments, "")
            .expect("list all");
        let moved = after.iter().find(|d| d.id == doc_pct.id).expect("doc kept");
        assert_eq!(moved.folder_id, None);

        db.checkpoint_wal().expect("checkpoint wal");
        drop(db);
        let _ = std::fs::remove_file(&path);
        let _ = std::fs::remove_file(path.with_extension("sqlite-wal"));
        let _ = std::fs::remove_file(path.with_extension("sqlite-shm"));
    }
}
