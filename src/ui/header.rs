//! Active session header bar and modern workspace-scoped tab strip.

use crate::icons::{
    ButtonStyle, Icon, PortChipState, action_button, danger_icon_button, enabled_icon_button,
    icon_button, paint_icon, port_chip, status_pill,
};
use crate::native::elide_middle;
use crate::port_monitor::PortConflict;
use crate::session_manager::{SessionState, TerminalSession};
use crate::theme::{SPACE_1, SPACE_2, SPACE_3, ThemePalette};
use crate::ui::motion::color_lerp;
use crate::ui::{HeaderAction, shell_display_name, shell_icon};
use eframe::egui::{
    self, Color32, CornerRadius, CursorIcon, FontId, Pos2, Rect, RichText, Sense, Stroke, Vec2,
};
use std::collections::HashSet;

pub struct HeaderView<'a> {
    pub palette: &'a ThemePalette,
    pub active_session: Option<&'a TerminalSession>,
    pub workspace_name: &'a str,
    pub visible_sessions: &'a [&'a TerminalSession],
    pub total_live_ports: usize,
    pub sidebar_visible: bool,
    pub inspector_visible: bool,
    pub conflicts: &'a [PortConflict],
    pub available_shells: &'a [(&'static str, std::path::PathBuf)],
    pub split_session_ids: &'a [String],
    pub max_split_panes: usize,
    pub popped_out_ids: &'a HashSet<String>,
    pub service_map_open: bool,
    pub git_branch: Option<&'a str>,
}

pub fn render_header_and_tabs(ui: &mut egui::Ui, view: &HeaderView<'_>) -> Vec<HeaderAction> {
    let mut actions = Vec::new();
    let p = view.palette;
    let conflict_ports: HashSet<u16> = view.conflicts.iter().map(|c| c.port).collect();

    // Header Bar (explicit non-overlapping left & right regions so icons never collide)
    let hdr_resp = egui::Frame::new()
        .fill(p.panel)
        .inner_margin(egui::Margin::symmetric(SPACE_3 as i8, SPACE_2 as i8))
        .show(ui, |ui| {
            let row_h = 28.0_f32;
            let total_w = ui.available_width().max(120.0);
            let (row_rect, _) = ui.allocate_exact_size(Vec2::new(total_w, row_h), Sense::hover());

            // Reserve exact right-side width so left info clips cleanly before touching buttons
            let inspector_w: f32 = if !view.inspector_visible {
                if view.total_live_ports > 0 {
                    108.0
                } else {
                    92.0
                }
            } else {
                0.0
            };
            let session_btns_w: f32 = if view.active_session.is_some() {
                // Service Map button + 5 compact 22px icon buttons + spacing + separator
                228.0 + if !view.inspector_visible { 12.0 } else { 0.0 }
            } else {
                84.0
            };
            let right_w = (inspector_w + session_btns_w).min((total_w * 0.65).max(80.0));
            let left_w = (total_w - right_w - 8.0).max(40.0);

            let left_rect = Rect::from_min_size(row_rect.min, Vec2::new(left_w, row_h));
            let right_rect = Rect::from_min_max(
                Pos2::new(row_rect.right() - right_w, row_rect.top()),
                row_rect.max,
            );

            // Left info region (hard-clipped + progressive responsive hiding)
            let mut left_ui = ui.new_child(
                egui::UiBuilder::new()
                    .max_rect(left_rect)
                    .layout(egui::Layout::left_to_right(egui::Align::Center)),
            );
            left_ui.set_clip_rect(left_rect.intersect(ui.clip_rect()));
            {
                let ui = &mut left_ui;
                if !view.sidebar_visible {
                    if action_button(ui, p, Icon::PanelLeft, "Workspaces", ButtonStyle::Secondary)
                        .on_hover_text("Expand Workspaces sidebar (Ctrl+Shift+B)")
                        .clicked()
                    {
                        actions.push(HeaderAction::ToggleSidebar);
                    }
                    ui.separator();
                }
                if let Some(s) = view.active_session {
                    let (state_icon, state_fg, state_bg, state_border) = match s.state {
                        SessionState::Ready => (
                            Icon::CheckCircle,
                            p.listening,
                            p.listening_bg,
                            p.listening_border,
                        ),
                        SessionState::Running => (
                            Icon::Activity,
                            p.listening,
                            p.listening_bg,
                            p.listening_border,
                        ),
                        SessionState::Starting | SessionState::Stopping => {
                            (Icon::Radio, p.waiting, p.waiting_bg, p.waiting_border)
                        }
                        SessionState::Failed => (
                            Icon::AlertTriangle,
                            p.destructive,
                            p.destructive_bg,
                            p.destructive_border,
                        ),
                        SessionState::Exited => (Icon::Stop, p.text_muted, p.surface, p.border),
                    };
                    status_pill(
                        ui,
                        state_bg,
                        state_fg,
                        state_border,
                        Some(state_icon),
                        s.state.as_str(),
                    );
                    if left_w >= 280.0 {
                        ui.label(
                            RichText::new(view.workspace_name)
                                .size(12.0)
                                .color(p.text_muted),
                        );
                        if let Some(branch) = view.git_branch
                            && left_w >= 400.0
                        {
                            status_pill(
                                ui,
                                p.surface,
                                p.text_secondary,
                                p.border,
                                Some(Icon::GitBranch),
                                branch,
                            );
                        }
                        ui.label(RichText::new("/").size(12.0).color(p.text_disabled));
                    }
                    let cwd_show = if !s.current_cwd.is_empty() {
                        &s.current_cwd
                    } else {
                        &s.cwd
                    };
                    let name_tip = if cwd_show.is_empty() {
                        format!("{} ({})", s.name, s.shell)
                    } else {
                        format!("{} ({})\n{cwd_show}", s.name, s.shell)
                    };
                    ui.label(RichText::new(&s.name).strong().size(14.0).color(p.text))
                        .on_hover_text(name_tip);
                    if left_w >= 350.0 {
                        ui.label(
                            RichText::new(&s.shell)
                                .monospace()
                                .size(11.0)
                                .color(p.text_muted),
                        );
                    }
                    if left_w >= 460.0 && !cwd_show.is_empty() {
                        let cwd_resp = action_button(
                            ui,
                            p,
                            Icon::Folder,
                            &elide_middle(cwd_show, 2),
                            ButtonStyle::Ghost,
                        )
                        .on_hover_text(format!("{cwd_show}\nClick to copy working directory"));
                        if cwd_resp.clicked() {
                            actions.push(HeaderAction::CopyText(
                                cwd_show.to_owned(),
                                "Copied working directory".to_owned(),
                            ));
                        }
                    }

                    // Live & expected port pills (clipped cleanly inside left_rect)
                    let mut live_ports = HashSet::new();
                    for lst in &s.listeners {
                        live_ports.insert(lst.port);
                        if port_chip(
                            ui,
                            p,
                            lst.port,
                            PortChipState::Live,
                            &format!("Open http://127.0.0.1:{} in browser", lst.port),
                        )
                        .clicked()
                        {
                            actions.push(HeaderAction::OpenPort(lst.port));
                        }
                    }
                    for &ep in &s.expected_ports {
                        if live_ports.contains(&ep) {
                            continue;
                        }
                        let is_conflict = conflict_ports.contains(&ep);
                        let (state, tip) = if is_conflict {
                            (
                                PortChipState::Conflict,
                                format!("Conflict: :{ep} is held by an external process"),
                            )
                        } else {
                            (
                                PortChipState::ExpectedWaiting,
                                format!("Expected port :{ep} (waiting for process to bind)"),
                            )
                        };
                        if port_chip(ui, p, ep, state, &tip).clicked() && is_conflict {
                            actions.push(HeaderAction::FocusInspector);
                        }
                    }
                } else {
                    status_pill(
                        ui,
                        p.surface,
                        p.text_secondary,
                        p.border,
                        Some(Icon::Folder),
                        view.workspace_name,
                    );
                    if let Some(branch) = view.git_branch {
                        status_pill(
                            ui,
                            p.surface,
                            p.text_secondary,
                            p.border,
                            Some(Icon::GitBranch),
                            branch,
                        );
                    }
                    ui.label(
                        RichText::new("No active terminal")
                            .size(12.0)
                            .color(p.text_muted),
                    );
                }
            }

            // Right compact icon-only controls + `...` overflow menu
            let mut right_ui = ui.new_child(
                egui::UiBuilder::new()
                    .max_rect(right_rect)
                    .layout(egui::Layout::right_to_left(egui::Align::Center)),
            );
            {
                let ui = &mut right_ui;
                if !view.inspector_visible {
                    let inspector_label = if view.total_live_ports > 0 {
                        format!("Inspector ({})", view.total_live_ports)
                    } else {
                        "Inspector".to_owned()
                    };
                    if action_button(
                        ui,
                        p,
                        Icon::PanelRight,
                        &inspector_label,
                        ButtonStyle::Secondary,
                    )
                    .on_hover_text("Expand Inspector (Ctrl+Shift+E)")
                    .clicked()
                    {
                        actions.push(HeaderAction::ToggleInspector);
                    }
                }

                if action_button(
                    ui,
                    p,
                    Icon::Network,
                    "Map",
                    if view.service_map_open {
                        ButtonStyle::Primary
                    } else {
                        ButtonStyle::Secondary
                    },
                )
                .on_hover_text("Toggle Service Map topology (Ctrl+Shift+M)")
                .clicked()
                {
                    actions.push(HeaderAction::ToggleServiceMap);
                }

                if let Some(s) = view.active_session {
                    if !view.inspector_visible {
                        ui.separator();
                    }
                    if danger_icon_button(ui, p, Icon::Close, "Close terminal (Ctrl+W)").clicked() {
                        actions.push(HeaderAction::CloseSession(s.id.clone()));
                    }

                    // Overflow `...` menu for Restart, Clear scrollback, and Copy CWD
                    let more_popup_id = ui.make_persistent_id("header_more_actions_popup");
                    let more_resp = icon_button(
                        ui,
                        p,
                        Icon::MoreHorizontal,
                        "More actions (Restart, Clear, Copy CWD)",
                    );
                    if more_resp.clicked() {
                        ui.memory_mut(|m| m.toggle_popup(more_popup_id));
                    }
                    egui::popup_below_widget(
                        ui,
                        more_popup_id,
                        &more_resp,
                        egui::PopupCloseBehavior::CloseOnClick,
                        |ui| {
                            ui.set_min_width(188.0);
                            ui.spacing_mut().item_spacing.y = 2.0;

                            let can_rst = s.can_restart();
                            let rst_tip = s.restart_reason();
                            if render_overflow_item(
                                ui,
                                p,
                                Icon::Restart,
                                "Restart command",
                                can_rst,
                                if rst_tip.is_empty() {
                                    "Restart explicit command"
                                } else {
                                    &rst_tip
                                },
                            ) {
                                actions.push(HeaderAction::RestartSession(s.id.clone()));
                            }
                            if render_overflow_item(
                                ui,
                                p,
                                Icon::Clear,
                                "Clear scrollback",
                                true,
                                "Clear terminal scrollback buffer",
                            ) {
                                actions.push(HeaderAction::ClearSession(s.id.clone()));
                            }
                            let cwd_show = if !s.current_cwd.is_empty() {
                                &s.current_cwd
                            } else {
                                &s.cwd
                            };
                            if !cwd_show.is_empty()
                                && render_overflow_item(
                                    ui,
                                    p,
                                    Icon::Copy,
                                    "Copy working directory",
                                    true,
                                    cwd_show,
                                )
                            {
                                actions.push(HeaderAction::CopyText(
                                    cwd_show.to_owned(),
                                    "Copied working directory".to_owned(),
                                ));
                            }
                        },
                    );

                    if icon_button(ui, p, Icon::Zap, "Interrupt process (Ctrl+C)").clicked() {
                        actions.push(HeaderAction::InterruptSession(s.id.clone()));
                    }
                    if icon_button(ui, p, Icon::PopOut, "Open terminal in separate window")
                        .clicked()
                    {
                        actions.push(HeaderAction::PopOutSession(s.id.clone()));
                    }
                    let active_splits = view.split_session_ids.len().max(1);
                    let can_split = active_splits < view.max_split_panes;
                    let split_tip = if can_split {
                        format!(
                            "Split screen with new terminal ({active_splits}/{} panes, Ctrl+Shift+D)",
                            view.max_split_panes
                        )
                    } else {
                        format!(
                            "Maximum split limit reached ({}/{} panes — change in Preferences)",
                            view.max_split_panes, view.max_split_panes
                        )
                    };
                    if enabled_icon_button(ui, p, can_split, Icon::Columns, &split_tip).clicked() {
                        actions.push(HeaderAction::SplitNewDefault);
                    }
                }
            }
        });
    let hr = hdr_resp.response.rect;
    ui.painter().line_segment(
        [hr.left_bottom(), hr.right_bottom()],
        Stroke::new(1.0_f32, p.divider),
    );

    // Tab Strip
    if !view.visible_sessions.is_empty() {
        let active_id = view.active_session.map(|s| s.id.as_str());
        let strip_resp = egui::Frame::new()
            .fill(p.panel)
            .inner_margin(egui::Margin::symmetric(SPACE_2 as i8, SPACE_1 as i8))
            .show(ui, |ui| {
                egui::ScrollArea::horizontal()
                    .id_salt("terminal_tab_strip")
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            let has_split_group = view.split_session_ids.len() >= 2;
                            let mut split_tab_rendered = false;

                            for s in view.visible_sessions {
                                let in_split = has_split_group
                                    && view.split_session_ids.iter().any(|id| id == &s.id);
                                if in_split {
                                    if split_tab_rendered {
                                        continue;
                                    }
                                    split_tab_rendered = true;

                                    let split_sessions: Vec<&TerminalSession> = view
                                        .split_session_ids
                                        .iter()
                                        .filter_map(|sid| {
                                            view.visible_sessions
                                                .iter()
                                                .copied()
                                                .find(|cand| &cand.id == sid)
                                        })
                                        .collect();
                                    let primary = split_sessions
                                        .iter()
                                        .copied()
                                        .find(|cand| active_id == Some(cand.id.as_str()))
                                        .unwrap_or(s);
                                    let is_cur = active_id.is_some_and(|aid| {
                                        view.split_session_ids.iter().any(|id| id == aid)
                                    });
                                    let active_t = ui.ctx().animate_bool_with_time_and_easing(
                                        egui::Id::new("tab_act_split_group"),
                                        is_cur,
                                        ui.style().animation_time,
                                        egui::emath::easing::cubic_out,
                                    );
                                    let dot_col = match primary.state {
                                        SessionState::Ready | SessionState::Running => p.listening,
                                        SessionState::Starting | SessionState::Stopping => {
                                            p.waiting
                                        }
                                        SessionState::Failed => p.destructive,
                                        SessionState::Exited => p.text_muted,
                                    };
                                    let extra = split_sessions.len().saturating_sub(1);
                                    let title = format!("{} +{extra}", primary.name);
                                    let names_tip = split_sessions
                                        .iter()
                                        .map(|cs| cs.name.as_str())
                                        .collect::<Vec<_>>()
                                        .join(" · ");

                                    let tab_bg = color_lerp(p.surface, p.canvas, active_t);
                                    let tab_border = color_lerp(p.divider, p.border, active_t);
                                    let tab_frame = egui::Frame::new()
                                        .fill(tab_bg)
                                        .stroke(Stroke::new(1.0_f32, tab_border))
                                        .corner_radius(6)
                                        .inner_margin(egui::Margin::symmetric(8, 4))
                                        .show(ui, |ui| {
                                            ui.horizontal(|ui| {
                                                let (dot_r, _) = ui.allocate_exact_size(
                                                    Vec2::splat(8.0),
                                                    Sense::hover(),
                                                );
                                                ui.painter()
                                                    .circle_filled(dot_r.center(), 3.0, dot_col);
                                                let (sr, _) = ui.allocate_exact_size(
                                                    Vec2::splat(12.0),
                                                    Sense::hover(),
                                                );
                                                paint_icon(
                                                    ui.painter(),
                                                    sr,
                                                    Icon::Columns,
                                                    if is_cur { p.accent } else { p.text_muted },
                                                );
                                                let lbl_resp = ui
                                                    .add(
                                                        egui::Label::new(
                                                            RichText::new(title).size(12.0).color(
                                                                color_lerp(
                                                                    p.text_secondary,
                                                                    p.text,
                                                                    active_t,
                                                                ),
                                                            ),
                                                        )
                                                        .sense(Sense::click()),
                                                    )
                                                    .on_hover_cursor(CursorIcon::PointingHand)
                                                    .on_hover_text(format!(
                                                        "Split tab ({} panes): {names_tip}",
                                                        split_sessions.len()
                                                    ));
                                                if lbl_resp.clicked() {
                                                    actions.push(HeaderAction::SelectSession(
                                                        primary.id.clone(),
                                                    ));
                                                }
                                                if lbl_resp.middle_clicked() {
                                                    actions.push(HeaderAction::CloseSession(
                                                        primary.id.clone(),
                                                    ));
                                                }
                                                if danger_icon_button(
                                                    ui,
                                                    p,
                                                    Icon::Close,
                                                    "Close active split pane (Ctrl+W)",
                                                )
                                                .clicked()
                                                {
                                                    actions.push(HeaderAction::CloseSession(
                                                        primary.id.clone(),
                                                    ));
                                                }
                                            });
                                        });
                                    if active_t > 0.01 {
                                        let r = tab_frame.response.rect;
                                        let half = ((r.width() - 12.0).max(4.0) * 0.5) * active_t;
                                        let cx = r.center().x;
                                        ui.painter().rect_filled(
                                            Rect::from_min_max(
                                                Pos2::new(cx - half, r.top() + 1.0),
                                                Pos2::new(cx + half, r.top() + 3.0),
                                            ),
                                            CornerRadius::same(1),
                                            p.accent.gamma_multiply(active_t),
                                        );
                                    }
                                    continue;
                                }

                                let is_cur = active_id == Some(s.id.as_str());
                                let active_t = ui.ctx().animate_bool_with_time_and_easing(
                                    egui::Id::new(("tab_act", &s.id)),
                                    is_cur,
                                    ui.style().animation_time,
                                    egui::emath::easing::cubic_out,
                                );
                                let dot_col = match s.state {
                                    SessionState::Ready | SessionState::Running => p.listening,
                                    SessionState::Starting | SessionState::Stopping => p.waiting,
                                    SessionState::Failed => p.destructive,
                                    SessionState::Exited => p.text_muted,
                                };

                                let tab_bg = color_lerp(p.surface, p.canvas, active_t);
                                let tab_border = color_lerp(p.divider, p.border, active_t);

                                let tab_frame = egui::Frame::new()
                                    .fill(tab_bg)
                                    .stroke(Stroke::new(1.0_f32, tab_border))
                                    .corner_radius(6)
                                    .inner_margin(egui::Margin::symmetric(8, 4))
                                    .show(ui, |ui| {
                                        ui.horizontal(|ui| {
                                            let (dot_r, _) = ui.allocate_exact_size(
                                                Vec2::splat(8.0),
                                                Sense::hover(),
                                            );
                                            ui.painter().circle_filled(dot_r.center(), 3.0, dot_col);

                                            let title = if s.listeners.is_empty() {
                                                s.name.clone()
                                            } else {
                                                format!("{} :{}", s.name, s.listeners[0].port)
                                            };
                                            let lbl_resp = ui
                                                .add(
                                                    egui::Label::new(
                                                        RichText::new(title).size(12.0).color(
                                                            color_lerp(
                                                                p.text_secondary,
                                                                p.text,
                                                                active_t,
                                                            ),
                                                        ),
                                                    )
                                                    .sense(Sense::click()),
                                                )
                                                .on_hover_cursor(CursorIcon::PointingHand);
                                            let is_popped = view.popped_out_ids.contains(&s.id);
                                            if is_popped {
                                                let (pr, _) = ui.allocate_exact_size(
                                                    Vec2::splat(12.0),
                                                    Sense::hover(),
                                                );
                                                paint_icon(ui.painter(), pr, Icon::PopOut, p.waiting);
                                            }
                                            if lbl_resp.clicked() {
                                                actions.push(HeaderAction::SelectSession(
                                                    s.id.clone(),
                                                ));
                                            }
                                            if lbl_resp.middle_clicked() {
                                                actions.push(HeaderAction::CloseSession(
                                                    s.id.clone(),
                                                ));
                                            }
                                            lbl_resp.context_menu(|ui| {
                                                if !is_popped
                                                    && ui.button("Add to split tab").clicked()
                                                {
                                                    actions.push(HeaderAction::ToggleSplitSession(
                                                        s.id.clone(),
                                                    ));
                                                    ui.close_menu();
                                                }
                                                let pop_lbl = if is_popped {
                                                    "Dock back to main window"
                                                } else {
                                                    "Pop out to new window"
                                                };
                                                if ui.button(pop_lbl).clicked() {
                                                    actions.push(HeaderAction::PopOutSession(
                                                        s.id.clone(),
                                                    ));
                                                    ui.close_menu();
                                                }
                                                ui.separator();
                                                if ui.button("Close tab").clicked() {
                                                    actions.push(HeaderAction::CloseSession(
                                                        s.id.clone(),
                                                    ));
                                                    ui.close_menu();
                                                }
                                            });
                                            if danger_icon_button(
                                                ui,
                                                p,
                                                Icon::Close,
                                                "Close tab (Ctrl+W)",
                                            )
                                            .clicked()
                                            {
                                                actions.push(HeaderAction::CloseSession(
                                                    s.id.clone(),
                                                ));
                                            }
                                        });
                                    });

                                if active_t > 0.01 {
                                    let r = tab_frame.response.rect;
                                    let half = ((r.width() - 12.0).max(4.0) * 0.5) * active_t;
                                    let cx = r.center().x;
                                    ui.painter().rect_filled(
                                        Rect::from_min_max(
                                            Pos2::new(cx - half, r.top() + 1.0),
                                            Pos2::new(cx + half, r.top() + 3.0),
                                        ),
                                        CornerRadius::same(1),
                                        p.accent.gamma_multiply(active_t),
                                    );
                                }
                                if tab_frame.response.middle_clicked() {
                                    actions.push(HeaderAction::CloseSession(s.id.clone()));
                                }
                            }

                            render_shell_split_button(ui, p, view.available_shells, &mut actions);
                        });
                    });
            });
        let sr = strip_resp.response.rect;
        ui.painter().line_segment(
            [sr.left_bottom(), sr.right_bottom()],
            Stroke::new(1.0_f32, p.divider),
        );
    }

    actions
}

/// Connected Windows Terminal-style `[ + | v ]` split button with shell selector dropdown.
fn render_shell_split_button(
    ui: &mut egui::Ui,
    p: &ThemePalette,
    available_shells: &[(&'static str, std::path::PathBuf)],
    actions: &mut Vec<HeaderAction>,
) {
    let popup_id = ui.make_persistent_id("tab_shell_picker_popup");
    let mut drop_resp_opt: Option<egui::Response> = None;

    egui::Frame::new()
        .fill(p.surface)
        .stroke(Stroke::new(1.0_f32, p.border))
        .corner_radius(6)
        .inner_margin(egui::Margin::ZERO)
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 0.0;

                // Left half: `+` opens default shell immediately
                let (plus_rect, plus_resp) =
                    ui.allocate_exact_size(Vec2::new(26.0, 24.0), Sense::click());
                if ui.is_rect_visible(plus_rect) {
                    let hov_t = ui.ctx().animate_bool_with_time(
                        plus_resp.id.with("hov"),
                        plus_resp.hovered(),
                        ui.style().animation_time,
                    );
                    let fill = if plus_resp.is_pointer_button_down_on() {
                        p.pressed
                    } else {
                        color_lerp(Color32::TRANSPARENT, p.hover, hov_t)
                    };
                    if fill != Color32::TRANSPARENT {
                        ui.painter().rect_filled(
                            plus_rect.shrink(1.0),
                            CornerRadius {
                                nw: 5,
                                sw: 5,
                                ne: 0,
                                se: 0,
                            },
                            fill,
                        );
                    }
                    let fg = color_lerp(p.text_secondary, p.text, hov_t);
                    paint_icon(
                        ui.painter(),
                        Rect::from_center_size(plus_rect.center(), Vec2::splat(13.0)),
                        Icon::Plus,
                        fg,
                    );
                }
                if plus_resp
                    .on_hover_cursor(CursorIcon::PointingHand)
                    .on_hover_text("New terminal in workspace (Ctrl+Shift+T)")
                    .clicked()
                {
                    actions.push(HeaderAction::CreateAdhocDefault);
                }

                // Vertical hairline divider
                let (div_rect, _) = ui.allocate_exact_size(Vec2::new(1.0, 24.0), Sense::hover());
                ui.painter().line_segment(
                    [
                        Pos2::new(div_rect.center().x, div_rect.top() + 4.0),
                        Pos2::new(div_rect.center().x, div_rect.bottom() - 4.0),
                    ],
                    Stroke::new(1.0_f32, p.divider),
                );

                // Right half: `v` toggles shell selector dropdown
                let (drop_rect, drop_resp) =
                    ui.allocate_exact_size(Vec2::new(22.0, 24.0), Sense::click());
                let is_open = ui.memory(|m| m.is_popup_open(popup_id));
                if ui.is_rect_visible(drop_rect) {
                    let hov_t = ui.ctx().animate_bool_with_time(
                        drop_resp.id.with("hov"),
                        drop_resp.hovered() || is_open,
                        ui.style().animation_time,
                    );
                    let fill = if drop_resp.is_pointer_button_down_on() || is_open {
                        p.pressed
                    } else {
                        color_lerp(Color32::TRANSPARENT, p.hover, hov_t)
                    };
                    if fill != Color32::TRANSPARENT {
                        ui.painter().rect_filled(
                            drop_rect.shrink(1.0),
                            CornerRadius {
                                nw: 0,
                                sw: 0,
                                ne: 5,
                                se: 5,
                            },
                            fill,
                        );
                    }
                    let fg = color_lerp(p.text_secondary, p.text, hov_t);
                    paint_icon(
                        ui.painter(),
                        Rect::from_center_size(drop_rect.center(), Vec2::splat(11.0)),
                        Icon::ChevronDownSmall,
                        fg,
                    );
                }
                let drop_resp = drop_resp
                    .on_hover_cursor(CursorIcon::PointingHand)
                    .on_hover_text("Choose terminal shell");
                if drop_resp.clicked() {
                    ui.memory_mut(|m| m.toggle_popup(popup_id));
                }
                drop_resp_opt = Some(drop_resp);
            });
        });

    if let Some(ref drop_resp) = drop_resp_opt {
        egui::popup_below_widget(
            ui,
            popup_id,
            drop_resp,
            egui::PopupCloseBehavior::CloseOnClick,
            |ui| {
                ui.set_min_width(236.0);
                ui.spacing_mut().item_spacing.y = 2.0;
                for (idx, (key, _)) in available_shells.iter().enumerate() {
                    let label = shell_display_name(key);
                    let shortcut = format!("Ctrl+Shift+{}", idx + 1);
                    let row_size = Vec2::new(ui.available_width().max(236.0), 28.0);
                    let (row_rect, row_resp) = ui.allocate_exact_size(row_size, Sense::click());
                    if ui.is_rect_visible(row_rect) {
                        let hov_t = ui.ctx().animate_bool_with_time(
                            row_resp.id.with("hov"),
                            row_resp.hovered(),
                            ui.style().animation_time,
                        );
                        let fill = if row_resp.is_pointer_button_down_on() {
                            p.pressed
                        } else {
                            color_lerp(Color32::TRANSPARENT, p.hover, hov_t)
                        };
                        if fill != Color32::TRANSPARENT {
                            ui.painter()
                                .rect_filled(row_rect, CornerRadius::same(5), fill);
                        }
                        let icon_r = Rect::from_min_size(
                            Pos2::new(row_rect.left() + 8.0, row_rect.center().y - 7.0),
                            Vec2::splat(14.0),
                        );
                        let icon_col = if idx == 0 { p.accent } else { p.text_secondary };
                        paint_icon(ui.painter(), icon_r, shell_icon(key), icon_col);

                        let title_galley = ui.fonts(|f| {
                            let mut job = egui::text::LayoutJob::default();
                            job.append(
                                label,
                                0.0,
                                egui::TextFormat {
                                    font_id: FontId::proportional(12.5),
                                    color: p.text,
                                    ..Default::default()
                                },
                            );
                            f.layout_job(job)
                        });
                        ui.painter().galley(
                            Pos2::new(
                                icon_r.right() + 9.0,
                                row_rect.center().y - title_galley.size().y * 0.5,
                            ),
                            title_galley,
                            p.text,
                        );

                        let key_galley = ui.fonts(|f| {
                            f.layout_no_wrap(shortcut, FontId::monospace(10.5), p.text_muted)
                        });
                        ui.painter().galley(
                            Pos2::new(
                                row_rect.right() - key_galley.size().x - 8.0,
                                row_rect.center().y - key_galley.size().y * 0.5,
                            ),
                            key_galley,
                            p.text_muted,
                        );
                    }
                    if row_resp
                        .on_hover_cursor(CursorIcon::PointingHand)
                        .clicked()
                    {
                        actions.push(HeaderAction::CreateAdhocShell((*key).to_owned()));
                    }
                }
            },
        );
    }
}

fn render_overflow_item(
    ui: &mut egui::Ui,
    p: &ThemePalette,
    icon: Icon,
    label: &str,
    enabled: bool,
    tooltip: &str,
) -> bool {
    let sense = if enabled {
        Sense::click()
    } else {
        Sense::hover()
    };
    let row_size = Vec2::new(ui.available_width().max(188.0), 26.0);
    let (row_rect, mut row_resp) = ui.allocate_exact_size(row_size, sense);
    if ui.is_rect_visible(row_rect) {
        let hov_t = ui.ctx().animate_bool_with_time(
            row_resp.id.with("hov"),
            enabled && row_resp.hovered(),
            ui.style().animation_time,
        );
        let fill = if enabled && row_resp.is_pointer_button_down_on() {
            p.pressed
        } else {
            color_lerp(Color32::TRANSPARENT, p.hover, hov_t)
        };
        if fill != Color32::TRANSPARENT {
            ui.painter()
                .rect_filled(row_rect, CornerRadius::same(5), fill);
        }
        let fg = if enabled {
            color_lerp(p.text_secondary, p.text, hov_t)
        } else {
            p.text_disabled
        };
        let icon_r = Rect::from_min_size(
            Pos2::new(row_rect.left() + 8.0, row_rect.center().y - 6.5),
            Vec2::splat(13.0),
        );
        paint_icon(ui.painter(), icon_r, icon, fg);
        let galley = ui.fonts(|f| f.layout_no_wrap(label.to_owned(), FontId::proportional(12.0), fg));
        ui.painter().galley(
            Pos2::new(
                icon_r.right() + 8.0,
                row_rect.center().y - galley.size().y * 0.5,
            ),
            galley,
            fg,
        );
    }
    if enabled {
        row_resp = row_resp.on_hover_cursor(CursorIcon::PointingHand);
    }
    row_resp.on_hover_text(tooltip).clicked() && enabled
}
