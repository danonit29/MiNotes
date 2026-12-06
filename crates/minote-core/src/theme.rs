use serde::{Deserialize, Serialize};

use crate::ColorRgba;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum ThemeMode {
    System,
    #[default]
    Dark,
    Light,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ThemeTokens {
    pub is_dark: bool,
    pub app_bg: ColorRgba,
    pub sidebar: ColorRgba,
    pub surface: ColorRgba,
    pub accent: ColorRgba,
    pub text_primary: ColorRgba,
    pub text_secondary: ColorRgba,
    pub border: ColorRgba,
    pub hover: ColorRgba,
    pub selection: ColorRgba,
}

impl ThemeTokens {
    pub const DARK: Self = Self {
        is_dark: true,
        app_bg: ColorRgba::rgb(0x14, 0x14, 0x16),
        sidebar: ColorRgba::rgb(0x1C, 0x1C, 0x1F),
        surface: ColorRgba::rgb(0x24, 0x24, 0x27),
        accent: ColorRgba::rgb(0xD3, 0x32, 0x40),
        text_primary: ColorRgba::rgb(0xF5, 0xF5, 0xF5),
        text_secondary: ColorRgba::rgb(0xA1, 0xA1, 0xAA),
        border: ColorRgba::rgb(0x34, 0x34, 0x38),
        hover: ColorRgba::rgb(0x2C, 0x2C, 0x30),
        selection: ColorRgba::rgb(0x54, 0x25, 0x2B),
    };

    pub const LIGHT: Self = Self {
        is_dark: false,
        app_bg: ColorRgba::rgb(0xFA, 0xFA, 0xFC),
        sidebar: ColorRgba::rgb(0xF2, 0xF2, 0xF5),
        surface: ColorRgba::rgb(0xFF, 0xFF, 0xFF),
        accent: ColorRgba::rgb(0xC9, 0x23, 0x32),
        text_primary: ColorRgba::rgb(0x16, 0x16, 0x18),
        text_secondary: ColorRgba::rgb(0x71, 0x71, 0x7A),
        border: ColorRgba::rgb(0xE4, 0xE4, 0xE7),
        hover: ColorRgba::rgb(0xED, 0xED, 0xF0),
        selection: ColorRgba::rgb(0xF9, 0xDF, 0xE2),
    };

    #[must_use]
    pub fn for_mode(mode: ThemeMode, system_is_dark: bool) -> Self {
        match mode {
            ThemeMode::Dark => Self::DARK,
            ThemeMode::Light => Self::LIGHT,
            ThemeMode::System => {
                if system_is_dark {
                    Self::DARK
                } else {
                    Self::LIGHT
                }
            }
        }
    }
}
