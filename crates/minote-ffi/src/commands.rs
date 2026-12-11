//! Engine JSON command execution, document/PDF management and export handlers.

use std::sync::atomic::Ordering;
use std::time::{SystemTime, UNIX_EPOCH};

use minote_core::{
    ColorRgba, DocId, FolderId, ObjectId, PaperColor, PaperSize, PaperTemplate, PenBackendMode,
    ScreenPoint, ThemeMode, ToolKind, pen::PenButtonAction,
};
use minote_engine::{
    DocumentKind, FolderItem, LibraryFilter, NoteDocument, Page, PageBackground, PageLayoutMode,
    ShapeKind, TextObject, ViewportEngine, ZoomFit, build_stroke_segments,
};
use minote_pdf::{
    ExportCapsule, ExportPageOverlay, ExportShape, ExportShapeKind, ExportStroke, LopdfEditor,
    PdfBackend, PdfSource, ReadingColors, ReadingPreset, RenderRequest,
};
use minote_storage::{CachedTileKey, DocumentCommand, HistoryManager, ReadingPosition, TileEntry};

use crate::dto::EngineCommand;
use crate::shape_ops::shape_kind_from_str;
use crate::{MiNoteEngineHandle, OpenDocSession, PALETTE};

impl MiNoteEngineHandle {
    pub(crate) fn execute(&mut self, cmd: EngineCommand) {
        match cmd {
            EngineCommand::GetState => {}
            EngineCommand::ToggleTheme => {
                self.settings.theme = match self.settings.theme {
                    ThemeMode::Dark => ThemeMode::Light,
                    _ => ThemeMode::Dark,
                };
                let _ = self.workspace.save_settings(&self.settings);
                self.dirty_canvas = true;
            }
            EngineCommand::SetThemeMode { mode } => {
                self.settings.theme = match mode.as_str() {
                    "light" => ThemeMode::Light,
                    "system" => ThemeMode::System,
                    _ => ThemeMode::Dark,
                };
                let _ = self.workspace.save_settings(&self.settings);
                self.dirty_canvas = true;
            }
            EngineCommand::SetLibraryFilter { filter, folder_id } => {
                self.filter = match filter.as_str() {
                    "favorites" => LibraryFilter::Favorites,
                    "trash" => LibraryFilter::Trash,
                    "folder" => {
                        if let Ok(u) = uuid::Uuid::parse_str(&folder_id) {
                            LibraryFilter::Folder(FolderId::from_uuid(u))
                        } else {
                            LibraryFilter::AllDocuments
                        }
                    }
                    _ => LibraryFilter::AllDocuments,
                };
            }
            EngineCommand::SetLibrarySearch { query } => {
                self.search_query = query;
            }
            EngineCommand::OpenDocument { id } | EngineCommand::SwitchTab { id } => {
                self.reset_transient_selection();
                self.open_doc_by_str(&id);
            }
            EngineCommand::CloseTab { id } => {
                self.close_tab_by_str(&id);
            }
            EngineCommand::GoHome => {
                self.save_all_open();
                self.active_doc_id = None;
            }
            EngineCommand::CreateNew { kind } => {
                self.create_new_item(&kind);
            }
            EngineCommand::CreateFolder { name } => {
                let trimmed = name.trim();
                if !trimmed.is_empty() {
                    let item = FolderItem {
                        id: FolderId::new(),
                        name: trimmed.to_string(),
                        parent_id: None,
                        item_count: 0,
                    };
                    let _ = self.workspace.db.upsert_folder(&item);
                }
            }
            EngineCommand::ToggleFavorite { id } => {
                if let Ok(u) = uuid::Uuid::parse_str(&id) {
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
            EngineCommand::RenameDocument { id, title } => {
                let trimmed = title.trim();
                if !trimmed.is_empty()
                    && let Ok(u) = uuid::Uuid::parse_str(&id)
                {
                    let doc_id = DocId::from_uuid(u);
                    let _ = self.workspace.db.rename_document(doc_id, trimmed);
                    if let Some(s) = self.sessions.get_mut(&doc_id) {
                        s.doc.title = trimmed.to_string();
                        let _ = self.workspace.save_document(&s.doc);
                    }
                }
            }
            EngineCommand::MoveToTrash { id } => {
                if let Ok(u) = uuid::Uuid::parse_str(&id) {
                    let _ = self.workspace.db.set_trashed(DocId::from_uuid(u), true);
                }
            }
            EngineCommand::RestoreFromTrash { id } => {
                if let Ok(u) = uuid::Uuid::parse_str(&id) {
                    let _ = self.workspace.db.set_trashed(DocId::from_uuid(u), false);
                }
            }
            EngineCommand::DeleteForever { id } => {
                if let Ok(u) = uuid::Uuid::parse_str(&id) {
                    let doc_id = DocId::from_uuid(u);
                    self.close_tab_by_str(&id);
                    let _ = self.workspace.db.delete_permanently(doc_id);
                }
            }
            EngineCommand::ExportPdf { id } => {
                self.export_pdf(&id);
            }
            EngineCommand::ExportMinote { id } => {
                self.export_minote(&id);
            }
            EngineCommand::MergePdf => {
                self.merge_pdfs();
            }
            EngineCommand::SplitPdf => {
                self.split_current_pdf();
            }
            EngineCommand::SelectTool { tool } => {
                if tool == "ruler" {
                    self.ruler.visible = !self.ruler.visible;
                } else {
                    if tool != "lasso" {
                        self.reset_transient_selection();
                    }
                    self.active_tool = match tool.as_str() {
                        "hand" => ToolKind::Hand,
                        "fountain" => ToolKind::FountainPen,
                        "ballpoint" => ToolKind::BallpointPen,
                        "pencil" => ToolKind::Pencil,
                        "brush" => ToolKind::BrushPen,
                        "highlighter" => ToolKind::Highlighter,
                        "whole_eraser" => ToolKind::WholeEraser,
                        "partial_eraser" => ToolKind::PartialEraser,
                        "lasso" => ToolKind::Lasso,
                        "shape" => ToolKind::Shape,
                        "smart_shape" => ToolKind::SmartShape,
                        "tape" => ToolKind::TapeTool,
                        "laser" => ToolKind::LaserPointer,
                        "text" => ToolKind::TextTool,
                        "image" => ToolKind::ImageTool,
                        _ => ToolKind::FountainPen,
                    };
                }
                self.dirty_canvas = true;
            }
            EngineCommand::SelectColor { index } => {
                if index < PALETTE.len() {
                    self.active_color_index = index;
                }
            }
            EngineCommand::SetStrokeWidth { width } => {
                self.stroke_width_pt = width.clamp(1.0, 18.0);
            }
            EngineCommand::SetDpiScale { dpi_scale } => {
                let next = dpi_scale.clamp(1.0, 3.0);
                if (self.dpi_scale - next).abs() > 0.01 {
                    self.dpi_scale = next;
                    self.request_visible_pdf_tiles();
                    self.dirty_canvas = true;
                }
            }
            EngineCommand::Undo => {
                self.reset_transient_selection();
                if let Some(id) = self.active_doc_id
                    && let Some(s) = self.sessions.get_mut(&id)
                    && s.history.undo(&mut s.doc)
                {
                    self.dirty_canvas = true;
                }
            }
            EngineCommand::Redo => {
                self.reset_transient_selection();
                if let Some(id) = self.active_doc_id
                    && let Some(s) = self.sessions.get_mut(&id)
                    && s.history.redo(&mut s.doc)
                {
                    self.dirty_canvas = true;
                }
            }
            EngineCommand::ZoomStep { factor } => {
                if let Some(id) = self.active_doc_id
                    && let Some(s) = self.sessions.get_mut(&id)
                {
                    let center = ScreenPoint {
                        x: s.viewport.viewport_w * 0.5,
                        y: s.viewport.viewport_h * 0.5,
                    };
                    let target = s.viewport.zoom * factor;
                    s.viewport.zoom_at_screen_point(&s.doc.pages, target, center);
                    self.request_visible_pdf_tiles();
                    self.dirty_canvas = true;
                }
            }
            EngineCommand::ZoomFitWidth => {
                if let Some(id) = self.active_doc_id
                    && let Some(s) = self.sessions.get_mut(&id)
                {
                    if s.viewport.layout == PageLayoutMode::Infinite {
                        if let Some(bounds) = s.doc.pages.first().and_then(|p| p.content_bounds()) {
                            s.viewport.fit_world_bounds(bounds);
                        } else {
                            s.viewport.reset_origin();
                        }
                    } else {
                        s.viewport.fit = ZoomFit::FitWidth;
                        s.viewport.recompute_fit_zoom(&s.doc.pages);
                    }
                    self.request_visible_pdf_tiles();
                    self.dirty_canvas = true;
                }
            }
            EngineCommand::ZoomFitPage => {
                if let Some(id) = self.active_doc_id
                    && let Some(s) = self.sessions.get_mut(&id)
                {
                    if s.viewport.layout == PageLayoutMode::Infinite {
                        if let Some(bounds) = s.doc.pages.first().and_then(|p| p.content_bounds()) {
                            s.viewport.fit_world_bounds(bounds);
                        } else {
                            s.viewport.reset_origin();
                        }
                    } else {
                        s.viewport.fit = ZoomFit::FitPage;
                        s.viewport.recompute_fit_zoom(&s.doc.pages);
                    }
                    self.request_visible_pdf_tiles();
                    self.dirty_canvas = true;
                }
            }
            EngineCommand::ResetViewportOrigin => {
                if let Some(id) = self.active_doc_id
                    && let Some(s) = self.sessions.get_mut(&id)
                {
                    s.viewport.reset_origin();
                    self.dirty_canvas = true;
                }
            }
            EngineCommand::CycleLayout => {
                if let Some(id) = self.active_doc_id
                    && let Some(s) = self.sessions.get_mut(&id)
                {
                    if s.doc.kind != DocumentKind::Whiteboard {
                        s.viewport.layout = match s.viewport.layout {
                            PageLayoutMode::ContinuousVertical => PageLayoutMode::SinglePage,
                            PageLayoutMode::SinglePage => PageLayoutMode::TwoPageSpread,
                            PageLayoutMode::TwoPageSpread => PageLayoutMode::ContinuousVertical,
                            PageLayoutMode::Infinite => PageLayoutMode::Infinite,
                        };
                    }
                    s.viewport.recompute_fit_zoom(&s.doc.pages);
                    self.request_visible_pdf_tiles();
                    self.dirty_canvas = true;
                }
            }
            EngineCommand::ToggleGaps => {
                if let Some(id) = self.active_doc_id
                    && let Some(s) = self.sessions.get_mut(&id)
                {
                    s.viewport.show_gaps = !s.viewport.show_gaps;
                    self.dirty_canvas = true;
                }
            }
            EngineCommand::CycleReadingMode => {
                if let Some(id) = self.active_doc_id
                    && let Some(s) = self.sessions.get_mut(&id)
                {
                    s.doc.reading_colors.preset = match s.doc.reading_colors.preset {
                        ReadingPreset::Original => ReadingPreset::Sepia,
                        ReadingPreset::Sepia => ReadingPreset::NightDark,
                        ReadingPreset::NightDark | ReadingPreset::HighContrastYellow => {
                            ReadingPreset::Original
                        }
                    };
                    if let Ok(mut tc) = self.tile_cache.lock() {
                        tc.invalidate_doc(&id.as_str_hyphenated());
                    }
                    self.request_visible_pdf_tiles();
                    self.dirty_canvas = true;
                }
            }
            EngineCommand::InsertBlankPage => {
                if let Some(id) = self.active_doc_id
                    && let Some(s) = self.sessions.get_mut(&id)
                {
                    let insert_at = s.viewport.current_page + 1;
                    let page =
                        Page::new_paper(PaperSize::A4Portrait, PaperTemplate::Grid, PaperColor::PureWhite);
                    let jp = self.workspace.journal_path(id);
                    s.history.execute(
                        DocumentCommand::InsertPage {
                            page_index: insert_at,
                            page,
                        },
                        &mut s.doc,
                        Some(&jp),
                    );
                    s.viewport.go_to_page(&s.doc.pages, insert_at, true);
                    self.dirty_canvas = true;
                }
            }
            EngineCommand::RotateCurrentPage => {
                if let Some(id) = self.active_doc_id
                    && let Some(s) = self.sessions.get_mut(&id)
                {
                    let idx = s.viewport.current_page;
                    if let Some(p) = s.doc.pages.get(idx)
                        && let PageBackground::PdfPage { rotation_deg, .. } = p.background
                    {
                        let new_deg = (rotation_deg + 90) % 360;
                        let jp = self.workspace.journal_path(id);
                        s.history.execute(
                            DocumentCommand::RotatePdfPage {
                                page_index: idx,
                                old_deg: rotation_deg,
                                new_deg,
                            },
                            &mut s.doc,
                            Some(&jp),
                        );
                        self.dirty_canvas = true;
                    }
                }
            }
            EngineCommand::GoToPage { index } => {
                if let Some(id) = self.active_doc_id
                    && let Some(s) = self.sessions.get_mut(&id)
                {
                    s.viewport.go_to_page(&s.doc.pages, index, true);
                    self.request_visible_pdf_tiles();
                    self.dirty_canvas = true;
                }
            }
            EngineCommand::ToggleBookmark { index } => {
                if let Some(id) = self.active_doc_id
                    && let Some(s) = self.sessions.get_mut(&id)
                    && let Some(p) = s.doc.pages.get_mut(index)
                {
                    p.bookmarked = !p.bookmarked;
                }
            }
            EngineCommand::SearchPdf { query } => {
                if let Some(id) = self.active_doc_id
                    && let Some(s) = self.sessions.get_mut(&id)
                    && let Some(handle) = s.pdf_handle
                {
                    s.search_hits = self.pdf_backend.search(handle, &query, false).unwrap_or_default();
                    if let Some(first) = s.search_hits.first()
                        && let Some(page_idx) = s.doc.pages.iter().position(|p| {
                            matches!(
                                p.background,
                                PageBackground::PdfPage { pdf_page_index, .. } if pdf_page_index == first.page
                            )
                        })
                    {
                        s.viewport.go_to_page(&s.doc.pages, page_idx, true);
                        self.request_visible_pdf_tiles();
                    }
                    self.dirty_canvas = true;
                }
            }
            EngineCommand::AddTextAt { x, y, text } => {
                let trimmed = text.trim();
                if trimmed.is_empty() {
                    return;
                }
                if let Some(id) = self.active_doc_id
                    && let Some(s) = self.sessions.get_mut(&id)
                    && let Some((page_idx, page_pt)) =
                        s.viewport.hit_test_page(&s.doc.pages, ScreenPoint { x, y })
                {
                    let jp = self.workspace.journal_path(id);
                    s.history.execute(
                        DocumentCommand::AddText {
                            page_index: page_idx,
                            text: TextObject {
                                id: ObjectId::new(),
                                rect_pt: [page_pt.x, page_pt.y, page_pt.x + 260.0, page_pt.y + 80.0],
                                text: trimmed.to_string(),
                                color: PALETTE[self.active_color_index],
                                font_size_pt: 14.0,
                                bold: false,
                            },
                        },
                        &mut s.doc,
                        Some(&jp),
                    );
                    self.dirty_canvas = true;
                }
            }
            EngineCommand::UpdateTextDocBody { body } => {
                if let Some(id) = self.active_doc_id
                    && let Some(s) = self.sessions.get_mut(&id)
                {
                    s.doc.text_body = body;
                    s.doc.modified_at = chrono::Utc::now();
                }
            }
            EngineCommand::SetPenConfig {
                backend,
                gamma,
                palm_rejection,
                stroke_prediction,
                smoothing_strength,
                barrel_action,
            } => {
                if let Some(act) = barrel_action {
                    self.settings.pen.barrel_action = match act.as_str() {
                        "lasso" | "temporary_lasso" => PenButtonAction::TemporaryLasso,
                        "color_cycle" => PenButtonAction::ColorCycle,
                        "none" => PenButtonAction::None,
                        _ => PenButtonAction::TemporaryEraser,
                    };
                }
                self.settings.pen.backend = match backend.as_str() {
                    "windows_ink" => PenBackendMode::WindowsInk,
                    "wintab" => PenBackendMode::WinTab,
                    _ => PenBackendMode::Auto,
                };
                if let Some(hw) = &self.hw_pen {
                    hw.set_backend_mode(self.settings.pen.backend);
                }
                self.settings.pen.curve.gamma = gamma.clamp(0.3, 2.5);
                self.settings.pen.palm_rejection = palm_rejection;
                self.settings.pen.stroke_prediction = stroke_prediction;
                self.settings.pen.smoothing_strength = smoothing_strength.clamp(0.0, 1.0);
                let _ = self.workspace.save_settings(&self.settings);
            }
            EngineCommand::SaveAll | EngineCommand::SaveAllQuiet => {
                self.save_all_open();
            }
            EngineCommand::SelectShapeTool { kind } => {
                self.reset_transient_selection();
                self.active_shape_kind = shape_kind_from_str(&kind);
                self.active_tool = ToolKind::Shape;
                self.dirty_canvas = true;
            }
            EngineCommand::ToggleShapeFill => {
                self.shape_fill_enabled = !self.shape_fill_enabled;
                self.dirty_canvas = true;
            }
            EngineCommand::DeleteSelection => {
                self.delete_lasso_selection();
            }
            EngineCommand::InsertShape { kind } => {
                if let Some(id) = self.active_doc_id
                    && let Some(s) = self.sessions.get_mut(&id)
                {
                    let page_idx = s.viewport.current_page;
                    if let Some(page) = s.doc.pages.get(page_idx) {
                        let cx = page.width_pt * 0.5;
                        let cy = page.height_pt * 0.5;
                        let shape_kind = match kind.as_str() {
                            "grid" => ShapeKind::Grid,
                            _ => ShapeKind::CoordSystem2D,
                        };
                        let shape = minote_engine::ShapeObject {
                            id: ObjectId::new(),
                            kind: shape_kind,
                            rect_pt: [cx - 110.0, cy - 85.0, cx + 110.0, cy + 85.0],
                            color: PALETTE[self.active_color_index],
                            stroke_width_pt: self.stroke_width_pt.clamp(1.0, 4.0),
                            fill_color: None,
                        };
                        let jp = self.workspace.journal_path(id);
                        s.history.execute(
                            DocumentCommand::AddShape {
                                page_index: page_idx,
                                shape,
                            },
                            &mut s.doc,
                            Some(&jp),
                        );
                        self.dirty_canvas = true;
                    }
                }
            }
        }
    }

    pub(crate) fn open_doc_by_str(&mut self, id_str: &str) {
        let Ok(uuid) = uuid::Uuid::parse_str(id_str) else {
            return;
        };
        let doc_id = DocId::from_uuid(uuid);
        if !self.sessions.contains_key(&doc_id) {
            let Ok(doc) = self.workspace.load_document(doc_id) else {
                self.status_message = "Failed to load document".into();
                return;
            };
            let mut viewport = ViewportEngine::default();
            if doc.kind == DocumentKind::Whiteboard {
                viewport.layout = PageLayoutMode::Infinite;
                viewport.fit = ZoomFit::ActualSize;
                viewport.set_viewport_size(&doc.pages, self.last_canvas_w, self.last_canvas_h);
                if let Ok(Some(saved_pos)) = self.workspace.db.load_reading_position(doc_id) {
                    viewport.zoom = saved_pos.zoom.clamp(0.05, 10.0);
                    viewport.scroll_x = -viewport.viewport_w * 0.5;
                    viewport.scroll_y = saved_pos.scroll_y;
                } else {
                    viewport.reset_origin();
                }
            } else {
                if doc.pages.first().is_some_and(|p| p.width_pt > p.height_pt) {
                    viewport.fit = ZoomFit::FitPage;
                }
                viewport.set_viewport_size(&doc.pages, self.last_canvas_w, self.last_canvas_h);
                if let Ok(Some(saved_pos)) = self.workspace.db.load_reading_position(doc_id) {
                    viewport.go_to_page(&doc.pages, saved_pos.page_index, false);
                    viewport.zoom = saved_pos.zoom.clamp(0.2, 6.0);
                    viewport.scroll_y = saved_pos.scroll_y.max(0.0);
                }
            }

            let mut pdf_handle = None;
            let mut outline = Vec::new();
            if let Some(pdf_path) = &doc.pdf_asset_path
                && let Ok(h) = self.pdf_backend.open(PdfSource::Path(pdf_path.clone()))
            {
                outline = self.pdf_backend.outline(h).unwrap_or_default();
                pdf_handle = Some(h);
            }

            self.sessions.insert(
                doc_id,
                OpenDocSession {
                    doc,
                    history: HistoryManager::default(),
                    viewport,
                    pdf_handle,
                    outline,
                    search_hits: Vec::new(),
                },
            );
            self.tab_order.push(doc_id);
        }
        self.active_doc_id = Some(doc_id);
        self.dirty_canvas = true;
        self.request_visible_pdf_tiles();
    }

    fn close_tab_by_str(&mut self, id_str: &str) {
        let Ok(uuid) = uuid::Uuid::parse_str(id_str) else {
            return;
        };
        let doc_id = DocId::from_uuid(uuid);
        if let Some(session) = self.sessions.remove(&doc_id) {
            let _ = self.workspace.save_document(&session.doc);
            let _ = self.workspace.db.save_reading_position(
                doc_id,
                ReadingPosition {
                    page_index: session.viewport.current_page,
                    zoom: session.viewport.zoom,
                    scroll_y: session.viewport.scroll_y,
                },
            );
            if let Some(h) = session.pdf_handle {
                self.pdf_backend.close(h);
            }
        }
        self.tab_order.retain(|x| *x != doc_id);
        if self.active_doc_id == Some(doc_id) {
            self.active_doc_id = self.tab_order.last().copied();
        }
        self.dirty_canvas = true;
    }

    fn create_new_item(&mut self, kind: &str) {
        let folder_id = match self.filter {
            LibraryFilter::Folder(fid) => Some(fid),
            _ => None,
        };
        match kind {
            "import" => {
                if let Some(path) = rfd::FileDialog::new()
                    .add_filter("PDF & MiNote", &["pdf", "minote"])
                    .pick_file()
                {
                    let ext = path
                        .extension()
                        .and_then(|s| s.to_str())
                        .unwrap_or("")
                        .to_ascii_lowercase();
                    if ext == "minote" {
                        if let Ok(doc) = self.workspace.import_minote_archive(&path, folder_id) {
                            let id = doc.id.as_str_hyphenated();
                            self.open_doc_by_str(&id);
                        }
                    } else if ext == "pdf" {
                        self.import_pdf_path(&path, folder_id);
                    }
                }
            }
            "notebook" => {
                let doc = NoteDocument::new_notebook(
                    "Untitled Notebook".into(),
                    PaperSize::A4Landscape,
                    PaperTemplate::Ruled,
                    PaperColor::PureWhite,
                    PALETTE[1],
                    folder_id,
                );
                let id = doc.id.as_str_hyphenated();
                if self.workspace.save_document(&doc).is_ok() {
                    self.open_doc_by_str(&id);
                }
            }
            "quick_note" => {
                let doc = NoteDocument::new_notebook(
                    format!("Quick Note {}", chrono::Local::now().format("%H:%M")),
                    PaperSize::A4Landscape,
                    PaperTemplate::Ruled,
                    PaperColor::WarmCream,
                    PALETTE[4],
                    folder_id,
                );
                let id = doc.id.as_str_hyphenated();
                if self.workspace.save_document(&doc).is_ok() {
                    self.open_doc_by_str(&id);
                }
            }
            "whiteboard" => {
                let doc = NoteDocument::new_whiteboard("Infinite Whiteboard".into(), folder_id);
                let id = doc.id.as_str_hyphenated();
                if self.workspace.save_document(&doc).is_ok() {
                    self.open_doc_by_str(&id);
                }
            }
            "text" => {
                let doc = NoteDocument::new_text_document("New Text Note".into(), folder_id);
                let id = doc.id.as_str_hyphenated();
                if self.workspace.save_document(&doc).is_ok() {
                    self.open_doc_by_str(&id);
                }
            }
            "image" => {
                let doc = NoteDocument::new_notebook(
                    "Image Annotation".into(),
                    PaperSize::A4Landscape,
                    PaperTemplate::Blank,
                    PaperColor::PureWhite,
                    PALETTE[2],
                    folder_id,
                );
                let id = doc.id.as_str_hyphenated();
                if self.workspace.save_document(&doc).is_ok() {
                    self.open_doc_by_str(&id);
                }
            }
            _ => {}
        }
    }

    fn import_pdf_path(&mut self, src: &std::path::Path, folder_id: Option<FolderId>) {
        let doc_id = DocId::new();
        let dst = self.workspace.doc_dir(doc_id).join("assets").join("original.pdf");
        if let Some(p) = dst.parent() {
            let _ = std::fs::create_dir_all(p);
        }
        if std::fs::copy(src, &dst).is_err() {
            return;
        }
        let Ok(handle) = self.pdf_backend.open(PdfSource::Path(dst.clone())) else {
            return;
        };
        let count = self.pdf_backend.page_count(handle).unwrap_or(1);
        let mut pages = Vec::with_capacity(count as usize);
        for i in 0..count {
            let info = self.pdf_backend.page_info(handle, i).ok();
            let w = info.as_ref().map_or(595.0, |x| x.width_pt);
            let h = info.as_ref().map_or(842.0, |x| x.height_pt);
            pages.push(Page::new_pdf(i, w, h));
        }
        self.pdf_backend.close(handle);

        let title = src
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("Imported.pdf")
            .to_string();
        let now = chrono::Utc::now();
        let doc = NoteDocument {
            id: doc_id,
            title,
            kind: DocumentKind::PdfDocument,
            folder_id,
            cover_color: ColorRgba::rgb(38, 92, 156),
            pages,
            pdf_asset_path: Some(dst),
            reading_colors: ReadingColors::default(),
            text_body: String::new(),
            created_at: now,
            modified_at: now,
            revisions: Default::default(),
        };
        if self.workspace.save_document(&doc).is_ok() {
            self.open_doc_by_str(&doc_id.as_str_hyphenated());
        }
    }

    fn export_pdf(&mut self, id_str: &str) {
        let Ok(uuid) = uuid::Uuid::parse_str(id_str) else {
            return;
        };
        let doc_id = DocId::from_uuid(uuid);
        let doc = if let Some(s) = self.sessions.get(&doc_id) {
            s.doc.clone()
        } else if let Ok(loaded) = self.workspace.load_document(doc_id) {
            loaded
        } else {
            return;
        };
        let default_name = format!("{}.annotated.pdf", doc.title.trim_end_matches(".pdf"));
        let Some(out_path) = rfd::FileDialog::new()
            .set_file_name(&default_name)
            .add_filter("PDF", &["pdf"])
            .save_file()
        else {
            return;
        };
        let overlays: Vec<ExportPageOverlay> = doc
            .pages
            .iter()
            .enumerate()
            .map(|(i, p)| {
                let mut strokes = Vec::new();
                for s in &p.strokes {
                    let points: Vec<_> = s.points.iter().map(|pt| pt.pos()).collect();
                    match s.tool {
                        ToolKind::Highlighter => strokes.push(ExportStroke {
                            points,
                            color: s.color,
                            width_pt: s.base_width_pt * 4.2,
                            is_highlighter: true,
                            capsules: Vec::new(),
                        }),
                        ToolKind::BallpointPen => strokes.push(ExportStroke {
                            points,
                            color: s.color,
                            width_pt: s.base_width_pt,
                            is_highlighter: false,
                            capsules: Vec::new(),
                        }),
                        _ => strokes.push(ExportStroke {
                            points,
                            color: s.color,
                            width_pt: s.base_width_pt,
                            is_highlighter: false,
                            capsules: build_stroke_segments(s)
                                .into_iter()
                                .map(|seg| ExportCapsule {
                                    p0: seg.p0,
                                    r0: seg.r0,
                                    p1: seg.p1,
                                    r1: seg.r1,
                                })
                                .collect(),
                        }),
                    }
                }
                let shapes = p
                    .shapes
                    .iter()
                    .map(|sh| ExportShape {
                        kind: match sh.kind {
                            ShapeKind::Line => ExportShapeKind::Line,
                            ShapeKind::Arrow => ExportShapeKind::Arrow,
                            ShapeKind::Rectangle => ExportShapeKind::Rectangle,
                            ShapeKind::Ellipse => ExportShapeKind::Ellipse,
                            ShapeKind::Triangle => ExportShapeKind::Triangle,
                            ShapeKind::Diamond => ExportShapeKind::Diamond,
                            ShapeKind::RoundedRectangle => ExportShapeKind::RoundedRectangle,
                            ShapeKind::ElbowArrow => ExportShapeKind::ElbowArrow,
                            ShapeKind::CurvedArrow => ExportShapeKind::CurvedArrow,
                            ShapeKind::CoordSystem2D => ExportShapeKind::CoordSystem2D,
                            ShapeKind::Grid => ExportShapeKind::Grid,
                        },
                        rect_pt: sh.rect_pt,
                        color: sh.color,
                        stroke_width_pt: sh.stroke_width_pt,
                        fill_color: sh.fill_color,
                    })
                    .collect();
                ExportPageOverlay {
                    page_index: i,
                    is_blank_inserted: matches!(p.background, PageBackground::Paper { .. }),
                    width_pt: p.width_pt,
                    height_pt: p.height_pt,
                    strokes,
                    highlights: Vec::new(),
                    shapes,
                }
            })
            .collect();

        match LopdfEditor::export_annotated_pdf(doc.pdf_asset_path.as_deref(), &overlays, &out_path) {
            Ok(()) => self.status_message = format!("Exported PDF: {}", out_path.display()),
            Err(e) => self.status_message = format!("Export failed: {e}"),
        }
    }

    fn export_minote(&mut self, id_str: &str) {
        let Ok(uuid) = uuid::Uuid::parse_str(id_str) else {
            return;
        };
        let doc_id = DocId::from_uuid(uuid);
        let doc = if let Some(s) = self.sessions.get(&doc_id) {
            s.doc.clone()
        } else if let Ok(loaded) = self.workspace.load_document(doc_id) {
            loaded
        } else {
            return;
        };
        let Some(out_path) = rfd::FileDialog::new()
            .set_file_name(format!("{}.minote", doc.title))
            .add_filter("MiNote Package", &["minote"])
            .save_file()
        else {
            return;
        };
        match self.workspace.export_minote_archive(&doc, &out_path) {
            Ok(()) => self.status_message = format!("Saved {}", out_path.display()),
            Err(e) => self.status_message = format!("Export error: {e}"),
        }
    }

    fn merge_pdfs(&mut self) {
        let Some(files) = rfd::FileDialog::new().add_filter("PDF", &["pdf"]).pick_files() else {
            return;
        };
        if files.len() < 2 {
            self.status_message = "Select at least 2 PDFs to merge".into();
            return;
        }
        let Some(out) = rfd::FileDialog::new()
            .set_file_name("merged.pdf")
            .add_filter("PDF", &["pdf"])
            .save_file()
        else {
            return;
        };
        let refs: Vec<&std::path::Path> = files.iter().map(|p| p.as_path()).collect();
        match LopdfEditor::merge_pdfs(&refs, &out) {
            Ok(()) => {
                self.status_message = format!("Merged {} PDFs", files.len());
                self.import_pdf_path(&out, None);
            }
            Err(e) => self.status_message = format!("Merge failed: {e}"),
        }
    }

    fn split_current_pdf(&mut self) {
        let Some(id) = self.active_doc_id else {
            return;
        };
        let Some(s) = self.sessions.get(&id) else {
            return;
        };
        let Some(src) = &s.doc.pdf_asset_path else {
            return;
        };
        let page_num = (s.viewport.current_page as u32) + 1;
        let Some(out) = rfd::FileDialog::new()
            .set_file_name(format!("split_page_{page_num}.pdf"))
            .add_filter("PDF", &["pdf"])
            .save_file()
        else {
            return;
        };
        match LopdfEditor::split_pdf(src, &[page_num], &out) {
            Ok(()) => self.status_message = format!("Extracted page {page_num}"),
            Err(e) => self.status_message = format!("Split failed: {e}"),
        }
    }

    pub(crate) fn request_visible_pdf_tiles(&mut self) {
        let Some(doc_id) = self.active_doc_id else {
            return;
        };
        let Some(session) = self.sessions.get(&doc_id) else {
            return;
        };
        let Some(pdf_path) = &session.doc.pdf_asset_path else {
            return;
        };
        let doc_key = doc_id.as_str_hyphenated();
        let preset = session.doc.reading_colors.preset as u8;
        let specs = session
            .viewport
            .required_pdf_tiles(&session.doc.pages, self.dpi_scale);
        for spec in specs {
            let quant = (spec.scale * 100.0).round() as u32;
            let key = CachedTileKey {
                doc_key: doc_key.clone(),
                page_index: spec.pdf_page_index,
                scale_quantized: quant,
                tile: spec.tile,
                reading_preset: preset,
                revision_tag: 0,
            };
            let missing = self
                .tile_cache
                .lock()
                .map_or(true, |mut tc| tc.get(&key).is_none());
            if missing {
                self.pdf_pool.submit(
                    doc_key.clone(),
                    PdfSource::Path(pdf_path.clone()),
                    RenderRequest {
                        page: spec.pdf_page_index,
                        scale: spec.scale,
                        tile: spec.tile,
                        reading_colors: session.doc.reading_colors,
                        revision_tag: 0,
                        preview: spec.tile.is_none(),
                    },
                );
            }
        }
    }

    pub(crate) fn poll_pdf(&mut self) -> bool {
        let mut changed = false;
        let _ = self.pdf_wakeup.swap(false, Ordering::AcqRel);
        while let Some(job) = self.pdf_pool.try_recv() {
            if let Ok(res) = job.result {
                let quant = (res.scale * 100.0).round() as u32;
                let preset = self
                    .active_doc_id
                    .and_then(|id| self.sessions.get(&id))
                    .map_or(0, |s| s.doc.reading_colors.preset as u8);
                let key = CachedTileKey {
                    doc_key: job.doc_key,
                    page_index: res.page,
                    scale_quantized: quant,
                    tile: res.tile,
                    reading_preset: preset,
                    revision_tag: 0,
                };
                if let Ok(mut tc) = self.tile_cache.lock() {
                    tc.insert(
                        key,
                        TileEntry {
                            width: res.width,
                            height: res.height,
                            rgba_premul: res.rgba_premul,
                        },
                    );
                }
                changed = true;
            }
        }
        if !self.laser_trail.is_empty() {
            let now_ms = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map_or(0, |d| d.as_millis() as u64);
            let before = self.laser_trail.len();
            self.laser_trail
                .retain(|p| now_ms.saturating_sub(p.created_ms) < 1200);
            if self.laser_trail.len() != before {
                changed = true;
            }
        }
        if changed {
            self.pdf_epoch = self.pdf_epoch.wrapping_add(1);
            self.dirty_canvas = true;
        }
        changed
    }
}
