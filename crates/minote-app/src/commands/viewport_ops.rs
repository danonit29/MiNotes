//! Viewport navigation, zoom/layout, page manipulation, PDF search, and quick-insert handlers.

use minote_core::{
    ObjectId, PageId, PagePoint, PaperColor, PaperSize, PaperTemplate, ScreenPoint, ToolKind,
};
use minote_engine::{DocumentKind, Page, PageBackground, PageLayoutMode, ShapeKind, ZoomFit};
use minote_pdf::{PdfBackend, ReadingPreset};
use minote_storage::DocumentCommand;

use crate::{MiNoteEngineHandle, PALETTE};

impl MiNoteEngineHandle {
    pub(super) fn apply_undo_redo(&mut self, is_redo: bool) {
        self.reset_transient_selection();
        self.stroke_builder.active = None;
        self.active_pen_xform = None;
        let changed = if let Some(id) = self.active_doc_id
            && let Some(s) = self.sessions.get_mut(&id)
            && {
                let jp = self.workspace.journal_path(id);
                if is_redo {
                    s.history.redo_with_journal(&mut s.doc, Some(&jp))
                } else {
                    s.history.undo_with_journal(&mut s.doc, Some(&jp))
                }
            }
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

    pub(super) fn zoom_step(&mut self, factor: f32) {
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

    pub(super) fn zoom_fit(&mut self, fit: ZoomFit) {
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
                s.viewport.fit = fit;
                s.viewport.fit_and_center(&s.doc.pages);
            }
            self.request_visible_pdf_tiles();
            self.dirty_canvas = true;
        }
    }

    pub(super) fn cycle_layout(&mut self) {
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

    pub(super) fn cycle_reading_mode(&mut self) {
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

    pub(super) fn insert_blank_page(&mut self) {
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

    pub(super) fn duplicate_current_page(&mut self) {
        if let Some(id) = self.active_doc_id {
            self.hydrate_visible_pages(id);
            if let Some(s) = self.sessions.get_mut(&id) {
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

    pub(super) fn rotate_current_page(&mut self) {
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

    pub(super) fn search_pdf(&mut self, query: &str) {
        if let Some(id) = self.active_doc_id
            && let Some(s) = self.sessions.get_mut(&id)
            && let Some(handle) = s.pdf_handle
        {
            s.search_hits = self
                .pdf_backend
                .search(handle, query, false)
                .unwrap_or_default();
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

    pub(super) fn insert_quick_shape(&mut self, kind: &str) {
        if let Some(id) = self.active_doc_id
            && let Some(s) = self.sessions.get_mut(&id)
        {
            let page_idx = s.viewport.current_page;
            if let Some(page) = s.doc.pages.get(page_idx) {
                let cx = page.width_pt * 0.5;
                let cy = page.height_pt * 0.5;
                let shape_kind = match kind {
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

    pub(super) fn insert_image_from_path(
        &mut self,
        src_path: &std::path::Path,
        x: Option<f32>,
        y: Option<f32>,
    ) {
        if let Some(id) = self.active_doc_id {
            let assets_dir = self.workspace.doc_dir(id).join("assets");
            let jp = self.workspace.journal_path(id);
            if let Some(s) = self.sessions.get_mut(&id) {
                let target_screen = ScreenPoint {
                    x: x.unwrap_or(s.viewport.viewport_w * 0.5),
                    y: y.unwrap_or(s.viewport.viewport_h * 0.5),
                };
                let (page_idx, page_pt) = s
                    .viewport
                    .hit_test_page_with_xform(&s.doc.pages, target_screen)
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
                            .map_or(PagePoint::new(200.0, 200.0), |p| {
                                PagePoint::new(p.width_pt * 0.5, p.height_pt * 0.5)
                            });
                        (idx, pt)
                    });
                if let Some(img) = crate::input::pen_input::insert_image_from_path_at(
                    &assets_dir,
                    &jp,
                    s,
                    page_idx,
                    page_pt,
                    src_path,
                ) {
                    self.lasso.clear();
                    self.lasso.page_index = Some(page_idx);
                    self.lasso.selected_images.push(img.id);
                    self.lasso.selected_bounds = Some(img.rect_pt);
                    self.active_tool = ToolKind::Lasso;
                    self.status_message = "Inserted image".to_string();
                    self.dirty_canvas = true;
                } else {
                    self.set_status("Failed to insert image", true);
                }
            }
        }
    }

    pub(super) fn insert_image_from_dialog(&mut self) {
        if let Some(id) = self.active_doc_id {
            let assets_dir = self.workspace.doc_dir(id).join("assets");
            let jp = self.workspace.journal_path(id);
            if let Some(s) = self.sessions.get_mut(&id) {
                let center_screen = ScreenPoint {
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
                            .map_or(PagePoint::new(200.0, 200.0), |p| {
                                PagePoint::new(p.width_pt * 0.5, p.height_pt * 0.5)
                            });
                        (idx, pt)
                    });
                if let Some(img) = crate::input::pen_input::insert_image_dialog_at(
                    self.file_dialog.as_ref(),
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
