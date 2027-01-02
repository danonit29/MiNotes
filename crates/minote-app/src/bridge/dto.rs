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
    pub width_pt: f32,
    pub height_pt: f32,
    pub rotation_deg: u16,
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

#[derive(Clone, Serialize, Deserialize)]
pub(crate) struct TextRunDto {
    pub start: usize,
    pub end: usize,
    #[serde(default)]
    pub color: Option<[u8; 4]>,
    #[serde(default)]
    pub font_size_pt: Option<f32>,
    #[serde(default)]
    pub bold: Option<bool>,
    #[serde(default)]
    pub italic: Option<bool>,
    #[serde(default)]
    pub font_family: Option<String>,
}

#[derive(Serialize)]
pub(crate) struct EditingTextDto {
    pub id: String,
    pub page_index: usize,
    pub rect_pt: [f32; 4],
    pub screen_rect: [f32; 5],
    pub is_new: bool,
    pub text: String,
    pub color_r: u8,
    pub color_g: u8,
    pub color_b: u8,
    pub color_a: u8,
    pub font_size_pt: f32,
    pub bold: bool,
    pub italic: bool,
    pub align: String,
    pub font_family: String,
    pub bg_color: Option<[u8; 4]>,
    pub border_color: Option<[u8; 4]>,
    pub bullet_list: bool,
    pub rotation_rad: f32,
    pub spans: Vec<TextRunDto>,
}

#[derive(Serialize)]
pub(crate) struct StateSnapshotDto {
    pub theme_mode: String,
    pub is_dark: bool,
    pub library_filter: String,
    pub active_folder_id: String,
    pub search_query: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub folders: Option<Vec<FolderDto>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub documents: Option<Vec<DocCardDto>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tree_docs: Option<Vec<TreeDocDto>>,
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
    #[serde(default)]
    pub pdf_backend: String,
    #[serde(default)]
    pub pdf_backend_active: String,
    #[serde(default)]
    pub available_pdf_backends: Vec<String>,
    pub pages_meta: Vec<PageMetaDto>,
    pub outline: Vec<OutlineDto>,
    pub search_hits: Vec<SearchHitDto>,
    pub pen_backend: String,
    pub pressure_gamma: f32,
    pub palm_rejection: bool,
    pub stroke_prediction: bool,
    pub smoothing_strength: f32,
    pub draw_and_hold_enabled: bool,
    pub draw_and_hold_ms: u16,
    pub auto_fix_shapes_on_lift: bool,
    pub live_snap_label: Option<String>,
    pub barrel_action: String,
    pub active_shape_kind: String,
    pub active_shape_style: String,
    pub shape_fill_enabled: bool,
    pub eraser_radius_pt: f32,
    pub eraser_deletes_tape: bool,
    pub tape_height_pt: f32,
    pub tape_color_rgba: [u8; 4],
    pub tape_toggle_seq: u64,
    pub has_selection: bool,
    pub selected_tape_count: usize,
    pub selected_tape_all_revealed: bool,
    pub selected_tape_color_rgba: Option<[u8; 4]>,
    pub straight_highlighter: bool,
    pub windows_ink_available: bool,
    pub wintab_detected: bool,
    pub live_pen_pressure: f32,
    pub live_pen_tilt_x: f32,
    pub live_pen_tilt_y: f32,
    pub live_pen_hover: bool,
    pub editing_text: Option<EditingTextDto>,
    pub selected_text_box: Option<EditingTextDto>,
    pub status_message: String,
    pub status_seq: u64,
    pub status_is_error: bool,
}

fn default_smoothing_strength() -> f32 {
    0.55
}

fn default_true() -> bool {
    true
}

fn default_draw_and_hold_ms() -> u16 {
    500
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
    ExportImage {
        id: String,
        #[serde(default)]
        scope: String,
        #[serde(default)]
        format: String,
        #[serde(default)]
        dpi: Option<f32>,
        #[serde(default)]
        use_reading_colors: bool,
    },
    MergePdf,
    MergePdfPaths {
        paths: Vec<String>,
        out_path: String,
    },
    SplitPdf,
    SplitPdfToPath {
        out_path: String,
    },
    ImportFilePath {
        path: String,
    },
    ExportPdfToPath {
        id: String,
        out_path: String,
    },
    ExportMinoteToPath {
        id: String,
        out_path: String,
    },
    ExportImageToPath {
        id: String,
        out_path: String,
        #[serde(default)]
        scope: String,
        #[serde(default)]
        format: String,
        #[serde(default)]
        dpi: Option<f32>,
        #[serde(default)]
        use_reading_colors: bool,
    },
    InsertImagePath {
        path: String,
        #[serde(default)]
        x: Option<f32>,
        #[serde(default)]
        y: Option<f32>,
    },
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
    OpenTextAt {
        x: f32,
        y: f32,
        #[serde(default)]
        only_existing: bool,
    },
    SetEditingTextBounds {
        page_index: usize,
        id: String,
        rect_pt: [f32; 4],
    },
    CommitTextObject {
        page_index: usize,
        id: String,
        rect_pt: [f32; 4],
        text: String,
        color_rgba: [u8; 4],
        font_size_pt: f32,
        bold: bool,
        italic: bool,
        align: String,
        font_family: String,
        #[serde(default)]
        bg_color: Option<[u8; 4]>,
        #[serde(default)]
        border_color: Option<[u8; 4]>,
        #[serde(default)]
        bullet_list: bool,
        #[serde(default)]
        rotation_rad: f32,
        #[serde(default)]
        spans: Vec<TextRunDto>,
    },
    DuplicateTextObject {
        page_index: usize,
        id: String,
        rect_pt: [f32; 4],
        text: String,
        color_rgba: [u8; 4],
        font_size_pt: f32,
        bold: bool,
        italic: bool,
        align: String,
        font_family: String,
        #[serde(default)]
        bg_color: Option<[u8; 4]>,
        #[serde(default)]
        border_color: Option<[u8; 4]>,
        #[serde(default)]
        bullet_list: bool,
        #[serde(default)]
        rotation_rad: f32,
        #[serde(default)]
        spans: Vec<TextRunDto>,
    },
    PasteTextObject {
        width_pt: f32,
        height_pt: f32,
        text: String,
        color_rgba: [u8; 4],
        font_size_pt: f32,
        bold: bool,
        italic: bool,
        align: String,
        font_family: String,
        #[serde(default)]
        bg_color: Option<[u8; 4]>,
        #[serde(default)]
        border_color: Option<[u8; 4]>,
        #[serde(default)]
        bullet_list: bool,
        #[serde(default)]
        rotation_rad: f32,
        #[serde(default)]
        spans: Vec<TextRunDto>,
        #[serde(default)]
        x: Option<f32>,
        #[serde(default)]
        y: Option<f32>,
    },
    DeleteTextObject {
        page_index: usize,
        id: String,
    },
    CancelEditingText,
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
        #[serde(default = "default_true")]
        draw_and_hold_enabled: bool,
        #[serde(default = "default_draw_and_hold_ms")]
        draw_and_hold_ms: u16,
        #[serde(default)]
        auto_fix_shapes_on_lift: bool,
    },
    SetPdfBackend {
        backend: String,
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
    ToggleEraserDeletesTape,
    SetTapeHeight {
        height_pt: f32,
    },
    SetTapeColor {
        rgba: [u8; 4],
    },
    ToggleTapeAtScreen {
        x: f32,
        y: f32,
    },
    SelectObjectAtScreen {
        x: f32,
        y: f32,
        #[serde(default)]
        only_tapes: bool,
    },
    ToggleSelectedTapes,
    RecolorSelectedTapes {
        rgba: [u8; 4],
    },
    ClearSelection,
    CoverAllTapes,
    RevealAllTapes,
    ClearAllTapes,
    ToggleStraightHighlighter,
    SnapLiveStrokeToLine,
    DeleteSelection,
    InsertShape {
        kind: String,
    },
    InsertImage,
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
    pub eraser_deletes_tape: bool,
    pub tape_height_pt: f32,
    pub tape_color_rgba: [u8; 4],
    pub tape_toggle_seq: u64,
    pub has_selection: bool,
    pub selected_tape_count: usize,
    pub selected_tape_all_revealed: bool,
    pub selected_tape_color_rgba: Option<[u8; 4]>,
    pub active_shape_style: String,
    pub straight_highlighter: bool,
    pub live_pen_pressure: f32,
    pub live_pen_tilt_x: f32,
    pub live_pen_tilt_y: f32,
    pub live_pen_hover: bool,
    pub live_snap_label: Option<String>,
    pub editing_text_rect: Option<[f32; 5]>,
}
