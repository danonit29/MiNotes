//! R-tree spatial index for fast O(log N) Lasso and Eraser queries.

use rstar::{AABB, RTree, RTreeObject};

use minote_core::StrokeId;

use crate::ink::Stroke;
#[derive(Clone, Debug, PartialEq)]
pub struct IndexedStroke {
    pub id: StrokeId,
    pub bbox: [f32; 4],
}

impl RTreeObject for IndexedStroke {
    type Envelope = AABB<[f32; 2]>;

    fn envelope(&self) -> Self::Envelope {
        AABB::from_corners([self.bbox[0], self.bbox[1]], [self.bbox[2], self.bbox[3]])
    }
}

/// R-tree spatial index for fast O(log N) Lasso and Eraser queries across tens of thousands of strokes.
#[derive(Clone, Debug, Default)]
pub struct StrokeSpatialIndex {
    tree: RTree<IndexedStroke>,
}

impl StrokeSpatialIndex {
    #[must_use]
    pub fn build(strokes: &[Stroke]) -> Self {
        let items: Vec<IndexedStroke> = strokes
            .iter()
            .map(|s| IndexedStroke {
                id: s.id,
                bbox: s.bbox,
            })
            .collect();
        Self {
            tree: RTree::bulk_load(items),
        }
    }

    pub fn insert_stroke(&mut self, stroke: &Stroke) {
        self.tree.insert(IndexedStroke {
            id: stroke.id,
            bbox: stroke.bbox,
        });
    }

    #[must_use]
    pub fn query_rect(&self, min_x: f32, min_y: f32, max_x: f32, max_y: f32) -> Vec<StrokeId> {
        let env = AABB::from_corners([min_x, min_y], [max_x, max_y]);
        self.tree
            .locate_in_envelope_intersecting(&env)
            .map(|item| item.id)
            .collect()
    }
}
