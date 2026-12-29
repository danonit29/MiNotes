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
        if let Err(e) = self.workspace.db.upsert_folder(&item) {
            log::error!("failed to create folder: {e}");
            self.set_status(format!("Failed to create folder: {e}"), true);
        }
    }

    pub(super) fn set_folder_color(&mut self, id: &str, r: u8, g: u8, b: u8) {
        if let Ok(u) = uuid::Uuid::parse_str(id)
            && let Err(e) = self
                .workspace
                .db
                .set_folder_color(FolderId::from_uuid(u), ColorRgba::rgb(r, g, b))
        {
            log::error!("failed to set folder color for {id}: {e}");
            self.set_status(format!("Failed to update folder color: {e}"), true);
        }
    }

    pub(super) fn toggle_folder_favorite(&mut self, id: &str) {
        if let Ok(u) = uuid::Uuid::parse_str(id) {
            let list = match self.workspace.db.list_folders() {
                Ok(v) => v,
                Err(e) => {
                    log::error!("failed to list folders for favorite toggle: {e}");
                    self.set_status(format!("Failed to update folder favorite: {e}"), true);
                    return;
                }
            };
            let cur = list.into_iter().find(|f| f.id.0 == u).is_some_and(|f| f.is_favorite);
            if let Err(e) = self
                .workspace
                .db
                .set_folder_favorite(FolderId::from_uuid(u), !cur)
            {
                log::error!("failed to toggle folder favorite for {id}: {e}");
                self.set_status(format!("Failed to update folder favorite: {e}"), true);
            }
        }
    }

    pub(super) fn rename_folder(&mut self, id: &str, name: &str) {
        let trimmed = name.trim();
        if !trimmed.is_empty()
            && let Ok(u) = uuid::Uuid::parse_str(id)
            && let Err(e) = self
                .workspace
                .db
                .rename_folder(FolderId::from_uuid(u), trimmed)
        {
            log::error!("failed to rename folder {id}: {e}");
            self.set_status(format!("Failed to rename folder: {e}"), true);
        }
    }

    pub(super) fn delete_folder(&mut self, id: &str) {
        if let Ok(u) = uuid::Uuid::parse_str(id) {
            let fid = FolderId::from_uuid(u);
            match self.workspace.db.delete_folder(fid) {
                Ok(()) => {
                    if self.filter == LibraryFilter::Folder(fid) {
                        self.filter = LibraryFilter::AllDocuments;
                    }
                }
                Err(e) => {
                    log::error!("failed to delete folder {id}: {e}");
                    self.set_status(format!("Failed to delete folder: {e}"), true);
                }
            }
        }
    }

    pub(super) fn toggle_document_favorite(&mut self, id: &str) {
        if let Ok(u) = uuid::Uuid::parse_str(id) {
            let list = match self
                .workspace
                .db
                .list_documents(LibraryFilter::AllDocuments, "")
            {
                Ok(v) => v,
                Err(e) => {
                    log::error!("failed to list documents for favorite toggle: {e}");
                    self.set_status(format!("Failed to update favorite: {e}"), true);
                    return;
                }
            };
            let cur = list.into_iter().find(|d| d.id.0 == u).is_some_and(|d| d.is_favorite);
            if let Err(e) = self.workspace.db.set_favorite(DocId::from_uuid(u), !cur) {
                log::error!("failed to toggle document favorite for {id}: {e}");
                self.set_status(format!("Failed to update favorite: {e}"), true);
            }
        }
    }

    pub(super) fn rename_document(&mut self, id: &str, title: &str) {
        let trimmed = title.trim();
        if !trimmed.is_empty()
            && let Ok(u) = uuid::Uuid::parse_str(id)
        {
            let doc_id = DocId::from_uuid(u);
            if let Err(e) = self.workspace.db.rename_document(doc_id, trimmed) {
                log::error!("failed to rename document {doc_id}: {e}");
                self.set_status(format!("Failed to rename document: {e}"), true);
                return;
            }
            if let Some(s) = self.sessions.get_mut(&doc_id) {
                s.doc.title = trimmed.to_string();
                if let Err(e) = self
                    .workspace
                    .save_document_selective(&s.doc, &s.unhydrated_page_ids)
                {
                    log::error!("failed to save renamed document {doc_id}: {e}");
                    self.set_status(format!("Failed to save renamed document: {e}"), true);
                }
            }
        }
    }

    pub(super) fn set_document_trashed(&mut self, id: &str, trashed: bool) {
        if let Ok(u) = uuid::Uuid::parse_str(id)
            && let Err(e) = self.workspace.db.set_trashed(DocId::from_uuid(u), trashed)
        {
            log::error!("failed to set trashed={trashed} for {id}: {e}");
            let action = if trashed { "move document to trash" } else { "restore document" };
            self.set_status(format!("Failed to {action}: {e}"), true);
        }
    }

    pub(super) fn delete_document_forever(&mut self, id: &str) {
        if let Ok(u) = uuid::Uuid::parse_str(id) {
            let doc_id = DocId::from_uuid(u);
            self.close_tab_by_str(id);
            if let Err(e) = self.workspace.db.delete_permanently(doc_id) {
                log::error!("failed to permanently delete document {doc_id}: {e}");
                self.set_status(format!("Failed to delete document: {e}"), true);
            }
        }
    }
}
