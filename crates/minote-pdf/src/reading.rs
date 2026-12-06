use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum ReadingPreset {
    #[default]
    Original,
    Sepia,
    NightDark,
    HighContrastYellow,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReadingParams {
    pub text: [u8; 3],
    pub background: [u8; 3],
    pub invert_luminance: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReadingColors {
    pub preset: ReadingPreset,
}

impl ReadingColors {
    #[must_use]
    pub fn params(self) -> Option<ReadingParams> {
        match self.preset {
            ReadingPreset::Original => None,
            ReadingPreset::Sepia => Some(ReadingParams {
                text: [48, 36, 24],
                background: [248, 239, 218],
                invert_luminance: false,
            }),
            ReadingPreset::NightDark => Some(ReadingParams {
                text: [232, 234, 238],
                background: [28, 30, 34],
                invert_luminance: true,
            }),
            ReadingPreset::HighContrastYellow => Some(ReadingParams {
                text: [255, 230, 80],
                background: [16, 16, 18],
                invert_luminance: true,
            }),
        }
    }

    /// Remaps premultiplied RGBA8 pixels for eye comfort without mutating the source PDF.
    pub fn apply_to_premul_rgba(self, rgba: &mut [u8]) {
        let Some(p) = self.params() else {
            return;
        };
        for px in rgba.as_chunks_mut::<4>().0 {
            let a = px[3];
            if a == 0 {
                continue;
            }
            let r = px[0] as f32 / a as f32;
            let g = px[1] as f32 / a as f32;
            let b = px[2] as f32 / a as f32;
            let luma = (0.299 * r + 0.587 * g + 0.114 * b).clamp(0.0, 1.0);
            let t = if p.invert_luminance { 1.0 - luma } else { luma };
            let out_r = p.text[0] as f32 * (1.0 - t) + p.background[0] as f32 * t;
            let out_g = p.text[1] as f32 * (1.0 - t) + p.background[1] as f32 * t;
            let out_b = p.text[2] as f32 * (1.0 - t) + p.background[2] as f32 * t;
            let alpha_norm = a as f32 / 255.0;
            px[0] = (out_r * alpha_norm).round().clamp(0.0, 255.0) as u8;
            px[1] = (out_g * alpha_norm).round().clamp(0.0, 255.0) as u8;
            px[2] = (out_b * alpha_norm).round().clamp(0.0, 255.0) as u8;
        }
    }
}
