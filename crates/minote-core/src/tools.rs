use serde::{Deserialize, Serialize};

use crate::ColorRgba;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
pub enum ToolKind {
    Hand,
    #[default]
    FountainPen,
    BallpointPen,
    Pencil,
    BrushPen,
    Highlighter,
    WholeEraser,
    PartialEraser,
    Lasso,
    Shape,
    SmartShape,
    LaserPointer,
    Ruler,
    TextTool,
    ImageTool,
    TapeTool,
}

impl ToolKind {
    #[must_use]
    pub fn is_drawing_ink(self) -> bool {
        matches!(
            self,
            Self::FountainPen
                | Self::BallpointPen
                | Self::Pencil
                | Self::BrushPen
                | Self::Highlighter
                | Self::SmartShape
                | Self::Shape
        )
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum PaperTemplate {
    Blank,
    Ruled,
    #[default]
    Grid,
    DotGrid,
    Cornell,
    Music,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum PaperColor {
    #[default]
    PureWhite,
    WarmCream,
    SoftYellow,
    DarkSlate,
}

impl PaperColor {
    #[must_use]
    pub fn background_rgba(self) -> ColorRgba {
        match self {
            Self::PureWhite => ColorRgba::rgb(255, 255, 255),
            Self::WarmCream => ColorRgba::rgb(253, 251, 244),
            Self::SoftYellow => ColorRgba::rgb(254, 249, 224),
            Self::DarkSlate => ColorRgba::rgb(36, 37, 42),
        }
    }

    #[must_use]
    pub fn rule_rgba(self) -> ColorRgba {
        match self {
            Self::DarkSlate => ColorRgba::new(110, 115, 130, 120),
            _ => ColorRgba::new(148, 163, 188, 170),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, Default)]
pub enum PaperSize {
    #[default]
    A4Portrait,
    A4Landscape,
    A5Portrait,
    LetterPortrait,
    Custom {
        width_pt: f32,
        height_pt: f32,
    },
}

impl PaperSize {
    #[must_use]
    pub fn dimensions_pt(self) -> (f32, f32) {
        match self {
            Self::A4Portrait => (595.28, 841.89),
            Self::A4Landscape => (841.89, 595.28),
            Self::A5Portrait => (419.53, 595.28),
            Self::LetterPortrait => (612.0, 792.0),
            Self::Custom {
                width_pt,
                height_pt,
            } => (width_pt.max(100.0), height_pt.max(100.0)),
        }
    }
}
