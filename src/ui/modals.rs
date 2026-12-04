//! Modals, guided profile editor, command palette, preferences, confirmations, and toasts.

use crate::app_icon::BrandTextures;
use crate::config_store::{Config, config_path, recover, save};
use crate::icons::{
    ButtonStyle, Icon, action_button, danger_icon_button, enabled_icon_button, icon_button,
    keycap, paint_icon, status_pill,
};
use crate::process_control::kill_windows;
use crate::profiles::{ACCENTS, TerminalProfile, WorkspaceProfile, new_id, parse_expected_ports_csv};
use crate::session_manager::TerminalSession;
use crate::theme::{
    SPACE_1, SPACE_2, SPACE_3, TerminalColorScheme, ThemeMode, ThemePalette, parse_hex_color,
};
use crate::ui::motion::{DURATION_STANDARD, motion_duration};
use crate::ui::{
    PendingKill, PendingReview, PendingStopWorkspace, PendingWorkspaceReview, ProfileDraft,
    REPO_LABEL, REPO_URL, TerminalDraft,
};
use crate::updater::{UpdateRelease, UpdateState};
use eframe::egui::{
    self, Color32, CornerRadius, CursorIcon, FontId, Key, LayerId, Order, Pos2, RichText, Sense,
    Stroke, StrokeKind, Vec2,
};
use std::path::PathBuf;
use std::time::Duration;

pub struct ModalState<'a> {
    pub palette: &'a ThemePalette,
    pub theme_mode: ThemeMode,
    pub terminal_color_scheme: TerminalColorScheme,
    pub available_mono_fonts: &'a [String],
    pub config: &'a mut Config,
    pub sessions: &'a mut Vec<TerminalSession>,
    pub brand_textures: &'a mut BrandTextures,
    pub default_shell: &'static str,

    pub palette_open: &'a mut bool,
    pub palette_just_opened: &'a mut bool,
    pub palette_query: &'a mut String,
    pub shortcuts_open: &'a mut bool,
    pub prefs_open: &'a mut bool,
    pub about_open: &'a mut bool,
    pub update_modal_open: &'a mut bool,
    pub update_state: &'a UpdateState,
    pub manage_profiles_open: &'a mut bool,
    pub profile_draft: &'a mut Option<ProfileDraft>,
    pub editing_label: &'a mut Option<(String, u16, String)>,
    pub pending_kill: &'a mut Option<PendingKill>,
    pub pending_close_session: &'a mut Option<String>,
    pub pending_stop_workspace: &'a mut Option<PendingStopWorkspace>,
    pub pending_review: &'a mut Option<PendingReview>,
    pub pending_workspace_review: &'a mut Option<PendingWorkspaceReview>,
    pub pending_cmd_restart: &'a mut Option<String>,
    pub toast: &'a Option<(String, std::time::Instant)>,
}

pub enum ModalCommand {
    OpenPrefs,
    OpenShortcuts,
    OpenAbout,
    NewProfile,
    SetTheme(ThemeMode),
    SetTerminalColorScheme(TerminalColorScheme),
    SetTerminalFontFamily(String),
    CycleTheme,
    ToggleServiceMap,
    CreateAdhocDefault,
    SplitNewDefault,
    PopOutActive,
    ToggleSidebar,
    ToggleInspector,
    ProbeAllManaged,
    SelectSession(String),
    CloseSessionNow(String),
    StopWorkspaceNow(String),
    LaunchApprovedDef(String, Box<TerminalProfile>, String),
    StartWorkspaceApproved(String),
    LoadWorkspace(String),
    StartWorkspace(String),
    UnpinWorkspace(String),
    OpenUrl(u16),
    OpenRepo,
    CheckForUpdates,
    DownloadUpdate(Box<UpdateRelease>),
    CancelUpdateDownload,
    InstallUpdateNow(PathBuf),
    SkipUpdateVersion(String),
    OpenReleaseUrl(String),
    SetStartup {
        enabled: bool,
        start_in_background: bool,
    },
    HideToTray,
    QuitApp,
    Toast(String),
}

pub fn render_modals(ctx: &egui::Context, state: &mut ModalState<'_>) -> Vec<ModalCommand> {
    let mut cmds = Vec::new();
    let p = state.palette;
    let mut esc_available = ctx.input(|i| i.key_pressed(Key::Escape));

    // Subtle translucent backdrop behind modal dialogs (never behind the instant Command Palette)
    let any_dialog = *state.shortcuts_open
        || *state.prefs_open
        || *state.about_open
        || *state.update_modal_open
        || *state.manage_profiles_open
        || state.profile_draft.is_some()
        || state.editing_label.is_some()
        || state.pending_kill.is_some()
        || state.pending_close_session.is_some()
        || state.pending_stop_workspace.is_some()
        || state.pending_review.is_some()
        || state.pending_workspace_review.is_some()
        || state.pending_cmd_restart.is_some();
    let scrim_t = ctx.animate_bool_with_time_and_easing(
        egui::Id::new("modal_scrim_anim"),
        any_dialog,
        motion_duration(&state.config.reduced_motion, DURATION_STANDARD),
        egui::emath::easing::cubic_out,
    );
    if scrim_t > 0.005 {
        let max_alpha = if p.is_dark { 110.0_f32 } else { 52.0_f32 };
        let alpha = (max_alpha * scrim_t).round().clamp(0.0, 255.0) as u8;
        let scrim = ctx.layer_painter(LayerId::new(
            Order::Background,
            egui::Id::new("ports_modal_scrim"),
        ));
        scrim.rect_filled(
            ctx.screen_rect(),
            0.0,
            Color32::from_rgba_unmultiplied(0, 0, 0, alpha),
        );
    }

    // 1. Command Palette
    if *state.palette_open {
        let mut open = *state.palette_open;
        let mut close_now = false;
        let enter_pressed = ctx.input(|i| i.key_pressed(Key::Enter));
        if esc_available {
            esc_available = false;
            close_now = true;
        }

        if !close_now {
            egui::Window::new("Command Palette")
                .open(&mut open)
                .collapsible(false)
                .resizable(false)
                .default_width(420.0)
                .max_width(420.0)
                .anchor(egui::Align2::CENTER_TOP, egui::vec2(0.0, 64.0))
                .show(ctx, |ui| {
                    ui.set_width(404.0);
                    ui.horizontal(|ui| {
                        let (sr, _) = ui.allocate_exact_size(Vec2::splat(14.0), Sense::hover());
                        paint_icon(ui.painter(), sr, Icon::Command, p.accent);
                        let ed = ui.add(
                            egui::TextEdit::singleline(state.palette_query)
                                .hint_text("Type a command, workspace, terminal, or port...")
                                .desired_width(376.0),
                        );
                        if *state.palette_just_opened {
                            ed.request_focus();
                            *state.palette_just_opened = false;
                        }
                    });
                    ui.separator();

                    let q = state.palette_query.trim().to_lowercase();
                    let mut items: Vec<(Icon, String, &str, ModalCommand)> = vec![
                        (
                            Icon::Terminal,
                            "New terminal".to_owned(),
                            "Ctrl+Shift+T",
                            ModalCommand::CreateAdhocDefault,
                        ),
                        (
                            Icon::Columns,
                            "Split screen with new terminal".to_owned(),
                            "Ctrl+Shift+D",
                            ModalCommand::SplitNewDefault,
                        ),
                        (
                            Icon::PopOut,
                            "Pop out active terminal to new window".to_owned(),
                            "",
                            ModalCommand::PopOutActive,
                        ),
                        (
                            Icon::PanelLeft,
                            "Toggle Workspaces Sidebar".to_owned(),
                            "Ctrl+Shift+B",
                            ModalCommand::ToggleSidebar,
                        ),
                        (
                            Icon::PanelRight,
                            "Toggle Ports Inspector".to_owned(),
                            "Ctrl+Shift+E",
                            ModalCommand::ToggleInspector,
                        ),
                        (
                            Icon::Network,
                            "Toggle Service Map (topology & live telemetry)".to_owned(),
                            "Ctrl+Shift+M",
                            ModalCommand::ToggleServiceMap,
                        ),
                        (
                            if state.theme_mode.is_dark() {
                                Icon::Sun
                            } else {
                                Icon::Moon
                            },
                            format!("Cycle theme (current: {})", state.theme_mode.label()),
                            "",
                            ModalCommand::CycleTheme,
                        ),
                        (
                            Icon::Activity,
                            "Probe all managed ports".to_owned(),
                            "",
                            ModalCommand::ProbeAllManaged,
                        ),
                        (
                            Icon::Settings,
                            "Preferences".to_owned(),
                            "",
                            ModalCommand::OpenPrefs,
                        ),
                        (
                            Icon::Keyboard,
                            "Keyboard shortcuts".to_owned(),
                            "Ctrl+/",
                            ModalCommand::OpenShortcuts,
                        ),
                        (
                            Icon::Plus,
                            "New workspace profile".to_owned(),
                            "",
                            ModalCommand::NewProfile,
                        ),
                        (
                            Icon::Info,
                            "About Ports (version & app details)".to_owned(),
                            "",
                            ModalCommand::OpenAbout,
                        ),
                        (
                            Icon::Download,
                            "Check for updates".to_owned(),
                            "",
                            ModalCommand::CheckForUpdates,
                        ),
                        (
                            Icon::DockIn,
                            "Hide to system tray (run in background)".to_owned(),
                            "",
                            ModalCommand::HideToTray,
                        ),
                        (
                            Icon::Close,
                            "Quit Ports (stop all terminals & exit)".to_owned(),
                            "",
                            ModalCommand::QuitApp,
                        ),
                        (
                            Icon::ExternalLink,
                            format!("Open GitHub repository ({REPO_LABEL})"),
                            "",
                            ModalCommand::OpenRepo,
                        ),
                    ];

                    for prof in &state.config.profiles {
                        items.push((
                            Icon::FolderOpen,
                            format!("Load workspace: {}", prof.name),
                            "",
                            ModalCommand::LoadWorkspace(prof.id.clone()),
                        ));
                        items.push((
                            Icon::PlayAll,
                            format!("Start workspace: {}", prof.name),
                            "",
                            ModalCommand::StartWorkspace(prof.id.clone()),
                        ));
                    }

                    for s in state.sessions.iter() {
                        items.push((
                            Icon::Terminal,
                            format!("Switch to terminal: {}", s.name),
                            "",
                            ModalCommand::SelectSession(s.id.clone()),
                        ));
                        for lst in &s.listeners {
                            items.push((
                                Icon::ExternalLink,
                                format!("Open http://127.0.0.1:{} ({})", lst.port, s.name),
                                "",
                                ModalCommand::OpenUrl(lst.port),
                            ));
                        }
                    }

                    let mut first_triggered = false;
                    egui::ScrollArea::vertical()
                        .max_height(300.0)
                        .auto_shrink([false, true])
                        .show(ui, |ui| {
                            for (icon, label, shortcut, cmd) in items {
                                if !q.is_empty() && !label.to_lowercase().contains(&q) {
                                    continue;
                                }
                                let clicked = ui
                                    .horizontal(|ui| {
                                        let (ir, _) = ui.allocate_exact_size(
                                            Vec2::splat(14.0),
                                            Sense::hover(),
                                        );
                                        paint_icon(ui.painter(), ir, icon, p.text_secondary);
                                        let resp = ui
                                            .add(
                                                egui::Button::new(
                                                    RichText::new(&label).size(12.5).color(p.text),
                                                )
                                                .frame(false),
                                            )
                                            .on_hover_cursor(CursorIcon::PointingHand);
                                        if !shortcut.is_empty() {
                                            ui.with_layout(
                                                egui::Layout::right_to_left(egui::Align::Center),
                                                |ui| {
                                                    ui.label(
                                                        RichText::new(shortcut)
                                                            .monospace()
                                                            .size(11.0)
                                                            .color(p.text_muted),
                                                    );
                                                },
                                            );
                                        }
                                        resp.clicked()
                                    })
                                    .inner;

                                let trigger = clicked || (enter_pressed && !first_triggered);
                                if trigger {
                                    first_triggered = true;
                                    match cmd {
                                        ModalCommand::OpenPrefs => *state.prefs_open = true,
                                        ModalCommand::OpenShortcuts => *state.shortcuts_open = true,
                                        ModalCommand::OpenAbout => *state.about_open = true,
                                        ModalCommand::NewProfile => {
                                            *state.profile_draft = Some(ProfileDraft::new_blank());
                                        }
                                        other => cmds.push(other),
                                    }
                                    close_now = true;
                                    break;
                                }
                            }
                        });
                });
        }
        if !open || close_now {
            *state.palette_open = false;
        }
    }

    // 2. Keyboard Shortcuts Sheet
    if *state.shortcuts_open {
        let mut open = *state.shortcuts_open;
        if esc_available {
            esc_available = false;
            open = false;
        }
        egui::Window::new("Keyboard Shortcuts")
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
            .show(ctx, |ui| {
                egui::Grid::new("shortcuts_grid")
                    .num_columns(2)
                    .spacing([16.0, 8.0])
                    .show(ui, |ui| {
                        for (keys, desc) in [
                            ("Ctrl+Shift+T", "New terminal in selected workspace"),
                            ("Ctrl+Shift+1..4", "Open specific shell from tab dropdown"),
                            ("Ctrl+Shift+D", "Split screen with new terminal"),
                            ("Ctrl+Tab / Ctrl+Shift+Tab", "Next / previous visible terminal"),
                            ("Ctrl+1..9", "Switch to visible terminal by position"),
                            ("Ctrl+W / Middle-click", "Close selected terminal"),
                            ("Ctrl+F", "Search terminal buffer"),
                            ("Ctrl+K", "Open Command Palette"),
                            ("Ctrl+Shift+B", "Toggle workspaces sidebar"),
                            ("Ctrl+Shift+E", "Toggle Ports Inspector"),
                            ("Ctrl+Shift+M", "Toggle Service Map topology"),
                            ("Ctrl+= / Ctrl+-", "Increase / decrease terminal font size"),
                            ("Ctrl+/", "Toggle this shortcut sheet"),
                        ] {
                            keycap(ui, p, keys);
                            ui.label(RichText::new(desc).size(12.5).color(p.text_secondary));
                            ui.end_row();
                        }
                    });
            });
        *state.shortcuts_open = open;
    }

    // 3. Preferences Modal (with Theme Selector cards & opt-in Auto-Probe)
    if *state.prefs_open {
        let mut open = *state.prefs_open;
        if esc_available {
            esc_available = false;
            open = false;
        }
        egui::Window::new("Preferences")
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .default_width(440.0)
            .max_width(440.0)
            .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
            .show(ctx, |ui| {
                if state.config.read_only {
                    ui.colored_label(p.waiting, &state.config.warning);
                    if action_button(
                        ui,
                        p,
                        Icon::CheckCircle,
                        "Back up & unlock config",
                        ButtonStyle::Secondary,
                    )
                    .clicked()
                    {
                        recover(state.config);
                        save(state.config);
                    }
                    ui.separator();
                }

                ui.label(
                    RichText::new("APPEARANCE")
                        .strong()
                        .size(11.0)
                        .color(p.text_muted),
                );
                ui.add_space(SPACE_1);
                ui.horizontal(|ui| {
                    for mode in ThemeMode::ALL {
                        let selected = state.theme_mode == mode;
                        let tp = mode.palette();
                        let (rect, resp) =
                            ui.allocate_exact_size(Vec2::new(128.0, 56.0), Sense::click());
                        if ui.is_rect_visible(rect) {
                            let fill = if selected {
                                p.accent_bg
                            } else if resp.hovered() {
                                p.hover
                            } else {
                                p.surface
                            };
                            let border = if selected {
                                p.accent
                            } else if resp.hovered() {
                                p.text_muted
                            } else {
                                p.border
                            };
                            ui.painter().rect_filled(rect, CornerRadius::same(7), fill);
                            ui.painter().rect_stroke(
                                rect,
                                CornerRadius::same(7),
                                Stroke::new(if selected { 1.5_f32 } else { 1.0_f32 }, border),
                                StrokeKind::Inside,
                            );
                            for (i, swatch) in
                                [tp.canvas, tp.surface, tp.accent, tp.listening]
                                    .into_iter()
                                    .enumerate()
                            {
                                let cx = rect.left() + 16.0 + (i as f32) * 14.0;
                                let cy = rect.top() + 18.0;
                                ui.painter().circle_filled(Pos2::new(cx, cy), 4.5, swatch);
                            }
                            if selected {
                                let check_r = egui::Rect::from_min_size(
                                    Pos2::new(rect.right() - 22.0, rect.top() + 11.0),
                                    Vec2::splat(13.0),
                                );
                                paint_icon(ui.painter(), check_r, Icon::CheckCircle, p.accent);
                            }
                            ui.painter().text(
                                Pos2::new(rect.left() + 11.0, rect.bottom() - 16.0),
                                egui::Align2::LEFT_CENTER,
                                mode.label(),
                                FontId::proportional(12.0),
                                p.text,
                            );
                        }
                        if resp
                            .on_hover_cursor(CursorIcon::PointingHand)
                            .on_hover_text(mode.description())
                            .clicked()
                        {
                            cmds.push(ModalCommand::SetTheme(mode));
                        }
                    }
                });

                ui.add_space(SPACE_2);
                ui.label(
                    RichText::new("TERMINAL COLOR SCHEME")
                        .strong()
                        .size(11.0)
                        .color(p.text_muted),
                );
                ui.add_space(SPACE_1);
                egui::Grid::new("term_scheme_grid")
                    .num_columns(3)
                    .spacing([SPACE_2, SPACE_2])
                    .show(ui, |ui| {
                        for (idx, scheme) in TerminalColorScheme::ALL.into_iter().enumerate() {
                            let selected = state.terminal_color_scheme == scheme;
                            let swatches = scheme.swatches(p);
                            let (rect, resp) =
                                ui.allocate_exact_size(Vec2::new(128.0, 44.0), Sense::click());
                            if ui.is_rect_visible(rect) {
                                let fill = if selected {
                                    p.accent_bg
                                } else if resp.hovered() {
                                    p.hover
                                } else {
                                    p.surface
                                };
                                let border = if selected {
                                    p.accent
                                } else if resp.hovered() {
                                    p.text_muted
                                } else {
                                    p.border
                                };
                                ui.painter().rect_filled(rect, CornerRadius::same(7), fill);
                                ui.painter().rect_stroke(
                                    rect,
                                    CornerRadius::same(7),
                                    Stroke::new(if selected { 1.5_f32 } else { 1.0_f32 }, border),
                                    StrokeKind::Inside,
                                );
                                for (i, sw) in swatches.into_iter().enumerate() {
                                    let cx = rect.left() + 14.0 + (i as f32) * 13.0;
                                    let cy = rect.top() + 14.0;
                                    ui.painter().circle_filled(Pos2::new(cx, cy), 4.0, sw);
                                }
                                if selected {
                                    let check_r = egui::Rect::from_min_size(
                                        Pos2::new(rect.right() - 20.0, rect.top() + 8.0),
                                        Vec2::splat(12.0),
                                    );
                                    paint_icon(ui.painter(), check_r, Icon::CheckCircle, p.accent);
                                }
                                ui.painter().text(
                                    Pos2::new(rect.left() + 10.0, rect.bottom() - 13.0),
                                    egui::Align2::LEFT_CENTER,
                                    scheme.label(),
                                    FontId::proportional(11.5),
                                    p.text,
                                );
                            }
                            if resp.on_hover_cursor(CursorIcon::PointingHand).clicked() {
                                cmds.push(ModalCommand::SetTerminalColorScheme(scheme));
                            }
                            if (idx + 1) % 3 == 0 {
                                ui.end_row();
                            }
                        }
                    });

                ui.add_space(SPACE_2);
                ui.separator();
                ui.label(
                    RichText::new("TERMINAL & INSPECTOR")
                        .strong()
                        .size(11.0)
                        .color(p.text_muted),
                );
                ui.add_space(SPACE_1);

                let mut changed = false;
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new("Terminal font family")
                            .size(12.0)
                            .color(p.text_secondary),
                    );
                    egui::ComboBox::from_id_salt("prefs_mono_font_combo")
                        .selected_text(&state.config.terminal_font_family)
                        .width(180.0)
                        .show_ui(ui, |ui| {
                            for font_name in state.available_mono_fonts {
                                if ui
                                    .selectable_label(
                                        state.config.terminal_font_family == *font_name,
                                        font_name,
                                    )
                                    .clicked()
                                {
                                    cmds.push(ModalCommand::SetTerminalFontFamily(
                                        font_name.clone(),
                                    ));
                                }
                            }
                        });
                });
                ui.add_space(SPACE_1);
                let mut font = state.config.terminal_font_size as i32;
                if ui
                    .add(egui::Slider::new(&mut font, 9..=20).text("Terminal font size"))
                    .changed()
                {
                    state.config.terminal_font_size = font as u16;
                    changed = true;
                }
                let mut sb = state.config.scrollback_lines as i32;
                if ui
                    .add(egui::Slider::new(&mut sb, 100..=100_000).text("Scrollback lines"))
                    .changed()
                {
                    state.config.scrollback_lines = sb as u32;
                    changed = true;
                }
                let mut max_splits = state.config.max_split_panes as i32;
                if ui
                    .add(egui::Slider::new(&mut max_splits, 2..=4).text("Max split-screen panes"))
                    .changed()
                {
                    state.config.max_split_panes = max_splits.clamp(2, 4) as u8;
                    changed = true;
                }
                changed |= ui
                    .checkbox(
                        &mut state.config.ports_inspector_visible,
                        "Show Ports Inspector",
                    )
                    .changed();

                ui.add_space(SPACE_1);
                changed |= ui
                    .checkbox(
                        &mut state.config.auto_probe_managed,
                        "Auto-probe Managed ports (HTTP HEAD health check)",
                    )
                    .changed();
                if state.config.auto_probe_managed {
                    let mut interval = state.config.probe_interval as i32;
                    if ui
                        .add(egui::Slider::new(&mut interval, 2..=60).text("Probe interval (sec)"))
                        .changed()
                    {
                        state.config.probe_interval = interval as u32;
                        changed = true;
                    }
                }
                if changed {
                    save(state.config);
                }

                ui.add_space(SPACE_2);
                ui.separator();
                ui.label(
                    RichText::new("BACKGROUND & STARTUP")
                        .strong()
                        .size(11.0)
                        .color(p.text_muted),
                );
                ui.add_space(SPACE_1);
                if ui
                    .checkbox(
                        &mut state.config.close_to_tray,
                        "Keep running in background (system tray) when closed",
                    )
                    .changed()
                {
                    save(state.config);
                }
                let mut launch_startup = state.config.launch_at_startup;
                if ui
                    .checkbox(&mut launch_startup, "Launch Ports when Windows starts")
                    .changed()
                {
                    cmds.push(ModalCommand::SetStartup {
                        enabled: launch_startup,
                        start_in_background: state.config.start_in_background,
                    });
                }
                if state.config.launch_at_startup {
                    ui.horizontal(|ui| {
                        ui.add_space(18.0);
                        let mut start_bg = state.config.start_in_background;
                        if ui
                            .checkbox(&mut start_bg, "Start hidden in system tray")
                            .changed()
                        {
                            cmds.push(ModalCommand::SetStartup {
                                enabled: true,
                                start_in_background: start_bg,
                            });
                        }
                    });
                }

                ui.add_space(SPACE_2);
                ui.separator();
                ui.label(
                    RichText::new("UPDATES")
                        .strong()
                        .size(11.0)
                        .color(p.text_muted),
                );
                ui.add_space(SPACE_1);
                if ui
                    .checkbox(
                        &mut state.config.auto_check_updates,
                        "Automatically check for updates on startup",
                    )
                    .changed()
                {
                    save(state.config);
                }
                ui.horizontal(|ui| {
                    match state.update_state {
                        UpdateState::Checking { .. } => {
                            ui.label(
                                RichText::new("Checking GitHub Releases…")
                                    .size(11.5)
                                    .color(p.text_muted),
                            );
                        }
                        UpdateState::Available(rel) => {
                            if action_button(
                                ui,
                                p,
                                Icon::Download,
                                &format!("Update to v{}", rel.version),
                                ButtonStyle::Primary,
                            )
                            .clicked()
                            {
                                *state.update_modal_open = true;
                            }
                        }
                        UpdateState::Downloading {
                            downloaded, total, ..
                        } => {
                            let pct = if *total > 0 {
                                (*downloaded as f64 / *total as f64 * 100.0).min(100.0)
                            } else {
                                0.0
                            };
                            if action_button(
                                ui,
                                p,
                                Icon::Download,
                                &format!("Downloading ({pct:.0}%)…"),
                                ButtonStyle::Secondary,
                            )
                            .clicked()
                            {
                                *state.update_modal_open = true;
                            }
                        }
                        UpdateState::ReadyToInstall { release, .. } => {
                            if action_button(
                                ui,
                                p,
                                Icon::Download,
                                &format!("Install v{} & Restart", release.version),
                                ButtonStyle::Success,
                            )
                            .clicked()
                            {
                                *state.update_modal_open = true;
                            }
                        }
                        _ => {
                            if action_button(
                                ui,
                                p,
                                Icon::Download,
                                "Check for Updates",
                                ButtonStyle::Secondary,
                            )
                            .clicked()
                            {
                                cmds.push(ModalCommand::CheckForUpdates);
                            }
                            if matches!(state.update_state, UpdateState::UpToDate { .. }) {
                                ui.label(
                                    RichText::new("Up to date")
                                        .size(11.5)
                                        .color(p.listening),
                                );
                            }
                        }
                    }
                });

                ui.add_space(SPACE_2);
                ui.separator();
                ui.label(
                    RichText::new("ABOUT & REPOSITORY")
                        .strong()
                        .size(11.0)
                        .color(p.text_muted),
                );
                ui.add_space(SPACE_1);
                ui.label(
                    RichText::new(
                        "Workspace-aware Windows terminal & descendant-tracked localhost port manager.",
                    )
                    .size(11.5)
                    .color(p.text_muted),
                );
                ui.add_space(SPACE_1);
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new(format!("Ports v{}", env!("CARGO_PKG_VERSION")))
                            .strong()
                            .size(12.0)
                            .color(p.text),
                    );
                    if action_button(ui, p, Icon::Info, "Details", ButtonStyle::Ghost)
                        .on_hover_text("Open About Ports dialog")
                        .clicked()
                    {
                        *state.about_open = true;
                    }
                    if action_button(ui, p, Icon::ExternalLink, REPO_LABEL, ButtonStyle::Secondary)
                        .on_hover_text(format!("Open {REPO_URL}"))
                        .clicked()
                    {
                        cmds.push(ModalCommand::OpenRepo);
                    }
                    if icon_button(ui, p, Icon::Copy, "Copy repository URL").clicked() {
                        ctx.copy_text(REPO_URL.to_owned());
                        cmds.push(ModalCommand::Toast("Copied repository URL".to_owned()));
                    }
                });
            });
        *state.prefs_open = open;
    }

    // 3b. About Ports Modal (version, stack, config path & repository link)
    if *state.about_open {
        let mut open = *state.about_open;
        if esc_available {
            esc_available = false;
            open = false;
        }
        egui::Window::new("About Ports")
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .default_width(430.0)
            .max_width(430.0)
            .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
            .show(ctx, |ui| {
                ui.set_width(414.0);
                ui.horizontal(|ui| {
                    if let Some(tex) = state.brand_textures.hero_logo(ui.ctx()) {
                        ui.add(
                            egui::Image::new((tex.id(), Vec2::splat(44.0)))
                                .sense(Sense::hover()),
                        );
                    }
                    ui.vertical(|ui| {
                        ui.horizontal(|ui| {
                            ui.label(RichText::new("Ports").strong().size(18.0).color(p.text));
                            status_pill(
                                ui,
                                p.surface,
                                p.text_secondary,
                                p.border,
                                None,
                                &format!("v{}", env!("CARGO_PKG_VERSION")),
                            );
                        });
                        ui.label(
                            RichText::new(
                                "Workspace-aware Windows terminal & localhost port manager",
                            )
                            .size(12.0)
                            .color(p.text_secondary),
                        );
                    });
                });

                ui.add_space(SPACE_2);
                ui.separator();
                ui.add_space(SPACE_1);

                let cfg_path = config_path().to_string_lossy().into_owned();
                egui::Grid::new("about_details_grid")
                    .num_columns(2)
                    .spacing([14.0, 6.0])
                    .show(ui, |ui| {
                        for (k, v) in [
                            ("Version", format!("{} (Rust 2024)", env!("CARGO_PKG_VERSION"))),
                            ("Platform", "Windows 10 / 11 (x64 ConPTY)".to_owned()),
                            ("Engine", "Pure Rust · egui / eframe · vt100 · Win32".to_owned()),
                            ("Config", cfg_path),
                        ] {
                            ui.label(
                                RichText::new(k)
                                    .strong()
                                    .size(11.5)
                                    .color(p.text_muted),
                            );
                            ui.label(
                                RichText::new(v)
                                    .monospace()
                                    .size(11.0)
                                    .color(p.text_secondary),
                            );
                            ui.end_row();
                        }
                    });

                ui.add_space(SPACE_2);
                ui.separator();
                ui.add_space(SPACE_1);

                ui.horizontal(|ui| {
                    if action_button(ui, p, Icon::Download, "Check for Updates", ButtonStyle::Primary)
                        .clicked()
                    {
                        cmds.push(ModalCommand::CheckForUpdates);
                    }
                    if action_button(ui, p, Icon::ExternalLink, "GitHub", ButtonStyle::Secondary)
                        .on_hover_text(format!("Open {REPO_URL}"))
                        .clicked()
                    {
                        cmds.push(ModalCommand::OpenRepo);
                    }
                    if action_button(ui, p, Icon::Copy, "Copy Link", ButtonStyle::Ghost)
                        .clicked()
                    {
                        ctx.copy_text(REPO_URL.to_owned());
                        cmds.push(ModalCommand::Toast("Copied repository URL".to_owned()));
                    }
                });
            });
        *state.about_open = open;
    }

    // 3c. Auto-Update Modal
    if *state.update_modal_open {
        let mut open = *state.update_modal_open;
        let mut close_update_modal = false;
        if esc_available {
            esc_available = false;
            open = false;
        }
        egui::Window::new("Ports Update")
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .default_width(450.0)
            .max_width(450.0)
            .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
            .show(ctx, |ui| {
                ui.set_width(434.0);
                let running_count = state
                    .sessions
                    .iter()
                    .filter(|s| {
                        !matches!(
                            s.state,
                            crate::session_manager::SessionState::Exited
                                | crate::session_manager::SessionState::Failed
                        )
                    })
                    .count();

                match state.update_state {
                    UpdateState::Idle => {
                        ui.label(
                            RichText::new(format!(
                                "Current version: v{}",
                                env!("CARGO_PKG_VERSION")
                            ))
                            .size(12.5)
                            .color(p.text),
                        );
                        ui.add_space(SPACE_2);
                        if action_button(
                            ui,
                            p,
                            Icon::Download,
                            "Check for Updates",
                            ButtonStyle::Primary,
                        )
                        .clicked()
                        {
                            cmds.push(ModalCommand::CheckForUpdates);
                        }
                    }
                    UpdateState::Checking { .. } => {
                        ui.horizontal(|ui| {
                            ui.spinner();
                            ui.label(
                                RichText::new("Checking GitHub Releases for a newer version…")
                                    .size(12.5)
                                    .color(p.text_secondary),
                            );
                        });
                    }
                    UpdateState::UpToDate { .. } => {
                        ui.horizontal(|ui| {
                            let (ir, _) = ui.allocate_exact_size(Vec2::splat(16.0), Sense::hover());
                            paint_icon(ui.painter(), ir, Icon::CheckCircle, p.listening);
                            ui.label(
                                RichText::new(format!(
                                    "Ports v{} is up to date.",
                                    env!("CARGO_PKG_VERSION")
                                ))
                                .strong()
                                .size(13.0)
                                .color(p.text),
                            );
                        });
                        ui.add_space(SPACE_2);
                        if action_button(
                            ui,
                            p,
                            Icon::Download,
                            "Check Again",
                            ButtonStyle::Secondary,
                        )
                        .clicked()
                        {
                            cmds.push(ModalCommand::CheckForUpdates);
                        }
                    }
                    UpdateState::Available(release) => {
                        render_release_header(ui, p, release);
                        render_release_notes(ui, p, &release.release_notes);
                        if running_count > 0 {
                            ui.add_space(SPACE_1);
                            ui.label(
                                RichText::new(format!(
                                    "Note: Installing will close {running_count} active terminal session(s) and restart Ports."
                                ))
                                .size(11.5)
                                .color(p.waiting),
                            );
                        }
                        ui.add_space(SPACE_2);
                        ui.horizontal(|ui| {
                            if action_button(
                                ui,
                                p,
                                Icon::Download,
                                "Download & Install",
                                ButtonStyle::Primary,
                            )
                            .clicked()
                            {
                                cmds.push(ModalCommand::DownloadUpdate(Box::new(release.clone())));
                            }
                            if action_button(
                                ui,
                                p,
                                Icon::ExternalLink,
                                "Release Notes",
                                ButtonStyle::Secondary,
                            )
                            .clicked()
                            {
                                cmds.push(ModalCommand::OpenReleaseUrl(release.html_url.clone()));
                            }
                            if action_button(
                                ui,
                                p,
                                Icon::Close,
                                "Skip Version",
                                ButtonStyle::Ghost,
                            )
                            .clicked()
                            {
                                cmds.push(ModalCommand::SkipUpdateVersion(release.version.clone()));
                                close_update_modal = true;
                            }
                        });
                    }
                    UpdateState::Downloading {
                        release,
                        downloaded,
                        total,
                    } => {
                        render_release_header(ui, p, release);
                        ui.add_space(SPACE_1);
                        let frac = if *total > 0 {
                            (*downloaded as f32 / *total as f32).clamp(0.0, 1.0)
                        } else {
                            0.0
                        };
                        ui.add(
                            egui::ProgressBar::new(frac)
                                .show_percentage()
                                .animate(true),
                        );
                        ui.add_space(SPACE_1);
                        let dl_mb = *downloaded as f64 / (1024.0 * 1024.0);
                        let tot_mb = *total as f64 / (1024.0 * 1024.0);
                        let size_text = if *total > 0 {
                            format!("Downloading {} ({dl_mb:.2} / {tot_mb:.2} MB)…", release.installer_name)
                        } else {
                            format!("Downloading {} ({dl_mb:.2} MB)…", release.installer_name)
                        };
                        ui.label(RichText::new(size_text).size(11.5).color(p.text_muted));
                        ui.add_space(SPACE_2);
                        if action_button(ui, p, Icon::Close, "Cancel", ButtonStyle::Secondary)
                            .clicked()
                        {
                            cmds.push(ModalCommand::CancelUpdateDownload);
                        }
                    }
                    UpdateState::ReadyToInstall {
                        release,
                        installer_path,
                    } => {
                        render_release_header(ui, p, release);
                        ui.add_space(SPACE_1);
                        ui.horizontal(|ui| {
                            let (ir, _) = ui.allocate_exact_size(Vec2::splat(16.0), Sense::hover());
                            paint_icon(ui.painter(), ir, Icon::CheckCircle, p.listening);
                            ui.label(
                                RichText::new("Installer downloaded and verified.")
                                    .strong()
                                    .size(12.5)
                                    .color(p.text),
                            );
                        });
                        if running_count > 0 {
                            ui.add_space(SPACE_1);
                            ui.label(
                                RichText::new(format!(
                                    "Restarting will close {running_count} active terminal session(s)."
                                ))
                                .size(11.5)
                                .color(p.waiting),
                            );
                        }
                        ui.add_space(SPACE_2);
                        ui.horizontal(|ui| {
                            if action_button(
                                ui,
                                p,
                                Icon::Download,
                                "Install & Restart Now",
                                ButtonStyle::Success,
                            )
                            .clicked()
                            {
                                cmds.push(ModalCommand::InstallUpdateNow(installer_path.clone()));
                            }
                            if action_button(ui, p, Icon::Close, "Later", ButtonStyle::Ghost)
                                .clicked()
                            {
                                close_update_modal = true;
                            }
                        });
                    }
                    UpdateState::Error { message, .. } => {
                        ui.label(
                            RichText::new(format!("Update check failed: {message}"))
                                .size(12.0)
                                .color(p.destructive),
                        );
                        ui.add_space(SPACE_2);
                        ui.horizontal(|ui| {
                            if action_button(
                                ui,
                                p,
                                Icon::Download,
                                "Retry",
                                ButtonStyle::Primary,
                            )
                            .clicked()
                            {
                                cmds.push(ModalCommand::CheckForUpdates);
                            }
                            if action_button(
                                ui,
                                p,
                                Icon::ExternalLink,
                                "Open Releases Page",
                                ButtonStyle::Secondary,
                            )
                            .clicked()
                            {
                                cmds.push(ModalCommand::OpenReleaseUrl(format!(
                                    "{REPO_URL}/releases"
                                )));
                            }
                        });
                    }
                }
            });
        *state.update_modal_open = open && !close_update_modal;
    }

    // 4. Saved Workspace Profiles Manager
    if *state.manage_profiles_open {
        let mut open = *state.manage_profiles_open;
        if esc_available && state.profile_draft.is_none() {
            esc_available = false;
            open = false;
        }
        egui::Window::new("Saved Workspace Profiles")
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .default_width(440.0)
            .max_width(440.0)
            .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
            .show(ctx, |ui| {
                let mut delete_id = None;
                if state.config.profiles.is_empty() {
                    ui.label(
                        RichText::new("No saved workspace profiles yet.")
                            .size(12.0)
                            .color(p.text_muted),
                    );
                } else {
                    egui::ScrollArea::vertical()
                        .max_height(280.0)
                        .show(ui, |ui| {
                            for prof in state.config.profiles.clone() {
                                egui::Frame::new()
                                    .fill(p.surface)
                                    .stroke(Stroke::new(1.0_f32, p.border))
                                    .corner_radius(6)
                                    .inner_margin(7.0)
                                    .show(ui, |ui| {
                                        ui.horizontal(|ui| {
                                            ui.label(
                                                RichText::new(&prof.name)
                                                    .strong()
                                                    .size(13.0)
                                                    .color(p.text),
                                            );
                                            ui.label(
                                                RichText::new(format!(
                                                    "{} terminals",
                                                    prof.terminals.len()
                                                ))
                                                .size(11.0)
                                                .color(p.text_muted),
                                            );
                                            ui.with_layout(
                                                egui::Layout::right_to_left(egui::Align::Center),
                                                |ui| {
                                                    if danger_icon_button(
                                                        ui,
                                                        p,
                                                        Icon::Trash,
                                                        "Delete profile",
                                                    )
                                                    .clicked()
                                                    {
                                                        delete_id = Some(prof.id.clone());
                                                    }
                                                    if icon_button(
                                                        ui,
                                                        p,
                                                        Icon::Edit,
                                                        "Edit profile",
                                                    )
                                                    .clicked()
                                                    {
                                                        *state.profile_draft =
                                                            Some(ProfileDraft::from_profile(&prof));
                                                    }
                                                    if icon_button(
                                                        ui,
                                                        p,
                                                        Icon::PlayAll,
                                                        "Load & start all terminals",
                                                    )
                                                    .clicked()
                                                    {
                                                        cmds.push(ModalCommand::StartWorkspace(
                                                            prof.id.clone(),
                                                        ));
                                                    }
                                                    if icon_button(
                                                        ui,
                                                        p,
                                                        Icon::FolderOpen,
                                                        "Pin to sidebar",
                                                    )
                                                    .clicked()
                                                    {
                                                        cmds.push(ModalCommand::LoadWorkspace(
                                                            prof.id.clone(),
                                                        ));
                                                    }
                                                },
                                            );
                                        });
                                    });
                                ui.add_space(SPACE_1);
                            }
                        });
                }
                if let Some(did) = delete_id {
                    state.config.profiles.retain(|pr| pr.id != did);
                    cmds.push(ModalCommand::UnpinWorkspace(did));
                }
                ui.separator();
                if action_button(
                    ui,
                    p,
                    Icon::Plus,
                    "New Workspace Profile",
                    ButtonStyle::Primary,
                )
                .clicked()
                {
                    *state.profile_draft = Some(ProfileDraft::new_blank());
                }
            });
        *state.manage_profiles_open = open;
    }

    // 5. Guided Profile Editor (fixed width prevents egui TextEdit available_width auto-expansion)
    if let Some(mut draft) = state.profile_draft.take() {
        let mut keep = !esc_available;
        if esc_available {
            esc_available = false;
        }
        let mut do_save = false;
        let title = if draft.editing_id.is_some() {
            "Edit Workspace Profile"
        } else {
            "New Workspace Profile"
        };

        egui::Window::new(title)
            .collapsible(false)
            .resizable(false)
            .default_width(540.0)
            .max_width(540.0)
            .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
            .show(ctx, |ui| {
                ui.set_width(524.0);
                ui.horizontal(|ui| {
                    ui.label(RichText::new("Workspace Name:").strong().color(p.text));
                    ui.add(
                        egui::TextEdit::singleline(&mut draft.name)
                            .hint_text("e.g. Fullstack App")
                            .desired_width(330.0),
                    );
                    status_pill(
                        ui,
                        p.surface,
                        p.text_secondary,
                        p.border,
                        None,
                        &format!("{} term", draft.terminals.len()),
                    );
                });
                if draft.name.trim().is_empty() {
                    ui.label(
                        RichText::new("Workspace name is required.")
                            .size(11.0)
                            .color(p.destructive),
                    );
                }

                ui.separator();

                let mut remove_idx: Option<usize> = None;
                let mut duplicate_idx: Option<usize> = None;
                let mut swap_indices: Option<(usize, usize)> = None;
                let term_len = draft.terminals.len();

                egui::ScrollArea::vertical()
                    .max_height(390.0)
                    .auto_shrink([false, true])
                    .show(ui, |ui| {
                        for (i, t) in draft.terminals.iter_mut().enumerate() {
                            ui.push_id(&t.profile.id, |ui| {
                                egui::Frame::new()
                                    .fill(p.surface)
                                    .stroke(Stroke::new(1.0_f32, p.border))
                                    .corner_radius(7)
                                    .inner_margin(8.0)
                                    .show(ui, |ui| {
                                        ui.set_width(488.0);
                                        // Top row: #index, name, shell, move/dup/delete
                                        ui.horizontal(|ui| {
                                            ui.label(
                                                RichText::new(format!("#{}", i + 1))
                                                    .monospace()
                                                    .strong()
                                                    .color(p.text_muted),
                                            );
                                            ui.add(
                                                egui::TextEdit::singleline(&mut t.profile.name)
                                                    .hint_text("Terminal name")
                                                    .desired_width(150.0),
                                            );
                                            egui::ComboBox::from_id_salt(format!(
                                                "shell-{}",
                                                t.profile.id
                                            ))
                                            .selected_text(&t.profile.shell)
                                            .width(96.0)
                                            .show_ui(ui, |ui| {
                                                for sh in ["pwsh", "powershell", "cmd", "wsl"] {
                                                    ui.selectable_value(
                                                        &mut t.profile.shell,
                                                        sh.to_owned(),
                                                        sh,
                                                    );
                                                }
                                            });
                                            ui.with_layout(
                                                egui::Layout::right_to_left(egui::Align::Center),
                                                |ui| {
                                                    if term_len > 1
                                                        && danger_icon_button(
                                                            ui,
                                                            p,
                                                            Icon::Trash,
                                                            "Remove terminal",
                                                        )
                                                        .clicked()
                                                    {
                                                        remove_idx = Some(i);
                                                    }
                                                    if term_len < 32
                                                        && icon_button(
                                                            ui,
                                                            p,
                                                            Icon::Copy,
                                                            "Duplicate terminal",
                                                        )
                                                        .clicked()
                                                    {
                                                        duplicate_idx = Some(i);
                                                    }
                                                    if enabled_icon_button(
                                                        ui,
                                                        p,
                                                        i + 1 < term_len,
                                                        Icon::ArrowDown,
                                                        "Move down",
                                                    )
                                                    .clicked()
                                                    {
                                                        swap_indices = Some((i, i + 1));
                                                    }
                                                    if enabled_icon_button(
                                                        ui,
                                                        p,
                                                        i > 0,
                                                        Icon::ArrowUp,
                                                        "Move up",
                                                    )
                                                    .clicked()
                                                    {
                                                        swap_indices = Some((i - 1, i));
                                                    }
                                                },
                                            );
                                        });

                                        // Accent swatches
                                        ui.horizontal(|ui| {
                                            ui.add_sized(
                                                [92.0, 18.0],
                                                egui::Label::new(
                                                    RichText::new("Accent:")
                                                        .size(11.0)
                                                        .color(p.text_muted),
                                                ),
                                            );
                                            for hex in ACCENTS {
                                                let col =
                                                    parse_hex_color(hex).unwrap_or(p.accent);
                                                let is_sel =
                                                    t.profile.accent.eq_ignore_ascii_case(hex);
                                                let (sr, sresp) = ui.allocate_exact_size(
                                                    Vec2::splat(16.0),
                                                    Sense::click(),
                                                );
                                                ui.painter().circle_filled(sr.center(), 6.0, col);
                                                if is_sel {
                                                    ui.painter().circle_stroke(
                                                        sr.center(),
                                                        7.5,
                                                        Stroke::new(1.5_f32, p.text),
                                                    );
                                                }
                                                if sresp
                                                    .on_hover_cursor(CursorIcon::PointingHand)
                                                    .on_hover_text(hex)
                                                    .clicked()
                                                {
                                                    t.profile.accent = hex.to_owned();
                                                }
                                            }
                                        });

                                        // Progressive disclosure: WSL Distro only when shell == "wsl"
                                        if t.profile.shell == "wsl" {
                                            ui.horizontal(|ui| {
                                                ui.add_sized(
                                                    [92.0, 20.0],
                                                    egui::Label::new(
                                                        RichText::new("Distro:")
                                                            .size(11.5)
                                                            .color(p.text_secondary),
                                                    ),
                                                );
                                                ui.add(
                                                    egui::TextEdit::singleline(
                                                        &mut t.profile.distro,
                                                    )
                                                    .hint_text(
                                                        "Default distro (optional, e.g. Ubuntu)",
                                                    )
                                                    .desired_width(372.0),
                                                );
                                            });
                                        }

                                        // CWD with native folder picker
                                        ui.horizontal(|ui| {
                                            ui.add_sized(
                                                [92.0, 20.0],
                                                egui::Label::new(
                                                    RichText::new("Folder:")
                                                        .size(11.5)
                                                        .color(p.text_secondary),
                                                ),
                                            );
                                            ui.add(
                                                egui::TextEdit::singleline(&mut t.profile.cwd)
                                                    .hint_text("Working directory (optional)")
                                                    .desired_width(284.0),
                                            );
                                            if action_button(
                                                ui,
                                                p,
                                                Icon::Folder,
                                                "Browse",
                                                ButtonStyle::Secondary,
                                            )
                                            .clicked()
                                            {
                                                let mut dlg = rfd::FileDialog::new();
                                                if !t.profile.cwd.is_empty() {
                                                    dlg = dlg.set_directory(&t.profile.cwd);
                                                }
                                                if let Some(folder) = dlg.pick_folder() {
                                                    t.profile.cwd =
                                                        folder.to_string_lossy().into_owned();
                                                }
                                            }
                                        });

                                        // Expected Ports CSV with inline validation
                                        ui.horizontal(|ui| {
                                            ui.add_sized(
                                                [92.0, 20.0],
                                                egui::Label::new(
                                                    RichText::new("Expected Ports:")
                                                        .size(11.5)
                                                        .color(p.text_secondary),
                                                ),
                                            );
                                            let resp = ui.add(
                                                egui::TextEdit::singleline(
                                                    &mut t.expected_ports_text,
                                                )
                                                .hint_text("e.g. 3000, 5173 (optional)")
                                                .desired_width(372.0),
                                            );
                                            if resp.changed() {
                                                match parse_expected_ports_csv(
                                                    &t.expected_ports_text,
                                                ) {
                                                    Ok(ports) => {
                                                        t.profile.expected_ports = ports;
                                                        t.ports_error = None;
                                                    }
                                                    Err(err) => t.ports_error = Some(err),
                                                }
                                            }
                                        });
                                        if let Some(ref err) = t.ports_error {
                                            ui.label(
                                                RichText::new(err)
                                                    .size(11.0)
                                                    .color(p.destructive),
                                            );
                                        }
                                        ui.horizontal(|ui| {
                                            ui.add_space(96.0);
                                            ui.checkbox(
                                                &mut t.profile.auto_restart,
                                                "Auto-restart on crash (Watchdog with safe backoff)",
                                            );
                                        });

                                        ui.horizontal(|ui| {
                                            ui.add_sized(
                                                [92.0, 20.0],
                                                egui::Label::new(
                                                    RichText::new("Startup:")
                                                        .size(11.5)
                                                        .color(p.text_secondary),
                                                ),
                                            );
                                            ui.add(
                                                egui::TextEdit::singleline(
                                                    &mut t.profile.startup_cmd,
                                                )
                                                .hint_text(
                                                    "Command run after prompt is ready (optional)",
                                                )
                                                .desired_width(372.0),
                                            );
                                        });
                                        ui.horizontal(|ui| {
                                            ui.add_sized(
                                                [92.0, 20.0],
                                                egui::Label::new(
                                                    RichText::new("Restart:")
                                                        .size(11.5)
                                                        .color(p.text_secondary),
                                                ),
                                            );
                                            ui.add(
                                                egui::TextEdit::singleline(
                                                    &mut t.profile.restart_cmd,
                                                )
                                                .hint_text(
                                                    "Explicit command for Restart button (optional)",
                                                )
                                                .desired_width(372.0),
                                            );
                                        });
                                    });
                            });
                            ui.add_space(SPACE_1);
                        }
                    });

                if let Some((a, b)) = swap_indices {
                    draft.terminals.swap(a, b);
                }
                if let Some(idx) = duplicate_idx
                    && draft.terminals.len() < 32
                {
                    let mut cloned = draft.terminals[idx].profile.clone();
                    cloned.id = new_id();
                    cloned.name = format!("{} Copy", cloned.name);
                    draft
                        .terminals
                        .insert(idx + 1, TerminalDraft::from_terminal(cloned));
                }
                if let Some(idx) = remove_idx
                    && draft.terminals.len() > 1
                {
                    draft.terminals.remove(idx);
                }

                ui.separator();
                let all_ports_valid = draft.terminals.iter().all(|t| t.ports_error.is_none());
                let all_names_valid = !draft.name.trim().is_empty()
                    && draft.terminals.iter().all(|t| !t.profile.name.trim().is_empty());
                let can_save = all_ports_valid && all_names_valid;

                ui.horizontal(|ui| {
                    if action_button(ui, p, Icon::Plus, "Add Terminal", ButtonStyle::Secondary)
                        .clicked()
                        && draft.terminals.len() < 32
                    {
                        draft.terminals.push(TerminalDraft::from_terminal(
                            TerminalProfile {
                                name: format!("Terminal {}", draft.terminals.len() + 1),
                                shell: state.default_shell.to_owned(),
                                ..Default::default()
                            },
                        ));
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if action_button(ui, p, Icon::Close, "Cancel", ButtonStyle::Secondary)
                            .clicked()
                        {
                            keep = false;
                        }
                        if can_save
                            && action_button(
                                ui,
                                p,
                                Icon::CheckCircle,
                                "Save Profile",
                                ButtonStyle::Primary,
                            )
                            .clicked()
                        {
                            do_save = true;
                            keep = false;
                        }
                    });
                });
            });

        if do_save {
            let terminals: Vec<TerminalProfile> = draft
                .terminals
                .into_iter()
                .map(|mut d| {
                    d.profile.name = d.profile.name.trim().to_owned();
                    d.profile
                })
                .collect();
            let mut profile = WorkspaceProfile {
                id: draft.editing_id.clone().unwrap_or_else(new_id),
                name: draft.name.trim().to_owned(),
                terminals,
                revision: 1,
                reviewed_fingerprint: String::new(),
            };
            profile.approve();
            if let Some(existing) = state
                .config
                .profiles
                .iter_mut()
                .find(|pr| pr.id == profile.id)
            {
                profile.revision = existing.revision + 1;
                *existing = profile.clone();
            } else {
                state.config.profiles.push(profile.clone());
            }
            cmds.push(ModalCommand::LoadWorkspace(profile.id));
        } else if keep {
            *state.profile_draft = Some(draft);
        }
    }

    // 6. Port Label Editor
    if let Some((scope, port, mut text)) = state.editing_label.take() {
        let mut keep = !esc_available;
        if esc_available {
            esc_available = false;
        }
        egui::Window::new(format!("Label for :{port}"))
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
            .show(ctx, |ui| {
                let ed = ui.add(
                    egui::TextEdit::singleline(&mut text)
                        .hint_text("e.g. Auth API, Vite Dev")
                        .desired_width(240.0),
                );
                let enter = ed.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
                ui.add_space(SPACE_1);
                ui.horizontal(|ui| {
                    if enter
                        || action_button(ui, p, Icon::CheckCircle, "Save", ButtonStyle::Primary)
                            .clicked()
                    {
                        state.config.set_label(&scope, port, &text);
                        save(state.config);
                        keep = false;
                    }
                    if action_button(ui, p, Icon::Close, "Cancel", ButtonStyle::Secondary)
                        .clicked()
                    {
                        keep = false;
                    }
                });
            });
        if keep {
            *state.editing_label = Some((scope, port, text));
        }
    }

    // 7. Terminate Process Confirmation
    if let Some(pk) = state.pending_kill.clone() {
        if esc_available {
            esc_available = false;
            *state.pending_kill = None;
        } else {
            egui::Window::new("Terminate Process")
                .collapsible(false)
                .resizable(false)
                .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
                .show(ctx, |ui| {
                    ui.horizontal(|ui| {
                        let (ar, _) = ui.allocate_exact_size(Vec2::splat(16.0), Sense::hover());
                        paint_icon(ui.painter(), ar, Icon::AlertTriangle, p.destructive);
                        ui.label(
                            RichText::new(format!(
                                "Terminate {} (PID {}) listening on {}:{}?",
                                pk.owner.name, pk.owner.pid, pk.address, pk.port
                            ))
                            .color(p.text),
                        );
                    });
                    ui.add_space(SPACE_2);
                    ui.horizontal(|ui| {
                        if action_button(ui, p, Icon::Trash, "Terminate", ButtonStyle::Danger)
                            .clicked()
                        {
                            let res = kill_windows(
                                &pk.owner,
                                3000,
                                Some(pk.port),
                                Some(&pk.address),
                                &pk.protected_pids,
                            );
                            cmds.push(ModalCommand::Toast(res.message));
                            *state.pending_kill = None;
                        }
                        if action_button(ui, p, Icon::Close, "Cancel", ButtonStyle::Secondary)
                            .clicked()
                        {
                            *state.pending_kill = None;
                        }
                    });
                });
        }
    }

    // 8. Close Single Running Terminal Confirmation
    if let Some(sid) = state.pending_close_session.clone() {
        if esc_available {
            esc_available = false;
            *state.pending_close_session = None;
        } else {
            egui::Window::new("Close Running Terminal")
                .collapsible(false)
                .resizable(false)
                .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
                .show(ctx, |ui| {
                    ui.horizontal(|ui| {
                        let (ar, _) = ui.allocate_exact_size(Vec2::splat(16.0), Sense::hover());
                        paint_icon(ui.painter(), ar, Icon::AlertTriangle, p.destructive);
                        ui.label("Terminate this running terminal session and its child processes?");
                    });
                    ui.add_space(SPACE_2);
                    ui.horizontal(|ui| {
                        if action_button(ui, p, Icon::Stop, "Close Terminal", ButtonStyle::Danger)
                            .clicked()
                        {
                            cmds.push(ModalCommand::CloseSessionNow(sid));
                            *state.pending_close_session = None;
                        }
                        if action_button(ui, p, Icon::Close, "Cancel", ButtonStyle::Secondary)
                            .clicked()
                        {
                            *state.pending_close_session = None;
                        }
                    });
                });
        }
    }

    // 9. Batch Stop All Workspace Confirmation
    if let Some(sw) = state.pending_stop_workspace.clone() {
        if esc_available {
            esc_available = false;
            *state.pending_stop_workspace = None;
        } else {
            egui::Window::new("Stop Workspace Terminals")
                .collapsible(false)
                .resizable(false)
                .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
                .show(ctx, |ui| {
                    ui.horizontal(|ui| {
                        let (ar, _) = ui.allocate_exact_size(Vec2::splat(16.0), Sense::hover());
                        paint_icon(ui.painter(), ar, Icon::AlertTriangle, p.destructive);
                        ui.label(format!(
                            "Stop all {} running terminal(s) and child processes in \"{}\"?",
                            sw.running_count, sw.profile_name
                        ));
                    });
                    ui.add_space(SPACE_2);
                    ui.horizontal(|ui| {
                        if action_button(ui, p, Icon::Stop, "Stop All", ButtonStyle::Danger)
                            .clicked()
                        {
                            cmds.push(ModalCommand::StopWorkspaceNow(sw.profile_id));
                            *state.pending_stop_workspace = None;
                        }
                        if action_button(ui, p, Icon::Close, "Cancel", ButtonStyle::Secondary)
                            .clicked()
                        {
                            *state.pending_stop_workspace = None;
                        }
                    });
                });
        }
    }

    // 10. Single Terminal Command Review
    if let Some(rev) = state.pending_review.clone() {
        if esc_available {
            esc_available = false;
            *state.pending_review = None;
        } else {
            egui::Window::new("Review Terminal Commands")
                .collapsible(false)
                .resizable(false)
                .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
                .show(ctx, |ui| {
                    ui.label(format!(
                        "Review commands before launching {} ({}):",
                        rev.definition.name, rev.definition.shell
                    ));
                    ui.label(
                        RichText::new(format!("CWD: {}", rev.definition.cwd))
                            .monospace()
                            .size(11.5),
                    );
                    ui.label(
                        RichText::new(format!("Startup: {}", rev.definition.startup_cmd))
                            .monospace()
                            .size(11.5),
                    );
                    ui.label(
                        RichText::new(format!("Restart: {}", rev.definition.restart_cmd))
                            .monospace()
                            .size(11.5),
                    );
                    ui.add_space(SPACE_2);
                    ui.horizontal(|ui| {
                        if action_button(
                            ui,
                            p,
                            Icon::CheckCircle,
                            "Approve & Start",
                            ButtonStyle::Success,
                        )
                        .clicked()
                        {
                            if let Some(prof) = state
                                .config
                                .profiles
                                .iter_mut()
                                .find(|pr| pr.id == rev.profile_id)
                            {
                                prof.approve();
                            }
                            save(state.config);
                            cmds.push(ModalCommand::LaunchApprovedDef(
                                rev.profile_id,
                                Box::new(rev.definition),
                                rev.instance_id,
                            ));
                            *state.pending_review = None;
                        }
                        if action_button(ui, p, Icon::Close, "Cancel", ButtonStyle::Secondary)
                            .clicked()
                        {
                            *state.pending_review = None;
                        }
                    });
                });
        }
    }

    // 11. Batch Workspace Command Review
    if let Some(wrev) = state.pending_workspace_review.clone() {
        if esc_available {
            esc_available = false;
            *state.pending_workspace_review = None;
        } else {
            egui::Window::new("Review Workspace Commands")
                .collapsible(false)
                .resizable(false)
                .default_width(460.0)
                .max_width(460.0)
                .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
                .show(ctx, |ui| {
                    ui.label(format!(
                        "Workspace \"{}\" has unreviewed commands. Approve before starting all:",
                        wrev.profile_name
                    ));
                    ui.add_space(SPACE_1);
                    egui::ScrollArea::vertical()
                        .max_height(240.0)
                        .show(ui, |ui| {
                            for def in &wrev.definitions {
                                if def.startup_cmd.is_empty() && def.restart_cmd.is_empty() {
                                    continue;
                                }
                                egui::Frame::new()
                                    .fill(p.surface)
                                    .stroke(Stroke::new(1.0_f32, p.border))
                                    .corner_radius(6)
                                    .inner_margin(6.0)
                                    .show(ui, |ui| {
                                        ui.label(
                                            RichText::new(format!("{} ({})", def.name, def.shell))
                                                .strong(),
                                        );
                                        if !def.cwd.is_empty() {
                                            ui.label(
                                                RichText::new(format!("CWD: {}", def.cwd))
                                                    .monospace()
                                                    .size(11.0)
                                                    .color(p.text_muted),
                                            );
                                        }
                                        if !def.startup_cmd.is_empty() {
                                            ui.label(
                                                RichText::new(format!(
                                                    "Startup: {}",
                                                    def.startup_cmd
                                                ))
                                                .monospace()
                                                .size(11.0),
                                            );
                                        }
                                        if !def.restart_cmd.is_empty() {
                                            ui.label(
                                                RichText::new(format!(
                                                    "Restart: {}",
                                                    def.restart_cmd
                                                ))
                                                .monospace()
                                                .size(11.0),
                                            );
                                        }
                                    });
                                ui.add_space(SPACE_1);
                            }
                        });
                    ui.add_space(SPACE_2);
                    ui.horizontal(|ui| {
                        if action_button(
                            ui,
                            p,
                            Icon::CheckCircle,
                            "Approve & Start All",
                            ButtonStyle::Success,
                        )
                        .clicked()
                        {
                            if let Some(prof) = state
                                .config
                                .profiles
                                .iter_mut()
                                .find(|pr| pr.id == wrev.profile_id)
                            {
                                prof.approve();
                            }
                            save(state.config);
                            cmds.push(ModalCommand::StartWorkspaceApproved(wrev.profile_id));
                            *state.pending_workspace_review = None;
                        }
                        if action_button(ui, p, Icon::Close, "Cancel", ButtonStyle::Secondary)
                            .clicked()
                        {
                            *state.pending_workspace_review = None;
                        }
                    });
                });
        }
    }

    // 12. CMD Restart Confirmation
    if let Some(sid) = state.pending_cmd_restart.clone() {
        if esc_available {
            let _ = esc_available;
            *state.pending_cmd_restart = None;
        } else {
            egui::Window::new("Confirm CMD Restart")
                .collapsible(false)
                .resizable(false)
                .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
                .show(ctx, |ui| {
                    ui.label("CMD has no reliable prompt hook. Confirm the prompt is idle/ready before running the restart command.");
                    ui.add_space(SPACE_2);
                    ui.horizontal(|ui| {
                        if action_button(ui, p, Icon::Restart, "Run Restart", ButtonStyle::Primary)
                            .clicked()
                        {
                            if let Some(s) = state.sessions.iter_mut().find(|x| x.id == sid) {
                                s.restart(true);
                            }
                            *state.pending_cmd_restart = None;
                        }
                        if action_button(ui, p, Icon::Close, "Cancel", ButtonStyle::Secondary)
                            .clicked()
                        {
                            *state.pending_cmd_restart = None;
                        }
                    });
                });
        }
    }

    // 13. Toast Notification (smooth entrance & symmetric exit above bottom status bar)
    if let Some((ref msg, since)) = *state.toast {
        let elapsed = since.elapsed().as_secs_f32();
        let reduced = state.config.reduced_motion == "on";
        let alpha = if reduced {
            1.0
        } else {
            let enter_t = egui::emath::easing::cubic_out((elapsed / 0.18).clamp(0.0, 1.0));
            let exit_t = egui::emath::easing::cubic_out(((4.0 - elapsed) / 0.22).clamp(0.0, 1.0));
            if elapsed < 0.20 || elapsed >= 3.74 {
                ctx.request_repaint();
            } else {
                ctx.request_repaint_after(Duration::from_secs_f32((3.74 - elapsed).max(0.05)));
            }
            enter_t.min(exit_t)
        };
        let y_offset = if reduced { 0.0 } else { (1.0 - alpha) * 8.0 };

        if alpha > 0.005 {
            egui::Area::new(egui::Id::new("ports_toast"))
                .anchor(egui::Align2::RIGHT_BOTTOM, egui::vec2(-16.0, -40.0 + y_offset))
                .show(ctx, |ui| {
                    ui.multiply_opacity(alpha);
                    egui::Frame::new()
                        .fill(p.surface)
                        .stroke(Stroke::new(1.0_f32, p.listening_border))
                        .corner_radius(7)
                        .inner_margin(egui::Margin::symmetric(SPACE_3 as i8, SPACE_2 as i8))
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                let (ir, _) =
                                    ui.allocate_exact_size(Vec2::splat(14.0), Sense::hover());
                                paint_icon(ui.painter(), ir, Icon::CheckCircle, p.listening);
                                ui.label(RichText::new(msg).size(12.0).color(p.text));
                            });
                        });
                });
        }
    }

    cmds
}

fn render_release_header(ui: &mut egui::Ui, p: &ThemePalette, release: &UpdateRelease) {
    ui.horizontal(|ui| {
        ui.label(
            RichText::new(format!("Ports v{} available", release.version))
                .strong()
                .size(14.0)
                .color(p.text),
        );
        status_pill(
            ui,
            p.surface,
            p.text_muted,
            p.border,
            None,
            &format!("current v{}", env!("CARGO_PKG_VERSION")),
        );
    });
}

fn render_release_notes(ui: &mut egui::Ui, p: &ThemePalette, notes: &str) {
    ui.add_space(SPACE_1);
    let body = if notes.trim().is_empty() {
        "No release notes provided for this release."
    } else {
        notes.trim()
    };
    egui::Frame::new()
        .fill(p.surface)
        .stroke(Stroke::new(1.0_f32, p.border))
        .corner_radius(6)
        .inner_margin(8.0)
        .show(ui, |ui| {
            egui::ScrollArea::vertical()
                .max_height(180.0)
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.label(RichText::new(body).size(11.5).color(p.text_secondary));
                });
        });
}
