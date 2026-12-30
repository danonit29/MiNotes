use serde::{Deserialize, Serialize};

pub use minote_core::{ReadingColors, ReadingPreset};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReadingParams {
    pub text: [u8; 3],
    pub background: [u8; 3],
    pub invert_luminance: bool,
}

#[must_use]
pub fn reading_params(colors: ReadingColors) -> Option<ReadingParams> {
    match colors.preset {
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
pub fn apply_reading_colors_to_premul_rgba(colors: ReadingColors, rgba: &mut [u8]) {
    let Some(p) = reading_params(colors) else {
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
        // `text` and `background` already encode target polarity for dark presets
        // (white input -> `background`, black input -> `text`), so do not double-invert.
        let t = luma;
        let out_r = p.text[0] as f32 * (1.0 - t) + p.background[0] as f32 * t;
        let out_g = p.text[1] as f32 * (1.0 - t) + p.background[1] as f32 * t;
        let out_b = p.text[2] as f32 * (1.0 - t) + p.background[2] as f32 * t;
        let alpha_norm = a as f32 / 255.0;
        px[0] = (out_r * alpha_norm).round().clamp(0.0, 255.0) as u8;
        px[1] = (out_g * alpha_norm).round().clamp(0.0, 255.0) as u8;
        px[2] = (out_b * alpha_norm).round().clamp(0.0, 255.0) as u8;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reading_presets_map_white_to_background_and_black_to_text() {
        let cases = [
            (
                ReadingPreset::Sepia,
                [248, 239, 218, 255],
                [48, 36, 24, 255],
            ),
            (
                ReadingPreset::NightDark,
                [28, 30, 34, 255],
                [232, 234, 238, 255],
            ),
            (
                ReadingPreset::HighContrastYellow,
                [16, 16, 18, 255],
                [255, 230, 80, 255],
            ),
        ];
        for (preset, expected_white_bg, expected_black_ink) in cases {
            let mut px = [
                255, 255, 255, 255, // white paper
                0, 0, 0, 255, // black ink
                0, 0, 0, 0, // transparent
            ];
            apply_reading_colors_to_premul_rgba(ReadingColors { preset }, &mut px);
            assert_eq!(
                &px[0..4],
                &expected_white_bg,
                "preset {preset:?} white paper must map to background"
            );
            assert_eq!(
                &px[4..8],
                &expected_black_ink,
                "preset {preset:?} black ink must map to text"
            );
            assert_eq!(
                &px[8..12],
                &[0, 0, 0, 0],
                "preset {preset:?} must leave transparent pixels untouched"
            );
        }
    }

    #[test]
    fn original_preset_leaves_pixels_unchanged() {
        let mut px = [255, 255, 255, 255, 10, 20, 30, 255];
        let orig = px;
        apply_reading_colors_to_premul_rgba(
            ReadingColors {
                preset: ReadingPreset::Original,
            },
            &mut px,
        );
        assert_eq!(px, orig);
    }

    #[test]
    fn night_dark_preserves_premultiplied_alpha() {
        // Half-opaque white pixel (premul RGBA: 128, 128, 128, 128 -> unpremul luma 1.0).
        let mut px = [128, 128, 128, 128];
        apply_reading_colors_to_premul_rgba(
            ReadingColors {
                preset: ReadingPreset::NightDark,
            },
            &mut px,
        );
        let a = 128.0_f32 / 255.0;
        let expected = [
            (28.0 * a).round() as u8,
            (30.0 * a).round() as u8,
            (34.0 * a).round() as u8,
            128,
        ];
        assert_eq!(px, expected);
    }
}
