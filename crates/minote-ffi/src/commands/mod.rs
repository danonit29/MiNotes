//! Engine JSON command execution, document/PDF management and export handlers.

mod doc_ops;
mod export_ops;
mod text_ops;

use minote_core::{
    ColorRgba, DocId, FolderId, ObjectId, PageId, PaperColor, PaperSize, PaperTemplate,
    PenBackendMode, ScreenPoint, ThemeMode, ToolKind, pen::PenButtonAction,
};
use minote_engine::{
    DocumentKind, FolderItem, LibraryFilter, Page, PageBackground, PageLayoutMode, ShapeKind,
    ShapeStrokeStyle, ZoomFit,
};
use minote_pdf::{PdfBackend, ReadingPreset};
use minote_storage::DocumentCommand;

use crate::bridge::dto::EngineCommand;
use crate::input::shape_ops::shape_kind_from_str;
use crate::{MiNoteEngineHandle, PALETTE};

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
                if let Some(prev_id) = self.active_doc_id
                    && prev_id.as_str_hyphenated() != id
                {
                    self.update_cover_thumb(prev_id);
                }
                self.reset_transient_selection();
                self.open_doc_by_str(&id);
            }
            EngineCommand::CloseTab { id } => {
                self.close_tab_by_str(&id);
            }
            EngineCommand::GoHome => {
                self.save_all_open();
                if let Some(doc_id) = self.active_doc_id {
                    self.update_cover_thumb(doc_id);
                }
                self.active_doc_id = None;
                self.frame_buffer = Vec::new();
                self.page_cache.clear_all_including_frame();
                self.render_worker.clear_caches();
            }
            EngineCommand::CreateNew { kind } => {
                self.create_new_item(&kind);
            }
            EngineCommand::CreateFolder { name, r, g, b } => {
                let trimmed = name.trim();
                if !trimmed.is_empty() {
                    let item = FolderItem {
                        id: FolderId::new(),
                        name: trimmed.to_string(),
                        parent_id: None,
                        item_count: 0,
                        color: ColorRgba::rgb(
                            r.unwrap_or(245),
                            g.unwrap_or(194),
                            b.unwrap_or(66),
                        ),
                        is_favorite: false,
                    };
                    let _ = self.workspace.db.upsert_folder(&item);
                }
            }
            EngineCommand::SetFolderColor { id, r, g, b } => {
                if let Ok(u) = uuid::Uuid::parse_str(&id) {
                    let _ = self
                        .workspace
                        .db
                        .set_folder_color(FolderId::from_uuid(u), ColorRgba::rgb(r, g, b));
                }
            }
            EngineCommand::ToggleFolderFavorite { id } => {
                if let Ok(u) = uuid::Uuid::parse_str(&id) {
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
            EngineCommand::RenameFolder { id, name } => {
                let trimmed = name.trim();
                if !trimmed.is_empty()
                    && let Ok(u) = uuid::Uuid::parse_str(&id)
                {
                    let _ = self
                        .workspace
                        .db
                        .rename_folder(FolderId::from_uuid(u), trimmed);
                }
            }
            EngineCommand::DeleteFolder { id } => {
                if let Ok(u) = uuid::Uuid::parse_str(&id) {
                    let fid = FolderId::from_uuid(u);
                    let _ = self.workspace.db.delete_folder(fid);
                    if self.filter == LibraryFilter::Folder(fid) {
                        self.filter = LibraryFilter::AllDocuments;
                    }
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
                        let _ = self
                            .workspace
                            .save_document_selective(&s.doc, &s.unhydrated_page_ids);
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
            EngineCommand::MoveDocuments { ids, folder_id } => {
                self.move_docs_to_folder(&ids, folder_id.as_deref());
            }
            EngineCommand::DuplicateDocuments { ids } => {
                self.duplicate_docs(&ids);
            }
            EngineCommand::ExportPdf { id } => {
                self.export_pdf(&id);
            }
            EngineCommand::ExportMinote { id } => {
                self.export_minote(&id);
            }
            EngineCommand::ExportImage {
                id,
                scope,
                format,
                dpi,
                use_reading_colors,
            } => {
                self.export_image(&id, &scope, &format, dpi, use_reading_colors);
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
                        _ => ToolKind::BallpointPen,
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
                self.stroke_builder.active = None;
                self.active_pen_xform = None;
                let changed = if let Some(id) = self.active_doc_id
                    && let Some(s) = self.sessions.get_mut(&id)
                    && s.history.undo(&mut s.doc)
                {
                    s.doc.modified_at = chrono::Utc::now();
                    if !s.doc.pages.is_empty() && s.viewport.current_page >= s.doc.pages.len() {
                        s.viewport.current_page = s.doc.pages.len() - 1;
                    }
                    true
                } else {
                    false
                };
                if changed {
                    self.request_visible_pdf_tiles();
                    self.dirty_canvas = true;
                }
            }
            EngineCommand::Redo => {
                self.reset_transient_selection();
                self.stroke_builder.active = None;
                self.active_pen_xform = None;
                let changed = if let Some(id) = self.active_doc_id
                    && let Some(s) = self.sessions.get_mut(&id)
                    && s.history.redo(&mut s.doc)
                {
                    s.doc.modified_at = chrono::Utc::now();
                    if !s.doc.pages.is_empty() && s.viewport.current_page >= s.doc.pages.len() {
                        s.viewport.current_page = s.doc.pages.len() - 1;
                    }
                    true
                } else {
                    false
                };
                if changed {
                    self.request_visible_pdf_tiles();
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
                        s.viewport.fit_and_center(&s.doc.pages);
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
                        s.viewport.fit_and_center(&s.doc.pages);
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
                    s.viewport.fit_and_center(&s.doc.pages);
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
            EngineCommand::DuplicatePage => {
                if let Some(id) = self.active_doc_id {
                    self.hydrate_visible_pages(id);
                    if let Some(s) = self.sessions.get_mut(&id)
                {
                    let cur = s.viewport.current_page;
                    if let Some(src) = s.doc.pages.get(cur) {
                        let mut cloned = src.clone();
                        cloned.id = PageId::new();
                        cloned.rebuild_spatial_index();
                        let insert_at = cur + 1;
                        let jp = self.workspace.journal_path(id);
                        s.history.execute(
                            DocumentCommand::InsertPage {
                                page_index: insert_at,
                                page: cloned,
                            },
                            &mut s.doc,
                            Some(&jp),
                        );
                        s.viewport.go_to_page(&s.doc.pages, insert_at, true);
                        self.request_visible_pdf_tiles();
                        self.dirty_canvas = true;
                    }
                }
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
            EngineCommand::AddTextAt {
                x,
                y,
                text,
                font_size_pt,
                bold,
            } => {
                self.add_quick_text_at(x, y, text, font_size_pt, bold);
            }
            EngineCommand::OpenTextAt {
                x,
                y,
                only_existing,
            } => {
                self.open_text_at(x, y, only_existing);
            }
            EngineCommand::SetEditingTextBounds {
                page_index,
                id,
                rect_pt,
            } => {
                self.set_editing_text_bounds(page_index, &id, rect_pt);
            }
            EngineCommand::CommitTextObject {
                page_index,
                id,
                rect_pt,
                text,
                color_rgba,
                font_size_pt,
                bold,
                italic,
                align,
                font_family,
                bg_color,
                border_color,
                bullet_list,
                rotation_rad,
                spans,
            } => {
                self.commit_text_object(
                    text_ops::TextUpsertArgs {
                        page_index,
                        id,
                        rect_pt,
                        text,
                        color_rgba,
                        font_size_pt,
                        bold,
                        italic,
                        align,
                        font_family,
                        bg_color,
                        border_color,
                        bullet_list,
                        rotation_rad,
                        spans,
                    },
                    true,
                );
            }
            EngineCommand::DuplicateTextObject {
                page_index,
                id,
                rect_pt,
                text,
                color_rgba,
                font_size_pt,
                bold,
                italic,
                align,
                font_family,
                bg_color,
                border_color,
                bullet_list,
                rotation_rad,
                spans,
            } => {
                self.duplicate_text_object(text_ops::TextUpsertArgs {
                    page_index,
                    id,
                    rect_pt,
                    text,
                    color_rgba,
                    font_size_pt,
                    bold,
                    italic,
                    align,
                    font_family,
                    bg_color,
                    border_color,
                    bullet_list,
                    rotation_rad,
                    spans,
                });
            }
            EngineCommand::PasteTextObject {
                width_pt,
                height_pt,
                text,
                color_rgba,
                font_size_pt,
                bold,
                italic,
                align,
                font_family,
                bg_color,
                border_color,
                bullet_list,
                rotation_rad,
                spans,
                x,
                y,
            } => {
                self.paste_text_object(
                    width_pt,
                    height_pt,
                    text_ops::TextUpsertArgs {
                        page_index: 0,
                        id: String::new(),
                        rect_pt: [0.0, 0.0, width_pt, height_pt],
                        text,
                        color_rgba,
                        font_size_pt,
                        bold,
                        italic,
                        align,
                        font_family,
                        bg_color,
                        border_color,
                        bullet_list,
                        rotation_rad,
                        spans,
                    },
                    x,
                    y,
                );
            }
            EngineCommand::DeleteTextObject { page_index, id } => {
                self.delete_text_object(page_index, &id);
            }
            EngineCommand::CancelEditingText => {
                self.editing_text = None;
                self.dirty_canvas = true;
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
                draw_and_hold_enabled,
                draw_and_hold_ms,
                auto_fix_shapes_on_lift,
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
                self.settings.pen.draw_and_hold_enabled = draw_and_hold_enabled;
                self.settings.pen.draw_and_hold_ms = draw_and_hold_ms.clamp(500, 1000);
                self.settings.pen.auto_fix_shapes_on_lift = auto_fix_shapes_on_lift;
                let _ = self.workspace.save_settings(&self.settings);
            }
            EngineCommand::SaveAll => {
                self.save_all_open();
            }
            EngineCommand::SaveAllQuiet => {
                self.save_all_open_quiet_async();
            }
            EngineCommand::SelectShapeTool { kind } => {
                self.reset_transient_selection();
                self.active_shape_kind = shape_kind_from_str(&kind);
                self.active_tool = ToolKind::Shape;
                self.dirty_canvas = true;
            }
            EngineCommand::SetShapeStrokeStyle { style } => {
                self.active_shape_style = match style.as_str() {
                    "dashed" => ShapeStrokeStyle::Dashed,
                    "dotted" => ShapeStrokeStyle::Dotted,
                    _ => ShapeStrokeStyle::Solid,
                };
                self.dirty_canvas = true;
            }
            EngineCommand::ToggleShapeFill => {
                self.shape_fill_enabled = !self.shape_fill_enabled;
                self.dirty_canvas = true;
            }
            EngineCommand::SetEraserRadius { radius_pt } => {
                self.eraser_radius_pt = radius_pt.clamp(4.0, 48.0);
            }
            EngineCommand::ToggleStraightHighlighter => {
                self.straight_highlighter = !self.straight_highlighter;
                self.stroke_builder.smart_highlighter = self.straight_highlighter;
            }
            EngineCommand::SnapLiveStrokeToLine => {
                if self.stroke_builder.lock_straight_line() {
                    self.dirty_canvas = true;
                }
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
                            stroke_style: self.active_shape_style,
                            ..Default::default()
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
            EngineCommand::InsertImage => {
                if let Some(id) = self.active_doc_id {
                    let assets_dir = self.workspace.doc_dir(id).join("assets");
                    let jp = self.workspace.journal_path(id);
                    if let Some(s) = self.sessions.get_mut(&id) {
                        let center_screen = minote_core::ScreenPoint {
                            x: s.viewport.viewport_w * 0.5,
                            y: s.viewport.viewport_h * 0.5,
                        };
                        let (page_idx, page_pt) = s
                            .viewport
                            .hit_test_page_with_xform(&s.doc.pages, center_screen)
                            .map(|(idx, pt, _)| (idx, pt))
                            .unwrap_or_else(|| {
                                let idx = s
                                    .viewport
                                    .current_page
                                    .min(s.doc.pages.len().saturating_sub(1));
                                let pt = s
                                    .doc
                                    .pages
                                    .get(idx)
                                    .map_or(minote_core::PagePoint::new(200.0, 200.0), |p| {
                                        minote_core::PagePoint::new(p.width_pt * 0.5, p.height_pt * 0.5)
                                    });
                                (idx, pt)
                            });
                        if let Some(img) = crate::input::pen_input::insert_image_dialog_at(
                            &assets_dir,
                            &jp,
                            s,
                            page_idx,
                            page_pt,
                        ) {
                            self.lasso.clear();
                            self.lasso.page_index = Some(page_idx);
                            self.lasso.selected_images.push(img.id);
                            self.lasso.selected_bounds = Some(img.rect_pt);
                            self.active_tool = ToolKind::Lasso;
                            self.status_message = "Inserted image".to_string();
                            self.dirty_canvas = true;
                        }
                    }
                }
            }
        }
    }
}
