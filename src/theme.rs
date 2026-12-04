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

/// Install Windows system UI and monospace fonts once at startup.
pub fn install_fonts(ctx: &egui::Context) {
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

    let mono_candidates = [
        r"C:\Windows\Fonts\CascadiaMono.ttf",
        r"C:\Windows\Fonts\consola.ttf",
        r"C:\Windows\Fonts\lucon.ttf",
    ];
    for path in mono_candidates {
        if let Ok(bytes) = std::fs::read(path) {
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
