//! Virtual straightedge ruler geometry and stroke-snapping helper.

use minote_core::PagePoint;

#[derive(Clone, Debug)]
pub struct RulerState {
    pub visible: bool,
    pub center: PagePoint,
    pub angle_rad: f32,
    pub length_pt: f32,
}

impl Default for RulerState {
    fn default() -> Self {
        Self {
            visible: false,
            center: PagePoint::new(297.0, 420.0),
            angle_rad: 0.0,
            length_pt: 340.0,
        }
    }
}

impl RulerState {
    #[must_use]
    pub fn snap_point(&self, p: PagePoint, threshold_pt: f32) -> PagePoint {
        if !self.visible {
            return p;
        }
        let dir = PagePoint::new(self.angle_rad.cos(), self.angle_rad.sin());
        let normal = PagePoint::new(-dir.y, dir.x);
        let rel_x = p.x - self.center.x;
        let rel_y = p.y - self.center.y;
        let dist_perp = rel_x * normal.x + rel_y * normal.y;
        let proj = rel_x * dir.x + rel_y * dir.y;
        if dist_perp.abs() <= threshold_pt && proj.abs() <= self.length_pt * 0.52 {
            let sign = if dist_perp >= 0.0 { 1.0 } else { -1.0 };
            let edge_offset = 18.0 * sign;
            PagePoint::new(
                self.center.x + dir.x * proj + normal.x * edge_offset,
                self.center.y + dir.y * proj + normal.y * edge_offset,
            )
        } else {
            p
        }
    }
}
