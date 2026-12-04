//! Pure-Rust vector icon painter (1.5px Lucide-style strokes) and reusable UI widgets.

use crate::theme::ThemePalette;
use crate::ui::motion::{DURATION_STANDARD, color_lerp};
use eframe::egui::{
    self, Color32, CornerRadius, CursorIcon, FontId, Pos2, Rect, Response, Sense, Shape, Stroke,
    StrokeKind, Vec2,
};

/// Crisp vector icons rendered directly via `egui::Painter`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Icon {
    PanelLeft,
    PanelRight,
    Search,
    Command,
    Settings,
    Keyboard,
    Sun,
    Moon,
    Sliders,
    Folder,
    FolderOpen,
    Terminal,
    Plus,
    Play,
    PlayAll,
    Stop,
    Restart,
    Edit,
    Copy,
    Trash,
    Close,
    ArrowUp,
    ArrowDown,
    Clear,
    ExternalLink,
    Activity,
    Tag,
    AlertTriangle,
    CheckCircle,
    Radio,
    Zap,
    Columns,
    PopOut,
    DockIn,
    ChevronDownSmall,
    ShellPwsh,
    ShellCmd,
    ShellWsl,
    MoreHorizontal,
    Info,
    Download,
    Network,
    GitBranch,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ButtonStyle {
    Primary,
    Success,
    Secondary,
    Ghost,
    Danger,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PortChipState {
    Live,
    ExpectedWaiting,
    Conflict,
}

/// Paint a crisp 1.5px-stroke vector icon inside `rect`.
pub fn paint_icon(painter: &egui::Painter, rect: Rect, icon: Icon, color: Color32) {
    let pt = |nx: f32, ny: f32| -> Pos2 {
        Pos2::new(rect.left() + nx * rect.width(), rect.top() + ny * rect.height())
    };
    let stroke = Stroke::new(1.5_f32, color);
    let thin = Stroke::new(1.35_f32, color);
    let r = rect.width().min(rect.height());

    match icon {
        Icon::PanelLeft => {
            let box_rect = Rect::from_min_max(pt(0.14, 0.16), pt(0.86, 0.84));
            painter.rect_stroke(box_rect, 2.5, stroke, StrokeKind::Inside);
            painter.line_segment([pt(0.38, 0.16), pt(0.38, 0.84)], stroke);
        }
        Icon::PanelRight => {
            let box_rect = Rect::from_min_max(pt(0.14, 0.16), pt(0.86, 0.84));
            painter.rect_stroke(box_rect, 2.5, stroke, StrokeKind::Inside);
            painter.line_segment([pt(0.62, 0.16), pt(0.62, 0.84)], stroke);
        }
        Icon::Search => {
            painter.circle_stroke(pt(0.44, 0.44), r * 0.27, stroke);
            painter.line_segment([pt(0.64, 0.64), pt(0.85, 0.85)], stroke);
        }
        Icon::Command => {
            let box_rect = Rect::from_min_max(pt(0.35, 0.35), pt(0.65, 0.65));
            painter.rect_stroke(box_rect, 0.0, thin, StrokeKind::Middle);
            for (lx, ly) in [(0.24, 0.24), (0.76, 0.24), (0.24, 0.76), (0.76, 0.76)] {
                painter.circle_stroke(pt(lx, ly), r * 0.11, thin);
            }
        }
        Icon::Settings => {
            painter.circle_stroke(pt(0.50, 0.50), r * 0.14, stroke);
            painter.circle_stroke(pt(0.50, 0.50), r * 0.28, thin);
            for i in 0..8 {
                let ang = (i as f32) * std::f32::consts::FRAC_PI_4;
                let (s, c) = ang.sin_cos();
                let p0 = Pos2::new(rect.center().x + c * r * 0.30, rect.center().y + s * r * 0.30);
                let p1 = Pos2::new(rect.center().x + c * r * 0.41, rect.center().y + s * r * 0.41);
                painter.line_segment([p0, p1], stroke);
            }
        }
        Icon::Keyboard => {
            let body = Rect::from_min_max(pt(0.10, 0.24), pt(0.90, 0.76));
            painter.rect_stroke(body, 2.5, stroke, StrokeKind::Inside);
            for x in [0.26, 0.42, 0.58, 0.74] {
                painter.line_segment([pt(x, 0.40), pt(x + 0.04, 0.40)], stroke);
            }
            painter.line_segment([pt(0.30, 0.60), pt(0.70, 0.60)], stroke);
        }
        Icon::Sun => {
            painter.circle_stroke(pt(0.50, 0.50), r * 0.20, stroke);
            for i in 0..8 {
                let ang = (i as f32) * std::f32::consts::FRAC_PI_4;
                let (s, c) = ang.sin_cos();
                let p0 = Pos2::new(rect.center().x + c * r * 0.30, rect.center().y + s * r * 0.30);
                let p1 = Pos2::new(rect.center().x + c * r * 0.40, rect.center().y + s * r * 0.40);
                painter.line_segment([p0, p1], stroke);
            }
        }
        Icon::Moon => {
            painter.add(Shape::line(
                vec![
                    pt(0.62, 0.18),
                    pt(0.42, 0.22),
                    pt(0.26, 0.36),
                    pt(0.22, 0.54),
                    pt(0.30, 0.72),
                    pt(0.48, 0.82),
                    pt(0.68, 0.80),
                    pt(0.82, 0.66),
                    pt(0.62, 0.68),
                    pt(0.48, 0.56),
                    pt(0.48, 0.36),
                    pt(0.62, 0.18),
                ],
                stroke,
            ));
        }
        Icon::Sliders => {
            for (y, kx) in [(0.26, 0.36), (0.50, 0.66), (0.74, 0.44)] {
                painter.line_segment([pt(0.14, y), pt(0.86, y)], thin);
                painter.circle_filled(pt(kx, y), r * 0.09, color);
            }
        }
        Icon::Folder | Icon::FolderOpen => {
            painter.add(Shape::line(
                vec![
                    pt(0.12, 0.24),
                    pt(0.40, 0.24),
                    pt(0.48, 0.34),
                    pt(0.88, 0.34),
                    pt(0.88, 0.80),
                    pt(0.12, 0.80),
                    pt(0.12, 0.24),
                ],
                stroke,
            ));
            if icon == Icon::FolderOpen {
                painter.line_segment([pt(0.20, 0.52), pt(0.80, 0.52)], thin);
            }
        }
        Icon::Terminal => {
            let frame = Rect::from_min_max(pt(0.12, 0.18), pt(0.88, 0.82));
            painter.rect_stroke(frame, 2.5, stroke, StrokeKind::Inside);
            painter.add(Shape::line(
                vec![pt(0.26, 0.36), pt(0.42, 0.50), pt(0.26, 0.64)],
                stroke,
            ));
            painter.line_segment([pt(0.48, 0.64), pt(0.72, 0.64)], stroke);
        }
        Icon::Plus => {
            painter.line_segment([pt(0.50, 0.20), pt(0.50, 0.80)], stroke);
            painter.line_segment([pt(0.20, 0.50), pt(0.80, 0.50)], stroke);
        }
        Icon::Play => {
            painter.add(Shape::convex_polygon(
                vec![pt(0.30, 0.20), pt(0.80, 0.50), pt(0.30, 0.80)],
                color,
                Stroke::NONE,
            ));
        }
        Icon::PlayAll => {
            painter.add(Shape::convex_polygon(
                vec![pt(0.14, 0.22), pt(0.54, 0.50), pt(0.14, 0.78)],
                color,
                Stroke::NONE,
            ));
            painter.add(Shape::line(
                vec![pt(0.56, 0.22), pt(0.86, 0.50), pt(0.56, 0.78)],
                stroke,
            ));
        }
        Icon::Stop => {
            let sq = Rect::from_min_max(pt(0.24, 0.24), pt(0.76, 0.76));
            painter.rect_filled(sq, 2.0, color);
        }
        Icon::Restart => {
            let pts = [
                pt(0.76, 0.34),
                pt(0.62, 0.20),
                pt(0.36, 0.20),
                pt(0.20, 0.38),
                pt(0.20, 0.62),
                pt(0.36, 0.80),
                pt(0.64, 0.80),
                pt(0.78, 0.64),
            ];
            painter.add(Shape::line(pts.to_vec(), stroke));
            painter.add(Shape::line(
                vec![pt(0.78, 0.18), pt(0.78, 0.38), pt(0.58, 0.38)],
                stroke,
            ));
        }
        Icon::Edit => {
            painter.add(Shape::line(
                vec![
                    pt(0.66, 0.18),
                    pt(0.82, 0.34),
                    pt(0.34, 0.82),
                    pt(0.18, 0.82),
                    pt(0.18, 0.66),
                    pt(0.66, 0.18),
                ],
                stroke,
            ));
        }
        Icon::Copy => {
            let back = Rect::from_min_max(pt(0.16, 0.16), pt(0.64, 0.64));
            let front = Rect::from_min_max(pt(0.36, 0.36), pt(0.84, 0.84));
            painter.rect_stroke(back, 2.0, thin, StrokeKind::Inside);
            painter.rect_stroke(front, 2.0, stroke, StrokeKind::Inside);
        }
        Icon::Trash => {
            painter.line_segment([pt(0.20, 0.28), pt(0.80, 0.28)], stroke);
            painter.line_segment([pt(0.38, 0.18), pt(0.62, 0.18)], stroke);
            let body = Rect::from_min_max(pt(0.26, 0.28), pt(0.74, 0.84));
            painter.rect_stroke(body, 2.0, stroke, StrokeKind::Inside);
            painter.line_segment([pt(0.42, 0.42), pt(0.42, 0.70)], thin);
            painter.line_segment([pt(0.58, 0.42), pt(0.58, 0.70)], thin);
        }
        Icon::Close => {
            painter.line_segment([pt(0.24, 0.24), pt(0.76, 0.76)], stroke);
            painter.line_segment([pt(0.76, 0.24), pt(0.24, 0.76)], stroke);
        }
        Icon::ArrowUp => {
            painter.line_segment([pt(0.50, 0.80), pt(0.50, 0.22)], stroke);
            painter.add(Shape::line(
                vec![pt(0.26, 0.46), pt(0.50, 0.22), pt(0.74, 0.46)],
                stroke,
            ));
        }
        Icon::ArrowDown => {
            painter.line_segment([pt(0.50, 0.20), pt(0.50, 0.78)], stroke);
            painter.add(Shape::line(
                vec![pt(0.26, 0.54), pt(0.50, 0.78), pt(0.74, 0.54)],
                stroke,
            ));
        }
        Icon::Clear => {
            painter.line_segment([pt(0.18, 0.30), pt(0.76, 0.30)], stroke);
            painter.line_segment([pt(0.26, 0.50), pt(0.82, 0.50)], stroke);
            painter.line_segment([pt(0.18, 0.70), pt(0.60, 0.70)], stroke);
        }
        Icon::ExternalLink => {
            painter.add(Shape::line(
                vec![
                    pt(0.50, 0.22),
                    pt(0.20, 0.22),
                    pt(0.20, 0.80),
                    pt(0.78, 0.80),
                    pt(0.78, 0.50),
                ],
                stroke,
            ));
            painter.line_segment([pt(0.46, 0.54), pt(0.82, 0.18)], stroke);
            painter.add(Shape::line(
                vec![pt(0.58, 0.18), pt(0.82, 0.18), pt(0.82, 0.42)],
                stroke,
            ));
        }
        Icon::Activity => {
            painter.add(Shape::line(
                vec![
                    pt(0.10, 0.52),
                    pt(0.30, 0.52),
                    pt(0.42, 0.22),
                    pt(0.58, 0.78),
                    pt(0.70, 0.52),
                    pt(0.90, 0.52),
                ],
                stroke,
            ));
        }
        Icon::Tag => {
            painter.add(Shape::line(
                vec![
                    pt(0.18, 0.18),
                    pt(0.52, 0.18),
                    pt(0.84, 0.50),
                    pt(0.50, 0.84),
                    pt(0.18, 0.52),
                    pt(0.18, 0.18),
                ],
                stroke,
            ));
            painter.circle_filled(pt(0.36, 0.36), r * 0.06, color);
        }
        Icon::AlertTriangle => {
            painter.add(Shape::line(
                vec![pt(0.50, 0.16), pt(0.86, 0.82), pt(0.14, 0.82), pt(0.50, 0.16)],
                stroke,
            ));
            painter.line_segment([pt(0.50, 0.40), pt(0.50, 0.58)], stroke);
            painter.circle_filled(pt(0.50, 0.70), r * 0.05, color);
        }
        Icon::CheckCircle => {
            painter.circle_stroke(pt(0.50, 0.50), r * 0.36, stroke);
            painter.add(Shape::line(
                vec![pt(0.33, 0.52), pt(0.45, 0.64), pt(0.68, 0.38)],
                stroke,
            ));
        }
        Icon::Radio => {
            painter.circle_filled(pt(0.50, 0.50), r * 0.11, color);
            painter.circle_stroke(pt(0.50, 0.50), r * 0.25, thin);
            painter.circle_stroke(pt(0.50, 0.50), r * 0.38, thin);
        }
        Icon::Zap => {
            painter.add(Shape::line(
                vec![
                    pt(0.56, 0.14),
                    pt(0.24, 0.54),
                    pt(0.50, 0.54),
                    pt(0.44, 0.86),
                    pt(0.76, 0.46),
                    pt(0.50, 0.46),
                    pt(0.56, 0.14),
                ],
                stroke,
            ));
        }
        Icon::Columns => {
            let box_rect = Rect::from_min_max(pt(0.14, 0.16), pt(0.86, 0.84));
            painter.rect_stroke(box_rect, 2.5, stroke, StrokeKind::Inside);
            painter.line_segment([pt(0.50, 0.16), pt(0.50, 0.84)], stroke);
        }
        Icon::PopOut => {
            // Window frame with top-right pop-out arrow
            painter.add(Shape::line(
                vec![
                    pt(0.48, 0.18),
                    pt(0.16, 0.18),
                    pt(0.16, 0.84),
                    pt(0.82, 0.84),
                    pt(0.82, 0.52),
                ],
                stroke,
            ));
            painter.line_segment([pt(0.16, 0.34), pt(0.44, 0.34)], thin);
            painter.line_segment([pt(0.46, 0.54), pt(0.84, 0.16)], stroke);
            painter.add(Shape::line(
                vec![pt(0.58, 0.16), pt(0.84, 0.16), pt(0.84, 0.42)],
                stroke,
            ));
        }
        Icon::DockIn => {
            // Window frame with inward bottom-left dock arrow
            let box_rect = Rect::from_min_max(pt(0.16, 0.18), pt(0.84, 0.82));
            painter.rect_stroke(box_rect, 2.0, stroke, StrokeKind::Inside);
            painter.line_segment([pt(0.74, 0.28), pt(0.42, 0.60)], stroke);
            painter.add(Shape::line(
                vec![pt(0.42, 0.38), pt(0.42, 0.60), pt(0.64, 0.60)],
                stroke,
            ));
        }
        Icon::ChevronDownSmall => {
            painter.add(Shape::line(
                vec![pt(0.26, 0.38), pt(0.50, 0.64), pt(0.74, 0.38)],
                thin,
            ));
        }
        Icon::ShellPwsh => {
            // PowerShell-style slanted prompt frame `>_`
            let frame = Rect::from_min_max(pt(0.12, 0.18), pt(0.88, 0.82));
            painter.rect_stroke(frame, 2.5, stroke, StrokeKind::Inside);
            painter.add(Shape::line(
                vec![pt(0.30, 0.36), pt(0.48, 0.50), pt(0.26, 0.64)],
                stroke,
            ));
            painter.line_segment([pt(0.50, 0.64), pt(0.72, 0.64)], stroke);
        }
        Icon::ShellCmd => {
            // Classic Command Prompt box with top title bar & `C:\` style prompt
            let frame = Rect::from_min_max(pt(0.12, 0.18), pt(0.88, 0.82));
            painter.rect_stroke(frame, 2.0, stroke, StrokeKind::Inside);
            painter.line_segment([pt(0.12, 0.34), pt(0.88, 0.34)], thin);
            painter.add(Shape::line(
                vec![pt(0.26, 0.46), pt(0.40, 0.56), pt(0.26, 0.66)],
                thin,
            ));
            painter.line_segment([pt(0.46, 0.66), pt(0.68, 0.66)], thin);
        }
        Icon::ShellWsl => {
            // Penguin/Linux-inspired shell globe/terminal badge
            painter.circle_stroke(pt(0.50, 0.50), r * 0.36, stroke);
            painter.add(Shape::line(
                vec![pt(0.36, 0.38), pt(0.52, 0.50), pt(0.36, 0.62)],
                thin,
            ));
            painter.line_segment([pt(0.54, 0.62), pt(0.68, 0.62)], thin);
        }
        Icon::MoreHorizontal => {
            let dot_r = (r * 0.085).max(1.25);
            painter.circle_filled(pt(0.22, 0.50), dot_r, color);
            painter.circle_filled(pt(0.50, 0.50), dot_r, color);
            painter.circle_filled(pt(0.78, 0.50), dot_r, color);
        }
        Icon::Info => {
            painter.circle_stroke(pt(0.50, 0.50), r * 0.38, stroke);
            painter.circle_filled(pt(0.50, 0.31), (r * 0.065).max(1.0), color);
            painter.line_segment([pt(0.50, 0.45), pt(0.50, 0.70)], stroke);
        }
        Icon::Download => {
            painter.line_segment([pt(0.50, 0.16), pt(0.50, 0.64)], stroke);
            painter.add(Shape::line(
                vec![pt(0.30, 0.46), pt(0.50, 0.66), pt(0.70, 0.46)],
                stroke,
            ));
            painter.add(Shape::line(
                vec![pt(0.18, 0.68), pt(0.18, 0.84), pt(0.82, 0.84), pt(0.82, 0.68)],
                stroke,
            ));
        }
        Icon::Network => {
            // 3-node topology icon (left root connected to two right nodes)
            painter.line_segment([pt(0.32, 0.50), pt(0.68, 0.28)], thin);
            painter.line_segment([pt(0.32, 0.50), pt(0.68, 0.72)], thin);
            painter.circle_stroke(pt(0.22, 0.50), r * 0.12, stroke);
            painter.circle_stroke(pt(0.76, 0.26), r * 0.12, stroke);
            painter.circle_stroke(pt(0.76, 0.74), r * 0.12, stroke);
        }
        Icon::GitBranch => {
            painter.circle_stroke(pt(0.30, 0.24), r * 0.10, thin);
            painter.circle_stroke(pt(0.30, 0.76), r * 0.10, thin);
            painter.circle_stroke(pt(0.72, 0.36), r * 0.10, thin);
            painter.line_segment([pt(0.30, 0.34), pt(0.30, 0.66)], thin);
            painter.add(Shape::line(
                vec![pt(0.72, 0.46), pt(0.72, 0.58), pt(0.30, 0.68)],
                thin,
            ));
        }
    }
}

/// Paint a crisp hardware-accelerated sparkline with translucent fill and end-dot.
pub fn paint_sparkline(
    painter: &egui::Painter,
    rect: Rect,
    values: &[f32],
    stroke_color: Color32,
    fill_color: Color32,
) {
    if values.len() < 2 || rect.width() < 6.0 || rect.height() < 4.0 {
        return;
    }
    let min_v = values
        .iter()
        .copied()
        .fold(f32::INFINITY, f32::min)
        .min(0.0);
    let max_v = values
        .iter()
        .copied()
        .fold(f32::NEG_INFINITY, f32::max)
        .max(min_v + 1.0);
    let span = (max_v - min_v).max(1e-3);
    let pad_y = 2.0_f32;
    let inner_h = (rect.height() - pad_y * 2.0).max(2.0);
    let step_x = rect.width() / (values.len() - 1) as f32;

    let mut pts = Vec::with_capacity(values.len());
    for (i, &v) in values.iter().enumerate() {
        let norm = ((v - min_v) / span).clamp(0.0, 1.0);
        let x = rect.left() + (i as f32) * step_x;
        let y = rect.bottom() - pad_y - norm * inner_h;
        pts.push(Pos2::new(x, y));
    }

    if fill_color != Color32::TRANSPARENT {
        let mut poly = Vec::with_capacity(pts.len() + 2);
        poly.push(Pos2::new(rect.left(), rect.bottom()));
        poly.extend_from_slice(&pts);
        poly.push(Pos2::new(rect.right(), rect.bottom()));
        painter.add(Shape::convex_polygon(poly, fill_color, Stroke::NONE));
    }
    painter.add(Shape::line(pts.clone(), Stroke::new(1.35_f32, stroke_color)));
    if let Some(&last) = pts.last() {
        painter.circle_filled(last, 2.2, stroke_color);
    }
}

/// Compact 22x22 icon-only button with hover background and accessible tooltip.
pub fn icon_button(
    ui: &mut egui::Ui,
    palette: &ThemePalette,
    icon: Icon,
    tooltip: &str,
) -> Response {
    enabled_icon_button(ui, palette, true, icon, tooltip)
}

/// Icon-only button that supports a disabled visual state while preserving layout.
pub fn enabled_icon_button(
    ui: &mut egui::Ui,
    palette: &ThemePalette,
    enabled: bool,
    icon: Icon,
    tooltip: &str,
) -> Response {
    let size = Vec2::splat(22.0);
    let sense = if enabled {
        Sense::click()
    } else {
        Sense::hover()
    };
    let (rect, mut response) = ui.allocate_exact_size(size, sense);
    if ui.is_rect_visible(rect) {
        let hovered = enabled && response.hovered();
        let hover_t = ui.ctx().animate_bool_with_time(
            response.id.with("hov"),
            hovered,
            ui.style().animation_time,
        );
        let bg = if !enabled {
            Color32::TRANSPARENT
        } else if response.is_pointer_button_down_on() {
            palette.pressed
        } else {
            color_lerp(Color32::TRANSPARENT, palette.hover, hover_t)
        };
        if bg != Color32::TRANSPARENT {
            ui.painter().rect_filled(rect, 5.0, bg);
        }
        let fg = if !enabled {
            palette.text_disabled
        } else {
            color_lerp(palette.text_secondary, palette.text, hover_t)
        };
        paint_icon(ui.painter(), rect.shrink(4.0), icon, fg);
    }
    if enabled {
        response = response.on_hover_cursor(CursorIcon::PointingHand);
    }
    response.on_hover_text(tooltip)
}

/// Danger-tinted compact 22x22 icon button for close / terminate actions.
pub fn danger_icon_button(
    ui: &mut egui::Ui,
    palette: &ThemePalette,
    icon: Icon,
    tooltip: &str,
) -> Response {
    let size = Vec2::splat(22.0);
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    if ui.is_rect_visible(rect) {
        let hover_t = ui.ctx().animate_bool_with_time(
            response.id.with("hov"),
            response.hovered(),
            ui.style().animation_time,
        );
        if response.is_pointer_button_down_on() {
            ui.painter().rect_filled(rect, 5.0, palette.destructive_border);
            ui.painter().rect_stroke(
                rect,
                5.0,
                Stroke::new(1.0_f32, palette.destructive_border),
                StrokeKind::Inside,
            );
        } else if hover_t > 0.01 {
            ui.painter().rect_filled(
                rect,
                5.0,
                color_lerp(Color32::TRANSPARENT, palette.destructive_bg, hover_t),
            );
            ui.painter().rect_stroke(
                rect,
                5.0,
                Stroke::new(
                    1.0_f32,
                    color_lerp(Color32::TRANSPARENT, palette.destructive_border, hover_t),
                ),
                StrokeKind::Inside,
            );
        }
        let fg = color_lerp(palette.text_muted, palette.destructive, hover_t);
        paint_icon(ui.painter(), rect.shrink(4.0), icon, fg);
    }
    response
        .on_hover_cursor(CursorIcon::PointingHand)
        .on_hover_text(tooltip)
}

/// Consistent pill button with leading vector icon and label.
pub fn action_button(
    ui: &mut egui::Ui,
    palette: &ThemePalette,
    icon: Icon,
    label: &str,
    style: ButtonStyle,
) -> Response {
    enabled_action_button(ui, palette, true, icon, label, style)
}

/// Pill button with leading vector icon, label, and explicit enabled state.
pub fn enabled_action_button(
    ui: &mut egui::Ui,
    palette: &ThemePalette,
    enabled: bool,
    icon: Icon,
    label: &str,
    style: ButtonStyle,
) -> Response {
    sized_action_button(ui, palette, enabled, icon, label, style, 27.0, 12.0, 13.0, 10.0)
}

/// Compact 22px-tall action pill for tight sidebar rows and inline toolbars.
pub fn compact_action_button(
    ui: &mut egui::Ui,
    palette: &ThemePalette,
    enabled: bool,
    icon: Icon,
    label: &str,
    style: ButtonStyle,
) -> Response {
    sized_action_button(ui, palette, enabled, icon, label, style, 22.0, 11.0, 11.0, 7.0)
}

#[expect(clippy::too_many_arguments)]
fn sized_action_button(
    ui: &mut egui::Ui,
    palette: &ThemePalette,
    enabled: bool,
    icon: Icon,
    label: &str,
    style: ButtonStyle,
    height: f32,
    font_size: f32,
    icon_sz: f32,
    pad_x: f32,
) -> Response {
    let font_id = FontId::proportional(font_size);
    let galley = ui.fonts(|f| f.layout_no_wrap(label.to_owned(), font_id, palette.text));
    let gap = 5.0_f32;
    let width = pad_x * 2.0 + icon_sz + gap + galley.size().x;

    let sense = if enabled {
        Sense::click()
    } else {
        Sense::hover()
    };
    let (rect, mut response) = ui.allocate_exact_size(Vec2::new(width, height), sense);

    if ui.is_rect_visible(rect) {
        let (base_bg, hover_bg, border, hover_border, fg) = if !enabled {
            (
                palette.panel,
                palette.panel,
                palette.divider,
                palette.divider,
                palette.text_disabled,
            )
        } else {
            match style {
                ButtonStyle::Primary => (
                    palette.accent,
                    palette.accent_hover,
                    palette.accent,
                    palette.accent_hover,
                    palette.accent_fg,
                ),
                ButtonStyle::Success => (
                    palette.listening_bg,
                    palette.hover,
                    palette.listening_border,
                    palette.listening,
                    palette.listening,
                ),
                ButtonStyle::Secondary => (
                    palette.surface,
                    palette.hover,
                    palette.border,
                    palette.text_muted,
                    palette.text,
                ),
                ButtonStyle::Ghost => (
                    Color32::TRANSPARENT,
                    palette.hover,
                    Color32::TRANSPARENT,
                    palette.border,
                    palette.text_secondary,
                ),
                ButtonStyle::Danger => (
                    palette.destructive_bg,
                    palette.destructive_bg,
                    palette.destructive_border,
                    palette.destructive,
                    palette.destructive,
                ),
            }
        };

        let hover_t = ui.ctx().animate_bool_with_time(
            response.id.with("hov"),
            enabled && response.hovered(),
            ui.style().animation_time,
        );
        let bg = if !enabled {
            base_bg
        } else if response.is_pointer_button_down_on() {
            if style == ButtonStyle::Primary {
                palette.accent
            } else {
                palette.pressed
            }
        } else {
            color_lerp(base_bg, hover_bg, hover_t)
        };

        ui.painter().rect_filled(rect, CornerRadius::same(6), bg);
        let stroke_col = if enabled {
            color_lerp(border, hover_border, hover_t)
        } else {
            border
        };
        if stroke_col != Color32::TRANSPARENT {
            ui.painter().rect_stroke(
                rect,
                CornerRadius::same(6),
                Stroke::new(1.0_f32, stroke_col),
                StrokeKind::Inside,
            );
        }

        let icon_rect = Rect::from_min_size(
            Pos2::new(rect.left() + pad_x, rect.center().y - icon_sz * 0.5),
            Vec2::splat(icon_sz),
        );
        paint_icon(ui.painter(), icon_rect, icon, fg);

        let text_pos = Pos2::new(
            icon_rect.right() + gap,
            rect.center().y - galley.size().y * 0.5,
        );
        let text_galley =
            ui.fonts(|f| f.layout_no_wrap(label.to_owned(), FontId::proportional(font_size), fg));
        ui.painter().galley(text_pos, text_galley, fg);
    }

    if enabled {
        response = response.on_hover_cursor(CursorIcon::PointingHand);
    }
    response
}

/// Recessed segmented pill switch returning `Some(clicked_index)` when changed.
pub fn segmented_control(
    ui: &mut egui::Ui,
    palette: &ThemePalette,
    options: &[&str],
    active_idx: usize,
) -> Option<usize> {
    let mut selected = None;
    let ctrl_id = ui
        .id()
        .with("segmented")
        .with(options.first().copied().unwrap_or(""));
    let anim_dur = if ui.style().animation_time > 0.0 {
        DURATION_STANDARD
    } else {
        0.0
    };

    egui::Frame::new()
        .fill(palette.canvas)
        .stroke(Stroke::new(1.0_f32, palette.divider))
        .corner_radius(7)
        .inner_margin(2.0)
        .show(ui, |ui| {
            let mut items = Vec::with_capacity(options.len());
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 2.0;
                for (idx, label) in options.iter().enumerate() {
                    let font_id = FontId::proportional(11.5);
                    let galley = ui
                        .fonts(|f| f.layout_no_wrap((*label).to_owned(), font_id, palette.text));
                    let size = Vec2::new(galley.size().x + 18.0, 22.0);
                    let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
                    items.push((idx, rect, resp, *label));
                }
            });

            if let Some((_, target_rect, _, _)) = items.get(active_idx) {
                let target_x = target_rect.left();
                let target_w = target_rect.width();
                let pill_x = ui
                    .ctx()
                    .animate_value_with_time(ctrl_id.with("x"), target_x, anim_dur);
                let pill_w = ui
                    .ctx()
                    .animate_value_with_time(ctrl_id.with("w"), target_w, anim_dur);

                for (idx, rect, resp, _) in &items {
                    if *idx != active_idx && ui.is_rect_visible(*rect) {
                        let hov_t = ui.ctx().animate_bool_with_time(
                            resp.id.with("hov"),
                            resp.hovered(),
                            ui.style().animation_time,
                        );
                        if hov_t > 0.01 {
                            ui.painter().rect_filled(
                                *rect,
                                CornerRadius::same(5),
                                color_lerp(Color32::TRANSPARENT, palette.hover, hov_t),
                            );
                        }
                    }
                }

                let pill_rect = Rect::from_min_size(
                    Pos2::new(pill_x, target_rect.top()),
                    Vec2::new(pill_w.max(1.0), target_rect.height()),
                );
                if ui.is_rect_visible(pill_rect) {
                    ui.painter()
                        .rect_filled(pill_rect, CornerRadius::same(5), palette.surface);
                    ui.painter().rect_stroke(
                        pill_rect,
                        CornerRadius::same(5),
                        Stroke::new(1.0_f32, palette.border),
                        StrokeKind::Inside,
                    );
                }

                for (idx, rect, resp, label) in items {
                    let is_active = idx == active_idx;
                    let act_t = ui.ctx().animate_bool_with_time_and_easing(
                        resp.id.with("txt"),
                        is_active,
                        anim_dur,
                        egui::emath::easing::cubic_out,
                    );
                    let fg = color_lerp(palette.text_muted, palette.text, act_t);
                    if ui.is_rect_visible(rect) {
                        let galley = ui.fonts(|f| {
                            f.layout_no_wrap(label.to_owned(), FontId::proportional(11.5), fg)
                        });
                        ui.painter().galley(
                            Pos2::new(
                                rect.center().x - galley.size().x * 0.5,
                                rect.center().y - galley.size().y * 0.5,
                            ),
                            galley,
                            fg,
                        );
                    }
                    if resp.on_hover_cursor(CursorIcon::PointingHand).clicked() && !is_active {
                        selected = Some(idx);
                    }
                }
            }
        });
    selected
}

/// Crisp monospace keycap badge for keyboard shortcut legends.
pub fn keycap(ui: &mut egui::Ui, palette: &ThemePalette, keys: &str) {
    let font_id = FontId::monospace(10.5);
    let galley = ui.fonts(|f| f.layout_no_wrap(keys.to_owned(), font_id, palette.text_secondary));
    let size = Vec2::new(galley.size().x + 12.0, 20.0);
    let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
    if ui.is_rect_visible(rect) {
        ui.painter()
            .rect_filled(rect, CornerRadius::same(4), palette.surface);
        ui.painter().rect_stroke(
            rect,
            CornerRadius::same(4),
            Stroke::new(1.0_f32, palette.border),
            StrokeKind::Inside,
        );
        ui.painter().line_segment(
            [
                Pos2::new(rect.left() + 2.0, rect.bottom() - 1.0),
                Pos2::new(rect.right() - 2.0, rect.bottom() - 1.0),
            ],
            Stroke::new(1.0_f32, palette.divider),
        );
        ui.painter().galley(
            Pos2::new(
                rect.center().x - galley.size().x * 0.5,
                rect.center().y - galley.size().y * 0.5,
            ),
            galley,
            palette.text_secondary,
        );
    }
}

/// Non-interactive semantic badge with optional icon and text.
pub fn status_pill(
    ui: &mut egui::Ui,
    bg: Color32,
    fg: Color32,
    border: Color32,
    icon: Option<Icon>,
    text: &str,
) {
    let font_id = FontId::proportional(11.0);
    let galley = ui.fonts(|f| f.layout_no_wrap(text.to_owned(), font_id, fg));
    let icon_w = if icon.is_some() { 12.0 + 4.0 } else { 0.0 };
    let pad_x = 7.0_f32;
    let size = Vec2::new(pad_x * 2.0 + icon_w + galley.size().x, 20.0);
    let (rect, _) = ui.allocate_exact_size(size, Sense::hover());

    if ui.is_rect_visible(rect) {
        ui.painter().rect_filled(rect, CornerRadius::same(10), bg);
        ui.painter().rect_stroke(
            rect,
            CornerRadius::same(10),
            Stroke::new(1.0_f32, border),
            StrokeKind::Inside,
        );
        let mut text_x = rect.left() + pad_x;
        if let Some(ic) = icon {
            let ir = Rect::from_min_size(
                Pos2::new(text_x, rect.center().y - 6.0),
                Vec2::splat(12.0),
            );
            paint_icon(ui.painter(), ir, ic, fg);
            text_x = ir.right() + 4.0;
        }
        ui.painter().galley(
            Pos2::new(text_x, rect.center().y - galley.size().y * 0.5),
            galley,
            fg,
        );
    }
}

/// Interactive `:PORT` pill representing a live, waiting, or conflicted port.
pub fn port_chip(
    ui: &mut egui::Ui,
    palette: &ThemePalette,
    port: u16,
    state: PortChipState,
    tooltip: &str,
) -> Response {
    let (bg, fg, border, icon) = match state {
        PortChipState::Live => (
            palette.listening_bg,
            palette.listening,
            palette.listening_border,
            Icon::ExternalLink,
        ),
        PortChipState::ExpectedWaiting => (
            palette.waiting_bg,
            palette.waiting,
            palette.waiting_border,
            Icon::Radio,
        ),
        PortChipState::Conflict => (
            palette.destructive_bg,
            palette.destructive,
            palette.destructive_border,
            Icon::AlertTriangle,
        ),
    };

    let text = format!(":{port}");
    let font_id = FontId::monospace(11.0);
    let galley = ui.fonts(|f| f.layout_no_wrap(text, font_id, fg));
    let pad_x = 6.0_f32;
    let icon_sz = 10.0_f32;
    let gap = 4.0_f32;
    let size = Vec2::new(pad_x * 2.0 + icon_sz + gap + galley.size().x, 20.0);
    let interactive = state != PortChipState::ExpectedWaiting;
    let sense = if interactive {
        Sense::click()
    } else {
        Sense::hover()
    };
    let (rect, response) = ui.allocate_exact_size(size, sense);

    if ui.is_rect_visible(rect) {
        let hovered = interactive && response.hovered();
        let hover_t = ui.ctx().animate_bool_with_time(
            response.id.with("hov"),
            hovered,
            ui.style().animation_time,
        );
        let fill = color_lerp(bg, palette.hover, hover_t);
        ui.painter()
            .rect_filled(rect, CornerRadius::same(10), fill);
        ui.painter().rect_stroke(
            rect,
            CornerRadius::same(10),
            Stroke::new(1.0_f32, color_lerp(border, fg, hover_t)),
            StrokeKind::Inside,
        );
        let ir = Rect::from_min_size(
            Pos2::new(rect.left() + pad_x, rect.center().y - icon_sz * 0.5),
            Vec2::splat(icon_sz),
        );
        paint_icon(ui.painter(), ir, icon, fg);
        ui.painter().galley(
            Pos2::new(ir.right() + gap, rect.center().y - galley.size().y * 0.5),
            galley,
            fg,
        );
    }

    let response = if interactive {
        response.on_hover_cursor(CursorIcon::PointingHand)
    } else {
        response
    };
    response.on_hover_text(tooltip)
}
