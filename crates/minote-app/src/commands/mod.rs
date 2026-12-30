//! Engine JSON command dispatcher delegating to domain-specific command handler modules.

mod doc_ops;
mod export_ops;
mod folder_ops;
mod pdf_poll_ops;
mod text_ops;
mod viewport_ops;

use minote_core::{PenBackendMode, ThemeMode, ToolKind, pen::PenButtonAction};
use minote_engine::{ShapeStrokeStyle, ZoomFit};
use minote_pdf::{AutoPdfBackend, PdfBackend, PdfBackendKind, PdfRenderPool, PdfSource};

use crate::bridge::dto::EngineCommand;
use crate::input::shape_ops::shape_kind_from_str;
use crate::{MiNoteEngineHandle, OpenDocSession, PALETTE};

pub(crate) fn toggle_page_bookmark(s: &mut OpenDocSession, index: usize) -> bool {
    let Some(p) = s.doc.pages.get_mut(index) else {
        return false;
    };
    p.bookmarked = !p.bookmarked;
    s.doc.revisions.bump(index);
    s.doc.modified_at = chrono::Utc::now();
    true
}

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
                self.set_library_filter(&filter, &folder_id);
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
                self.create_folder(&name, r, g, b);
            }
            EngineCommand::SetFolderColor { id, r, g, b } => {
                self.set_folder_color(&id, r, g, b);
            }
            EngineCommand::ToggleFolderFavorite { id } => {
                self.toggle_folder_favorite(&id);
            }
            EngineCommand::RenameFolder { id, name } => {
                self.rename_folder(&id, &name);
            }
            EngineCommand::DeleteFolder { id } => {
                self.delete_folder(&id);
            }
            EngineCommand::ToggleFavorite { id } => {
                self.toggle_document_favorite(&id);
            }
            EngineCommand::RenameDocument { id, title } => {
                self.rename_document(&id, &title);
            }
            EngineCommand::MoveToTrash { id } => {
                self.set_document_trashed(&id, true);
            }
            EngineCommand::RestoreFromTrash { id } => {
                self.set_document_trashed(&id, false);
            }
            EngineCommand::DeleteForever { id } => {
                self.delete_document_forever(&id);
            }
            EngineCommand::MoveDocuments { ids, folder_id } => {
                self.move_docs_to_folder(&ids, folder_id.as_deref());
            }
            EngineCommand::DuplicateDocuments { ids } => {
                self.duplicate_docs(&ids);
            }
            EngineCommand::ExportPdf { id } => self.export_pdf(&id),
            EngineCommand::ExportPdfToPath { id, out_path } => {
                self.export_pdf_to_path(&id, std::path::Path::new(&out_path));
            }
            EngineCommand::ExportMinote { id } => self.export_minote(&id),
            EngineCommand::ExportMinoteToPath { id, out_path } => {
                self.export_minote_to_path(&id, std::path::Path::new(&out_path));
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
            EngineCommand::ExportImageToPath {
                id,
                out_path,
                scope,
                format,
                dpi,
                use_reading_colors,
            } => {
                self.export_image_to_path(
                    &id,
                    std::path::Path::new(&out_path),
                    &scope,
                    &format,
                    dpi,
                    use_reading_colors,
                );
            }
            EngineCommand::MergePdf => self.merge_pdfs(),
            EngineCommand::MergePdfPaths { paths, out_path } => {
                let pbufs: Vec<std::path::PathBuf> =
                    paths.into_iter().map(std::path::PathBuf::from).collect();
                self.merge_pdfs_to_path(&pbufs, std::path::Path::new(&out_path));
            }
            EngineCommand::SplitPdf => self.split_current_pdf(),
            EngineCommand::SplitPdfToPath { out_path } => {
                self.split_current_pdf_to_path(std::path::Path::new(&out_path));
            }
            EngineCommand::ImportFilePath { path } => {
                self.import_file_from_path(std::path::Path::new(&path));
            }
            EngineCommand::InsertImagePath { path, x, y } => {
                self.insert_image_from_path(std::path::Path::new(&path), x, y);
            }
            EngineCommand::SelectTool { tool } => {
                if tool == "ruler" {
                    self.ruler.visible = !self.ruler.visible;
                } else {
                    if tool != "lasso" && tool != "hand" {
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
            EngineCommand::Undo => self.apply_undo_redo(false),
            EngineCommand::Redo => self.apply_undo_redo(true),
            EngineCommand::ZoomStep { factor } => self.zoom_step(factor),
            EngineCommand::ZoomFitWidth => self.zoom_fit(ZoomFit::FitWidth),
            EngineCommand::ZoomFitPage => self.zoom_fit(ZoomFit::FitPage),
            EngineCommand::ResetViewportOrigin => {
                if let Some(id) = self.active_doc_id
                    && let Some(s) = self.sessions.get_mut(&id)
                {
                    s.viewport.reset_origin();
                    self.dirty_canvas = true;
                }
            }
            EngineCommand::CycleLayout => self.cycle_layout(),
            EngineCommand::ToggleGaps => {
                if let Some(id) = self.active_doc_id
                    && let Some(s) = self.sessions.get_mut(&id)
                {
                    s.viewport.show_gaps = !s.viewport.show_gaps;
                    self.dirty_canvas = true;
                }
            }
            EngineCommand::CycleReadingMode => self.cycle_reading_mode(),
            EngineCommand::InsertBlankPage => self.insert_blank_page(),
            EngineCommand::DuplicatePage => self.duplicate_current_page(),
            EngineCommand::RotateCurrentPage => self.rotate_current_page(),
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
                    && toggle_page_bookmark(s, index)
                {
                    self.dirty_canvas = true;
                }
            }
            EngineCommand::SearchPdf { query } => self.search_pdf(&query),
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
            EngineCommand::SetPdfBackend { backend } => {
                let kind = PdfBackendKind::from_setting_str(&backend);
                self.settings.pdf_backend = kind.as_setting_str().to_string();
                let _ = self.workspace.save_settings(&self.settings);
                for session in self.sessions.values_mut() {
                    if let Some(handle) = session.pdf_handle.take() {
                        self.pdf_backend.close(handle);
                    }
                }
                self.pdf_backend = AutoPdfBackend::with_kind(kind);
                let wakeup_clone = self.pdf_wakeup.clone();
                self.pdf_pool = PdfRenderPool::new_with_kind(2, kind, move || {
                    wakeup_clone.store(true, std::sync::atomic::Ordering::Release);
                });
                for session in self.sessions.values_mut() {
                    if let Some(pdf_path) = session.doc.pdf_asset_path.clone()
                        && let Ok(handle) = self.pdf_backend.open(PdfSource::Path(pdf_path))
                    {
                        session.pdf_handle = Some(handle);
                    }
                }
                self.pdf_epoch = self.pdf_epoch.wrapping_add(1);
                self.page_pdf_epochs.clear();
                if let Ok(mut tc) = self.tile_cache.lock() {
                    tc.clear();
                }
                self.request_visible_pdf_tiles();
                self.dirty_canvas = true;
            }
            EngineCommand::SaveAll => self.save_all_open(),
            EngineCommand::SaveAllQuiet => self.save_all_open_quiet_async(),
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
            EngineCommand::ToggleEraserDeletesTape => {
                self.eraser_deletes_tape = !self.eraser_deletes_tape;
            }
            EngineCommand::SetTapeHeight { height_pt } => {
                self.tape_height_pt = height_pt.clamp(12.0, 72.0);
            }
            EngineCommand::SetTapeColor { rgba } => {
                self.tape_color = minote_core::ColorRgba::new(rgba[0], rgba[1], rgba[2], rgba[3]);
            }
            EngineCommand::ToggleTapeAtScreen { x, y } => {
                let _ = self.toggle_tape_at_screen(x, y);
            }
            EngineCommand::SelectObjectAtScreen { x, y, only_tapes } => {
                let _ = self.select_object_at_screen(x, y, only_tapes);
            }
            EngineCommand::ToggleSelectedTapes => {
                self.toggle_selected_tapes();
            }
            EngineCommand::RecolorSelectedTapes { rgba } => {
                self.recolor_selected_tapes(minote_core::ColorRgba::new(
                    rgba[0], rgba[1], rgba[2], rgba[3],
                ));
            }
            EngineCommand::ClearSelection => {
                if self.lasso.has_selection() {
                    self.lasso.clear();
                    self.dirty_canvas = true;
                }
            }
            EngineCommand::CoverAllTapes | EngineCommand::RevealAllTapes => {
                let revealed = matches!(cmd, EngineCommand::RevealAllTapes);
                if let Some(doc_id) = self.active_doc_id
                    && let Some(session) = self.sessions.get_mut(&doc_id)
                {
                    let page_idx = session.viewport.current_page;
                    if let Some(page) = session.doc.pages.get(page_idx)
                        && page.tapes.iter().any(|t| t.revealed != revealed)
                    {
                        let before = page.tapes.clone();
                        let after: Vec<_> = before
                            .iter()
                            .cloned()
                            .map(|mut t| {
                                t.revealed = revealed;
                                t
                            })
                            .collect();
                        let jp = self.workspace.journal_path(doc_id);
                        session.history.execute(
                            minote_storage::DocumentCommand::ReplacePageTapes {
                                page_index: page_idx,
                                before,
                                after,
                            },
                            &mut session.doc,
                            Some(&jp),
                        );
                        self.dirty_canvas = true;
                    }
                }
            }
            EngineCommand::ClearAllTapes => {
                if let Some(doc_id) = self.active_doc_id
                    && let Some(session) = self.sessions.get_mut(&doc_id)
                {
                    let page_idx = session.viewport.current_page;
                    if let Some(page) = session.doc.pages.get(page_idx)
                        && !page.tapes.is_empty()
                    {
                        let before = page.tapes.clone();
                        let jp = self.workspace.journal_path(doc_id);
                        session.history.execute(
                            minote_storage::DocumentCommand::ReplacePageTapes {
                                page_index: page_idx,
                                before,
                                after: Vec::new(),
                            },
                            &mut session.doc,
                            Some(&jp),
                        );
                        self.dirty_canvas = true;
                    }
                }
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
            EngineCommand::DeleteSelection => self.delete_lasso_selection(),
            EngineCommand::InsertShape { kind } => self.insert_quick_shape(&kind),
            EngineCommand::InsertImage => self.insert_image_from_dialog(),
        }
    }
}
