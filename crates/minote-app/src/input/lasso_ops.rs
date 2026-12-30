//! Lasso selection, rotate-handle hover switching, and undoable transform commit helpers.

use std::path::Path;

use minote_core::{PagePoint, PageTransform, ScreenPoint};
use minote_engine::LassoState;
use minote_storage::DocumentCommand;

use crate::input::shape_ops::{
    ActiveLassoTransform, LassoDragMode, apply_lasso_transform, begin_lasso_transform,
    selected_content,
};
use crate::{MiNoteEngineHandle, OpenDocSession};

pub(super) fn commit_lasso_transform_in_session(
    lasso: &mut LassoState,
    lasso_transform: &mut Option<ActiveLassoTransform>,
    session: &mut OpenDocSession,
    journal_path: &Path,
) -> bool {
    lasso.preview_box = None;
    let Some(tf) = lasso_transform.take() else {
        return false;
    };
    if tf.mode == LassoDragMode::Rotate {
        lasso.rotate_side =
            minote_engine::rotate_handle_side_by_angle(lasso.rotate_side, tf.last_delta_rad);
    }
    if !tf.changed {
        return false;
    }
    let Some(page) = session.doc.pages.get_mut(tf.page_index) else {
        return false;
    };
    let added = selected_content(lasso, page);
    let removed_strokes = tf
        .before_strokes
        .iter()
        .filter(|st| lasso.selected_strokes.contains(&st.id))
        .cloned()
        .collect();
    let removed_shapes = tf
        .before_shapes
        .iter()
        .filter(|sh| lasso.selected_shapes.contains(&sh.id))
        .cloned()
        .collect();
    let removed_texts = tf
        .before_texts
        .iter()
        .filter(|tx| lasso.selected_texts.contains(&tx.id))
        .cloned()
        .collect();
    let removed_images = tf
        .before_images
        .iter()
        .filter(|img| lasso.selected_images.contains(&img.id))
        .cloned()
        .collect();
    let removed_tapes = tf
        .before_tapes
        .iter()
        .filter(|tp| lasso.selected_tapes.contains(&tp.id))
        .cloned()
        .collect();
    page.strokes = tf.before_strokes;
    page.shapes = tf.before_shapes;
    page.texts = tf.before_texts;
    page.images = tf.before_images;
    page.tapes = tf.before_tapes;
    session.history.execute(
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
            removed_tapes,
            added_tapes: added.tapes,
        },
        &mut session.doc,
        Some(journal_path),
    );
    session.doc.modified_at = chrono::Utc::now();
    true
}

#[allow(clippy::too_many_arguments)]
pub(super) fn handle_lasso_point(
    session: &mut OpenDocSession,
    lasso: &mut LassoState,
    lasso_transform: &mut Option<ActiveLassoTransform>,
    journal_path: &Path,
    active_pen_xform: Option<(usize, PageTransform)>,
    kind_code: i32,
    page_idx: usize,
    page_pt: PagePoint,
) -> bool {
    match kind_code {
        0 => {
            let xf = active_pen_xform.map(|(_, xf)| xf);
            let (vw, vh) = (session.viewport.viewport_w, session.viewport.viewport_h);
            let started = xf.and_then(|xform| {
                session.doc.pages.get(page_idx).and_then(|page| {
                    begin_lasso_transform(lasso, page, page_idx, page_pt, &xform, vw, vh)
                })
            });
            if let Some(tf) = started {
                *lasso_transform = Some(tf);
            } else {
                lasso.clear();
                lasso.drawing = true;
                lasso.polygon.push(page_pt);
            }
            true
        }
        1 => {
            if let Some(tf) = lasso_transform.as_mut() {
                let tf_page = tf.page_index;
                let target_pt = if page_idx != tf_page {
                    let placements = session.viewport.layout_pages(&session.doc.pages);
                    let src_xf = active_pen_xform
                        .filter(|(idx, _)| *idx == page_idx)
                        .map(|(_, xf)| xf)
                        .or_else(|| {
                            placements
                                .iter()
                                .find(|p| p.page_index == page_idx)
                                .map(|p| p.xform)
                        });
                    let dst_xf = placements
                        .iter()
                        .find(|p| p.page_index == tf_page)
                        .map(|p| p.xform);
                    match (src_xf, dst_xf) {
                        (Some(sxf), Some(dxf)) => dxf.screen_to_page(sxf.page_to_screen(page_pt)),
                        _ => return false,
                    }
                } else {
                    page_pt
                };
                if let Some(page) = session.doc.pages.get_mut(tf_page) {
                    apply_lasso_transform(tf, lasso, page, target_pt);
                    session.doc.revisions.bump(tf_page);
                }
                true
            } else if lasso.drawing {
                lasso.polygon.push(page_pt);
                true
            } else {
                false
            }
        }
        2 => {
            if lasso_transform.is_some() {
                commit_lasso_transform_in_session(lasso, lasso_transform, session, journal_path);
                true
            } else if lasso.drawing {
                lasso.drawing = false;
                if let Some(page) = session.doc.pages.get(page_idx) {
                    lasso.select_on_page_with_all(
                        page_idx,
                        &page.strokes,
                        &page.spatial_index,
                        &page.shapes,
                        &page.texts,
                        &page.images,
                        &page.tapes,
                    );
                }
                true
            } else {
                false
            }
        }
        _ => false,
    }
}

impl MiNoteEngineHandle {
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
            removed_tapes: sel.tapes,
            added_tapes: Vec::new(),
        };
        s.history.execute(cmd, &mut s.doc, Some(&jp));
        s.doc.modified_at = chrono::Utc::now();
        self.lasso.clear();
        self.dirty_canvas = true;
    }

    /// Commits a finished lasso move / resize / rotate drag into history as a single undo step.
    pub(crate) fn commit_lasso_transform(&mut self) {
        let Some(doc_id) = self.active_doc_id else {
            self.lasso.preview_box = None;
            let _ = self.lasso_transform.take();
            return;
        };
        let jp = self.workspace.journal_path(doc_id);
        let Some(s) = self.sessions.get_mut(&doc_id) else {
            self.lasso.preview_box = None;
            let _ = self.lasso_transform.take();
            return;
        };
        if commit_lasso_transform_in_session(
            &mut self.lasso,
            &mut self.lasso_transform,
            s,
            &jp,
        ) {
            self.dirty_canvas = true;
        }
    }

    pub(super) fn update_lasso_hover_side(&mut self, screen_pos: ScreenPoint) -> bool {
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
        let (cur_side, _, cur_handle_pt) = minote_engine::resolve_lasso_rotate_handle(
            sb,
            self.lasso.rotate_side,
            &xf,
            vw,
            vh,
            1.0,
        );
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
}
