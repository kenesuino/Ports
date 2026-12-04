//! Multi-theme semantic design tokens and egui theme setup matching `Ports`.

use eframe::egui::{self, Color32, CornerRadius, FontData, FontDefinitions, FontFamily, Stroke};

pub const SPACE_1: f32 = 4.0;
pub const SPACE_2: f32 = 8.0;
pub const SPACE_3: f32 = 12.0;
pub const SPACE_4: f32 = 16.0;

/// Supported visual themes for `Ports`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ThemeMode {
    #[default]
    MaterialBlack,
    MaterialGray,
    CrispLight,
}

impl ThemeMode {
    pub const ALL: [Self; 3] = [Self::MaterialBlack, Self::MaterialGray, Self::CrispLight];

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::MaterialBlack => "material_black",
            Self::MaterialGray => "material_gray",
            Self::CrispLight => "crisp_light",
        }
    }

    pub fn from_str_lossy(value: &str) -> Self {
        match value.trim() {
            "material_gray" | "neutral_dark" => Self::MaterialGray,
            "crisp_light" => Self::CrispLight,
            _ => Self::MaterialBlack,
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::MaterialBlack => "Material Black",
            Self::MaterialGray => "Material Gray",
            Self::CrispLight => "Material Light",
        }
    }

    pub const fn description(self) -> &'static str {
        match self {
            Self::MaterialBlack => "Deep Material obsidian & charcoal surfaces with restrained accents",
            Self::MaterialGray => "Soft Material dark graphite surfaces with neutral contrast",
            Self::CrispLight => "Clean neutral paper & light gray daylight surfaces",
        }
    }

    pub const fn next(self) -> Self {
        match self {
            Self::MaterialBlack => Self::MaterialGray,
            Self::MaterialGray => Self::CrispLight,
            Self::CrispLight => Self::MaterialBlack,
        }
    }

    pub const fn is_dark(self) -> bool {
        !matches!(self, Self::CrispLight)
    }

    pub fn palette(self) -> ThemePalette {
        match self {
            Self::MaterialBlack => material_black(),
            Self::MaterialGray => material_gray(),
            Self::CrispLight => crisp_light(),
        }
    }
}

/// Independent terminal color schemes decoupled from the UI Material chrome.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum TerminalColorScheme {
    #[default]
    MatchUi,
    TokyoNight,
    CatppuccinMocha,
    GruvboxDark,
    RosePine,
    OneLight,
}

impl TerminalColorScheme {
    pub const ALL: [Self; 6] = [
        Self::MatchUi,
        Self::TokyoNight,
        Self::CatppuccinMocha,
        Self::GruvboxDark,
        Self::RosePine,
        Self::OneLight,
    ];

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::MatchUi => "match_ui",
            Self::TokyoNight => "tokyo_night",
            Self::CatppuccinMocha => "catppuccin_mocha",
            Self::GruvboxDark => "gruvbox_dark",
            Self::RosePine => "rose_pine",
            Self::OneLight => "one_light",
        }
    }

    pub fn from_str_lossy(value: &str) -> Self {
        match value.trim() {
            "tokyo_night" => Self::TokyoNight,
            "catppuccin_mocha" => Self::CatppuccinMocha,
            "gruvbox_dark" => Self::GruvboxDark,
            "rose_pine" => Self::RosePine,
            "one_light" => Self::OneLight,
            _ => Self::MatchUi,
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::MatchUi => "Match UI",
            Self::TokyoNight => "Tokyo Night",
            Self::CatppuccinMocha => "Catppuccin",
            Self::GruvboxDark => "Gruvbox",
            Self::RosePine => "Rosé Pine",
            Self::OneLight => "One Light",
        }
    }

    pub fn swatches(self, ui_palette: &ThemePalette) -> [Color32; 4] {
        match self {
            Self::MatchUi => [
                ui_palette.terminal_bg,
                ui_palette.terminal_fg,
                ui_palette.ansi_16[2],
                ui_palette.ansi_16[4],
            ],
            _ => {
                let p = palette_with_terminal_scheme(ThemeMode::MaterialBlack, self);
                [p.terminal_bg, p.terminal_fg, p.ansi_16[2], p.ansi_16[4]]
            }
        }
    }
}

/// Build a `ThemePalette` combining the selected UI `ThemeMode` with an optional
/// independent `TerminalColorScheme` override for the terminal canvas & ANSI 16 palette.
pub fn palette_with_terminal_scheme(mode: ThemeMode, scheme: TerminalColorScheme) -> ThemePalette {
    let mut p = mode.palette();
    match scheme {
        TerminalColorScheme::MatchUi => p,
        TerminalColorScheme::TokyoNight => {
            p.terminal_bg = Color32::from_rgb(0x1a, 0x1b, 0x26);
            p.terminal_fg = Color32::from_rgb(0xc0, 0xca, 0xf5);
            p.cursor_fill = Color32::from_rgb(0x7a, 0xa2, 0xf7);
            p.selection_bg = Color32::from_rgb(0x28, 0x34, 0x57);
            p.search_highlight = Color32::from_rgb(0x3d, 0x59, 0xa1);
            p.ansi_16 = [
                Color32::from_rgb(0x15, 0x16, 0x1e),
                Color32::from_rgb(0xf7, 0x76, 0x8e),
                Color32::from_rgb(0x9e, 0xce, 0x6a),
                Color32::from_rgb(0xe0, 0xaf, 0x68),
                Color32::from_rgb(0x7a, 0xa2, 0xf7),
                Color32::from_rgb(0xbb, 0x9a, 0xf7),
                Color32::from_rgb(0x7d, 0xcf, 0xff),
                Color32::from_rgb(0xa9, 0xb1, 0xd6),
                Color32::from_rgb(0x41, 0x48, 0x68),
                Color32::from_rgb(0xf7, 0x76, 0x8e),
                Color32::from_rgb(0x9e, 0xce, 0x6a),
                Color32::from_rgb(0xe0, 0xaf, 0x68),
                Color32::from_rgb(0x7a, 0xa2, 0xf7),
                Color32::from_rgb(0xbb, 0x9a, 0xf7),
                Color32::from_rgb(0x7d, 0xcf, 0xff),
                Color32::from_rgb(0xc0, 0xca, 0xf5),
            ];
            p
        }
        TerminalColorScheme::CatppuccinMocha => {
            p.terminal_bg = Color32::from_rgb(0x1e, 0x1e, 0x2e);
            p.terminal_fg = Color32::from_rgb(0xcd, 0xd6, 0xf4);
            p.cursor_fill = Color32::from_rgb(0xf5, 0xe0, 0xdc);
            p.selection_bg = Color32::from_rgb(0x31, 0x32, 0x44);
            p.search_highlight = Color32::from_rgb(0x58, 0x5b, 0x70);
            p.ansi_16 = [
                Color32::from_rgb(0x45, 0x47, 0x5a),
                Color32::from_rgb(0xf3, 0x8b, 0xa8),
                Color32::from_rgb(0xa6, 0xe3, 0xa1),
                Color32::from_rgb(0xf9, 0xe2, 0xaf),
                Color32::from_rgb(0x89, 0xb4, 0xfa),
                Color32::from_rgb(0xf5, 0xc2, 0xe7),
                Color32::from_rgb(0x94, 0xe2, 0xd5),
                Color32::from_rgb(0xba, 0xc2, 0xde),
                Color32::from_rgb(0x58, 0x5b, 0x70),
                Color32::from_rgb(0xf3, 0x8b, 0xa8),
                Color32::from_rgb(0xa6, 0xe3, 0xa1),
                Color32::from_rgb(0xf9, 0xe2, 0xaf),
                Color32::from_rgb(0x89, 0xb4, 0xfa),
                Color32::from_rgb(0xf5, 0xc2, 0xe7),
                Color32::from_rgb(0x94, 0xe2, 0xd5),
                Color32::from_rgb(0xcd, 0xd6, 0xf4),
            ];
            p
        }
        TerminalColorScheme::GruvboxDark => {
            p.terminal_bg = Color32::from_rgb(0x1d, 0x20, 0x21);
            p.terminal_fg = Color32::from_rgb(0xeb, 0xdb, 0xb2);
            p.cursor_fill = Color32::from_rgb(0xfe, 0x80, 0x19);
            p.selection_bg = Color32::from_rgb(0x3c, 0x38, 0x36);
            p.search_highlight = Color32::from_rgb(0x50, 0x49, 0x45);
            p.ansi_16 = [
                Color32::from_rgb(0x28, 0x28, 0x28),
                Color32::from_rgb(0xcc, 0x24, 0x1d),
                Color32::from_rgb(0x98, 0x97, 0x1a),
                Color32::from_rgb(0xd7, 0x99, 0x21),
                Color32::from_rgb(0x45, 0x85, 0x88),
                Color32::from_rgb(0xb1, 0x62, 0x86),
                Color32::from_rgb(0x68, 0x9d, 0x6a),
                Color32::from_rgb(0xa8, 0x99, 0x84),
                Color32::from_rgb(0x92, 0x83, 0x74),
                Color32::from_rgb(0xfb, 0x49, 0x34),
                Color32::from_rgb(0xb8, 0xbb, 0x26),
                Color32::from_rgb(0xfa, 0xbd, 0x2f),
                Color32::from_rgb(0x83, 0xa5, 0x98),
                Color32::from_rgb(0xd3, 0x86, 0x9b),
                Color32::from_rgb(0x8e, 0xc0, 0x7c),
                Color32::from_rgb(0xeb, 0xdb, 0xb2),
            ];
            p
        }
        TerminalColorScheme::RosePine => {
            p.terminal_bg = Color32::from_rgb(0x19, 0x17, 0x24);
            p.terminal_fg = Color32::from_rgb(0xe0, 0xde, 0xf4);
            p.cursor_fill = Color32::from_rgb(0xeb, 0xbc, 0xba);
            p.selection_bg = Color32::from_rgb(0x26, 0x23, 0x3a);
            p.search_highlight = Color32::from_rgb(0x40, 0x3d, 0x52);
            p.ansi_16 = [
                Color32::from_rgb(0x26, 0x23, 0x3a),
                Color32::from_rgb(0xeb, 0x6f, 0x92),
                Color32::from_rgb(0x31, 0x74, 0x8f),
                Color32::from_rgb(0xf6, 0xc1, 0x77),
                Color32::from_rgb(0x9c, 0xcf, 0xd8),
                Color32::from_rgb(0xc4, 0xa7, 0xe7),
                Color32::from_rgb(0xeb, 0xbc, 0xba),
                Color32::from_rgb(0xe0, 0xde, 0xf4),
                Color32::from_rgb(0x6e, 0x6a, 0x86),
                Color32::from_rgb(0xeb, 0x6f, 0x92),
                Color32::from_rgb(0x31, 0x74, 0x8f),
                Color32::from_rgb(0xf6, 0xc1, 0x77),
                Color32::from_rgb(0x9c, 0xcf, 0xd8),
                Color32::from_rgb(0xc4, 0xa7, 0xe7),
                Color32::from_rgb(0xeb, 0xbc, 0xba),
                Color32::from_rgb(0xe0, 0xde, 0xf4),
            ];
            p
        }
        TerminalColorScheme::OneLight => {
            p.terminal_bg = Color32::from_rgb(0xfa, 0xfa, 0xfa);
            p.terminal_fg = Color32::from_rgb(0x38, 0x3a, 0x42);
            p.cursor_fill = Color32::from_rgb(0x40, 0x78, 0xf2);
            p.selection_bg = Color32::from_rgb(0xe5, 0xe5, 0xe6);
            p.search_highlight = Color32::from_rgb(0xd4, 0xe4, 0xfc);
            p.ansi_16 = [
                Color32::from_rgb(0x38, 0x3a, 0x42),
                Color32::from_rgb(0xe4, 0x56, 0x49),
                Color32::from_rgb(0x50, 0xa1, 0x4f),
                Color32::from_rgb(0xc1, 0x84, 0x01),
                Color32::from_rgb(0x40, 0x78, 0xf2),
                Color32::from_rgb(0xa6, 0x26, 0xa4),
                Color32::from_rgb(0x01, 0x84, 0xbc),
                Color32::from_rgb(0xa0, 0xa1, 0xa7),
                Color32::from_rgb(0x69, 0x6c, 0x77),
                Color32::from_rgb(0xe4, 0x56, 0x49),
                Color32::from_rgb(0x50, 0xa1, 0x4f),
                Color32::from_rgb(0xc1, 0x84, 0x01),
                Color32::from_rgb(0x40, 0x78, 0xf2),
                Color32::from_rgb(0xa6, 0x26, 0xa4),
                Color32::from_rgb(0x01, 0x84, 0xbc),
                Color32::from_rgb(0x20, 0x22, 0x26),
            ];
            p
        }
    }
}

/// Complete semantic color palette for UI surfaces, status indicators, and terminal canvas.
#[derive(Debug, Clone, Copy)]
pub struct ThemePalette {
    pub is_dark: bool,
    pub canvas: Color32,
    pub panel: Color32,
    pub surface: Color32,
    pub hover: Color32,
    pub pressed: Color32,
    pub border: Color32,
    pub divider: Color32,
    pub text: Color32,
    pub text_secondary: Color32,
    pub text_muted: Color32,
    pub text_disabled: Color32,
    pub accent: Color32,
    pub accent_hover: Color32,
    pub accent_fg: Color32,
    pub accent_bg: Color32,
    pub listening: Color32,
    pub listening_bg: Color32,
    pub listening_border: Color32,
    pub waiting: Color32,
    pub waiting_bg: Color32,
    pub waiting_border: Color32,
    pub destructive: Color32,
    pub destructive_bg: Color32,
    pub destructive_border: Color32,
    pub selection_bg: Color32,
    pub focus: Color32,
    pub terminal_bg: Color32,
    pub terminal_fg: Color32,
    pub cursor_fill: Color32,
    pub search_highlight: Color32,
    pub ansi_16: [Color32; 16],
}

fn material_black() -> ThemePalette {
    ThemePalette {
    is_dark: true,
    canvas: Color32::from_rgb(0x0d, 0x0d, 0x0d),
    panel: Color32::from_rgb(0x14, 0x14, 0x14),
    surface: Color32::from_rgb(0x1c, 0x1c, 0x1c),
    hover: Color32::from_rgb(0x24, 0x24, 0x24),
    pressed: Color32::from_rgb(0x2e, 0x2e, 0x2e),
    border: Color32::from_rgb(0x2b, 0x2b, 0x2b),
    divider: Color32::from_rgb(0x20, 0x20, 0x20),
    text: Color32::from_rgb(0xeb, 0xeb, 0xeb),
    text_secondary: Color32::from_rgb(0xa8, 0xa8, 0xa8),
    text_muted: Color32::from_rgb(0x7d, 0x7d, 0x7d),
    text_disabled: Color32::from_rgb(0x52, 0x52, 0x52),
    accent: Color32::from_rgb(0xd4, 0xd4, 0xd4),
    accent_hover: Color32::from_rgb(0xe8, 0xe8, 0xe8),
    accent_fg: Color32::from_rgb(0x11, 0x11, 0x11),
    accent_bg: Color32::from_rgb(0x26, 0x26, 0x26),
    listening: Color32::from_rgb(0x6b, 0xa8, 0x88),
    listening_bg: Color32::from_rgb(0x18, 0x24, 0x1e),
    listening_border: Color32::from_rgb(0x2b, 0x42, 0x36),
    waiting: Color32::from_rgb(0xc7, 0xa5, 0x62),
    waiting_bg: Color32::from_rgb(0x26, 0x21, 0x17),
    waiting_border: Color32::from_rgb(0x47, 0x3c, 0x26),
    destructive: Color32::from_rgb(0xcf, 0x76, 0x7a),
    destructive_bg: Color32::from_rgb(0x26, 0x18, 0x19),
    destructive_border: Color32::from_rgb(0x4a, 0x2c, 0x2e),
    selection_bg: Color32::from_rgb(0x30, 0x30, 0x30),
    focus: Color32::from_rgb(0xa3, 0xa3, 0xa3),
    terminal_bg: Color32::from_rgb(0x0d, 0x0d, 0x0d),
    terminal_fg: Color32::from_rgb(0xe6, 0xe6, 0xe6),
    cursor_fill: Color32::from_rgba_unmultiplied(0xe6, 0xe6, 0xe6, 170),
    search_highlight: Color32::from_rgba_unmultiplied(0xc7, 0xa5, 0x62, 85),
    ansi_16: [
        Color32::from_rgb(0x1c, 0x1c, 0x1c),
        Color32::from_rgb(0xc4, 0x6a, 0x6f),
        Color32::from_rgb(0x6b, 0xa8, 0x88),
        Color32::from_rgb(0xc7, 0xa5, 0x62),
        Color32::from_rgb(0x73, 0x94, 0xb5),
        Color32::from_rgb(0xa3, 0x86, 0xb8),
        Color32::from_rgb(0x6a, 0xa3, 0xa8),
        Color32::from_rgb(0xcc, 0xcc, 0xcc),
        Color32::from_rgb(0x66, 0x66, 0x66),
        Color32::from_rgb(0xd4, 0x82, 0x86),
        Color32::from_rgb(0x82, 0xbd, 0x9e),
        Color32::from_rgb(0xd4, 0xb6, 0x79),
        Color32::from_rgb(0x8c, 0xab, 0xca),
        Color32::from_rgb(0xb5, 0x9b, 0xc9),
        Color32::from_rgb(0x82, 0xb8, 0xbd),
        Color32::from_rgb(0xed, 0xed, 0xed),
    ],
}
}

fn material_gray() -> ThemePalette {
    ThemePalette {
    is_dark: true,
    canvas: Color32::from_rgb(0x16, 0x16, 0x16),
    panel: Color32::from_rgb(0x1d, 0x1d, 0x1d),
    surface: Color32::from_rgb(0x25, 0x25, 0x25),
    hover: Color32::from_rgb(0x2e, 0x2e, 0x2e),
    pressed: Color32::from_rgb(0x38, 0x38, 0x38),
    border: Color32::from_rgb(0x34, 0x34, 0x34),
    divider: Color32::from_rgb(0x28, 0x28, 0x28),
    text: Color32::from_rgb(0xed, 0xed, 0xed),
    text_secondary: Color32::from_rgb(0xb0, 0xb0, 0xb0),
    text_muted: Color32::from_rgb(0x84, 0x84, 0x84),
    text_disabled: Color32::from_rgb(0x5a, 0x5a, 0x5a),
    accent: Color32::from_rgb(0xdc, 0xdc, 0xdc),
    accent_hover: Color32::from_rgb(0xf0, 0xf0, 0xf0),
    accent_fg: Color32::from_rgb(0x14, 0x14, 0x14),
    accent_bg: Color32::from_rgb(0x2f, 0x2f, 0x2f),
    listening: Color32::from_rgb(0x72, 0xad, 0x8e),
    listening_bg: Color32::from_rgb(0x1d, 0x2a, 0x23),
    listening_border: Color32::from_rgb(0x31, 0x4a, 0x3d),
    waiting: Color32::from_rgb(0xc9, 0xa8, 0x68),
    waiting_bg: Color32::from_rgb(0x2b, 0x25, 0x1b),
    waiting_border: Color32::from_rgb(0x4d, 0x41, 0x2c),
    destructive: Color32::from_rgb(0xd1, 0x7a, 0x7e),
    destructive_bg: Color32::from_rgb(0x2b, 0x1d, 0x1e),
    destructive_border: Color32::from_rgb(0x52, 0x32, 0x34),
    selection_bg: Color32::from_rgb(0x3a, 0x3a, 0x3a),
    focus: Color32::from_rgb(0xab, 0xab, 0xab),
    terminal_bg: Color32::from_rgb(0x16, 0x16, 0x16),
    terminal_fg: Color32::from_rgb(0xea, 0xea, 0xea),
    cursor_fill: Color32::from_rgba_unmultiplied(0xea, 0xea, 0xea, 170),
    search_highlight: Color32::from_rgba_unmultiplied(0xc9, 0xa8, 0x68, 85),
    ansi_16: [
        Color32::from_rgb(0x22, 0x22, 0x22),
        Color32::from_rgb(0xc4, 0x6a, 0x6f),
        Color32::from_rgb(0x72, 0xad, 0x8e),
        Color32::from_rgb(0xc9, 0xa8, 0x68),
        Color32::from_rgb(0x78, 0x99, 0xba),
        Color32::from_rgb(0xa8, 0x8b, 0xbd),
        Color32::from_rgb(0x70, 0xa8, 0xad),
        Color32::from_rgb(0xd2, 0xd2, 0xd2),
        Color32::from_rgb(0x70, 0x70, 0x70),
        Color32::from_rgb(0xd4, 0x82, 0x86),
        Color32::from_rgb(0x88, 0xc2, 0xa3),
        Color32::from_rgb(0xd6, 0xb8, 0x7d),
        Color32::from_rgb(0x90, 0xb0, 0xcf),
        Color32::from_rgb(0xba, 0xa0, 0xce),
        Color32::from_rgb(0x88, 0xbd, 0xc2),
        Color32::from_rgb(0xf0, 0xf0, 0xf0),
    ],
}
}

fn crisp_light() -> ThemePalette {
    ThemePalette {
    is_dark: false,
    canvas: Color32::from_rgb(0xfa, 0xfa, 0xfa),
    panel: Color32::from_rgb(0xf2, 0xf2, 0xf2),
    surface: Color32::from_rgb(0xff, 0xff, 0xff),
    hover: Color32::from_rgb(0xe6, 0xe6, 0xe6),
    pressed: Color32::from_rgb(0xd6, 0xd6, 0xd6),
    border: Color32::from_rgb(0xd4, 0xd4, 0xd4),
    divider: Color32::from_rgb(0xe3, 0xe3, 0xe3),
    text: Color32::from_rgb(0x17, 0x17, 0x17),
    text_secondary: Color32::from_rgb(0x40, 0x40, 0x40),
    text_muted: Color32::from_rgb(0x66, 0x66, 0x66),
    text_disabled: Color32::from_rgb(0x9e, 0x9e, 0x9e),
    accent: Color32::from_rgb(0x26, 0x26, 0x26),
    accent_hover: Color32::from_rgb(0x40, 0x40, 0x40),
    accent_fg: Color32::from_rgb(0xff, 0xff, 0xff),
    accent_bg: Color32::from_rgb(0xe8, 0xe8, 0xe8),
    listening: Color32::from_rgb(0x2f, 0x6f, 0x4e),
    listening_bg: Color32::from_rgb(0xe8, 0xf2, 0xec),
    listening_border: Color32::from_rgb(0xb8, 0xd4, 0xc4),
    waiting: Color32::from_rgb(0x8c, 0x62, 0x1b),
    waiting_bg: Color32::from_rgb(0xf7, 0xf1, 0xe3),
    waiting_border: Color32::from_rgb(0xde, 0xcb, 0xa4),
    destructive: Color32::from_rgb(0x9e, 0x3b, 0x40),
    destructive_bg: Color32::from_rgb(0xf7, 0xe8, 0xe9),
    destructive_border: Color32::from_rgb(0xde, 0xb8, 0xba),
    selection_bg: Color32::from_rgb(0xdc, 0xdc, 0xdc),
    focus: Color32::from_rgb(0x52, 0x52, 0x52),
    terminal_bg: Color32::from_rgb(0xfa, 0xfa, 0xfa),
    terminal_fg: Color32::from_rgb(0x17, 0x17, 0x17),
    cursor_fill: Color32::from_rgba_unmultiplied(0x17, 0x17, 0x17, 165),
    search_highlight: Color32::from_rgba_unmultiplied(0x8c, 0x62, 0x1b, 75),
    ansi_16: [
        Color32::from_rgb(0x17, 0x17, 0x17),
        Color32::from_rgb(0x9e, 0x3b, 0x40),
        Color32::from_rgb(0x2f, 0x6f, 0x4e),
        Color32::from_rgb(0x8c, 0x62, 0x1b),
        Color32::from_rgb(0x3a, 0x5a, 0x7a),
        Color32::from_rgb(0x6b, 0x4c, 0x82),
        Color32::from_rgb(0x2e, 0x68, 0x6e),
        Color32::from_rgb(0x52, 0x52, 0x52),
        Color32::from_rgb(0x73, 0x73, 0x73),
        Color32::from_rgb(0xb0, 0x48, 0x4d),
        Color32::from_rgb(0x3a, 0x82, 0x5d),
        Color32::from_rgb(0x9e, 0x70, 0x22),
        Color32::from_rgb(0x47, 0x6c, 0x91),
        Color32::from_rgb(0x7c, 0x59, 0x96),
        Color32::from_rgb(0x38, 0x7a, 0x80),
        Color32::from_rgb(0x33, 0x33, 0x33),
    ],
}
}

pub fn parse_hex_color(hex: &str) -> Option<Color32> {
    let raw = hex.strip_prefix('#')?;
    if raw.len() != 6 || !raw.is_ascii() {
        return None;
    }
    let r = u8::from_str_radix(&raw[0..2], 16).ok()?;
    let g = u8::from_str_radix(&raw[2..4], 16).ok()?;
    let b = u8::from_str_radix(&raw[4..6], 16).ok()?;
    Some(Color32::from_rgb(r, g, b))
}

const MONO_FONT_CATALOG: &[(&str, &[&str])] = &[
    ("Cascadia Code", &["CascadiaCode.ttf", "CascadiaCodePL.ttf"]),
    ("Cascadia Mono", &["CascadiaMono.ttf", "CascadiaMonoPL.ttf"]),
    (
        "JetBrains Mono",
        &["JetBrainsMono-Regular.ttf", "JetBrainsMonoNerdFont-Regular.ttf"],
    ),
    ("Fira Code", &["FiraCode-Regular.ttf", "FiraCodeNerdFont-Regular.ttf"]),
    ("Consolas", &["consola.ttf"]),
    ("Lucida Console", &["lucon.ttf"]),
];

fn find_windows_font_file(filenames: &[&str]) -> Option<std::path::PathBuf> {
    let mut dirs = Vec::new();
    if let Some(windir) = std::env::var_os("WINDIR") {
        dirs.push(std::path::PathBuf::from(windir).join("Fonts"));
    } else {
        dirs.push(std::path::PathBuf::from(r"C:\Windows\Fonts"));
    }
    if let Some(local) = std::env::var_os("LOCALAPPDATA") {
        dirs.push(
            std::path::PathBuf::from(local)
                .join("Microsoft")
                .join("Windows")
                .join("Fonts"),
        );
    }
    for dir in dirs {
        for file in filenames {
            let candidate = dir.join(file);
            if candidate.is_file() {
                return Some(candidate);
            }
        }
    }
    None
}

/// Detect installed Windows monospace developer fonts for the Preferences picker.
pub fn available_mono_fonts() -> Vec<String> {
    let mut out = vec!["Default".to_owned()];
    for (label, files) in MONO_FONT_CATALOG {
        if find_windows_font_file(files).is_some() {
            out.push((*label).to_owned());
        }
    }
    out
}

/// Install Windows system UI and preferred monospace fonts.
pub fn install_fonts(ctx: &egui::Context, preferred_mono: &str) {
    let mut fonts = FontDefinitions::default();

    let ui_candidates = [
        r"C:\Windows\Fonts\segoeui.ttf",
        r"C:\Windows\Fonts\arial.ttf",
    ];
    for path in ui_candidates {
        if let Ok(bytes) = std::fs::read(path) {
            fonts
                .font_data
                .insert("windows_ui".to_owned(), FontData::from_owned(bytes).into());
            if let Some(fam) = fonts.families.get_mut(&FontFamily::Proportional) {
                fam.insert(0, "windows_ui".to_owned());
            }
            break;
        }
    }

    let mut mono_loaded = false;
    if preferred_mono != "Default"
        && let Some((_, files)) = MONO_FONT_CATALOG
            .iter()
            .find(|(label, _)| label.eq_ignore_ascii_case(preferred_mono))
        && let Some(path) = find_windows_font_file(files)
        && let Ok(bytes) = std::fs::read(path)
    {
        fonts.font_data.insert(
            "windows_mono".to_owned(),
            FontData::from_owned(bytes).into(),
        );
        if let Some(fam) = fonts.families.get_mut(&FontFamily::Monospace) {
            fam.insert(0, "windows_mono".to_owned());
        }
        mono_loaded = true;
    }

    if !mono_loaded {
        for (_, files) in MONO_FONT_CATALOG {
            if let Some(path) = find_windows_font_file(files)
                && let Ok(bytes) = std::fs::read(path)
            {
                fonts.font_data.insert(
                    "windows_mono".to_owned(),
                    FontData::from_owned(bytes).into(),
                );
                if let Some(fam) = fonts.families.get_mut(&FontFamily::Monospace) {
                    fam.insert(0, "windows_mono".to_owned());
                }
                break;
            }
        }
    }
    ctx.set_fonts(fonts);
}

/// Apply semantic spacing and visuals for the selected `ThemeMode`.
pub fn apply_theme(ctx: &egui::Context, mode: ThemeMode) {
    let p = mode.palette();
    let mut style = (*ctx.style()).clone();
    style.spacing.item_spacing = egui::vec2(SPACE_2, SPACE_1);
    style.spacing.button_padding = egui::vec2(10.0, 5.0);
    style.spacing.window_margin = egui::Margin::same(SPACE_3 as i8);

    let mut v = if p.is_dark {
        egui::Visuals::dark()
    } else {
        egui::Visuals::light()
    };
    v.dark_mode = p.is_dark;
    v.window_fill = p.panel;
    v.panel_fill = p.panel;
    v.faint_bg_color = p.surface;
    v.extreme_bg_color = p.canvas;
    v.code_bg_color = p.canvas;
    v.override_text_color = Some(p.text);
    v.selection.bg_fill = p.selection_bg;
    v.selection.stroke = Stroke::new(1.0_f32, p.focus);

    v.widgets.noninteractive.bg_fill = p.panel;
    v.widgets.noninteractive.weak_bg_fill = p.panel;
    v.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, p.divider);
    v.widgets.noninteractive.fg_stroke = Stroke::new(1.0_f32, p.text_secondary);
    v.widgets.noninteractive.corner_radius = CornerRadius::same(6);

    v.widgets.inactive.bg_fill = p.surface;
    v.widgets.inactive.weak_bg_fill = p.surface;
    v.widgets.inactive.bg_stroke = Stroke::new(1.0_f32, p.border);
    v.widgets.inactive.fg_stroke = Stroke::new(1.0_f32, p.text);
    v.widgets.inactive.corner_radius = CornerRadius::same(6);

    v.widgets.hovered.bg_fill = p.hover;
    v.widgets.hovered.weak_bg_fill = p.hover;
    v.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, p.border);
    v.widgets.hovered.fg_stroke = Stroke::new(1.0_f32, p.text);
    v.widgets.hovered.corner_radius = CornerRadius::same(6);

    v.widgets.active.bg_fill = p.pressed;
    v.widgets.active.weak_bg_fill = p.pressed;
    v.widgets.active.bg_stroke = Stroke::new(1.0_f32, p.focus);
    v.widgets.active.fg_stroke = Stroke::new(1.0_f32, p.text);
    v.widgets.active.corner_radius = CornerRadius::same(6);

    v.widgets.open.bg_fill = p.hover;
    v.widgets.open.weak_bg_fill = p.hover;
    v.widgets.open.bg_stroke = Stroke::new(1.0_f32, p.border);
    v.widgets.open.fg_stroke = Stroke::new(1.0_f32, p.text);

    v.window_stroke = Stroke::new(1.0_f32, p.border);
    v.window_corner_radius = CornerRadius::same(8);

    style.visuals = v;
    ctx.set_style(style);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn relative_luminance(c: Color32) -> f64 {
        let lin = |ch: u8| -> f64 {
            let s = f64::from(ch) / 255.0;
            if s <= 0.03928 {
                s / 12.92
            } else {
                ((s + 0.055) / 1.055).powf(2.4)
            }
        };
        0.2126 * lin(c.r()) + 0.7152 * lin(c.g()) + 0.0722 * lin(c.b())
    }

    fn contrast_ratio(a: Color32, b: Color32) -> f64 {
        let la = relative_luminance(a);
        let lb = relative_luminance(b);
        let (hi, lo) = if la >= lb { (la, lb) } else { (lb, la) };
        (hi + 0.05) / (lo + 0.05)
    }

    #[test]
    fn parses_hex_accents() {
        let black = ThemeMode::MaterialBlack.palette();
        assert_eq!(parse_hex_color("#6ba888"), Some(black.listening));
        assert_eq!(parse_hex_color("#0d0d0d"), Some(black.canvas));
        assert_eq!(parse_hex_color("4fd18b"), None);
        assert_eq!(parse_hex_color("#zzzzzz"), None);
    }

    #[test]
    fn theme_mode_roundtrip_and_cycle() {
        for mode in ThemeMode::ALL {
            assert_eq!(ThemeMode::from_str_lossy(mode.as_str()), mode);
        }
        assert_eq!(ThemeMode::from_str_lossy("slate_dark"), ThemeMode::MaterialBlack);
        assert_eq!(ThemeMode::from_str_lossy("neutral_dark"), ThemeMode::MaterialGray);
        assert_eq!(ThemeMode::from_str_lossy("unknown"), ThemeMode::MaterialBlack);
        assert_eq!(ThemeMode::MaterialBlack.next(), ThemeMode::MaterialGray);
        assert_eq!(ThemeMode::MaterialGray.next(), ThemeMode::CrispLight);
        assert_eq!(ThemeMode::CrispLight.next(), ThemeMode::MaterialBlack);
    }

    #[test]
    fn terminal_color_scheme_roundtrip_and_override() {
        for scheme in TerminalColorScheme::ALL {
            assert_eq!(TerminalColorScheme::from_str_lossy(scheme.as_str()), scheme);
            let p = palette_with_terminal_scheme(ThemeMode::MaterialBlack, scheme);
            assert!(
                contrast_ratio(p.terminal_fg, p.terminal_bg) >= 4.5,
                "{:?} terminal text contrast too low",
                scheme
            );
        }
    }

    #[test]
    fn all_themes_meet_wcag_aa_text_contrast() {
        for mode in ThemeMode::ALL {
            let p = mode.palette();
            for bg in [p.canvas, p.panel, p.surface] {
                let primary_ratio = contrast_ratio(p.text, bg);
                assert!(
                    primary_ratio >= 4.5,
                    "{:?} primary text contrast too low: {primary_ratio:.2}",
                    mode
                );
                let secondary_ratio = contrast_ratio(p.text_secondary, bg);
                assert!(
                    secondary_ratio >= 4.5,
                    "{:?} secondary text contrast too low: {secondary_ratio:.2}",
                    mode
                );
            }
            let accent_btn_ratio = contrast_ratio(p.accent_fg, p.accent);
            assert!(
                accent_btn_ratio >= 4.5,
                "{:?} accent button contrast too low: {accent_btn_ratio:.2}",
                mode
            );
        }
    }
}
