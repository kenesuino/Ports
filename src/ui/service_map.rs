//! Interactive 3-Column Service Map (`Workspace -> Terminals -> Ports`) with
//! curved cubic-Bezier connections, live CPU/RAM & HTTP latency sparklines,
//! and click-to-jump / click-to-open interactivity.

use crate::config_store::Config;
use crate::http_probe::{ProbeHistory, ProbeResult};
use crate::icons::{ButtonStyle, Icon, action_button, paint_icon, paint_sparkline, status_pill};
use crate::port_monitor::PortConflict;
use crate::session_manager::{SessionState, TerminalSession};
use crate::telemetry::ResourceHistory;
use crate::theme::{SPACE_2, SPACE_3, ThemePalette, parse_hex_color};
use crate::ui::motion::pulse_alpha;
use crate::ui::{ServiceMapAction, shell_icon};
use crate::workspace_navigation::OTHER;
use eframe::egui::epaint::CubicBezierShape;
use eframe::egui::{
    self, Color32, CornerRadius, CursorIcon, Pos2, Rect, RichText, Sense, Stroke, StrokeKind, Vec2,
};
use std::collections::{HashMap, HashSet};

pub struct ServiceMapView<'a> {
    pub palette: &'a ThemePalette,
    pub config: &'a Config,
    pub workspace_id: &'a str,
    pub workspace_name: &'a str,
    pub git_branch: Option<&'a str>,
    pub visible_sessions: &'a [&'a TerminalSession],
    pub conflicts: &'a [PortConflict],
    pub resource_history: &'a HashMap<String, ResourceHistory>,
    pub probe_results: &'a HashMap<String, ProbeResult>,
    pub probe_history: &'a HashMap<String, ProbeHistory>,
}

struct PortNode {
    port: u16,
    label: String,
    owner_name: String,
    pid: Option<u32>,
    session_idx: usize,
    is_live: bool,
    is_conflict: bool,
    probe_key: Option<String>,
}

pub fn render_service_map(
    ui: &mut egui::Ui,
    view: &ServiceMapView<'_>,
) -> Vec<ServiceMapAction> {
    let mut actions = Vec::new();
    let p = view.palette;
    let pulse = pulse_alpha(ui.ctx(), &view.config.reduced_motion, 2.2);

    let running_count = view
        .visible_sessions
        .iter()
        .filter(|s| !matches!(s.state, SessionState::Exited | SessionState::Failed))
        .count();
    let total_cpu: f32 = view
        .visible_sessions
        .iter()
        .filter_map(|s| view.resource_history.get(&s.id))
        .map(|h| h.latest().cpu_percent)
        .sum();
    let total_mem_mb: f32 = view
        .visible_sessions
        .iter()
        .filter_map(|s| view.resource_history.get(&s.id))
        .map(|h| h.latest().memory_mb)
        .sum();

    let conflict_ports: HashSet<u16> = view.conflicts.iter().map(|c| c.port).collect();

    // Build port nodes mapped to their owning terminal indices
    let mut port_nodes: Vec<PortNode> = Vec::new();
    for (idx, s) in view.visible_sessions.iter().enumerate() {
        let scope = s.label_scope();
        let mut seen = HashSet::new();
        for lst in &s.listeners {
            if seen.insert(lst.port) {
                let lbl = view.config.get_label(&scope, lst.port);
                let global_lbl = if lbl.is_empty() {
                    view.config.get_label("global", lst.port)
                } else {
                    lbl
                };
                port_nodes.push(PortNode {
                    port: lst.port,
                    label: global_lbl.to_owned(),
                    owner_name: lst
                        .owner
                        .as_ref()
                        .map(|o| o.name.clone())
                        .unwrap_or_else(|| "unknown".to_owned()),
                    pid: lst.owner.as_ref().map(|o| o.pid),
                    session_idx: idx,
                    is_live: true,
                    is_conflict: false,
                    probe_key: Some(format!("m:{}:{}", s.id, lst.port)),
                });
            }
        }
        for &exp in &s.expected_ports {
            if seen.insert(exp) {
                let lbl = view.config.get_label(&scope, exp);
                let is_conflict = conflict_ports.contains(&exp);
                port_nodes.push(PortNode {
                    port: exp,
                    label: lbl.to_owned(),
                    owner_name: if is_conflict {
                        "External conflict".to_owned()
                    } else {
                        "Waiting for listener".to_owned()
                    },
                    pid: None,
                    session_idx: idx,
                    is_live: false,
                    is_conflict,
                    probe_key: None,
                });
            }
        }
    }

    let live_port_count = port_nodes.iter().filter(|n| n.is_live).count();

    // 1. Top Telemetry Summary Bar
    egui::Frame::new()
        .fill(p.panel)
        .stroke(Stroke::new(1.0_f32, p.divider))
        .inner_margin(egui::Margin::symmetric(SPACE_3 as i8, SPACE_2 as i8))
        .show(ui, |ui| {
            egui::Sides::new().show(
                ui,
                |ui| {
                    let (ir, _) = ui.allocate_exact_size(Vec2::splat(14.0), Sense::hover());
                    paint_icon(ui.painter(), ir, Icon::Network, p.accent);
                    ui.label(
                        RichText::new("Service Map")
                            .strong()
                            .size(13.0)
                            .color(p.text),
                    );
                    ui.separator();
                    status_pill(
                        ui,
                        p.surface,
                        p.text_secondary,
                        p.border,
                        None,
                        &format!("CPU {:.1}%", total_cpu.min(100.0)),
                    );
                    status_pill(
                        ui,
                        p.surface,
                        p.text_secondary,
                        p.border,
                        None,
                        &format!("RAM {:.0} MB", total_mem_mb),
                    );
                    status_pill(
                        ui,
                        if live_port_count > 0 {
                            p.listening_bg
                        } else {
                            p.surface
                        },
                        if live_port_count > 0 {
                            p.listening
                        } else {
                            p.text_muted
                        },
                        if live_port_count > 0 {
                            p.listening_border
                        } else {
                            p.border
                        },
                        None,
                        &format!("{running_count} running · {live_port_count} live ports"),
                    );
                },
                |ui| {
                    if view.workspace_id != OTHER {
                        if action_button(ui, p, Icon::PlayAll, "Start All", ButtonStyle::Secondary)
                            .clicked()
                        {
                            actions.push(ServiceMapAction::StartAllWorkspace(
                                view.workspace_id.to_owned(),
                            ));
                        }
                        if running_count > 0
                            && action_button(ui, p, Icon::Stop, "Stop All", ButtonStyle::Danger)
                                .clicked()
                        {
                            actions.push(ServiceMapAction::StopAllWorkspace(
                                view.workspace_id.to_owned(),
                            ));
                        }
                    }
                    if action_button(
                        ui,
                        p,
                        Icon::Terminal,
                        "Terminals",
                        ButtonStyle::Primary,
                    )
                    .on_hover_text("Return to terminal canvas (Ctrl+Shift+M)")
                    .clicked()
                    {
                        actions.push(ServiceMapAction::CloseMap);
                    }
                },
            );
        });

    // 2. Scrollable 3-Column Topology Canvas
    egui::ScrollArea::vertical()
        .auto_shrink([false, false])
        .show(ui, |ui| {
            let avail_w = ui.available_width().max(520.0);
            let pad = 20.0_f32;
            let gap = ((avail_w - pad * 2.0) * 0.08).clamp(32.0, 84.0);
            let col_w = ((avail_w - pad * 2.0 - gap * 2.0) / 3.0).clamp(150.0, 290.0);

            ui.add_space(16.0);

            let canvas_top = ui.cursor().top();
            let left_x = ui.min_rect().left() + pad;
            let mid_x = left_x + col_w + gap;
            let right_x = mid_x + col_w + gap;

            // Column headers
            let painter = ui.painter();
            for (x, title) in [
                (left_x, "WORKSPACE"),
                (mid_x, "TERMINALS & TELEMETRY"),
                (right_x, "LOCALHOST PORTS"),
            ] {
                painter.text(
                    Pos2::new(x, canvas_top),
                    egui::Align2::LEFT_TOP,
                    title,
                    egui::FontId::proportional(10.5),
                    p.text_muted,
                );
            }

            let nodes_top = canvas_top + 22.0;

            // Compute terminal card positions
            let term_card_h = 84.0_f32;
            let term_gap = 12.0_f32;
            let mut term_rects: Vec<Rect> = Vec::with_capacity(view.visible_sessions.len());
            for i in 0..view.visible_sessions.len() {
                let y = nodes_top + (i as f32) * (term_card_h + term_gap);
                term_rects.push(Rect::from_min_size(
                    Pos2::new(mid_x, y),
                    Vec2::new(col_w, term_card_h),
                ));
            }

            // Compute port card positions
            let port_card_h = 68.0_f32;
            let port_gap = 10.0_f32;
            let mut port_rects: Vec<Rect> = Vec::with_capacity(port_nodes.len());
            for i in 0..port_nodes.len() {
                let y = nodes_top + (i as f32) * (port_card_h + port_gap);
                port_rects.push(Rect::from_min_size(
                    Pos2::new(right_x, y),
                    Vec2::new(col_w, port_card_h),
                ));
            }

            let stopped_defs_count = if view.visible_sessions.is_empty() {
                view.config
                    .profiles
                    .iter()
                    .find(|pr| pr.id == view.workspace_id)
                    .map(|pr| pr.terminals.len())
                    .unwrap_or(0)
            } else {
                0
            };
            let terms_bottom = term_rects
                .last()
                .map(|r| r.bottom())
                .unwrap_or(nodes_top + 84.0 + (stopped_defs_count as f32) * 36.0 + 16.0);
            let ports_bottom = port_rects
                .last()
                .map(|r| r.bottom())
                .unwrap_or(nodes_top + 110.0);
            let total_h = (terms_bottom.max(ports_bottom) - canvas_top + 32.0).max(260.0);

            // Workspace root card vertically centered relative to terminals
            let ws_h = 108.0_f32;
            let ws_center_y = if let (Some(first), Some(last)) = (term_rects.first(), term_rects.last())
            {
                ((first.top() + last.bottom()) * 0.5).max(nodes_top + ws_h * 0.5)
            } else {
                nodes_top + ws_h * 0.5
            };
            let ws_rect = Rect::from_min_size(
                Pos2::new(left_x, ws_center_y - ws_h * 0.5),
                Vec2::new(col_w, ws_h),
            );

            // Allocate scroll area space for the full graph
            let _ = ui.allocate_exact_size(Vec2::new(avail_w, total_h), Sense::hover());

            // Paint curved cubic-Bezier wires first (underneath cards)
            let wire_painter = ui.painter();
            let ws_anchor = Pos2::new(ws_rect.right(), ws_rect.center().y);
            for (idx, tr) in term_rects.iter().enumerate() {
                let s = view.visible_sessions[idx];
                let alive = !matches!(s.state, SessionState::Exited | SessionState::Failed);
                let wire_color = if !s.listeners.is_empty() {
                    p.listening.gamma_multiply(0.65)
                } else if alive {
                    p.accent.gamma_multiply(0.45)
                } else {
                    p.border
                };
                paint_bezier_wire(
                    wire_painter,
                    ws_anchor,
                    Pos2::new(tr.left(), tr.center().y),
                    wire_color,
                );
            }

            for (pidx, node) in port_nodes.iter().enumerate() {
                if let Some(tr) = term_rects.get(node.session_idx) {
                    let pr = port_rects[pidx];
                    let wire_color = if node.is_conflict {
                        p.destructive.gamma_multiply(0.85)
                    } else if node.is_live {
                        p.listening.gamma_multiply(0.8)
                    } else {
                        p.waiting.gamma_multiply(0.65)
                    };
                    paint_bezier_wire(
                        wire_painter,
                        Pos2::new(tr.right(), tr.center().y),
                        Pos2::new(pr.left(), pr.center().y),
                        wire_color,
                    );
                }
            }

            // Paint Column 1: Workspace Root Card
            paint_workspace_card(ui, p, ws_rect, view, running_count, live_port_count);

            // Paint Column 2: Terminal Nodes
            if view.visible_sessions.is_empty() {
                let empty_rect = Rect::from_min_size(
                    Pos2::new(mid_x, nodes_top),
                    Vec2::new(col_w, 84.0),
                );
                ui.painter()
                    .rect_filled(empty_rect, CornerRadius::same(8), p.surface);
                ui.painter().rect_stroke(
                    empty_rect,
                    CornerRadius::same(8),
                    Stroke::new(1.0_f32, p.border),
                    StrokeKind::Inside,
                );
                let empty_galley = ui.fonts(|f| {
                    f.layout(
                        "No running terminals in this workspace".to_owned(),
                        egui::FontId::proportional(11.5),
                        p.text_muted,
                        (col_w - 24.0).max(60.0),
                    )
                });
                ui.painter().galley(
                    Pos2::new(
                        empty_rect.center().x - empty_galley.size().x * 0.5,
                        empty_rect.center().y - empty_galley.size().y * 0.5,
                    ),
                    empty_galley,
                    p.text_muted,
                );

                // Offer quick-start buttons for stopped definitions in this profile
                if let Some(prof) = view.config.profiles.iter().find(|pr| pr.id == view.workspace_id)
                    && !prof.terminals.is_empty()
                {
                    let mut y = empty_rect.bottom() + 10.0;
                    for def in &prof.terminals {
                        let btn_rect =
                            Rect::from_min_size(Pos2::new(mid_x, y), Vec2::new(col_w, 30.0));
                        let resp = ui
                            .interact(
                                btn_rect,
                                egui::Id::new(("smap_start_def", &def.id)),
                                Sense::click(),
                            )
                            .on_hover_cursor(CursorIcon::PointingHand);
                        let bg = if resp.hovered() { p.hover } else { p.surface };
                        ui.painter()
                            .rect_filled(btn_rect, CornerRadius::same(6), bg);
                        ui.painter().rect_stroke(
                            btn_rect,
                            CornerRadius::same(6),
                            Stroke::new(1.0_f32, p.border),
                            StrokeKind::Inside,
                        );
                        let ir = Rect::from_min_size(
                            Pos2::new(btn_rect.left() + 8.0, btn_rect.center().y - 6.0),
                            Vec2::splat(12.0),
                        );
                        paint_icon(ui.painter(), ir, Icon::Play, p.listening);
                        let btn_clip = ui
                            .painter()
                            .with_clip_rect(btn_rect.shrink2(Vec2::new(8.0, 2.0)));
                        btn_clip.text(
                            Pos2::new(ir.right() + 6.0, btn_rect.center().y),
                            egui::Align2::LEFT_CENTER,
                            format!("Start {}", def.name),
                            egui::FontId::proportional(11.5),
                            p.text,
                        );
                        if resp.clicked() {
                            actions.push(ServiceMapAction::StartDefinition(
                                prof.id.clone(),
                                Box::new(def.clone()),
                                "primary".to_owned(),
                            ));
                        }
                        y += 36.0;
                    }
                }
            } else {
                for (idx, s) in view.visible_sessions.iter().enumerate() {
                    let rect = term_rects[idx];
                    let hist = view.resource_history.get(&s.id);
                    paint_terminal_node(ui, p, rect, s, hist, pulse, &mut actions);
                }
            }

            // Paint Column 3: Port Nodes
            if port_nodes.is_empty() {
                let empty_rect = Rect::from_min_size(
                    Pos2::new(right_x, nodes_top),
                    Vec2::new(col_w, 68.0),
                );
                ui.painter()
                    .rect_filled(empty_rect, CornerRadius::same(8), p.surface);
                ui.painter().rect_stroke(
                    empty_rect,
                    CornerRadius::same(8),
                    Stroke::new(1.0_f32, p.border),
                    StrokeKind::Inside,
                );
                let empty_galley = ui.fonts(|f| {
                    f.layout(
                        "No live or expected ports yet".to_owned(),
                        egui::FontId::proportional(11.5),
                        p.text_muted,
                        (col_w - 24.0).max(60.0),
                    )
                });
                ui.painter().galley(
                    Pos2::new(
                        empty_rect.center().x - empty_galley.size().x * 0.5,
                        empty_rect.center().y - empty_galley.size().y * 0.5,
                    ),
                    empty_galley,
                    p.text_muted,
                );
            } else {
                for (idx, node) in port_nodes.iter().enumerate() {
                    let rect = port_rects[idx];
                    let probe = node
                        .probe_key
                        .as_deref()
                        .and_then(|k| view.probe_results.get(k));
                    let probe_hist = node
                        .probe_key
                        .as_deref()
                        .and_then(|k| view.probe_history.get(k));
                    paint_port_node(ui, p, rect, node, probe, probe_hist, pulse, &mut actions);
                }
            }
        });

    actions
}

fn paint_bezier_wire(painter: &egui::Painter, from: Pos2, to: Pos2, color: Color32) {
    let dx = ((to.x - from.x) * 0.48).max(20.0);
    let c1 = Pos2::new(from.x + dx, from.y);
    let c2 = Pos2::new(to.x - dx, to.y);
    painter.add(CubicBezierShape::from_points_stroke(
        [from, c1, c2, to],
        false,
        Color32::TRANSPARENT,
        Stroke::new(1.6_f32, color),
    ));
    painter.circle_filled(from, 2.5, color);
    painter.circle_filled(to, 2.5, color);
}

fn paint_workspace_card(
    ui: &mut egui::Ui,
    p: &ThemePalette,
    rect: Rect,
    view: &ServiceMapView<'_>,
    running_count: usize,
    live_port_count: usize,
) {
    let painter = ui.painter();
    painter.rect_filled(rect, CornerRadius::same(8), p.surface);
    painter.rect_stroke(
        rect,
        CornerRadius::same(8),
        Stroke::new(1.2_f32, p.accent),
        StrokeKind::Inside,
    );
    let painter = &painter.with_clip_rect(rect.shrink(6.0));

    let icon_r = Rect::from_min_size(
        Pos2::new(rect.left() + 12.0, rect.top() + 14.0),
        Vec2::splat(16.0),
    );
    paint_icon(painter, icon_r, Icon::FolderOpen, p.accent);

    painter.text(
        Pos2::new(icon_r.right() + 8.0, icon_r.center().y),
        egui::Align2::LEFT_CENTER,
        view.workspace_name,
        egui::FontId::proportional(13.5),
        p.text,
    );

    let mut y = icon_r.bottom() + 12.0;
    if let Some(branch) = view.git_branch {
        let br_icon = Rect::from_min_size(Pos2::new(rect.left() + 12.0, y), Vec2::splat(12.0));
        paint_icon(painter, br_icon, Icon::GitBranch, p.accent);
        painter.text(
            Pos2::new(br_icon.right() + 5.0, br_icon.center().y),
            egui::Align2::LEFT_CENTER,
            branch,
            egui::FontId::monospace(11.0),
            p.text_secondary,
        );
        y += 20.0;
    }

    painter.text(
        Pos2::new(rect.left() + 12.0, y + 4.0),
        egui::Align2::LEFT_CENTER,
        format!("{running_count} terminals · {live_port_count} live ports"),
        egui::FontId::proportional(11.0),
        p.text_muted,
    );
}

fn paint_terminal_node(
    ui: &mut egui::Ui,
    p: &ThemePalette,
    rect: Rect,
    s: &TerminalSession,
    hist: Option<&ResourceHistory>,
    pulse: f32,
    actions: &mut Vec<ServiceMapAction>,
) {
    let resp = ui
        .interact(rect, egui::Id::new(("smap_term", &s.id)), Sense::click())
        .on_hover_cursor(CursorIcon::PointingHand)
        .on_hover_text("Click to jump to this terminal");

    let alive = !matches!(s.state, SessionState::Exited | SessionState::Failed);
    let accent = parse_hex_color(&s.accent).unwrap_or(p.accent);
    let bg = if resp.hovered() { p.hover } else { p.surface };
    let border = if resp.hovered() { p.accent } else { p.border };

    let painter = ui.painter();
    painter.rect_filled(rect, CornerRadius::same(8), bg);
    painter.rect_stroke(
        rect,
        CornerRadius::same(8),
        Stroke::new(1.0_f32, border),
        StrokeKind::Inside,
    );

    // Left accent bar
    let bar = Rect::from_min_max(
        Pos2::new(rect.left() + 1.0, rect.top() + 8.0),
        Pos2::new(rect.left() + 4.0, rect.bottom() - 8.0),
    );
    painter.rect_filled(bar, CornerRadius::same(2), accent);
    let painter = &painter.with_clip_rect(rect.shrink(6.0));

    // Header row: shell icon + name + status dot
    let icon_r = Rect::from_min_size(
        Pos2::new(rect.left() + 12.0, rect.top() + 11.0),
        Vec2::splat(14.0),
    );
    paint_icon(painter, icon_r, shell_icon(&s.shell), p.text_secondary);

    painter.text(
        Pos2::new(icon_r.right() + 6.0, icon_r.center().y),
        egui::Align2::LEFT_CENTER,
        &s.name,
        egui::FontId::proportional(12.5),
        p.text,
    );

    let dot_color = if !s.listeners.is_empty() {
        p.listening.gamma_multiply(pulse)
    } else if alive {
        p.accent
    } else if s.watchdog_countdown_secs().is_some() {
        p.waiting.gamma_multiply(pulse)
    } else {
        p.text_disabled
    };
    painter.circle_filled(Pos2::new(rect.right() - 12.0, icon_r.center().y), 3.5, dot_color);

    // Telemetry line + CPU/RAM sparkline
    let sample = hist.map(|h| h.latest()).unwrap_or_default();
    let sub_text = if let Some(secs) = s.watchdog_countdown_secs() {
        format!("Watchdog restarting in {secs}s…")
    } else if s.watchdog_paused {
        "Watchdog paused (crash limit)".to_owned()
    } else if alive {
        format!(
            "CPU {:.1}% · RAM {:.0} MB · {} proc",
            sample.cpu_percent,
            sample.memory_mb,
            s.children.len().max(1)
        )
    } else {
        "Exited".to_owned()
    };
    painter.text(
        Pos2::new(rect.left() + 12.0, rect.top() + 36.0),
        egui::Align2::LEFT_CENTER,
        sub_text,
        egui::FontId::monospace(10.5),
        if s.watchdog_countdown_secs().is_some() {
            p.waiting
        } else {
            p.text_muted
        },
    );

    if let Some(h) = hist
        && !h.is_empty()
    {
        let spark_rect = Rect::from_min_max(
            Pos2::new(rect.left() + 12.0, rect.bottom() - 28.0),
            Pos2::new(rect.right() - 12.0, rect.bottom() - 8.0),
        );
        paint_sparkline(
            painter,
            spark_rect,
            &h.mem_series(),
            accent,
            accent.gamma_multiply(0.14),
        );
        paint_sparkline(
            painter,
            spark_rect,
            &h.cpu_series(),
            p.listening.gamma_multiply(0.85),
            Color32::TRANSPARENT,
        );
    }

    if resp.clicked() {
        actions.push(ServiceMapAction::SelectSession(s.id.clone()));
    }
}

#[allow(clippy::too_many_arguments)]
fn paint_port_node(
    ui: &mut egui::Ui,
    p: &ThemePalette,
    rect: Rect,
    node: &PortNode,
    probe: Option<&ProbeResult>,
    probe_hist: Option<&ProbeHistory>,
    pulse: f32,
    actions: &mut Vec<ServiceMapAction>,
) {
    let resp = ui
        .interact(
            rect,
            egui::Id::new(("smap_port", node.port, node.session_idx)),
            Sense::click(),
        )
        .on_hover_cursor(CursorIcon::PointingHand)
        .on_hover_text(if node.is_live {
            format!("Open http://127.0.0.1:{}", node.port)
        } else if node.is_conflict {
            format!("Port {} is occupied by an external process", node.port)
        } else {
            format!("Waiting for port {} to bind", node.port)
        });

    let (bg, border, fg) = if node.is_conflict {
        (
            if resp.hovered() { p.hover } else { p.destructive_bg },
            p.destructive_border,
            p.destructive,
        )
    } else if node.is_live {
        (
            if resp.hovered() { p.hover } else { p.listening_bg },
            p.listening_border,
            p.listening,
        )
    } else {
        (
            if resp.hovered() { p.hover } else { p.waiting_bg },
            p.waiting_border,
            p.waiting,
        )
    };

    let painter = ui.painter();
    painter.rect_filled(rect, CornerRadius::same(8), bg);
    painter.rect_stroke(
        rect,
        CornerRadius::same(8),
        Stroke::new(1.0_f32, border),
        StrokeKind::Inside,
    );

    let dot_pos = Pos2::new(rect.left() + 12.0, rect.top() + 16.0);
    let painter = &painter.with_clip_rect(rect.shrink(6.0));
    painter.circle_filled(dot_pos, 3.5, fg.gamma_multiply(pulse));

    let title = if node.label.is_empty() {
        format!(":{}", node.port)
    } else {
        format!(":{}  {}", node.port, node.label)
    };
    painter.text(
        Pos2::new(dot_pos.x + 10.0, dot_pos.y),
        egui::Align2::LEFT_CENTER,
        title,
        egui::FontId::monospace(12.0),
        fg,
    );

    if let Some(pr) = probe {
        painter.text(
            Pos2::new(rect.right() - 10.0, dot_pos.y),
            egui::Align2::RIGHT_CENTER,
            pr.label(),
            egui::FontId::monospace(10.0),
            p.text_secondary,
        );
    }

    let detail = match node.pid {
        Some(pid) => format!("{} (PID {pid})", node.owner_name),
        None => node.owner_name.clone(),
    };
    painter.text(
        Pos2::new(rect.left() + 12.0, rect.top() + 34.0),
        egui::Align2::LEFT_CENTER,
        detail,
        egui::FontId::proportional(10.5),
        p.text_muted,
    );

    if let Some(ph) = probe_hist
        && !ph.is_empty()
    {
        let spark_rect = Rect::from_min_max(
            Pos2::new(rect.left() + 12.0, rect.bottom() - 20.0),
            Pos2::new(rect.right() - 12.0, rect.bottom() - 6.0),
        );
        paint_sparkline(
            painter,
            spark_rect,
            &ph.latency_series(),
            fg,
            fg.gamma_multiply(0.15),
        );
    }

    if resp.clicked() && node.is_live {
        actions.push(ServiceMapAction::OpenPort(node.port));
    }
}
