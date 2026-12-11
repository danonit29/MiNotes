//! Partial stroke splitting when erasing inside a circular eraser tip.

use minote_core::{PagePoint, StrokeId};

use crate::ink::{Stroke, StrokePoint};
/// Splits a stroke into 0, 1, or multiple sub-strokes by removing points inside the eraser circle.
#[must_use]
pub fn erase_partial_stroke(stroke: &Stroke, center: PagePoint, radius_pt: f32) -> (bool, Vec<Stroke>) {
    let r2 = radius_pt * radius_pt;
    let mut changed = false;
    let mut segments: Vec<Vec<StrokePoint>> = Vec::new();
    let mut current: Vec<StrokePoint> = Vec::new();

    for pt in &stroke.points {
        let dx = pt.x - center.x;
        let dy = pt.y - center.y;
        if dx * dx + dy * dy <= r2 {
            changed = true;
            if current.len() >= 2 {
                segments.push(std::mem::take(&mut current));
            } else {
                current.clear();
            }
        } else {
            current.push(*pt);
        }
    }
    if current.len() >= 2 {
        segments.push(current);
    }

    if !changed {
        return (false, vec![stroke.clone()]);
    }

    let out = segments
        .into_iter()
        .map(|pts| {
            Stroke::new(
                StrokeId::new(),
                stroke.tool,
                stroke.color,
                stroke.base_width_pt,
                pts,
            )
        })
        .collect();
    (true, out)
}
