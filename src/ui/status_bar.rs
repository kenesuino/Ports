//! Full-width bottom status bar showing active workspace telemetry and quick controls.

use crate::icons::{Icon, icon_button, paint_icon};
use crate::theme::{SPACE_1, SPACE_2, ThemeMode, ThemePalette};
use crate::ui::{REPO_URL, StatusBarAction};
use eframe::egui::{
    self, Color32, CornerRadius, CursorIcon, FontId, Pos2, Rect, Sense, Stroke, StrokeKind, Vec2,
};

pub struct StatusBarView<'a> {
    pub palette: &'a ThemePalette,
    pub theme_mode: ThemeMode,
    pub workspace_name: &'a str,
    pub running_sessions: usize,
    pub live_ports: usize,
    pub conflict_count: usize,
    pub sidebar_visible: bool,
    pub inspector_visible: bool,
    pub font_size: u16,
    pub update_available: Option<&'a str>,
}

pub fn render_status_bar(
    ctx: &egui::Context,
    view: &StatusBarView<'_>,
) -> Option<StatusBarAction> {
    let p = view.palette;
    let mut action = None;

    egui::TopBottomPanel::bottom("status_bar")
        .exact_height(28.0)
        .frame(
            egui::Frame::new()
                .fill(p.panel)
                .inner_margin(egui::Margin::symmetric(SPACE_2 as i8, 3)),
        )
        .show(ctx, |ui| {
            // Single crisp 1px top hairline across full window width
            let r = ui.max_rect().expand2(Vec2::new(SPACE_2, 3.0));
            ui.painter()
                .line_segment([r.left_top(), r.right_top()], Stroke::new(1.0_f32, p.divider));

            let mut left_act = None;
            let mut right_act = None;
            egui::Sides::new().show(
                ui,
                |ui| {
                    let action = &mut left_act;
                    // Sleek flat IDE-style telemetry segments
                    if clickable_segment(
                        ui,
                        p,
                        if view.sidebar_visible {
                            p.surface
                        } else {
                            Color32::TRANSPARENT
                        },
                        p.text_secondary,
                        Icon::PanelLeft,
                        view.workspace_name,
                        "Toggle Workspaces Sidebar (Ctrl+Shift+B)",
                    )
                    .clicked()
                    {
                        *action = Some(StatusBarAction::ToggleSidebar);
                    }
                    ui.separator();

                    let run_fg = if view.running_sessions > 0 {
                        p.listening
                    } else {
                        p.text_muted
                    };
                    flat_segment(
                        ui,
                        run_fg,
                        Icon::Terminal,
                        &format!("{} running", view.running_sessions),
                    );
                    ui.separator();

                    let ports_fg = if view.live_ports > 0 {
                        p.listening
                    } else {
                        p.text_muted
                    };
                    if clickable_segment(
                        ui,
                        p,
                        if view.inspector_visible {
                            p.surface
                        } else {
                            Color32::TRANSPARENT
                        },
                        ports_fg,
                        Icon::PanelRight,
                        &format!("{} ports", view.live_ports),
                        "Toggle Ports Inspector (Ctrl+Shift+E)",
                    )
                    .clicked()
                    {
                        *action = Some(StatusBarAction::ToggleInspector);
                    }

                    // Highlighted alert pill only when port conflicts exist
                    if view.conflict_count > 0 {
                        ui.add_space(SPACE_1);
                        let label = if view.conflict_count == 1 {
                            "1 port conflict".to_owned()
                        } else {
                            format!("{} port conflicts", view.conflict_count)
                        };
                        if alert_pill(ui, p, Icon::AlertTriangle, &label, "Open Ports Inspector")
                            .clicked()
                        {
                            *action = Some(StatusBarAction::OpenInspector);
                        }
                    }
                },
                |ui| {
                    let action = &mut right_act;
                    if let Some(new_ver) = view.update_available
                        && update_pill(
                            ui,
                            p,
                            Icon::Download,
                            &format!("Update v{new_ver}"),
                            "New Ports release available — click to view details & install",
                        )
                        .clicked()
                    {
                        *action = Some(StatusBarAction::OpenUpdateModal);
                    }
                    if clickable_segment(
                        ui,
                        p,
                        Color32::TRANSPARENT,
                        p.text_muted,
                        Icon::Info,
                        &format!("v{}", env!("CARGO_PKG_VERSION")),
                        "About Ports (version & app details)",
                    )
                    .clicked()
                    {
                        *action = Some(StatusBarAction::OpenAbout);
                    }
                    if clickable_segment(
                        ui,
                        p,
                        Color32::TRANSPARENT,
                        p.text_muted,
                        Icon::ExternalLink,
                        "kenesuino/Ports",
                        &format!("Open {REPO_URL}"),
                    )
                    .clicked()
                    {
                        *action = Some(StatusBarAction::OpenRepo);
                    }
                    if icon_button(ui, p, Icon::Settings, "Preferences").clicked() {
                        *action = Some(StatusBarAction::OpenPrefs);
                    }
                    if icon_button(ui, p, Icon::Keyboard, "Keyboard Shortcuts (Ctrl+/)").clicked() {
                        *action = Some(StatusBarAction::OpenShortcuts);
                    }
                    if clickable_segment(
                        ui,
                        p,
                        p.surface,
                        p.text_secondary,
                        Icon::Command,
                        "Ctrl+K",
                        "Open Command Palette (Ctrl+K)",
                    )
                    .clicked()
                    {
                        *action = Some(StatusBarAction::OpenPalette);
                    }

                    let theme_icon = if view.theme_mode.is_dark() {
                        Icon::Sun
                    } else {
                        Icon::Moon
                    };
                    if icon_button(
                        ui,
                        p,
                        theme_icon,
                        &format!("Theme: {} (click to cycle)", view.theme_mode.label()),
                    )
                    .clicked()
                    {
                        *action = Some(StatusBarAction::CycleTheme);
                    }

                    ui.separator();

                    if clickable_mini_text(ui, p, "+", "Increase terminal font size (Ctrl+=)")
                        .clicked()
                    {
                        *action = Some(StatusBarAction::FontUp);
                    }
                    ui.label(
                        egui::RichText::new(format!("{}px", view.font_size))
                            .monospace()
                            .size(11.0)
                            .color(p.text_muted),
                    );
                    if clickable_mini_text(ui, p, "-", "Decrease terminal font size (Ctrl+-)")
                        .clicked()
                    {
                        *action = Some(StatusBarAction::FontDown);
                    }
                },
            );
            action = right_act.or(left_act);
        });

    action
}

fn flat_segment(ui: &mut egui::Ui, fg: Color32, icon: Icon, text: &str) {
    let font_id = FontId::proportional(11.0);
    let galley = ui.fonts(|f| f.layout_no_wrap(text.to_owned(), font_id, fg));
    let width = 4.0 + 12.0 + 5.0 + galley.size().x + 4.0;
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, 20.0), Sense::hover());
    if ui.is_rect_visible(rect) {
        let ir = Rect::from_min_size(
            Pos2::new(rect.left() + 4.0, rect.center().y - 6.0),
            Vec2::splat(12.0),
        );
        paint_icon(ui.painter(), ir, icon, fg);
        ui.painter().galley(
            Pos2::new(ir.right() + 5.0, rect.center().y - galley.size().y * 0.5),
            galley,
            fg,
        );
    }
}

fn clickable_segment(
    ui: &mut egui::Ui,
    palette: &ThemePalette,
    bg: Color32,
    fg: Color32,
    icon: Icon,
    text: &str,
    tooltip: &str,
) -> egui::Response {
    let font_id = FontId::proportional(11.0);
    let galley = ui.fonts(|f| f.layout_no_wrap(text.to_owned(), font_id, fg));
    let width = 6.0 + 12.0 + 5.0 + galley.size().x + 6.0;
    let (rect, response) = ui.allocate_exact_size(Vec2::new(width, 20.0), Sense::click());
    if ui.is_rect_visible(rect) {
        let fill = if response.hovered() { palette.hover } else { bg };
        if fill != Color32::TRANSPARENT {
            ui.painter().rect_filled(rect, CornerRadius::same(5), fill);
        }
        let ir = Rect::from_min_size(
            Pos2::new(rect.left() + 6.0, rect.center().y - 6.0),
            Vec2::splat(12.0),
        );
        paint_icon(ui.painter(), ir, icon, fg);
        ui.painter().galley(
            Pos2::new(ir.right() + 5.0, rect.center().y - galley.size().y * 0.5),
            galley,
            fg,
        );
    }
    response
        .on_hover_cursor(CursorIcon::PointingHand)
        .on_hover_text(tooltip)
}

fn alert_pill(
    ui: &mut egui::Ui,
    palette: &ThemePalette,
    icon: Icon,
    text: &str,
    tooltip: &str,
) -> egui::Response {
    let font_id = FontId::proportional(11.0);
    let fg = palette.destructive;
    let galley = ui.fonts(|f| f.layout_no_wrap(text.to_owned(), font_id, fg));
    let width = 7.0 + 12.0 + 4.0 + galley.size().x + 7.0;
    let (rect, response) = ui.allocate_exact_size(Vec2::new(width, 20.0), Sense::click());
    if ui.is_rect_visible(rect) {
        let bg = if response.hovered() {
            palette.hover
        } else {
            palette.destructive_bg
        };
        ui.painter().rect_filled(rect, CornerRadius::same(5), bg);
        ui.painter().rect_stroke(
            rect,
            CornerRadius::same(5),
            Stroke::new(
                1.0_f32,
                if response.hovered() {
                    fg
                } else {
                    palette.destructive_border
                },
            ),
            StrokeKind::Inside,
        );
        let ir = Rect::from_min_size(
            Pos2::new(rect.left() + 6.0, rect.center().y - 6.0),
            Vec2::splat(12.0),
        );
        paint_icon(ui.painter(), ir, icon, fg);
        ui.painter().galley(
            Pos2::new(ir.right() + 4.0, rect.center().y - galley.size().y * 0.5),
            galley,
            fg,
        );
    }
    response
        .on_hover_cursor(CursorIcon::PointingHand)
        .on_hover_text(tooltip)
}

fn update_pill(
    ui: &mut egui::Ui,
    palette: &ThemePalette,
    icon: Icon,
    text: &str,
    tooltip: &str,
) -> egui::Response {
    let font_id = FontId::proportional(11.0);
    let fg = palette.accent;
    let galley = ui.fonts(|f| f.layout_no_wrap(text.to_owned(), font_id, fg));
    let width = 7.0 + 12.0 + 4.0 + galley.size().x + 7.0;
    let (rect, response) = ui.allocate_exact_size(Vec2::new(width, 20.0), Sense::click());
    if ui.is_rect_visible(rect) {
        let bg = if response.hovered() {
            palette.hover
        } else {
            palette.accent_bg
        };
        ui.painter().rect_filled(rect, CornerRadius::same(5), bg);
        ui.painter().rect_stroke(
            rect,
            CornerRadius::same(5),
            Stroke::new(1.0_f32, fg),
            StrokeKind::Inside,
        );
        let ir = Rect::from_min_size(
            Pos2::new(rect.left() + 6.0, rect.center().y - 6.0),
            Vec2::splat(12.0),
        );
        paint_icon(ui.painter(), ir, icon, fg);
        ui.painter().galley(
            Pos2::new(ir.right() + 4.0, rect.center().y - galley.size().y * 0.5),
            galley,
            fg,
        );
    }
    response
        .on_hover_cursor(CursorIcon::PointingHand)
        .on_hover_text(tooltip)
}

fn clickable_mini_text(
    ui: &mut egui::Ui,
    palette: &ThemePalette,
    text: &str,
    tooltip: &str,
) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(Vec2::new(18.0, 18.0), Sense::click());
    if ui.is_rect_visible(rect) {
        if response.hovered() {
            ui.painter()
                .rect_filled(rect, CornerRadius::same(4), palette.hover);
        }
        ui.painter().text(
            rect.center(),
            egui::Align2::CENTER_CENTER,
            text,
            FontId::monospace(12.0),
            if response.hovered() {
                palette.text
            } else {
                palette.text_secondary
            },
        );
    }
    response
        .on_hover_cursor(CursorIcon::PointingHand)
        .on_hover_text(tooltip)
}
