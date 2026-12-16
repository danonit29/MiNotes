//! Pen/stylus input routing, active shape drag, lasso transforms, and ink finishing.

use std::time::{SystemTime, UNIX_EPOCH};

use minote_core::{ObjectId, PenSample, PointerKind, ScreenPoint, ToolKind, pen::PenButtonAction};
use minote_engine::{
    ImageObject, LaserTrailPoint, PageLayoutMode, ShapeObject, TapeObject, erase_partial_stroke,
    recognize_smart_shape,
};
use minote_graphics::probe_image_natural_size;
use minote_storage::DocumentCommand;

use crate::input::shape_ops::{
    apply_lasso_transform, begin_lasso_transform, build_drag_shape, eraser_hits_shape,
    selected_content,
};
use crate::{MiNoteEngineHandle, PALETTE};

impl MiNoteEngineHandle {
    pub(crate) fn reset_transient_selection(&mut self) {
        self.lasso.clear();
        self.lasso_transform = None;
        self.shape_drag = None;
        self.editing_text = None;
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

    /// Removes every lasso-selected stroke / shape / text as one undoable step.
    pub(crate) fn delete_lasso_selection(&mut self) {
        let Some(page_idx) = self.lasso.page_index else {
            return;
        };
        if !self.lasso.has_selection() {
            return;
        }
        let Some(doc_id) = self.active_doc_id else {
            return;
        };
        let jp = self.workspace.journal_path(doc_id);
        let Some(s) = self.sessions.get_mut(&doc_id) else {
            return;
        };
        let Some(page) = s.doc.pages.get(page_idx) else {
            return;
        };
        let sel = selected_content(&self.lasso, page);
        let cmd = DocumentCommand::PatchPageContent {
            page_index: page_idx,
            removed_strokes: sel.strokes,
            added_strokes: Vec::new(),
            removed_shapes: sel.shapes,
            added_shapes: Vec::new(),
            removed_texts: sel.texts,
            added_texts: Vec::new(),
            removed_images: sel.images,
            added_images: Vec::new(),
        };
        s.history.execute(cmd, &mut s.doc, Some(&jp));
        s.doc.modified_at = chrono::Utc::now();
        self.lasso.clear();
        self.dirty_canvas = true;
    }

    /// Commits a finished lasso move / resize / rotate drag into history as a single undo step.
    pub(crate) fn commit_lasso_transform(&mut self) {
        self.lasso.preview_box = None;
        let Some(tf) = self.lasso_transform.take() else {
            return;
        };
        if tf.mode == super::shape_ops::LassoDragMode::Rotate {
            self.lasso.rotate_side =
                minote_engine::rotate_handle_side_by_angle(self.lasso.rotate_side, tf.last_delta_rad);
        }
        if !tf.changed {
            return;
        }
        let Some(doc_id) = self.active_doc_id else {
            return;
        };
        let jp = self.workspace.journal_path(doc_id);
        let Some(s) = self.sessions.get_mut(&doc_id) else {
            return;
        };
        let Some(page) = s.doc.pages.get_mut(tf.page_index) else {
            return;
        };
        let added = selected_content(&self.lasso, page);
        let removed_strokes = tf
            .before_strokes
            .iter()
            .filter(|st| self.lasso.selected_strokes.contains(&st.id))
            .cloned()
            .collect();
        let removed_shapes = tf
            .before_shapes
            .iter()
            .filter(|sh| self.lasso.selected_shapes.contains(&sh.id))
            .cloned()
            .collect();
        let removed_texts = tf
            .before_texts
            .iter()
            .filter(|tx| self.lasso.selected_texts.contains(&tx.id))
            .cloned()
            .collect();
        let removed_images = tf
            .before_images
            .iter()
            .filter(|img| self.lasso.selected_images.contains(&img.id))
            .cloned()
            .collect();
        page.strokes = tf.before_strokes;
        page.shapes = tf.before_shapes;
        page.texts = tf.before_texts;
        page.images = tf.before_images;
        s.history.execute(
            DocumentCommand::PatchPageContent {
                page_index: tf.page_index,
                removed_strokes,
                added_strokes: added.strokes,
                removed_shapes,
                added_shapes: added.shapes,
                removed_texts,
                added_texts: added.texts,
                removed_images,
                added_images: added.images,
            },
            &mut s.doc,
            Some(&jp),
        );
        s.doc.modified_at = chrono::Utc::now();
        self.dirty_canvas = true;
    }

    fn update_lasso_hover_side(&mut self, screen_pos: ScreenPoint) -> bool {
        let Some(sb) = self.lasso.selected_bounds else {
            return false;
        };
        let Some(sel_page) = self.lasso.page_index else {
            return false;
        };
        let Some(doc_id) = self.active_doc_id else {
            return false;
        };
        self.hydrate_visible_pages(doc_id);
        let Some(session) = self.sessions.get(&doc_id) else {
            return false;
        };
        let Some(placed) = session
            .viewport
            .visible_pages(&session.doc.pages)
            .into_iter()
            .find(|p| p.page_index == sel_page)
        else {
            return false;
        };
        let xf = placed.xform;
        let pt = xf.screen_to_page(screen_pos);
        if pt.x >= sb[0] && pt.x <= sb[2] && pt.y >= sb[1] && pt.y <= sb[3] {
            return false;
        }
        let (vw, vh) = (session.viewport.viewport_w, session.viewport.viewport_h);
        let (cur_side, _, cur_handle_pt) =
            minote_engine::resolve_lasso_rotate_handle(sb, self.lasso.rotate_side, &xf, vw, vh, 1.0);
        let cur_handle_px = xf.page_to_screen(cur_handle_pt);
        let cur_dist = ((screen_pos.x - cur_handle_px.x).powi(2)
            + (screen_pos.y - cur_handle_px.y).powi(2))
        .sqrt();
        if cur_dist <= 28.0 {
            return false;
        }

        let offset_pt = 24.0 / xf.scale.max(0.25);
        let mut best_side = None;
        let mut best_dist = f32::MAX;
        for cand in [
            minote_engine::RotateHandleSide::Top,
            minote_engine::RotateHandleSide::Right,
            minote_engine::RotateHandleSide::Bottom,
            minote_engine::RotateHandleSide::Left,
        ] {
            let (resolved, _, h_pt) =
                minote_engine::resolve_lasso_rotate_handle(sb, cand, &xf, vw, vh, 1.0);
            if resolved != cand {
                continue;
            }
            let (_, raw_h) = minote_engine::side_midpoint_and_handle(sb, cand, offset_pt);
            if raw_h.distance_to(h_pt) > 1.0 {
                continue;
            }
            let h_px = xf.page_to_screen(h_pt);
            let d = ((screen_pos.x - h_px.x).powi(2) + (screen_pos.y - h_px.y).powi(2)).sqrt();
            if d < best_dist {
                best_dist = d;
                best_side = Some(cand);
            }
        }
        if let Some(next_side) = best_side
            && next_side != cur_side
            && best_dist <= 68.0
            && best_dist + 16.0 < cur_dist
        {
            self.lasso.rotate_side = next_side;
            self.dirty_canvas = true;
            return true;
        }
        false
    }

    pub(crate) fn handle_pen(&mut self, kind_code: i32, sample: PenSample) -> bool {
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

        if self.settings.pen.palm_rejection
            && sample.kind == PointerKind::Touch
            && self.stroke_builder.active.is_some()
        {
            return false;
        }

        let barrel_action = self.settings.pen.barrel_action;
        if !sample.barrel_pressed || kind_code == 2 {
            self.barrel_was_down = false;
        }
        if sample.barrel_pressed && !sample.eraser_inverted && barrel_action == PenButtonAction::ColorCycle {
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

        let effective_tool = if kind_code == 2 && (self.lasso.drawing || self.lasso_transform.is_some()) {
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
            match kind_code {
                0 => self.last_drag_screen = Some(sample.pos),
                1 => {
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
                _ => self.last_drag_screen = None,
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
            ToolKind::TapeTool => {
                if kind_code == 0 {
                    if let Some(page) = session.doc.pages.get(page_idx)
                        && let Some(hit) = page.tapes.iter().find(|t| {
                            page_pt.x >= t.rect_pt[0]
                                && page_pt.x <= t.rect_pt[2]
                                && page_pt.y >= t.rect_pt[1]
                                && page_pt.y <= t.rect_pt[3]
                        })
                    {
                        session.history.execute(
                            DocumentCommand::ToggleTape {
                                page_index: page_idx,
                                tape_id: hit.id,
                                new_revealed: !hit.revealed,
                            },
                            &mut session.doc,
                            Some(&jp),
                        );
                    } else {
                        session.history.execute(
                            DocumentCommand::AddTape {
                                page_index: page_idx,
                                tape: TapeObject {
                                    id: ObjectId::new(),
                                    rect_pt: [
                                        page_pt.x - 75.0,
                                        page_pt.y - 16.0,
                                        page_pt.x + 75.0,
                                        page_pt.y + 16.0,
                                    ],
                                    color: PALETTE[self.active_color_index],
                                    revealed: false,
                                },
                            },
                            &mut session.doc,
                            Some(&jp),
                        );
                    }
                    needs_redraw = true;
                }
            }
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
                if (kind_code == 0 || kind_code == 1)
                    && let Some(page) = session.doc.pages.get(page_idx)
                {
                    let radius = self.eraser_radius_pt;
                    let candidates = page.spatial_index.query_rect(
                        page_pt.x - radius,
                        page_pt.y - radius,
                        page_pt.x + radius,
                        page_pt.y + radius,
                    );
                    let hit_shape_ids: Vec<ObjectId> = page
                        .shapes
                        .iter()
                        .filter(|sh| eraser_hits_shape(page_pt, sh, radius))
                        .map(|sh| sh.id)
                        .collect();
                    if !candidates.is_empty() || !hit_shape_ids.is_empty() {
                        let mut removed_strokes = Vec::new();
                        let mut added_strokes = Vec::new();
                        for s in &page.strokes {
                            if !candidates.contains(&s.id) {
                                continue;
                            }
                            if effective_tool == ToolKind::WholeEraser {
                                if s.points.iter().any(|pt| pt.pos().distance_to(page_pt) <= radius) {
                                    removed_strokes.push(s.clone());
                                }
                            } else {
                                let (hit, parts) = erase_partial_stroke(s, page_pt, radius);
                                if hit {
                                    removed_strokes.push(s.clone());
                                    added_strokes.extend(parts);
                                }
                            }
                        }
                        let removed_shapes: Vec<ShapeObject> = if hit_shape_ids.is_empty() {
                            Vec::new()
                        } else {
                            page.shapes
                                .iter()
                                .filter(|sh| hit_shape_ids.contains(&sh.id))
                                .cloned()
                                .collect()
                        };
                        if !removed_strokes.is_empty() || !removed_shapes.is_empty() {
                            let cleared_selected_shape = !removed_shapes.is_empty()
                                && self
                                    .lasso
                                    .selected_shapes
                                    .iter()
                                    .any(|id| hit_shape_ids.contains(id));
                            session.history.execute(
                                DocumentCommand::PatchPageContent {
                                    page_index: page_idx,
                                    removed_strokes,
                                    added_strokes,
                                    removed_shapes,
                                    added_shapes: Vec::new(),
                                    removed_texts: Vec::new(),
                                    added_texts: Vec::new(),
                                    removed_images: Vec::new(),
                                    added_images: Vec::new(),
                                },
                                &mut session.doc,
                                Some(&jp),
                            );
                            if cleared_selected_shape {
                                self.lasso.clear();
                            }
                            needs_redraw = true;
                        }
                    }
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
            ToolKind::Lasso => match kind_code {
                0 => {
                    let xf = self.active_pen_xform.map(|(_, xf)| xf);
                    let (vw, vh) = (session.viewport.viewport_w, session.viewport.viewport_h);
                    let started = xf.and_then(|xform| {
                        session.doc.pages.get(page_idx).and_then(|page| {
                            begin_lasso_transform(&mut self.lasso, page, page_idx, page_pt, &xform, vw, vh)
                        })
                    });
                    if let Some(tf) = started {
                        self.lasso_transform = Some(tf);
                    } else {
                        self.lasso.clear();
                        self.lasso.drawing = true;
                        self.lasso.polygon.push(page_pt);
                    }
                    needs_redraw = true;
                }
                1 => {
                    if let Some(tf) = self.lasso_transform.as_mut() {
                        let tf_page = tf.page_index;
                        if let Some(page) = session.doc.pages.get_mut(tf_page) {
                            apply_lasso_transform(tf, &mut self.lasso, page, page_pt);
                            session.doc.revisions.bump(tf_page);
                        }
                        needs_redraw = true;
                    } else if self.lasso.drawing {
                        self.lasso.polygon.push(page_pt);
                        needs_redraw = true;
                    }
                }
                2 => {
                    if self.lasso_transform.is_some() {
                        self.commit_lasso_transform();
                        needs_redraw = true;
                    } else if self.lasso.drawing {
                        self.lasso.drawing = false;
                        if let Some(page) = session.doc.pages.get(page_idx) {
                            self.lasso.select_on_page_with_images(
                                page_idx,
                                &page.strokes,
                                &page.spatial_index,
                                &page.shapes,
                                &page.texts,
                                &page.images,
                            );
                        }
                        needs_redraw = true;
                    }
                }
                _ => {}
            },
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
                        self.stroke_builder.push(effective_pt, &sample, &self.settings.pen);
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
    let src_path = rfd::FileDialog::new()
        .add_filter("Images & SVG", &["png", "jpg", "jpeg", "webp", "svg", "svgz"])
        .pick_file()?;
    let ext = src_path
        .extension()
        .and_then(|e| e.to_str())
        .map(str::to_ascii_lowercase)
        .filter(|e| matches!(e.as_str(), "png" | "jpg" | "jpeg" | "webp" | "svg" | "svgz"))?;
    let file_name = format!("{}.{}", uuid::Uuid::new_v4(), ext);
    std::fs::create_dir_all(assets_dir).ok()?;
    let dst_path = assets_dir.join(&file_name);
    std::fs::copy(&src_path, &dst_path).ok()?;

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
