use glam::{Mat3, Vec2, Vec3};
use serde::{Deserialize, Serialize};

/// Displayed page dimensions in PDF points after applying clockwise view rotation.
#[must_use]
pub const fn displayed_dimensions_pt(width_pt: f32, height_pt: f32, rotation_deg: u16) -> (f32, f32) {
    if rotation_deg % 180 == 90 {
        (height_pt, width_pt)
    } else {
        (width_pt, height_pt)
    }
}

/// Logical pixels per PDF point at 100% zoom (96 DPI standard).
pub const PT_TO_PX_AT_100: f32 = 96.0 / 72.0;

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct DevicePoint {
    pub x: f32,
    pub y: f32,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct ScreenPoint {
    pub x: f32,
    pub y: f32,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct ViewportPoint {
    pub x: f32,
    pub y: f32,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct DocPoint {
    pub x: f32,
    pub y: f32,
}

/// Fixed page coordinates in PDF points (1 pt = 1/72 inch, origin at top-left of unrotated page).
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct PagePoint {
    pub x: f32,
    pub y: f32,
}

impl PagePoint {
    #[must_use]
    pub const fn new(x: f32, y: f32) -> Self {
        Self { x, y }
    }

    #[must_use]
    pub fn to_vec2(self) -> Vec2 {
        Vec2::new(self.x, self.y)
    }

    #[must_use]
    pub fn distance_to(self, other: Self) -> f32 {
        self.to_vec2().distance(other.to_vec2())
    }
}

/// Affine mapping between page coordinates (pt) and screen canvas pixels.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PageTransform {
    /// Page rectangle on canvas in logical pixels.
    pub origin_x: f32,
    pub origin_y: f32,
    /// Pixels per PDF point (`zoom * PT_TO_PX_AT_100`).
    pub scale: f32,
    /// Unrotated page size in points.
    pub width_pt: f32,
    pub height_pt: f32,
    /// Clockwise view rotation in degrees (0, 90, 180, 270).
    pub rotation_deg: u16,
}

impl PageTransform {
    #[must_use]
    pub fn m_page(&self) -> Mat3 {
        let w = self.width_pt;
        let h = self.height_pt;
        match self.rotation_deg % 360 {
            90 => Mat3::from_cols(
                Vec3::new(0.0, 1.0, 0.0),
                Vec3::new(-1.0, 0.0, 0.0),
                Vec3::new(h, 0.0, 1.0),
            ),
            180 => Mat3::from_cols(
                Vec3::new(-1.0, 0.0, 0.0),
                Vec3::new(0.0, -1.0, 0.0),
                Vec3::new(w, h, 1.0),
            ),
            270 => Mat3::from_cols(
                Vec3::new(0.0, -1.0, 0.0),
                Vec3::new(1.0, 0.0, 0.0),
                Vec3::new(0.0, w, 1.0),
            ),
            _ => Mat3::IDENTITY,
        }
    }

    #[must_use]
    pub fn m_viewport(&self) -> Mat3 {
        Mat3::from_cols(
            Vec3::new(self.scale, 0.0, 0.0),
            Vec3::new(0.0, self.scale, 0.0),
            Vec3::new(self.origin_x, self.origin_y, 1.0),
        )
    }

    #[must_use]
    pub fn displayed_size_px(&self) -> (f32, f32) {
        let (w_pt, h_pt) = displayed_dimensions_pt(self.width_pt, self.height_pt, self.rotation_deg);
        (w_pt * self.scale, h_pt * self.scale)
    }

    #[must_use]
    pub fn page_to_screen(&self, p: PagePoint) -> ScreenPoint {
        transform_page_to_screen(self.m_viewport(), self.m_page(), p)
    }

    #[must_use]
    pub fn screen_to_page(&self, s: ScreenPoint) -> PagePoint {
        transform_screen_to_page(self.m_viewport(), self.m_page(), s)
    }

    #[must_use]
    pub fn contains_screen_point(&self, s: ScreenPoint) -> bool {
        let (w, h) = self.displayed_size_px();
        s.x >= self.origin_x
            && s.y >= self.origin_y
            && s.x <= self.origin_x + w
            && s.y <= self.origin_y + h
    }
}

/// P_screen = M_viewport * M_page * P_page
#[must_use]
pub fn transform_page_to_screen(m_viewport: Mat3, m_page: Mat3, p: PagePoint) -> ScreenPoint {
    let out = m_viewport * m_page * Vec3::new(p.x, p.y, 1.0);
    ScreenPoint { x: out.x, y: out.y }
}

/// P_page = (M_viewport * M_page)^(-1) * P_screen
#[must_use]
pub fn transform_screen_to_page(m_viewport: Mat3, m_page: Mat3, s: ScreenPoint) -> PagePoint {
    let inv = (m_viewport * m_page).inverse();
    let out = inv * Vec3::new(s.x, s.y, 1.0);
    PagePoint { x: out.x, y: out.y }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Tile {
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn displayed_dimensions_pt_swaps_on_quarter_turns() {
        assert_eq!(displayed_dimensions_pt(595.0, 842.0, 0), (595.0, 842.0));
        assert_eq!(displayed_dimensions_pt(595.0, 842.0, 90), (842.0, 595.0));
        assert_eq!(displayed_dimensions_pt(595.0, 842.0, 180), (595.0, 842.0));
        assert_eq!(displayed_dimensions_pt(595.0, 842.0, 270), (842.0, 595.0));
        assert_eq!(displayed_dimensions_pt(595.0, 842.0, 450), (842.0, 595.0));
    }

    #[test]
    fn roundtrip_page_screen_all_rotations() {
        for rot in [0_u16, 90, 180, 270] {
            let xf = PageTransform {
                origin_x: 120.0,
                origin_y: 45.0,
                scale: 1.75,
                width_pt: 595.0,
                height_pt: 842.0,
                rotation_deg: rot,
            };
            let orig = PagePoint::new(123.45, 456.78);
            let scr = xf.page_to_screen(orig);
            let back = xf.screen_to_page(scr);
            assert!((orig.x - back.x).abs() < 1e-3, "rot={rot} x mismatch");
            assert!((orig.y - back.y).abs() < 1e-3, "rot={rot} y mismatch");
        }
    }
}
