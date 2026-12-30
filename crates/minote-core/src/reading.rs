use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum ReadingPreset {
    #[default]
    Original,
    Sepia,
    NightDark,
    HighContrastYellow,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReadingColors {
    pub preset: ReadingPreset,
}
