//! Serializable snapshot DTOs and incoming JSON commands exchanged across the FFI boundary.

use serde::{Deserialize, Serialize};

#[derive(Serialize)]
pub(crate) struct FolderDto {
    pub id: String,
    pub name: String,
    pub count: usize,
    pub color_r: u8,
    pub color_g: u8,
    pub color_b: u8,
    pub is_favorite: bool,
}

#[derive(Serialize)]
pub(crate) struct TreeDocDto {
    pub id: String,
    pub title: String,
    pub folder_id: Option<String>,
    pub is_pdf: bool,
}

#[derive(Serialize)]
pub(crate) struct DocCardDto {
    pub id: String,
    pub title: String,
    pub subtitle: String,
    pub kind: String,
    pub is_pdf: bool,
    pub is_favorite: bool,
    pub is_trashed: bool,
    pub spine_r: u8,
    pub spine_g: u8,
    pub spine_b: u8,
    pub folder_id: Option<String>,
    pub page_count: usize,
    pub thumb_path: Option<String>,
    pub thumb_rev: u64,
}

#[derive(Serialize)]
pub(crate) struct TabDto {
    pub id: String,
    pub title: String,
    pub is_pdf: bool,
    pub active: bool,
    pub last_edit: String,
}

#[derive(Serialize)]
pub(crate) struct PageMetaDto {
    pub index: usize,
    pub label: String,
    pub is_pdf: bool,
    pub bookmarked: bool,
}

#[derive(Serialize)]
pub(crate) struct OutlineDto {
    pub title: String,
    pub page_index: i32,
    pub indent: usize,
}

#[derive(Serialize)]
pub(crate) struct SearchHitDto {
    pub page_index: u32,
    pub snippet: String,
}

#[derive(Serialize)]
pub(crate) struct StateSnapshotDto {
    pub theme_mode: String,
    pub is_dark: bool,
    pub library_filter: String,
    pub active_folder_id: String,
    pub search_query: String,
    pub folders: Vec<FolderDto>,
    pub documents: Vec<DocCardDto>,
    pub tree_docs: Vec<TreeDocDto>,
    pub open_tabs: Vec<TabDto>,
    pub active_doc_id: Option<String>,
    pub active_doc_title: String,
    pub active_is_pdf: bool,
    pub active_is_text_doc: bool,
    pub text_doc_body: String,
    pub active_tool: String,
    pub active_color_index: usize,
    pub stroke_width_pt: f32,
    pub can_undo: bool,
    pub can_redo: bool,
    pub ruler_visible: bool,
    pub zoom_percent: i32,
    pub current_page: usize,
    pub page_count: usize,
    pub layout_mode: String,
    pub show_gaps: bool,
    pub reading_mode: String,
    pub pages_meta: Vec<PageMetaDto>,
    pub outline: Vec<OutlineDto>,
    pub search_hits: Vec<SearchHitDto>,
    pub pen_backend: String,
    pub pressure_gamma: f32,
    pub palm_rejection: bool,
    pub stroke_prediction: bool,
    pub smoothing_strength: f32,
    pub barrel_action: String,
    pub active_shape_kind: String,
    pub active_shape_style: String,
    pub shape_fill_enabled: bool,
    pub eraser_radius_pt: f32,
    pub straight_highlighter: bool,
    pub windows_ink_available: bool,
    pub wintab_detected: bool,
    pub live_pen_pressure: f32,
    pub live_pen_tilt_x: f32,
    pub live_pen_tilt_y: f32,
    pub live_pen_hover: bool,
    pub status_message: String,
}

fn default_smoothing_strength() -> f32 {
    0.55
}

#[derive(Deserialize)]
#[serde(tag = "cmd", rename_all = "snake_case")]
pub(crate) enum EngineCommand {
    GetState,
    ToggleTheme,
    SetThemeMode {
        mode: String,
    },
    SetLibraryFilter {
        filter: String,
        folder_id: String,
    },
    SetLibrarySearch {
        query: String,
    },
    OpenDocument {
        id: String,
    },
    SwitchTab {
        id: String,
    },
    CloseTab {
        id: String,
    },
    GoHome,
    CreateNew {
        kind: String,
    },
    CreateFolder {
        name: String,
        #[serde(default)]
        r: Option<u8>,
        #[serde(default)]
        g: Option<u8>,
        #[serde(default)]
        b: Option<u8>,
    },
    SetFolderColor {
        id: String,
        r: u8,
        g: u8,
        b: u8,
    },
    ToggleFolderFavorite {
        id: String,
    },
    RenameFolder {
        id: String,
        name: String,
    },
    DeleteFolder {
        id: String,
    },
    ToggleFavorite {
        id: String,
    },
    RenameDocument {
        id: String,
        title: String,
    },
    MoveToTrash {
        id: String,
    },
    RestoreFromTrash {
        id: String,
    },
    DeleteForever {
        id: String,
    },
    MoveDocuments {
        ids: Vec<String>,
        folder_id: Option<String>,
    },
    DuplicateDocuments {
        ids: Vec<String>,
    },
    ExportPdf {
        id: String,
    },
    ExportMinote {
        id: String,
    },
    MergePdf,
    SplitPdf,
    SelectTool {
        tool: String,
    },
    SelectColor {
        index: usize,
    },
    SetStrokeWidth {
        width: f32,
    },
    SetDpiScale {
        dpi_scale: f32,
    },
    Undo,
    Redo,
    ZoomStep {
        factor: f32,
    },
    ZoomFitWidth,
    ZoomFitPage,
    ResetViewportOrigin,
    CycleLayout,
    ToggleGaps,
    CycleReadingMode,
    InsertBlankPage,
    DuplicatePage,
    RotateCurrentPage,
    GoToPage {
        index: usize,
    },
    ToggleBookmark {
        index: usize,
    },
    SearchPdf {
        query: String,
    },
    AddTextAt {
        x: f32,
        y: f32,
        text: String,
        #[serde(default)]
        font_size_pt: Option<f32>,
        #[serde(default)]
        bold: Option<bool>,
    },
    UpdateTextDocBody {
        body: String,
    },
    SetPenConfig {
        backend: String,
        gamma: f32,
        palm_rejection: bool,
        stroke_prediction: bool,
        #[serde(default = "default_smoothing_strength")]
        smoothing_strength: f32,
        #[serde(default)]
        barrel_action: Option<String>,
    },
    SelectShapeTool {
        kind: String,
    },
    SetShapeStrokeStyle {
        style: String,
    },
    ToggleShapeFill,
    SetEraserRadius {
        radius_pt: f32,
    },
    ToggleStraightHighlighter,
    SnapLiveStrokeToLine,
    DeleteSelection,
    InsertShape {
        kind: String,
    },
    SaveAll,
    SaveAllQuiet,
}

#[derive(Serialize)]
pub(crate) struct HudSnapshotDto {
    pub can_undo: bool,
    pub can_redo: bool,
    pub ruler_visible: bool,
    pub zoom_percent: i32,
    pub current_page: usize,
    pub page_count: usize,
    pub active_tool: String,
    pub active_color_index: usize,
    pub stroke_width_pt: f32,
    pub eraser_radius_pt: f32,
    pub active_shape_style: String,
    pub straight_highlighter: bool,
    pub live_pen_pressure: f32,
    pub live_pen_tilt_x: f32,
    pub live_pen_tilt_y: f32,
    pub live_pen_hover: bool,
}
