//! Workspace sidebar with `PORTS.svg` branding, batch controls, and terminal/port rows.

use crate::app_icon::BrandTextures;
use crate::config_store::Config;
use crate::icons::{
    ButtonStyle, Icon, PortChipState, action_button, compact_action_button, danger_icon_button,
    enabled_icon_button, icon_button, paint_icon, port_chip, status_pill,
};
use crate::port_monitor::PortConflict;
use crate::profiles::ACCENTS;
use crate::session_manager::{SessionState, TerminalSession};
use crate::theme::{SPACE_1, SPACE_2, ThemePalette, parse_hex_color};
use crate::ui::motion::{
    DURATION_FAST, DURATION_PANEL, DURATION_STANDARD, animated_accordion, chevron_toggle_button,
    color_lerp, motion_duration,
};
use crate::ui::{REPO_URL, SidebarAction};
use crate::workspace_navigation::{
    NavSession, OTHER, RowEntry, WorkspaceNavigation, derive_rows, format_duration,
};
use eframe::egui::{self, Color32, CornerRadius, CursorIcon, Pos2, Rect, RichText, Sense, Stroke, Vec2};
use std::collections::HashSet;

pub struct SidebarView<'a> {
    pub palette: &'a ThemePalette,
    pub config: &'a Config,
    pub nav: &'a WorkspaceNavigation,
    pub sessions: &'a [TerminalSession],
    pub conflicts: &'a [PortConflict],
    pub available_shells: &'a [(&'static str, std::path::PathBuf)],
    pub selected_load_profile_idx: &'a mut usize,
}

pub fn render_sidebar(
    ctx: &egui::Context,
    brand: &mut BrandTextures,
    view: &mut SidebarView<'_>,
) -> (Vec<SidebarAction>, Option<f32>) {
    let mut actions = Vec::new();
    let panel_id = egui::Id::new("workspace_sidebar");
    let anim_time = motion_duration(&view.config.reduced_motion, DURATION_PANEL);
    let t = ctx.animate_bool_with_time_and_easing(
        panel_id.with("expand_anim"),
        view.config.left_sidebar_visible,
        anim_time,
        egui::emath::easing::cubic_out,
    );
    if t <= 0.001 {
        return (actions, None);
    }

    let p = view.palette;
    let default_w = view.config.left_sidebar_width.clamp(256, 420) as f32;

    if t >= 0.999 {
        let panel_resp = egui::SidePanel::left(panel_id)
            .resizable(true)
            .min_width(256.0)
            .max_width(420.0)
            .default_width(default_w)
            .frame(
                egui::Frame::new()
                    .fill(p.panel)
                    .inner_margin(egui::Margin::symmetric(10, 10)),
            )
            .show(ctx, |ui| {
                // Paint crisp 1px right hairline divider along sidebar edge
                let panel_rect = ui.max_rect().expand(10.0);
                ui.painter().line_segment(
                    [panel_rect.right_top(), panel_rect.right_bottom()],
                    Stroke::new(1.0_f32, p.divider),
                );
                render_sidebar_contents(ui, brand, view, &mut actions);
            });

        return (actions, Some(panel_resp.response.rect.width()));
    }

    let expanded_w = egui::containers::panel::PanelState::load(ctx, panel_id)
        .map_or(default_w, |s| s.rect.width().clamp(256.0, 420.0));
    egui::SidePanel::left(panel_id.with("anim"))
        .resizable(false)
        .exact_width((expanded_w * t).max(1.0))
        .frame(egui::Frame::new().fill(p.panel).inner_margin(egui::Margin::ZERO))
        .show(ctx, |ui| {
            let panel_rect = ui.max_rect();
            ui.painter().line_segment(
                [panel_rect.right_top(), panel_rect.right_bottom()],
                Stroke::new(1.0_f32, p.divider),
            );
            let outer_content = Rect::from_min_size(
                Pos2::new(panel_rect.right() - expanded_w, panel_rect.top()),
                Vec2::new(expanded_w, panel_rect.height()),
            );
            let mut child = ui.new_child(
                egui::UiBuilder::new()
                    .max_rect(outer_content.shrink(10.0))
                    .layout(egui::Layout::top_down(egui::Align::Min)),
            );
            child.set_clip_rect(panel_rect);
            child.multiply_opacity(t);
            let mut ignored = Vec::new();
            render_sidebar_contents(&mut child, brand, view, &mut ignored);
        });

    (actions, None)
}

fn render_sidebar_contents(
    ui: &mut egui::Ui,
    brand: &mut BrandTextures,
    view: &mut SidebarView<'_>,
    actions: &mut Vec<SidebarAction>,
) {
    let p = view.palette;

            // Brand Header with PORTS.svg logo
            egui::Sides::new().show(
                ui,
                |ui| {
                    if let Some(tex) = brand.sidebar_logo(ui.ctx()) {
                        ui.add(
                            egui::Image::new((tex.id(), Vec2::splat(24.0)))
                                .sense(egui::Sense::hover()),
                        );
                    }
                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing.y = 0.0;
                        ui.label(
                            RichText::new("Workspaces")
                                .strong()
                                .size(15.0)
                                .color(p.text),
                        );
                        ui.label(
                            RichText::new("TERMINALS")
                                .size(9.5)
                                .strong()
                                .color(p.text_muted),
                        );
                    });
                },
                |ui| {
                    if icon_button(
                        ui,
                        p,
                        Icon::PanelLeft,
                        "Collapse Workspaces sidebar (Ctrl+Shift+B)",
                    )
                    .clicked()
                    {
                        actions.push(SidebarAction::Collapse);
                    }
                    if icon_button(ui, p, Icon::Sliders, "Manage saved workspace profiles")
                        .clicked()
                    {
                        actions.push(SidebarAction::OpenManageProfiles);
                    }
                    if icon_button(ui, p, Icon::Plus, "Create new workspace profile").clicked() {
                        actions.push(SidebarAction::NewProfile);
                    }
                },
            );

            // Unloaded Profile Loader (compact, only shown when profiles exist outside sidebar)
            let unloaded: Vec<(usize, &str, &str)> = view
                .config
                .profiles
                .iter()
                .enumerate()
                .filter(|(_, prof)| !view.nav.loaded.contains(&prof.id))
                .map(|(i, prof)| (i, prof.id.as_str(), prof.name.as_str()))
                .collect();

            if !unloaded.is_empty() {
                ui.add_space(SPACE_2);
                if *view.selected_load_profile_idx >= unloaded.len() {
                    *view.selected_load_profile_idx = 0;
                }
                let current_name = unloaded[*view.selected_load_profile_idx].2;
                let current_id = unloaded[*view.selected_load_profile_idx].1.to_owned();
                ui.horizontal(|ui| {
                    egui::ComboBox::from_id_salt("load_profile_combo")
                        .selected_text(current_name)
                        .width((ui.available_width() - 82.0).max(90.0))
                        .show_ui(ui, |ui| {
                            for (idx, (_, _, name)) in unloaded.iter().enumerate() {
                                ui.selectable_value(view.selected_load_profile_idx, idx, *name);
                            }
                        });
                    if action_button(ui, p, Icon::FolderOpen, "Load", ButtonStyle::Secondary)
                        .on_hover_text("Pin saved workspace profile to sidebar")
                        .clicked()
                    {
                        actions.push(SidebarAction::LoadProfile(current_id));
                    }
                });
            }

            ui.add_space(SPACE_2);

            let nav_list: Vec<NavSession> = view
                .sessions
                .iter()
                .map(|s| NavSession {
                    id: s.id.clone(),
                    profile_id: s.profile_id.clone(),
                    definition_id: s.definition_id.clone(),
                    instance_id: s.instance_id.clone(),
                    state: s.state.as_str().to_owned(),
                })
                .collect();
            let active_id = view.nav.active(&nav_list).map(|s| s.id.clone());
            let conflict_ports: HashSet<u16> = view.conflicts.iter().map(|c| c.port).collect();

            let acc_time = motion_duration(&view.config.reduced_motion, DURATION_STANDARD);
            let fast_time = motion_duration(&view.config.reduced_motion, DURATION_FAST);

            // Reserve space at bottom for the shell quick-launch footer
            let scroll_h = (ui.available_height() - 62.0).max(100.0);
            egui::ScrollArea::vertical()
                .max_height(scroll_h)
                .show(ui, |ui| {
                    for pid in &view.nav.loaded {
                        let Some(profile) = view.config.profiles.iter().find(|pr| &pr.id == pid)
                        else {
                            continue;
                        };
                        let is_selected = view.nav.selected == profile.id;
                        let expanded = view.config.expanded_workspace_ids.contains(&profile.id);
                        let acc_id = egui::Id::new(("ws_acc", &profile.id));
                        let open_t = ui.ctx().animate_bool_with_time_and_easing(
                            acc_id.with("open"),
                            expanded,
                            acc_time,
                            egui::emath::easing::cubic_out,
                        );
                        let sel_t = ui.ctx().animate_bool_with_time_and_easing(
                            egui::Id::new(("ws_sel", &profile.id)),
                            is_selected,
                            fast_time,
                            egui::emath::easing::cubic_out,
                        );

                        let ws_sessions: Vec<&TerminalSession> = view
                            .sessions
                            .iter()
                            .filter(|s| s.profile_id == profile.id)
                            .collect();
                        let running_count = ws_sessions
                            .iter()
                            .filter(|s| {
                                !matches!(s.state, SessionState::Exited | SessionState::Failed)
                            })
                            .count();
                        let restartable_count =
                            ws_sessions.iter().filter(|s| s.can_restart()).count();
                        let ws_port_count: usize =
                            ws_sessions.iter().map(|s| s.listeners.len()).sum();
                        let total_defs = profile.terminals.len();

                        let card_fill = color_lerp(p.panel, p.surface, sel_t);
                        let card_border = color_lerp(p.divider, p.border, sel_t);

                        let card_resp = egui::Frame::new()
                            .fill(card_fill)
                            .stroke(Stroke::new(1.0_f32, card_border))
                            .corner_radius(8)
                            .inner_margin(8.0)
                            .show(ui, |ui| {
                                // Workspace Header Row
                                let mut ws_left = Vec::new();
                                let mut ws_right = Vec::new();
                                egui::Sides::new().show(
                                    ui,
                                    |ui| {
                                        let actions = &mut ws_left;
                                        if chevron_toggle_button(
                                            ui,
                                            p,
                                            open_t,
                                            if expanded {
                                                "Collapse workspace"
                                            } else {
                                                "Expand workspace"
                                            },
                                        )
                                        .clicked()
                                        {
                                            actions.push(SidebarAction::ToggleExpand(
                                                profile.id.clone(),
                                            ));
                                        }

                                        let name_color =
                                            if is_selected { p.text } else { p.text_secondary };
                                        let name_resp = ui
                                            .add(
                                                egui::Label::new(
                                                    RichText::new(&profile.name)
                                                        .strong()
                                                        .size(13.0)
                                                        .color(name_color),
                                                )
                                                .truncate()
                                                .sense(Sense::click()),
                                            )
                                            .on_hover_cursor(CursorIcon::PointingHand);
                                        if name_resp.clicked() {
                                            actions.push(SidebarAction::SelectWorkspace(
                                                profile.id.clone(),
                                            ));
                                        }

                                        let summary = if ws_port_count > 0 {
                                            format!("{running_count}/{total_defs} · {ws_port_count}p")
                                        } else {
                                            format!("{running_count}/{total_defs}")
                                        };
                                        let (pill_bg, pill_fg, pill_border) = if running_count > 0 {
                                            (p.listening_bg, p.listening, p.listening_border)
                                        } else {
                                            (p.canvas, p.text_muted, p.divider)
                                        };
                                        status_pill(
                                            ui,
                                            pill_bg,
                                            pill_fg,
                                            pill_border,
                                            None,
                                            &summary,
                                        );
                                    },
                                    |ui| {
                                        let actions = &mut ws_right;
                                        if danger_icon_button(
                                            ui,
                                            p,
                                            Icon::Close,
                                            "Unpin workspace from sidebar",
                                        )
                                        .clicked()
                                        {
                                            actions.push(SidebarAction::Unpin(profile.id.clone()));
                                        }
                                        if icon_button(
                                            ui,
                                            p,
                                            Icon::Edit,
                                            "Edit workspace profile",
                                        )
                                        .clicked()
                                        {
                                            actions.push(SidebarAction::EditProfile(
                                                profile.clone(),
                                            ));
                                        }
                                    },
                                );
                                actions.extend(ws_left);
                                actions.extend(ws_right);

                                ui.add_space(4.0);

                                // Clean Batch Action Strip
                                ui.horizontal(|ui| {
                                    ui.add_space(2.0);
                                    let has_stopped = profile.terminals.iter().any(|def| {
                                        !view.sessions.iter().any(|s| {
                                            s.profile_id == profile.id
                                                && s.definition_id == def.id
                                                && !matches!(
                                                    s.state,
                                                    SessionState::Exited | SessionState::Failed
                                                )
                                        })
                                    });
                                    if compact_action_button(
                                        ui,
                                        p,
                                        has_stopped,
                                        Icon::PlayAll,
                                        "Start All",
                                        ButtonStyle::Success,
                                    )
                                    .on_hover_text(if has_stopped {
                                        "Start all stopped terminals in workspace"
                                    } else {
                                        "All terminals in this workspace are running"
                                    })
                                    .clicked()
                                    {
                                        actions.push(SidebarAction::StartAll(profile.id.clone()));
                                    }
                                    if enabled_icon_button(
                                        ui,
                                        p,
                                        running_count > 0,
                                        Icon::Stop,
                                        "Stop all running terminals in workspace",
                                    )
                                    .clicked()
                                    {
                                        actions.push(SidebarAction::StopAll(profile.id.clone()));
                                    }
                                    if enabled_icon_button(
                                        ui,
                                        p,
                                        restartable_count > 0,
                                        Icon::Restart,
                                        "Restart all restartable terminals",
                                    )
                                    .clicked()
                                    {
                                        actions.push(SidebarAction::RestartAll(profile.id.clone()));
                                    }
                                });

                                animated_accordion(ui, acc_id, expanded, acc_time, |ui| {
                                    ui.add_space(4.0);
                                    let rows = derive_rows(Some(profile), &nav_list);
                                    let mut current_group = String::new();
                                    for row in &rows {
                                        if row.group != current_group {
                                            current_group = row.group.clone();
                                            ui.label(
                                                RichText::new(&current_group)
                                                    .size(10.0)
                                                    .strong()
                                                    .color(p.text_muted),
                                            );
                                        }
                                        ui.push_id(&row.key, |ui| {
                                            render_tree_row(
                                                ui,
                                                p,
                                                Some(&profile.id),
                                                row,
                                                view.sessions,
                                                active_id.as_deref(),
                                                &conflict_ports,
                                                actions,
                                            );
                                        });
                                    }
                                });
                            });

                        // Selected workspace left accent bar (grows smoothly from vertical center)
                        if sel_t > 0.01 {
                            let r = card_resp.response.rect;
                            let half = ((r.height() - 16.0).max(4.0) * 0.5) * sel_t;
                            let cy = r.center().y;
                            let bar = Rect::from_min_max(
                                Pos2::new(r.left() + 1.0, cy - half),
                                Pos2::new(r.left() + 3.5, cy + half),
                            );
                            ui.painter().rect_filled(
                                bar,
                                CornerRadius::same(2),
                                p.accent.gamma_multiply(sel_t),
                            );
                        }
                        ui.add_space(SPACE_1);
                    }

                    // Other / ad-hoc terminals group
                    let other_selected = view.nav.selected == OTHER;
                    let other_expanded = view
                        .config
                        .expanded_workspace_ids
                        .contains(&OTHER.to_owned());
                    let other_acc_id = egui::Id::new("ws_acc_other");
                    let other_open_t = ui.ctx().animate_bool_with_time_and_easing(
                        other_acc_id.with("open"),
                        other_expanded,
                        acc_time,
                        egui::emath::easing::cubic_out,
                    );
                    let other_sel_t = ui.ctx().animate_bool_with_time_and_easing(
                        egui::Id::new("ws_sel_other"),
                        other_selected,
                        fast_time,
                        egui::emath::easing::cubic_out,
                    );
                    let loose: Vec<NavSession> = nav_list
                        .iter()
                        .filter(|s| view.nav.scope(&s.profile_id) == OTHER)
                        .cloned()
                        .collect();

                    let other_card_resp = egui::Frame::new()
                        .fill(color_lerp(p.panel, p.surface, other_sel_t))
                        .stroke(Stroke::new(
                            1.0_f32,
                            color_lerp(p.divider, p.border, other_sel_t),
                        ))
                        .corner_radius(8)
                        .inner_margin(8.0)
                        .show(ui, |ui| {
                            ui.set_min_width((ui.available_width() - 2.0).max(160.0));
                            let mut other_left = Vec::new();
                            egui::Sides::new().show(
                                ui,
                                |ui| {
                                    if chevron_toggle_button(
                                        ui,
                                        p,
                                        other_open_t,
                                        "Toggle other terminals",
                                    )
                                    .clicked()
                                    {
                                        other_left.push(SidebarAction::ToggleExpand(
                                            OTHER.to_owned(),
                                        ));
                                    }
                                    let resp = ui
                                        .add(
                                            egui::Label::new(
                                                RichText::new("Other terminals")
                                                    .strong()
                                                    .size(13.0)
                                                    .color(if other_selected {
                                                        p.text
                                                    } else {
                                                        p.text_secondary
                                                    }),
                                            )
                                            .sense(Sense::click()),
                                        )
                                        .on_hover_cursor(CursorIcon::PointingHand);
                                    if resp.clicked() {
                                        other_left.push(SidebarAction::SelectWorkspace(
                                            OTHER.to_owned(),
                                        ));
                                    }
                                },
                                |ui| {
                                    if !loose.is_empty() {
                                        status_pill(
                                            ui,
                                            p.canvas,
                                            p.text_muted,
                                            p.divider,
                                            None,
                                            &loose.len().to_string(),
                                        );
                                    }
                                },
                            );
                            actions.extend(other_left);
                            animated_accordion(ui, other_acc_id, other_expanded, acc_time, |ui| {
                                ui.add_space(4.0);
                                let rows = derive_rows(None, &loose);
                                if rows.is_empty() {
                                    ui.label(
                                        RichText::new("No loose terminals")
                                            .size(11.0)
                                            .color(p.text_disabled),
                                    );
                                } else {
                                    for row in &rows {
                                        ui.push_id(&row.key, |ui| {
                                            render_tree_row(
                                                ui,
                                                p,
                                                None,
                                                row,
                                                view.sessions,
                                                active_id.as_deref(),
                                                &conflict_ports,
                                                actions,
                                            );
                                        });
                                    }
                                }
                            });
                        });

                    if other_sel_t > 0.01 {
                        let r = other_card_resp.response.rect;
                        let half = ((r.height() - 16.0).max(4.0) * 0.5) * other_sel_t;
                        let cy = r.center().y;
                        let bar = Rect::from_min_max(
                            Pos2::new(r.left() + 1.0, cy - half),
                            Pos2::new(r.left() + 3.5, cy + half),
                        );
                        ui.painter().rect_filled(
                            bar,
                            CornerRadius::same(2),
                            p.accent.gamma_multiply(other_sel_t),
                        );
                    }
                });

            // Bottom quick-launch shell pills
            ui.with_layout(egui::Layout::bottom_up(egui::Align::LEFT), |ui| {
                ui.horizontal_wrapped(|ui| {
                    for (key, _) in view.available_shells {
                        if compact_action_button(
                            ui,
                            p,
                            true,
                            Icon::Plus,
                            key,
                            ButtonStyle::Secondary,
                        )
                        .on_hover_text(format!("Open new {key} terminal in selected workspace"))
                        .clicked()
                        {
                            actions.push(SidebarAction::CreateAdhoc((*key).to_owned()));
                        }
                    }
                });
                let mut footer_repo_clicked = false;
                egui::Sides::new().show(
                    ui,
                    |ui| {
                        ui.label(
                            RichText::new("NEW SHELL")
                                .size(9.5)
                                .strong()
                                .color(p.text_muted),
                        );
                    },
                    |ui| {
                        if compact_action_button(
                            ui,
                            p,
                            true,
                            Icon::ExternalLink,
                            "GitHub",
                            ButtonStyle::Ghost,
                        )
                        .on_hover_text(format!("Open {REPO_URL}"))
                        .clicked()
                        {
                            footer_repo_clicked = true;
                        }
                    },
                );
                if footer_repo_clicked {
                    actions.push(SidebarAction::OpenRepo);
                }
                ui.separator();
            });
}

#[expect(clippy::too_many_arguments)]
fn render_tree_row(
    ui: &mut egui::Ui,
    palette: &ThemePalette,
    profile_id: Option<&str>,
    row: &RowEntry,
    sessions: &[TerminalSession],
    active_id: Option<&str>,
    conflict_ports: &HashSet<u16>,
    actions: &mut Vec<SidebarAction>,
) {
    let live_session = row
        .session_id
        .as_ref()
        .and_then(|id| sessions.iter().find(|s| &s.id == id));
    let is_active = row
        .session_id
        .as_ref()
        .is_some_and(|id| active_id == Some(id.as_str()));

    let name = live_session
        .map(|s| s.name.as_str())
        .or_else(|| row.definition.as_ref().map(|d| d.name.as_str()))
        .unwrap_or("Terminal");
    let shell = live_session
        .map(|s| s.shell.as_str())
        .or_else(|| row.definition.as_ref().map(|d| d.shell.as_str()))
        .unwrap_or("pwsh");
    let accent_hex = live_session
        .map(|s| s.accent.as_str())
        .or_else(|| row.definition.as_ref().map(|d| d.accent.as_str()))
        .unwrap_or(ACCENTS[0]);
    let accent_col = parse_hex_color(accent_hex).unwrap_or(palette.accent);

    let dot_color = match row.state.as_str() {
        "ready" | "running" => palette.listening,
        "starting" | "stopping" => palette.waiting,
        "failed" => palette.destructive,
        "exited" => palette.text_muted,
        _ => palette.text_disabled,
    };
    let age_text = live_session
        .map(|s| format_duration(s.age.seconds()))
        .unwrap_or_else(|| "—".to_owned());

    let row_fill = if is_active {
        palette.hover
    } else {
        Color32::TRANSPARENT
    };
    let row_border = if is_active {
        palette.border
    } else {
        Color32::TRANSPARENT
    };

    // IMPORTANT: Never attach `.context_menu` to the outer Frame response, as egui's
    // context_menu allocates a Sense::click() layer over the entire frame and steals clicks
    // from Start / Retry / Close buttons inside it.
    egui::Frame::new()
        .fill(row_fill)
        .stroke(Stroke::new(1.0_f32, row_border))
        .corner_radius(6)
        .inner_margin(egui::Margin::symmetric(6, 5))
        .show(ui, |ui| {
            let mut row_left = Vec::new();
            let mut row_right = Vec::new();
            egui::Sides::new().show(
                ui,
                |ui| {
                    let actions = &mut row_left;
                    let (dot_rect, _) =
                        ui.allocate_exact_size(Vec2::new(10.0, 16.0), Sense::hover());
                    ui.painter().rect_filled(
                        Rect::from_min_size(
                            Pos2::new(dot_rect.left(), dot_rect.top() + 2.0),
                            Vec2::new(2.5, 12.0),
                        ),
                        CornerRadius::same(1),
                        accent_col,
                    );
                    ui.painter().circle_filled(
                        Pos2::new(dot_rect.right() - 2.0, dot_rect.center().y),
                        3.0,
                        dot_color,
                    );

                    let name_resp = ui
                        .add(
                            egui::Label::new(
                                RichText::new(name).size(12.0).color(if is_active {
                                    palette.text
                                } else {
                                    palette.text_secondary
                                }),
                            )
                            .truncate()
                            .sense(Sense::click()),
                        )
                        .on_hover_cursor(CursorIcon::PointingHand)
                        .on_hover_text(format!("{name} ({shell})"));

                    if name_resp.clicked() {
                        if let Some(ref sid) = row.session_id {
                            actions.push(SidebarAction::SelectSession(sid.clone()));
                        } else if let (Some(pid), Some(def)) = (profile_id, row.definition.as_ref())
                        {
                            actions.push(SidebarAction::StartDef(
                                pid.to_owned(),
                                def.clone(),
                                row.instance_id.clone(),
                            ));
                        }
                    }

                    if let (Some(pid), Some(def)) = (profile_id, row.definition.as_ref()) {
                        let can_restart = live_session.is_some_and(TerminalSession::can_restart);
                        name_resp.context_menu(|ui| {
                            if menu_button(ui, palette, Icon::Copy, "Start another copy").clicked()
                            {
                                actions.push(SidebarAction::StartCopy(pid.to_owned(), def.clone()));
                                ui.close_menu();
                            }
                            if let Some(ref sid) = row.session_id {
                                if can_restart
                                    && menu_button(ui, palette, Icon::Restart, "Restart terminal")
                                        .clicked()
                                {
                                    actions.push(SidebarAction::RestartSession(sid.clone()));
                                    ui.close_menu();
                                }
                                if menu_button(ui, palette, Icon::Close, "Close terminal")
                                    .clicked()
                                {
                                    actions.push(SidebarAction::CloseSession(sid.clone()));
                                    ui.close_menu();
                                }
                            }
                        });
                    }

                    ui.label(
                        RichText::new(shell)
                            .monospace()
                            .size(10.0)
                            .color(palette.text_muted),
                    );
                },
                |ui| {
                    let actions = &mut row_right;
                    if let Some(ref sid) = row.session_id {
                        if matches!(row.state.as_str(), "exited" | "failed") {
                            if let (Some(pid), Some(def)) = (profile_id, row.definition.as_ref())
                                && compact_action_button(
                                    ui,
                                    palette,
                                    true,
                                    Icon::Restart,
                                    "Retry",
                                    ButtonStyle::Secondary,
                                )
                                .on_hover_text("Retry terminal")
                                .clicked()
                            {
                                actions.push(SidebarAction::StartDef(
                                    pid.to_owned(),
                                    def.clone(),
                                    row.instance_id.clone(),
                                ));
                            }
                        } else {
                            if danger_icon_button(ui, palette, Icon::Close, "Close terminal")
                                .clicked()
                            {
                                actions.push(SidebarAction::CloseSession(sid.clone()));
                            }
                            ui.label(
                                RichText::new(&age_text)
                                    .monospace()
                                    .size(10.5)
                                    .color(palette.text_muted),
                            );
                        }
                    } else if let (Some(pid), Some(def)) = (profile_id, row.definition.as_ref())
                        && compact_action_button(
                            ui,
                            palette,
                            true,
                            Icon::Play,
                            "Start",
                            ButtonStyle::Success,
                        )
                        .on_hover_text(format!("Start {}", def.name))
                        .clicked()
                    {
                        actions.push(SidebarAction::StartDef(
                            pid.to_owned(),
                            def.clone(),
                            row.instance_id.clone(),
                        ));
                    }
                },
            );
            actions.extend(row_left);
            actions.extend(row_right);

            // Live & expected port chips sub-row
            let live_ports: Vec<u16> = live_session
                .map(|s| s.listeners.iter().map(|l| l.port).collect())
                .unwrap_or_default();
            let expected_ports: &[u16] = live_session
                .map(|s| s.expected_ports.as_slice())
                .or_else(|| row.definition.as_ref().map(|d| d.expected_ports.as_slice()))
                .unwrap_or(&[]);
            let missing_expected: Vec<u16> = expected_ports
                .iter()
                .copied()
                .filter(|p| !live_ports.contains(p))
                .collect();

            if !live_ports.is_empty() || !missing_expected.is_empty() {
                ui.add_space(3.0);
                ui.horizontal_wrapped(|ui| {
                    ui.add_space(12.0);
                    for port in live_ports {
                        if port_chip(
                            ui,
                            palette,
                            port,
                            PortChipState::Live,
                            &format!("Open http://127.0.0.1:{port} in browser"),
                        )
                        .clicked()
                        {
                            actions.push(SidebarAction::OpenPort(port));
                        }
                    }
                    for port in missing_expected {
                        let is_conflict = conflict_ports.contains(&port);
                        let (state, tip) = if is_conflict {
                            (
                                PortChipState::Conflict,
                                format!("Conflict: :{port} is held by an external process"),
                            )
                        } else {
                            (
                                PortChipState::ExpectedWaiting,
                                format!("Waiting for :{port} to listen"),
                            )
                        };
                        if port_chip(ui, palette, port, state, &tip).clicked() && is_conflict {
                            actions.push(SidebarAction::FocusInspector);
                        }
                    }
                });
            }
        });
}

fn menu_button(ui: &mut egui::Ui, palette: &ThemePalette, icon: Icon, text: &str) -> egui::Response {
    ui.horizontal(|ui| {
        let (ir, _) = ui.allocate_exact_size(Vec2::splat(14.0), Sense::hover());
        paint_icon(ui.painter(), ir, icon, palette.text_secondary);
        ui.button(text)
    })
    .inner
}
