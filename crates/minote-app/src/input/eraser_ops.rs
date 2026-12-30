//! Partial/whole stroke and shape eraser input handler.

use std::path::Path;

use minote_core::{ObjectId, PagePoint};
use minote_engine::{LassoState, ShapeObject, TapeObject, erase_partial_stroke};
use minote_storage::DocumentCommand;

use crate::OpenDocSession;
use crate::input::shape_ops::eraser_hits_shape;

pub(super) fn handle_eraser_point(
    session: &mut OpenDocSession,
    lasso: &mut LassoState,
    journal_path: &Path,
    page_idx: usize,
    page_pt: PagePoint,
    radius: f32,
    whole_stroke: bool,
    deletes_tape: bool,
) -> bool {
    let Some(page) = session.doc.pages.get(page_idx) else {
        return false;
    };
    if deletes_tape
        && let Some(hit_tape) = page
            .tapes
            .iter()
            .rev()
            .find(|t| {
                let x0 = t.rect_pt[0].min(t.rect_pt[2]) - radius;
                let y0 = t.rect_pt[1].min(t.rect_pt[3]) - radius;
                let x1 = t.rect_pt[0].max(t.rect_pt[2]) + radius;
                let y1 = t.rect_pt[1].max(t.rect_pt[3]) + radius;
                page_pt.x >= x0 && page_pt.x <= x1 && page_pt.y >= y0 && page_pt.y <= y1
            })
            .cloned()
    {
        let _: TapeObject = hit_tape.clone();
        session.history.execute(
            DocumentCommand::RemoveTape {
                page_index: page_idx,
                tape: hit_tape,
            },
            &mut session.doc,
            Some(journal_path),
        );
        return true;
    }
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
    if candidates.is_empty() && hit_shape_ids.is_empty() {
        return false;
    }

    let mut removed_strokes = Vec::new();
    let mut added_strokes = Vec::new();
    for s in &page.strokes {
        if !candidates.contains(&s.id) {
            continue;
        }
        if whole_stroke {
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
    if removed_strokes.is_empty() && removed_shapes.is_empty() {
        return false;
    }

    let removed_stroke_ids: Vec<_> = removed_strokes.iter().map(|s| s.id).collect();
    let cleared_selected_shape = !removed_shapes.is_empty()
        && lasso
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
            removed_tapes: Vec::new(),
            added_tapes: Vec::new(),
        },
        &mut session.doc,
        Some(journal_path),
    );
    let mut removed_from_lasso = false;
    if !removed_stroke_ids.is_empty() && !lasso.selected_strokes.is_empty() {
        let before = lasso.selected_strokes.len();
        lasso
            .selected_strokes
            .retain(|id| !removed_stroke_ids.contains(id));
        removed_from_lasso = lasso.selected_strokes.len() != before;
    }
    if cleared_selected_shape || (removed_from_lasso && !lasso.has_selection()) {
        lasso.clear();
    }
    true
}
