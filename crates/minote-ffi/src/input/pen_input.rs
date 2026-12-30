//! Pen/stylus input routing, active shape drag, and ink stroke finishing.

use std::time::{SystemTime, UNIX_EPOCH};

use minote_core::{ObjectId, PagePoint, PenSample, PointerKind, ScreenPoint, ToolKind, pen::PenButtonAction};
use minote_engine::{
    ImageObject, LaserTrailPoint, PageLayoutMode, ShapeObject, TapeObject, recognize_smart_shape,
};
use minote_graphics::probe_image_natural_size;
use minote_storage::DocumentCommand;

use crate::input::eraser_ops::handle_eraser_point;
use crate::input::lasso_ops::handle_lasso_point;
use crate::input::shape_ops::build_drag_shape;
use crate::{MiNoteEngineHandle, PALETTE};

pub(crate) const PALM_REJECTION_WINDOW_US: u64 = 300_000;

pub(crate) fn is_touch_blocked_by_palm_rejection(
    palm_rejection_enabled: bool,
    sample_kind: PointerKind,
    stroke_active: bool,
    last_stylus_event_us: u64,
    sample_ts_us: u64,
) -> bool {
    if !palm_rejection_enabled || sample_kind != PointerKind::Touch {
        return false;
    }
    if stroke_active {
        return true;
    }
    last_stylus_event_us > 0
        && sample_ts_us >= last_stylus_event_us
        && sample_ts_us - last_stylus_event_us < PALM_REJECTION_WINDOW_US
}

impl MiNoteEngineHandle {
    pub(crate) fn reset_transient_selection(&mut self) {
        self.lasso.clear();
        self.lasso_transform = None;
        self.shape_drag = None;
        self.tape_drag = None;
        self.editing_text = None;
    }

    pub(crate) fn find_tape_hit(
        page: &minote_engine::Page,
        page_pt: PagePoint,
    ) -> Option<(ObjectId, bool)> {
        const MIN_HIT_PAD_PT: f32 = 8.0;
        const MIN_TOUCH_SPAN_PT: f32 = 44.0;
        page.tapes.iter().rev().find_map(|t| {
            let mut x0 = t.rect_pt[0].min(t.rect_pt[2]);
            let mut x1 = t.rect_pt[0].max(t.rect_pt[2]);
            let mut y0 = t.rect_pt[1].min(t.rect_pt[3]);
            let mut y1 = t.rect_pt[1].max(t.rect_pt[3]);
            let cx = (x0 + x1) * 0.5;
            let cy = (y0 + y1) * 0.5;
            let hw = ((x1 - x0) * 0.5 + MIN_HIT_PAD_PT).max(MIN_TOUCH_SPAN_PT * 0.5);
            let hh = ((y1 - y0) * 0.5 + MIN_HIT_PAD_PT).max(MIN_TOUCH_SPAN_PT * 0.5);
            x0 = cx - hw;
            x1 = cx + hw;
            y0 = cy - hh;
            y1 = cy + hh;
            if page_pt.x >= x0 && page_pt.x <= x1 && page_pt.y >= y0 && page_pt.y <= y1 {
                Some((t.id, t.revealed))
            } else {
                None
            }
        })
    }

    pub(crate) fn toggle_tape_at_screen(&mut self, x: f32, y: f32) -> bool {
        let Some(doc_id) = self.active_doc_id else {
            return false;
        };
        let Some(session) = self.sessions.get_mut(&doc_id) else {
            return false;
        };
        let sp = ScreenPoint { x, y };
        let Some((page_idx, page_pt)) = session.viewport.hit_test_page(&session.doc.pages, sp)
        else {
            return false;
        };
        let Some(page) = session.doc.pages.get(page_idx) else {
            return false;
        };
        let Some((tape_id, was_revealed)) = Self::find_tape_hit(page, page_pt) else {
            return false;
        };
        let jp = self.workspace.journal_path(doc_id);
        session.history.execute(
            DocumentCommand::ToggleTape {
                page_index: page_idx,
                tape_id,
                new_revealed: !was_revealed,
            },
            &mut session.doc,
            Some(&jp),
        );
        self.tape_toggle_seq = self.tape_toggle_seq.wrapping_add(1);
        self.dirty_canvas = true;
        true
    }

    pub(crate) fn selected_tapes_all_revealed(&self) -> bool {
        if self.lasso.selected_tapes.is_empty() {
            return false;
        }
        let Some(page_idx) = self.lasso.page_index else {
            return false;
        };
        let Some(doc_id) = self.active_doc_id else {
            return false;
        };
        let Some(session) = self.sessions.get(&doc_id) else {
            return false;
        };
        let Some(page) = session.doc.pages.get(page_idx) else {
            return false;
        };
        let mut any = false;
        for tp in page
            .tapes
            .iter()
            .filter(|t| self.lasso.selected_tapes.contains(&t.id))
        {
            any = true;
            if !tp.revealed {
                return false;
            }
        }
        any
    }

    pub(crate) fn select_object_at_screen(&mut self, x: f32, y: f32, only_tapes: bool) -> bool {
        let Some(doc_id) = self.active_doc_id else {
            return false;
        };
        self.hydrate_visible_pages(doc_id);
        let Some(page_idx_and_pt) = (|| {
            let session = self.sessions.get(&doc_id)?;
            let sp = ScreenPoint { x, y };
            session.viewport.hit_test_page(&session.doc.pages, sp)
        })() else {
            self.lasso_transform = None;
            if !only_tapes && self.lasso.has_selection() {
                self.lasso.clear();
                self.dirty_canvas = true;
            }
            return false;
        };
        let (page_idx, page_pt) = page_idx_and_pt;
        self.lasso_transform = None;
        let toggle_target = if !only_tapes
            && self.lasso.page_index == Some(page_idx)
            && self.lasso.selected_tapes.len() == 1
            && self.lasso.selected_strokes.is_empty()
            && self.lasso.selected_shapes.is_empty()
            && self.lasso.selected_texts.is_empty()
            && self.lasso.selected_images.is_empty()
        {
            let selected_id = self.lasso.selected_tapes[0];
            self.sessions
                .get(&doc_id)
                .and_then(|s| s.doc.pages.get(page_idx))
                .and_then(|page| Self::find_tape_hit(page, page_pt))
                .filter(|(id, _)| *id == selected_id)
        } else {
            None
        };
        if let Some((tape_id, was_revealed)) = toggle_target {
            let jp = self.workspace.journal_path(doc_id);
            if let Some(session_mut) = self.sessions.get_mut(&doc_id) {
                session_mut.history.execute(
                    DocumentCommand::ToggleTape {
                        page_index: page_idx,
                        tape_id,
                        new_revealed: !was_revealed,
                    },
                    &mut session_mut.doc,
                    Some(&jp),
                );
            }
            self.tape_toggle_seq = self.tape_toggle_seq.wrapping_add(1);
            self.dirty_canvas = true;
            return true;
        }
        let Some(session) = self.sessions.get(&doc_id) else {
            return false;
        };
        let Some(page) = session.doc.pages.get(page_idx) else {
            return false;
        };
        if only_tapes {
            let Some((tape_id, _)) = Self::find_tape_hit(page, page_pt) else {
                return false;
            };
            self.lasso.clear();
            self.lasso.selected_tapes.push(tape_id);
            self.lasso.recompute_bounds_with_all(
                &page.strokes,
                &page.shapes,
                &page.texts,
                &page.images,
                &page.tapes,
            );
            self.lasso.rotate_side = minote_engine::RotateHandleSide::Right;
            self.lasso.page_index = Some(page_idx);
            self.dirty_canvas = true;
            return true;
        }
        let hit = self.lasso.select_single_at_point(
            page_idx,
            page_pt,
            &page.strokes,
            &page.spatial_index,
            &page.shapes,
            &page.texts,
            &page.images,
            &page.tapes,
        );
        self.dirty_canvas = true;
        hit
    }

    pub(crate) fn toggle_selected_tapes(&mut self) {
        if self.lasso.selected_tapes.is_empty() {
            return;
        }
        let Some(page_idx) = self.lasso.page_index else {
            return;
        };
        let Some(doc_id) = self.active_doc_id else {
            return;
        };
        let target_revealed = !self.selected_tapes_all_revealed();
        let jp = self.workspace.journal_path(doc_id);
        let Some(session) = self.sessions.get_mut(&doc_id) else {
            return;
        };
        let Some(page) = session.doc.pages.get(page_idx) else {
            return;
        };
        let before = page.tapes.clone();
        let after: Vec<_> = before
            .iter()
            .cloned()
            .map(|mut tp| {
                if self.lasso.selected_tapes.contains(&tp.id) {
                    tp.revealed = target_revealed;
                }
                tp
            })
            .collect();
        session.history.execute(
            DocumentCommand::ReplacePageTapes {
                page_index: page_idx,
                before,
                after,
            },
            &mut session.doc,
            Some(&jp),
        );
        self.tape_toggle_seq = self.tape_toggle_seq.wrapping_add(1);
        self.dirty_canvas = true;
    }

    pub(crate) fn selected_tape_color_rgba(&self) -> Option<[u8; 4]> {
        let first_id = self.lasso.selected_tapes.first().copied()?;
        let page_idx = self.lasso.page_index?;
        let doc_id = self.active_doc_id?;
        let page = self.sessions.get(&doc_id)?.doc.pages.get(page_idx)?;
        let tp = page.tapes.iter().find(|t| t.id == first_id)?;
        Some([tp.color.r, tp.color.g, tp.color.b, tp.color.a])
    }

    pub(crate) fn recolor_selected_tapes(&mut self, color: minote_core::ColorRgba) {
        if self.lasso.selected_tapes.is_empty() {
            return;
        }
        let Some(page_idx) = self.lasso.page_index else {
            return;
        };
        let Some(doc_id) = self.active_doc_id else {
            return;
        };
        let jp = self.workspace.journal_path(doc_id);
        let Some(session) = self.sessions.get_mut(&doc_id) else {
            return;
        };
        let Some(page) = session.doc.pages.get(page_idx) else {
            return;
        };
        let before = page.tapes.clone();
        let after: Vec<_> = before
            .iter()
            .cloned()
            .map(|mut tp| {
                if self.lasso.selected_tapes.contains(&tp.id) {
                    tp.color = color;
                }
                tp
            })
            .collect();
        if before.iter().zip(&after).all(|(a, b)| a.color == b.color) {
            return;
        }
        session.history.execute(
            DocumentCommand::ReplacePageTapes {
                page_index: page_idx,
                before,
                after,
            },
            &mut session.doc,
            Some(&jp),
        );
        self.tape_color = color;
        self.dirty_canvas = true;
    }

    pub(crate) fn current_live_shape(&self) -> Option<(usize, ShapeObject)> {
        let (page, p0, p1) = self.shape_drag?;
        if p0.distance_to(p1) < 6.0 {
            return None;
        }
        Some((
            page,
            build_drag_shape(
                self.active_shape_kind,
                p0,
                p1,
                PALETTE[self.active_color_index],
                self.stroke_width_pt,
                self.shape_fill_enabled,
                self.active_shape_style,
            ),
        ))
    }

    pub(crate) fn handle_pen(&mut self, kind_code: i32, sample: PenSample) -> bool {
        let sample_ts = if sample.timestamp_us > 0 {
            sample.timestamp_us
        } else {
            minote_core::monotonic_us()
        };
        if sample.kind == PointerKind::Pen && kind_code != 4 {
            self.last_stylus_event_us = self.last_stylus_event_us.max(sample_ts);
        }

        self.last_pen_pressure = sample.pressure;
        self.last_pen_tilt_x = sample.tilt_x;
        self.last_pen_tilt_y = sample.tilt_y;
        self.last_pen_hover = sample.hover;

        // 3 = hover, 4 = leave: zero-cost GPU overlay unless Lasso hover switches rotate handle side.
        if kind_code == 3 {
            if self.active_tool == ToolKind::Lasso
                && self.lasso.has_selection()
                && self.lasso_transform.is_none()
                && !self.lasso.drawing
            {
                return self.update_lasso_hover_side(sample.pos);
            }
            return false;
        }
        if kind_code == 4 {
            return false;
        }

        let Some(doc_id) = self.active_doc_id else {
            return false;
        };
        self.hydrate_visible_pages(doc_id);
        let Some(session) = self.sessions.get_mut(&doc_id) else {
            return false;
        };

        if is_touch_blocked_by_palm_rejection(
            self.settings.pen.palm_rejection,
            sample.kind,
            self.stroke_builder.active.is_some(),
            self.last_stylus_event_us,
            sample_ts,
        ) {
            return false;
        }

        let barrel_action = self.settings.pen.barrel_action;
        if !sample.barrel_pressed || kind_code == 2 {
            self.barrel_was_down = false;
        }
        if sample.barrel_pressed
            && !sample.eraser_inverted
            && barrel_action == PenButtonAction::ColorCycle
        {
            if kind_code != 2 && !self.barrel_was_down {
                self.barrel_was_down = true;
                if self.stroke_builder.active.is_some() {
                    self.finish_stroke();
                }
                self.active_color_index = (self.active_color_index + 1) % PALETTE.len();
                self.status_message = "Switched ink color".to_string();
            }
            return false;
        }

        let effective_tool = if kind_code == 2 && (self.lasso.drawing || self.lasso_transform.is_some())
        {
            ToolKind::Lasso
        } else if sample.eraser_inverted {
            ToolKind::PartialEraser
        } else if sample.barrel_pressed {
            match barrel_action {
                PenButtonAction::TemporaryEraser => ToolKind::PartialEraser,
                PenButtonAction::TemporaryLasso => ToolKind::Lasso,
                PenButtonAction::ColorCycle | PenButtonAction::None => self.active_tool,
            }
        } else {
            self.active_tool
        };

        self.cursor = None;

        if effective_tool == ToolKind::Hand {
            // Allow dragging/resizing/rotating an active Lasso selection directly with Hand tool or finger.
            let jp = self.workspace.journal_path(doc_id);
            match kind_code {
                0 => {
                    if self.lasso.has_selection()
                        && let Some((page_idx, page_pt, xf)) = session
                            .viewport
                            .hit_test_page_with_xform(&session.doc.pages, sample.pos)
                    {
                        let (vw, vh) = (session.viewport.viewport_w, session.viewport.viewport_h);
                        let started = session.doc.pages.get(page_idx).and_then(|page| {
                            crate::input::shape_ops::begin_lasso_transform(
                                &mut self.lasso,
                                page,
                                page_idx,
                                page_pt,
                                &xf,
                                vw,
                                vh,
                            )
                        });
                        if let Some(tf) = started {
                            self.lasso_transform = Some(tf);
                            self.active_pen_xform = Some((page_idx, xf));
                            self.last_drag_screen = None;
                            self.dirty_canvas = true;
                            return true;
                        }
                    }
                    self.last_drag_screen = Some(sample.pos);
                }
                1 => {
                    if let Some(tf) = self.lasso_transform.as_mut()
                        && let Some((cached_idx, xf)) = self.active_pen_xform
                        && cached_idx == tf.page_index
                    {
                        let page_pt = xf.screen_to_page(sample.pos);
                        if let Some(page) = session.doc.pages.get_mut(cached_idx) {
                            crate::input::shape_ops::apply_lasso_transform(
                                tf,
                                &mut self.lasso,
                                page,
                                page_pt,
                            );
                            session.doc.revisions.bump(cached_idx);
                        }
                        self.dirty_canvas = true;
                        return true;
                    }
                    if let Some(prev) = self.last_drag_screen {
                        session.viewport.scroll_by(
                            &session.doc.pages,
                            prev.x - sample.pos.x,
                            prev.y - sample.pos.y,
                        );
                        self.last_drag_screen = Some(sample.pos);
                        self.request_visible_pdf_tiles();
                    }
                }
                _ => {
                    if self.lasso_transform.is_some() {
                        crate::input::lasso_ops::commit_lasso_transform_in_session(
                            &mut self.lasso,
                            &mut self.lasso_transform,
                            session,
                            &jp,
                        );
                        self.active_pen_xform = None;
                        self.dirty_canvas = true;
                        return true;
                    }
                    self.last_drag_screen = None;
                }
            }
            self.dirty_canvas = true;
            return true;
        }

        // O(1) coordinate mapping during active stroke / lasso transform drag (PointerMove)
        let mapped = if kind_code == 1
            && let Some((cached_idx, xf)) = self.active_pen_xform
        {
            Some((cached_idx, xf.screen_to_page(sample.pos)))
        } else if let Some((idx, pt, xf)) = session
            .viewport
            .hit_test_page_with_xform(&session.doc.pages, sample.pos)
        {
            if kind_code == 0 {
                self.active_pen_xform = Some((idx, xf));
            }
            Some((idx, pt))
        } else if kind_code == 0
            && effective_tool == ToolKind::Lasso
            && self.lasso.has_selection()
            && let Some(sel_page) = self.lasso.page_index
            && let Some(placed) = session
                .viewport
                .visible_pages(&session.doc.pages)
                .into_iter()
                .find(|p| p.page_index == sel_page)
        {
            self.active_pen_xform = Some((sel_page, placed.xform));
            Some((sel_page, placed.xform.screen_to_page(sample.pos)))
        } else {
            None
        };

        if kind_code == 2 {
            self.active_pen_xform = None;
        }

        let Some((page_idx, mut page_pt)) = mapped else {
            if kind_code == 2 {
                self.shape_drag = None;
                self.commit_lasso_transform();
                self.finish_stroke();
                self.dirty_canvas = true;
                return true;
            }
            return false;
        };

        if self.ruler.visible && effective_tool.is_drawing_ink() {
            page_pt = self.ruler.snap_point(page_pt, 16.0);
        }

        let jp = self.workspace.journal_path(doc_id);
        let mut needs_redraw = false;
        match effective_tool {
            ToolKind::TapeTool => match kind_code {
                0 => {
                    self.tape_drag = Some((page_idx, page_pt, page_pt));
                }
                1 => {
                    if let Some((drag_page, _, cur)) = self.tape_drag.as_mut()
                        && *drag_page == page_idx
                    {
                        *cur = page_pt;
                    }
                }
                2 => {
                    if let Some((drag_page, p0, p1)) = self.tape_drag.take() {
                        let end = if drag_page == page_idx { page_pt } else { p1 };
                        let dx = end.x - p0.x;
                        let dy = end.y - p0.y;
                        let dist = (dx * dx + dy * dy).sqrt();
                        if dist < 10.0 {
                            // Short tap: select existing tape (to open Tape selection pill; 2nd tap reveals) or place default strip.
                            if let Some(page) = session.doc.pages.get(drag_page)
                                && let Some((tape_id, _)) = Self::find_tape_hit(page, p0)
                            {
                                self.lasso.clear();
                                self.lasso.selected_tapes.push(tape_id);
                                self.lasso.recompute_bounds_with_all(
                                    &page.strokes,
                                    &page.shapes,
                                    &page.texts,
                                    &page.images,
                                    &page.tapes,
                                );
                                self.lasso.rotate_side = minote_engine::RotateHandleSide::Right;
                                self.lasso.page_index = Some(drag_page);
                            } else {
                                let hh = self.tape_height_pt.clamp(12.0, 72.0) * 0.5;
                                session.history.execute(
                                    DocumentCommand::AddTape {
                                        page_index: drag_page,
                                        tape: TapeObject {
                                            id: ObjectId::new(),
                                            rect_pt: [p0.x - 70.0, p0.y - hh, p0.x + 70.0, p0.y + hh],
                                            color: self.tape_color,
                                            revealed: false,
                                        },
                                    },
                                    &mut session.doc,
                                    Some(&jp),
                                );
                            }
                        } else {
                            // Drag-to-Tape: snap horizontally for single-line swipes, or cover a block diagonally.
                            let h_pt = self.tape_height_pt.clamp(12.0, 72.0);
                            let adx = dx.abs();
                            let ady = dy.abs();
                            let rect_pt = if adx >= ady * 2.2 || ady < h_pt * 0.85 {
                                let cy = (p0.y + end.y) * 0.5;
                                let x0 = p0.x.min(end.x);
                                let x1 = p0.x.max(end.x).max(x0 + 24.0);
                                [x0, cy - h_pt * 0.5, x1, cy + h_pt * 0.5]
                            } else {
                                let x0 = p0.x.min(end.x);
                                let x1 = p0.x.max(end.x).max(x0 + 20.0);
                                let y0 = p0.y.min(end.y);
                                let y1 = p0.y.max(end.y).max(y0 + 16.0);
                                [x0, y0, x1, y1]
                            };
                            session.history.execute(
                                DocumentCommand::AddTape {
                                    page_index: drag_page,
                                    tape: TapeObject {
                                        id: ObjectId::new(),
                                        rect_pt,
                                        color: self.tape_color,
                                        revealed: false,
                                    },
                                },
                                &mut session.doc,
                                Some(&jp),
                            );
                        }
                        session.doc.modified_at = chrono::Utc::now();
                        needs_redraw = true;
                    }
                }
                _ => {}
            },
            ToolKind::LaserPointer => {
                if kind_code == 0 || kind_code == 1 {
                    if kind_code == 0 {
                        self.laser_seq = self.laser_seq.wrapping_add(1);
                    }
                    let now_ms = SystemTime::now()
                        .duration_since(UNIX_EPOCH)
                        .map_or(0, |d| d.as_millis() as u64);
                    self.laser_trail.push(LaserTrailPoint {
                        page_index: page_idx,
                        pos: page_pt,
                        created_ms: now_ms,
                        stroke_seq: self.laser_seq,
                    });
                    needs_redraw = true;
                }
            }
            ToolKind::PartialEraser | ToolKind::WholeEraser => {
                if kind_code == 0 || kind_code == 1 {
                    needs_redraw = handle_eraser_point(
                        session,
                        &mut self.lasso,
                        &jp,
                        page_idx,
                        page_pt,
                        self.eraser_radius_pt,
                        effective_tool == ToolKind::WholeEraser,
                        self.eraser_deletes_tape,
                    );
                }
            }
            ToolKind::Shape => match kind_code {
                0 => {
                    self.shape_drag = Some((page_idx, page_pt, page_pt));
                    needs_redraw = true;
                }
                1 => {
                    if let Some((drag_page, _, cur)) = self.shape_drag.as_mut()
                        && *drag_page == page_idx
                    {
                        *cur = page_pt;
                        needs_redraw = true;
                    }
                }
                2 => {
                    if let Some((drag_page, p0, p1)) = self.shape_drag.take() {
                        let end = if drag_page == page_idx { page_pt } else { p1 };
                        let shape = build_drag_shape(
                            self.active_shape_kind,
                            p0,
                            end,
                            PALETTE[self.active_color_index],
                            self.stroke_width_pt,
                            self.shape_fill_enabled,
                            self.active_shape_style,
                        );
                        session.history.execute(
                            DocumentCommand::AddShape {
                                page_index: drag_page,
                                shape,
                            },
                            &mut session.doc,
                            Some(&jp),
                        );
                        session.doc.modified_at = chrono::Utc::now();
                        needs_redraw = true;
                    }
                }
                _ => {}
            },
            ToolKind::Lasso => {
                needs_redraw = handle_lasso_point(
                    session,
                    &mut self.lasso,
                    &mut self.lasso_transform,
                    &jp,
                    self.active_pen_xform,
                    kind_code,
                    page_idx,
                    page_pt,
                );
            }
            ToolKind::ImageTool => {
                if kind_code == 2 {
                    let assets_dir = self.workspace.doc_dir(doc_id).join("assets");
                    if let Some(img) =
                        insert_image_dialog_at(&assets_dir, &jp, session, page_idx, page_pt)
                    {
                        self.lasso.clear();
                        self.lasso.page_index = Some(page_idx);
                        self.lasso.selected_images.push(img.id);
                        self.lasso.selected_bounds = Some(img.rect_pt);
                        self.active_tool = ToolKind::Lasso;
                        self.status_message = "Inserted image".to_string();
                        needs_redraw = true;
                    }
                    self.active_pen_xform = None;
                }
            }
            _ => {
                let color = PALETTE[self.active_color_index];
                match kind_code {
                    0 => {
                        if self.stroke_builder.active.is_some() {
                            self.finish_stroke();
                        }
                        self.stroke_builder.smart_highlighter = self.straight_highlighter;
                        self.stroke_builder.begin(
                            page_idx,
                            page_pt,
                            &sample,
                            effective_tool,
                            color,
                            self.stroke_width_pt,
                            &self.settings.pen,
                        );
                    }
                    1 => {
                        let effective_pt = if self.stroke_builder.straight_locked {
                            let nearby = session
                                .doc
                                .pages
                                .get(page_idx)
                                .map(recent_stroke_endpoints)
                                .unwrap_or_default();
                            minote_engine::smart_stroke::straightener::snap_to_nearby_endpoints(
                                page_pt, &nearby, 10.0,
                            )
                        } else {
                            page_pt
                        };
                        self.stroke_builder
                            .push(effective_pt, &sample, &self.settings.pen);
                    }
                    2 => {
                        self.finish_stroke();
                        needs_redraw = true;
                    }
                    _ => {}
                }
            }
        }
        if needs_redraw {
            self.dirty_canvas = true;
        }
        needs_redraw
    }

    pub(crate) fn finish_stroke(&mut self) {
        let nearby_endpoints = self
            .stroke_builder
            .active
            .as_ref()
            .and_then(|live| {
                self.active_doc_id
                    .and_then(|id| self.sessions.get(&id))
                    .and_then(|s| s.doc.pages.get(live.page_index))
                    .map(recent_stroke_endpoints)
            })
            .unwrap_or_default();
        let Some((page_idx, stroke)) = self
            .stroke_builder
            .finish_with_options(self.settings.pen.auto_fix_shapes_on_lift, &nearby_endpoints)
        else {
            return;
        };
        let Some(doc_id) = self.active_doc_id else {
            return;
        };
        let Some(session) = self.sessions.get_mut(&doc_id) else {
            return;
        };
        let jp = self.workspace.journal_path(doc_id);
        if matches!(stroke.tool, ToolKind::Shape | ToolKind::SmartShape)
            && let Some(shape) = recognize_smart_shape(&stroke)
        {
            session.history.execute(
                DocumentCommand::AddShape {
                    page_index: page_idx,
                    shape,
                },
                &mut session.doc,
                Some(&jp),
            );
        } else {
            session.history.execute(
                DocumentCommand::AddStroke {
                    page_index: page_idx,
                    stroke,
                },
                &mut session.doc,
                Some(&jp),
            );
        }
        session.doc.modified_at = chrono::Utc::now();
        self.dirty_canvas = true;
    }
}

fn recent_stroke_endpoints(page: &minote_engine::Page) -> Vec<minote_core::PagePoint> {
    page.strokes
        .iter()
        .rev()
        .take(24)
        .filter_map(|st| {
            let first = st.points.first()?.pos();
            let last = st.points.last()?.pos();
            Some([first, last])
        })
        .flatten()
        .collect()
}

pub(crate) fn insert_image_dialog_at(
    assets_dir: &std::path::Path,
    journal_path: &std::path::Path,
    session: &mut crate::OpenDocSession,
    page_idx: usize,
    page_pt: minote_core::PagePoint,
) -> Option<ImageObject> {
    #[cfg(not(target_os = "android"))]
    {
        let src_path = rfd::FileDialog::new()
            .add_filter("Images & SVG", &["png", "jpg", "jpeg", "webp", "svg", "svgz"])
            .pick_file()?;
        insert_image_from_path_at(assets_dir, journal_path, session, page_idx, page_pt, &src_path)
    }
    #[cfg(target_os = "android")]
    {
        let _ = (assets_dir, journal_path, session, page_idx, page_pt);
        None
    }
}

pub(crate) fn insert_image_from_path_at(
    assets_dir: &std::path::Path,
    journal_path: &std::path::Path,
    session: &mut crate::OpenDocSession,
    page_idx: usize,
    page_pt: minote_core::PagePoint,
    src_path: &std::path::Path,
) -> Option<ImageObject> {
    let ext = src_path
        .extension()
        .and_then(|e| e.to_str())
        .map(str::to_ascii_lowercase)
        .filter(|e| matches!(e.as_str(), "png" | "jpg" | "jpeg" | "webp" | "svg" | "svgz"))?;
    let file_name = format!("{}.{}", uuid::Uuid::new_v4(), ext);
    std::fs::create_dir_all(assets_dir).ok()?;
    let dst_path = assets_dir.join(&file_name);
    std::fs::copy(src_path, &dst_path).ok()?;

    let (nat_w, nat_h) = probe_image_natural_size(&dst_path).unwrap_or((240.0, 180.0));
    let page = session.doc.pages.get(page_idx)?;
    let max_side = (page.width_pt.min(page.height_pt) * 0.45).clamp(120.0, 260.0);
    let scale = max_side / nat_w.max(nat_h).max(1.0);
    let w = (nat_w * scale).max(32.0);
    let h = (nat_h * scale).max(32.0);
    let mut x0 = page_pt.x - w * 0.5;
    let mut y0 = page_pt.y - h * 0.5;
    if session.viewport.layout != PageLayoutMode::Infinite {
        let max_x = (page.width_pt - w - 8.0).max(8.0);
        let max_y = (page.height_pt - h - 8.0).max(8.0);
        x0 = x0.clamp(8.0, max_x);
        y0 = y0.clamp(8.0, max_y);
    }

    let img = ImageObject {
        id: ObjectId::new(),
        rect_pt: [x0, y0, x0 + w, y0 + h],
        asset_rel_path: format!("assets/{file_name}"),
        crop_uv: [0.0, 0.0, 1.0, 1.0],
        rotation_rad: 0.0,
    };
    session.history.execute(
        DocumentCommand::AddImage {
            page_index: page_idx,
            image: img.clone(),
        },
        &mut session.doc,
        Some(journal_path),
    );
    session.doc.modified_at = chrono::Utc::now();
    Some(img)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn palm_rejection_blocks_touch_during_stroke_and_grace_window() {
        assert!(is_touch_blocked_by_palm_rejection(
            true,
            PointerKind::Touch,
            true,
            0,
            1_000_000,
        ));
        assert!(is_touch_blocked_by_palm_rejection(
            true,
            PointerKind::Touch,
            false,
            1_000_000,
            1_299_999,
        ));
        assert!(!is_touch_blocked_by_palm_rejection(
            true,
            PointerKind::Touch,
            false,
            1_000_000,
            1_300_000,
        ));
        assert!(!is_touch_blocked_by_palm_rejection(
            false,
            PointerKind::Touch,
            true,
            1_000_000,
            1_010_000,
        ));
        assert!(!is_touch_blocked_by_palm_rejection(
            true,
            PointerKind::Pen,
            true,
            1_000_000,
            1_010_000,
        ));
        assert!(!is_touch_blocked_by_palm_rejection(
            true,
            PointerKind::Mouse,
            true,
            1_000_000,
            1_010_000,
        ));
    }
}
