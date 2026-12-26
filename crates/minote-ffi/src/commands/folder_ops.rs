//! Folder CRUD, favorite, trash, rename, and library filter command handlers.

use minote_core::{ColorRgba, DocId, FolderId};
use minote_engine::{FolderItem, LibraryFilter};

use crate::MiNoteEngineHandle;

impl MiNoteEngineHandle {
    pub(super) fn set_library_filter(&mut self, filter: &str, folder_id: &str) {
        self.filter = match filter {
            "favorites" => LibraryFilter::Favorites,
            "trash" => LibraryFilter::Trash,
            "folder" => {
                if let Ok(u) = uuid::Uuid::parse_str(folder_id) {
                    LibraryFilter::Folder(FolderId::from_uuid(u))
                } else {
                    LibraryFilter::AllDocuments
                }
            }
            _ => LibraryFilter::AllDocuments,
        };
    }

    pub(super) fn create_folder(
        &mut self,
        name: &str,
        r: Option<u8>,
        g: Option<u8>,
        b: Option<u8>,
    ) {
        let trimmed = name.trim();
        if trimmed.is_empty() {
            return;
        }
        let item = FolderItem {
            id: FolderId::new(),
            name: trimmed.to_string(),
            parent_id: None,
            item_count: 0,
            color: ColorRgba::rgb(r.unwrap_or(245), g.unwrap_or(194), b.unwrap_or(66)),
            is_favorite: false,
        };
        let _ = self.workspace.db.upsert_folder(&item);
    }

    pub(super) fn set_folder_color(&mut self, id: &str, r: u8, g: u8, b: u8) {
        if let Ok(u) = uuid::Uuid::parse_str(id) {
            let _ = self
                .workspace
                .db
                .set_folder_color(FolderId::from_uuid(u), ColorRgba::rgb(r, g, b));
        }
    }

    pub(super) fn toggle_folder_favorite(&mut self, id: &str) {
        if let Ok(u) = uuid::Uuid::parse_str(id) {
            let cur = self
                .workspace
                .db
                .list_folders()
                .ok()
                .and_then(|list| list.into_iter().find(|f| f.id.0 == u))
                .is_some_and(|f| f.is_favorite);
            let _ = self
                .workspace
                .db
                .set_folder_favorite(FolderId::from_uuid(u), !cur);
        }
    }

    pub(super) fn rename_folder(&mut self, id: &str, name: &str) {
        let trimmed = name.trim();
        if !trimmed.is_empty()
            && let Ok(u) = uuid::Uuid::parse_str(id)
        {
            let _ = self
                .workspace
                .db
                .rename_folder(FolderId::from_uuid(u), trimmed);
        }
    }

    pub(super) fn delete_folder(&mut self, id: &str) {
        if let Ok(u) = uuid::Uuid::parse_str(id) {
            let fid = FolderId::from_uuid(u);
            let _ = self.workspace.db.delete_folder(fid);
            if self.filter == LibraryFilter::Folder(fid) {
                self.filter = LibraryFilter::AllDocuments;
            }
        }
    }

    pub(super) fn toggle_document_favorite(&mut self, id: &str) {
        if let Ok(u) = uuid::Uuid::parse_str(id) {
            let cur = self
                .workspace
                .db
                .list_documents(LibraryFilter::AllDocuments, "")
                .ok()
                .and_then(|list| list.into_iter().find(|d| d.id.0 == u))
                .is_some_and(|d| d.is_favorite);
            let _ = self.workspace.db.set_favorite(DocId::from_uuid(u), !cur);
        }
    }

    pub(super) fn rename_document(&mut self, id: &str, title: &str) {
        let trimmed = title.trim();
        if !trimmed.is_empty()
            && let Ok(u) = uuid::Uuid::parse_str(id)
        {
            let doc_id = DocId::from_uuid(u);
            let _ = self.workspace.db.rename_document(doc_id, trimmed);
            if let Some(s) = self.sessions.get_mut(&doc_id) {
                s.doc.title = trimmed.to_string();
                let _ = self
                    .workspace
                    .save_document_selective(&s.doc, &s.unhydrated_page_ids);
            }
        }
    }

    pub(super) fn set_document_trashed(&mut self, id: &str, trashed: bool) {
        if let Ok(u) = uuid::Uuid::parse_str(id) {
            let _ = self.workspace.db.set_trashed(DocId::from_uuid(u), trashed);
        }
    }

    pub(super) fn delete_document_forever(&mut self, id: &str) {
        if let Ok(u) = uuid::Uuid::parse_str(id) {
            let doc_id = DocId::from_uuid(u);
            self.close_tab_by_str(id);
            let _ = self.workspace.db.delete_permanently(doc_id);
        }
    }
}
