//! Smart Ports Inspector side panel with multi-field search, conflicts, copy, and probes.

use crate::config_store::Config;
use crate::http_probe::{ProbeHistory, ProbeResult};
use crate::icons::{
    ButtonStyle, Icon, compact_action_button, danger_icon_button, icon_button, paint_icon,
    paint_sparkline, segmented_control, status_pill,
};
use crate::port_monitor::{Listener, PortConflict, filter_noise, listener_matches_query};
use crate::session_manager::TerminalSession;
use crate::telemetry::ResourceHistory;
use crate::theme::{SPACE_1, SPACE_2, ThemePalette};
use crate::ui::motion::{
    DURATION_PANEL, DURATION_STANDARD, animated_accordion, color_lerp, motion_duration,
    paint_rotating_chevron,
};
use crate::ui::{InspectorAction, PendingKill};
use crate::workspace_navigation::WorkspaceNavigation;
use eframe::egui::{self, Color32, CornerRadius, CursorIcon, Pos2, Rect, RichText, Sense, Stroke, Vec2};
use std::collections::{HashMap, HashSet};

pub struct InspectorView<'a> {
    pub palette: &'a ThemePalette,
    pub config: &'a Config,
    pub nav: &'a WorkspaceNavigation,
    pub sessions: &'a [TerminalSession],
    pub external_listeners: &'a [Listener],
    pub conflicts: &'a [PortConflict],
    pub probe_results: &'a HashMap<String, ProbeResult>,
    pub probe_history: &'a HashMap<String, ProbeHistory>,
    pub resource_history: &'a HashMap<String, ResourceHistory>,
    pub port_search_query: &'a mut String,
}

pub fn render_inspector(
    ctx: &egui::Context,
    view: &mut InspectorView<'_>,
) -> (Vec<InspectorAction>, Option<f32>) {
    let mut actions = Vec::new();
    let panel_id = egui::Id::new("ports_inspector");
    let is_open = view.config.ports_inspector_visible && ctx.screen_rect().width() >= 760.0;
    let anim_time = motion_duration(&view.config.reduced_motion, DURATION_PANEL);
    let t = ctx.animate_bool_with_time_and_easing(
        panel_id.with("expand_anim"),
        is_open,
        anim_time,
        egui::emath::easing::cubic_out,
    );
    if t <= 0.001 {
        return (actions, None);
    }

    let p = view.palette;
    let total_managed: usize = view.sessions.iter().map(|s| s.listeners.len()).sum();
    let default_w = view.config.ports_inspector_width.clamp(272, 440) as f32;

    if t >= 0.999 {
        let panel_resp = egui::SidePanel::right(panel_id)
            .resizable(true)
            .min_width(272.0)
            .max_width(440.0)
            .default_width(default_w)
            .frame(
                egui::Frame::new()
                    .fill(p.panel)
                    .inner_margin(egui::Margin::symmetric(10, 10)),
            )
            .show(ctx, |ui| {
                // Paint crisp 1px left hairline divider
                let panel_rect = ui.max_rect().expand(10.0);
                ui.painter().line_segment(
                    [panel_rect.left_top(), panel_rect.left_bottom()],
                    Stroke::new(1.0_f32, p.divider),
                );
                render_inspector_contents(ui, view, total_managed, &mut actions);
            });

        return (actions, Some(panel_resp.response.rect.width()));
    }

    let expanded_w = egui::containers::panel::PanelState::load(ctx, panel_id)
        .map_or(default_w, |s| s.rect.width().clamp(272.0, 440.0));
    egui::SidePanel::right(panel_id.with("anim"))
        .resizable(false)
        .exact_width((expanded_w * t).max(1.0))
        .frame(egui::Frame::new().fill(p.panel).inner_margin(egui::Margin::ZERO))
        .show(ctx, |ui| {
            let panel_rect = ui.max_rect();
            ui.painter().line_segment(
                [panel_rect.left_top(), panel_rect.left_bottom()],
                Stroke::new(1.0_f32, p.divider),
            );
            let outer_content = Rect::from_min_size(
                Pos2::new(panel_rect.left(), panel_rect.top()),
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
            render_inspector_contents(&mut child, view, total_managed, &mut ignored);
        });

    (actions, None)
}

fn render_inspector_contents(
    ui: &mut egui::Ui,
    view: &mut InspectorView<'_>,
    total_managed: usize,
    actions: &mut Vec<InspectorAction>,
) {
    let p = view.palette;

            // Header (mirrored to left sidebar: collapse toggle on inner edge + Ports/INSPECTOR stack)
            let mut left_hdr = Vec::new();
            let mut right_hdr = Vec::new();
            egui::Sides::new().show(
                ui,
                |ui| {
                    let actions = &mut left_hdr;
                    if icon_button(
                        ui,
                        p,
                        Icon::PanelRight,
                        "Collapse Inspector (Ctrl+Shift+E)",
                    )
                    .clicked()
                    {
                        actions.push(InspectorAction::Close);
                    }
                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing.y = 0.0;
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 5.0;
                            ui.label(
                                RichText::new("Inspector")
                                    .strong()
                                    .size(15.0)
                                    .color(p.text),
                            );
                            status_pill(
                                ui,
                                p.surface,
                                p.text_secondary,
                                p.border,
                                None,
                                &total_managed.to_string(),
                            );
                        });
                        ui.label(
                            RichText::new("LOCALHOST")
                                .size(9.5)
                                .strong()
                                .color(p.text_muted),
                        );
                    });
                },
                |ui| {
                    let actions = &mut right_hdr;
                    let auto_label = if view.config.auto_probe_managed {
                        format!("Auto {}s", view.config.probe_interval)
                    } else {
                        "Auto".to_owned()
                    };
                    let auto_style = if view.config.auto_probe_managed {
                        ButtonStyle::Primary
                    } else {
                        ButtonStyle::Ghost
                    };
                    if compact_action_button(ui, p, true, Icon::Activity, &auto_label, auto_style)
                        .on_hover_text(
                            "Toggle automatic HTTP health checks for managed listeners",
                        )
                        .clicked()
                    {
                        actions.push(InspectorAction::ToggleAutoProbe);
                    }
                    if icon_button(ui, p, Icon::Zap, "Probe all managed endpoints now").clicked() {
                        actions.push(InspectorAction::ProbeAllManaged);
                    }
                },
            );
            actions.extend(left_hdr);
            actions.extend(right_hdr);

            ui.add_space(SPACE_1);

            // Segmented Scope Switch
            let active_scope_idx = usize::from(view.config.managed_ports_scope != "selected");
            if let Some(next_idx) =
                segmented_control(ui, p, &["Selected", "All workspaces"], active_scope_idx)
            {
                let next_scope = if next_idx == 0 { "selected" } else { "all" };
                actions.push(InspectorAction::SetScope(next_scope.to_owned()));
            }

            ui.add_space(SPACE_1);

            // Smart search bar (subtract margin + spacing + clear button so panel never auto-expands)
            ui.horizontal(|ui| {
                let (sr, _) = ui.allocate_exact_size(Vec2::splat(14.0), Sense::hover());
                paint_icon(ui.painter(), sr, Icon::Search, p.text_muted);
                let reserve = if view.port_search_query.is_empty() {
                    18.0
                } else {
                    44.0
                };
                ui.add(
                    egui::TextEdit::singleline(view.port_search_query)
                        .hint_text("Process, :3000, label, workspace...")
                        .desired_width((ui.available_width() - reserve).max(80.0)),
                );
                if !view.port_search_query.is_empty()
                    && icon_button(ui, p, Icon::Close, "Clear filter").clicked()
                {
                    view.port_search_query.clear();
                }
            });

            let has_query = !view.port_search_query.trim().is_empty();
            ui.separator();

            egui::ScrollArea::vertical().show(ui, |ui| {
                // Expected port conflict banners
                if !view.conflicts.is_empty() {
                    for conflict in view.conflicts {
                        let owner_name = conflict
                            .external_listener
                            .owner
                            .as_ref()
                            .map(|o| o.name.as_str())
                            .unwrap_or("unknown");
                        let owner_pid = conflict
                            .external_listener
                            .owner
                            .as_ref()
                            .map(|o| o.pid)
                            .unwrap_or(0);
                        egui::Frame::new()
                            .fill(p.destructive_bg)
                            .stroke(Stroke::new(1.0_f32, p.destructive_border))
                            .corner_radius(7)
                            .inner_margin(8.0)
                            .show(ui, |ui| {
                                ui.horizontal(|ui| {
                                    let (ar, _) = ui.allocate_exact_size(
                                        Vec2::splat(14.0),
                                        Sense::hover(),
                                    );
                                    paint_icon(
                                        ui.painter(),
                                        ar,
                                        Icon::AlertTriangle,
                                        p.destructive,
                                    );
                                    ui.label(
                                        RichText::new(format!(
                                            ":{} expected by {}",
                                            conflict.port, conflict.terminal_name
                                        ))
                                        .strong()
                                        .size(11.5)
                                        .color(p.destructive),
                                    );
                                });
                                ui.add_space(2.0);
                                egui::Sides::new().show(
                                    ui,
                                    |ui| {
                                        ui.label(
                                            RichText::new(format!(
                                                "Held by {owner_name} (PID {owner_pid})"
                                            ))
                                            .size(11.0)
                                            .color(p.text_secondary),
                                        );
                                    },
                                    |ui| {
                                        if let Some(ref owner) = conflict.external_listener.owner
                                            && compact_action_button(
                                                ui,
                                                p,
                                                true,
                                                Icon::Trash,
                                                "Kill",
                                                ButtonStyle::Danger,
                                            )
                                            .clicked()
                                        {
                                            actions.push(InspectorAction::RequestKill(
                                                PendingKill {
                                                    owner: owner.clone(),
                                                    port: conflict.port,
                                                    address: conflict
                                                        .external_listener
                                                        .address
                                                        .clone(),
                                                    protected_pids: HashSet::new(),
                                                },
                                            ));
                                        }
                                    },
                                );
                            });
                        ui.add_space(SPACE_1);
                    }
                    ui.add_space(SPACE_1);
                }

                // Managed Section
                ui.label(
                    RichText::new("MANAGED")
                        .size(10.0)
                        .strong()
                        .color(p.text_muted),
                );
                ui.add_space(2.0);
                let scope_all = view.config.managed_ports_scope == "all" || has_query;
                let mut any_managed = false;

                for s in view.sessions {
                    if !scope_all && view.nav.scope(&s.profile_id) != view.nav.selected {
                        continue;
                    }
                    let ws_name = view
                        .config
                        .profiles
                        .iter()
                        .find(|pr| pr.id == s.profile_id)
                        .map(|pr| pr.name.as_str())
                        .unwrap_or("Other");
                    let scope = s.label_scope();
                    let matching: Vec<&Listener> = s
                        .listeners
                        .iter()
                        .filter(|lst| {
                            let label = view.config.get_label(&scope, lst.port);
                            listener_matches_query(
                                lst,
                                label,
                                &s.name,
                                ws_name,
                                view.port_search_query,
                            )
                        })
                        .collect();

                    if matching.is_empty() {
                        continue;
                    }
                    any_managed = true;

                    for lst in matching {
                        let label = view.config.get_label(&scope, lst.port);
                        let probe_key = format!("m:{}:{}", s.id, lst.port);
                        let probe_res = view.probe_results.get(&probe_key);
                        let probe_hist = view.probe_history.get(&probe_key);
                        let res_hist = view.resource_history.get(&s.id);
                        render_listener_card(
                            ui,
                            p,
                            lst,
                            &scope,
                            label,
                            probe_res,
                            probe_hist,
                            res_hist,
                            &probe_key,
                            Some((&s.id, &s.name)),
                            s.protected_pids(),
                            actions,
                        );
                        ui.add_space(SPACE_1);
                    }
                }

                if !any_managed {
                    ui.label(
                        RichText::new("No active listeners in scope")
                            .size(11.5)
                            .color(p.text_disabled),
                    );
                }

                ui.add_space(SPACE_2);

                // External Section
                let filtered_external: Vec<&Listener> = view
                    .external_listeners
                    .iter()
                    .filter(|lst| {
                        let label = view.config.get_label("external", lst.port);
                        if has_query {
                            listener_matches_query(
                                lst,
                                label,
                                "",
                                "external",
                                view.port_search_query,
                            )
                        } else {
                            filter_noise(
                                lst,
                                &view.config.process_denylist,
                                &view.config.process_allowlist,
                            )
                        }
                    })
                    .collect();

                let open_ext = view.config.external_group_open || has_query;
                let acc_time = motion_duration(&view.config.reduced_motion, DURATION_STANDARD);
                let ext_id = egui::Id::new("inspector_ext_acc");
                let ext_open_t = ui.ctx().animate_bool_with_time_and_easing(
                    ext_id.with("open"),
                    open_ext,
                    acc_time,
                    egui::emath::easing::cubic_out,
                );
                let ext_label = format!("External ({})", filtered_external.len());
                let ext_font = egui::FontId::proportional(12.0);
                let ext_galley = ui
                    .fonts(|f| f.layout_no_wrap(ext_label, ext_font, p.text_secondary));
                let ext_sz = Vec2::new(28.0 + ext_galley.size().x + 12.0, 26.0);
                let (ext_rect, ext_resp) = ui.allocate_exact_size(ext_sz, Sense::click());
                if ui.is_rect_visible(ext_rect) {
                    let hov_t = ui.ctx().animate_bool_with_time(
                        ext_resp.id.with("hov"),
                        ext_resp.hovered(),
                        ui.style().animation_time,
                    );
                    let fill = if ext_resp.is_pointer_button_down_on() {
                        p.pressed
                    } else {
                        color_lerp(Color32::TRANSPARENT, p.hover, hov_t)
                    };
                    if fill != Color32::TRANSPARENT {
                        ui.painter()
                            .rect_filled(ext_rect, CornerRadius::same(6), fill);
                    }
                    let fg = color_lerp(p.text_secondary, p.text, hov_t);
                    let chev_r = Rect::from_min_size(
                        Pos2::new(ext_rect.left() + 6.0, ext_rect.center().y - 6.5),
                        Vec2::splat(13.0),
                    );
                    paint_rotating_chevron(ui.painter(), chev_r, ext_open_t, fg);
                    ui.painter().galley(
                        Pos2::new(
                            chev_r.right() + 6.0,
                            ext_rect.center().y - ext_galley.size().y * 0.5,
                        ),
                        ext_galley,
                        fg,
                    );
                }
                if ext_resp
                    .on_hover_cursor(CursorIcon::PointingHand)
                    .clicked()
                {
                    actions.push(InspectorAction::ToggleExternalGroup);
                }

                animated_accordion(ui, ext_id, open_ext, acc_time, |ui| {
                    ui.add_space(2.0);
                    if filtered_external.is_empty() {
                        ui.label(
                            RichText::new("No matching external listeners")
                                .size(11.5)
                                .color(p.text_disabled),
                        );
                    } else {
                        for lst in filtered_external {
                            let scope = "external";
                            let label = view.config.get_label(scope, lst.port);
                            let probe_key = format!("e:{}:{}", lst.address, lst.port);
                            let probe_res = view.probe_results.get(&probe_key);
                            render_listener_card(
                                ui,
                                p,
                                lst,
                                scope,
                                label,
                                probe_res,
                                view.probe_history.get(&probe_key),
                                None,
                                &probe_key,
                                None,
                                HashSet::new(),
                                actions,
                            );
                            ui.add_space(SPACE_1);
                        }
                    }
                });
            });
}

#[expect(clippy::too_many_arguments)]
fn render_listener_card(
    ui: &mut egui::Ui,
    palette: &ThemePalette,
    lst: &Listener,
    scope: &str,
    label: &str,
    probe_res: Option<&ProbeResult>,
    probe_hist: Option<&ProbeHistory>,
    res_hist: Option<&ResourceHistory>,
    probe_key: &str,
    session_ref: Option<(&str, &str)>,
    protected_pids: HashSet<u32>,
    actions: &mut Vec<InspectorAction>,
) {
    let owner_name = lst
        .owner
        .as_ref()
        .map(|o| o.name.as_str())
        .unwrap_or("unknown");
    let is_managed = session_ref.is_some();

    let card_resp = egui::Frame::new()
        .fill(palette.surface)
        .stroke(Stroke::new(1.0_f32, palette.border))
        .corner_radius(7)
        .inner_margin(egui::Margin::symmetric(9, 7))
        .show(ui, |ui| {
            // Line 1: Port pill + label + HTTP badge + icon actions
            let mut l1_left = Vec::new();
            let mut l1_right = Vec::new();
            egui::Sides::new().show(
                ui,
                |ui| {
                    let actions = &mut l1_left;
                    if compact_action_button(
                        ui,
                        palette,
                        true,
                        Icon::ExternalLink,
                        &lst.display(),
                        ButtonStyle::Success,
                    )
                    .on_hover_text(format!("Open http://127.0.0.1:{} in browser", lst.port))
                    .clicked()
                    {
                        actions.push(InspectorAction::OpenUrl(lst.port));
                    }

                    if !label.is_empty() {
                        status_pill(
                            ui,
                            palette.waiting_bg,
                            palette.waiting,
                            palette.waiting_border,
                            Some(Icon::Tag),
                            label,
                        );
                    }

                    if let Some(res) = probe_res {
                        let (bg, fg, border, icon) = match res.state.as_str() {
                            "responding" => (
                                palette.listening_bg,
                                palette.listening,
                                palette.listening_border,
                                Icon::CheckCircle,
                            ),
                            "timeout" => (
                                palette.waiting_bg,
                                palette.waiting,
                                palette.waiting_border,
                                Icon::AlertTriangle,
                            ),
                            _ => (
                                palette.panel,
                                palette.text_muted,
                                palette.divider,
                                Icon::Radio,
                            ),
                        };
                        status_pill(ui, bg, fg, border, Some(icon), &res.label());
                    }
                },
                |ui| {
                    let actions = &mut l1_right;
                    if let Some(ref owner) = lst.owner
                        && danger_icon_button(ui, palette, Icon::Trash, "Terminate process")
                            .clicked()
                    {
                        actions.push(InspectorAction::RequestKill(PendingKill {
                            owner: owner.clone(),
                            port: lst.port,
                            address: lst.address.clone(),
                            protected_pids: protected_pids.clone(),
                        }));
                    }
                    if icon_button(ui, palette, Icon::Tag, "Set custom label").clicked() {
                        actions.push(InspectorAction::EditLabel {
                            scope: scope.to_owned(),
                            port: lst.port,
                            current: label.to_owned(),
                        });
                    }
                    if icon_button(ui, palette, Icon::Activity, "Run HTTP HEAD health probe")
                        .clicked()
                    {
                        let host = if lst.address == "0.0.0.0" {
                            "127.0.0.1".to_owned()
                        } else if lst.address == "::" {
                            "::1".to_owned()
                        } else {
                            lst.address.clone()
                        };
                        actions.push(InspectorAction::ProbePort {
                            key: probe_key.to_owned(),
                            port: lst.port,
                            host,
                        });
                    }
                    if icon_button(
                        ui,
                        palette,
                        Icon::Copy,
                        &format!("Copy http://127.0.0.1:{}", lst.port),
                    )
                    .clicked()
                    {
                        actions.push(InspectorAction::CopyUrl(lst.port));
                    }
                },
            );

            ui.add_space(3.0);

            // Line 2: Process name, clickable PID, bind address, and session jump link
            let mut l2_left = Vec::new();
            let mut l2_right = Vec::new();
            egui::Sides::new().show(
                ui,
                |ui| {
                    let actions = &mut l2_left;
                    ui.label(
                        RichText::new(owner_name)
                            .size(11.0)
                            .color(palette.text_secondary),
                    );
                    if let Some(ref owner) = lst.owner {
                        let pid_resp = ui
                            .add(
                                egui::Label::new(
                                    RichText::new(format!("PID {}", owner.pid))
                                        .monospace()
                                        .size(10.5)
                                        .color(palette.text_muted),
                                )
                                .sense(Sense::click()),
                            )
                            .on_hover_cursor(CursorIcon::PointingHand)
                            .on_hover_text("Click to copy PID");
                        if pid_resp.clicked() {
                            actions.push(InspectorAction::CopyPid(owner.pid));
                        }
                    }
                    ui.label(
                        RichText::new(&lst.address)
                            .monospace()
                            .size(10.5)
                            .color(palette.text_disabled),
                    );
                },
                |ui| {
                    let actions = &mut l2_right;
                    if let Some((sid, sname)) = session_ref {
                        let jump = compact_action_button(
                            ui,
                            palette,
                            true,
                            Icon::Terminal,
                            sname,
                            ButtonStyle::Ghost,
                        )
                        .on_hover_text("Jump to owning workspace & terminal");
                        if jump.clicked() {
                            actions.push(InspectorAction::JumpToSession(sid.to_owned()));
                        }
                    }
                },
            );
            actions.extend(l1_left);
            actions.extend(l1_right);
            actions.extend(l2_left);
            actions.extend(l2_right);

            // Optional Line 3: compact inline telemetry (CPU/RAM + HTTP latency sparkline)
            let has_probe_spark = probe_hist.is_some_and(|h| h.latency_series().len() >= 2);
            let has_res = res_hist.is_some_and(|h| !h.is_empty());
            if has_probe_spark || has_res {
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    if let Some(rh) = res_hist
                        && !rh.is_empty()
                    {
                        let latest = rh.latest();
                        ui.label(
                            RichText::new(format!(
                                "CPU {:.1}% · {:.0} MB",
                                latest.cpu_percent, latest.memory_mb
                            ))
                            .monospace()
                            .size(10.0)
                            .color(palette.text_muted),
                        );
                    }
                    if let Some(ph) = probe_hist {
                        let series = ph.latency_series();
                        if series.len() >= 2 {
                            let (sr, _) =
                                ui.allocate_exact_size(Vec2::new(64.0, 14.0), Sense::hover());
                            paint_sparkline(
                                ui.painter(),
                                sr,
                                &series,
                                palette.listening,
                                palette.listening.gamma_multiply(0.16),
                            );
                        }
                    }
                });
            }
        });

    if is_managed {
        let r = card_resp.response.rect;
        ui.painter().rect_filled(
            Rect::from_min_max(
                Pos2::new(r.left() + 1.0, r.top() + 7.0),
                Pos2::new(r.left() + 3.5, r.bottom() - 7.0),
            ),
            CornerRadius::same(1),
            palette.listening,
        );
    }
}
