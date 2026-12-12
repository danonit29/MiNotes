use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

use minote_core::{ColorRgba, DocId, FolderId};

use crate::document::DocumentKind;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum LibraryFilter {
    #[default]
    AllDocuments,
    Favorites,
    Trash,
    Folder(FolderId),
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct FolderItem {
    pub id: FolderId,
    pub name: String,
    pub parent_id: Option<FolderId>,
    pub item_count: usize,
    pub color: ColorRgba,
    pub is_favorite: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct DocumentSummary {
    pub id: DocId,
    pub title: String,
    pub kind: DocumentKind,
    pub folder_id: Option<FolderId>,
    pub cover_color: ColorRgba,
    pub page_count: usize,
    pub is_favorite: bool,
    pub is_trashed: bool,
    pub updated_at: DateTime<Utc>,
}
