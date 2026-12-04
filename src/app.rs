//! Main egui desktop application coordinator for `ports-rust`.

use crate::app_icon::{BrandTextures, window_icon};
use crate::config_store::{Config, load, save};
use crate::http_probe::{ProbeHistory, ProbePool, ProbeResult};
use crate::icons::{
    ButtonStyle, Icon, PortChipState, action_button, danger_icon_button, enabled_action_button,
    icon_button, paint_icon, port_chip, status_pill,
};
use crate::native::{
    apply_window_chrome_for_frame, hide_hwnd, hwnd_from_handle, show_and_focus_hwnd,
};
use crate::port_monitor::{
    ExpectedPortSpec, Listener, PortConflict, collect_windows_listeners,
    detect_expected_port_conflicts, map_ports,
};
use crate::profiles::{TerminalProfile, new_id};
use crate::pty_session::available_shells;
use crate::session_manager::{SessionState, TerminalSession};
use crate::startup::{is_startup_enabled, set_startup_enabled};
use crate::telemetry::{CpuSampler, ResourceHistory, ResourceSample, read_git_branch};
use crate::terminal_widget::render_terminal;
use crate::theme::{
    SPACE_1, TerminalColorScheme, ThemeMode, apply_theme, available_mono_fonts, install_fonts,
    palette_with_terminal_scheme,
};
use crate::tray::{TrayController, TrayEvent};
use crate::ui::empty_state::render_empty_state;
use crate::ui::header::{HeaderView, render_header_and_tabs};
use crate::ui::inspector::{InspectorView, render_inspector};
use crate::ui::modals::{ModalCommand, ModalState, render_modals};
use crate::ui::motion::{DURATION_FAST, animated_accordion, motion_duration};
use crate::ui::service_map::{ServiceMapView, render_service_map};
use crate::ui::sidebar::{SidebarView, render_sidebar};
use crate::ui::status_bar::{StatusBarView, render_status_bar};
use crate::ui::title_bar::{TitleBarAction, TitleBarView, handle_borderless_resize, render_title_bar};
use crate::ui::{
    EmptyStateAction, HeaderAction, InspectorAction, PendingKill, PendingReview,
    PendingStopWorkspace, PendingWorkspaceReview, ProfileDraft, REPO_URL, ServiceMapAction,
    SidebarAction, StatusBarAction,
};
use crate::updater::{UpdateManager, UpdateState, launch_installer};
use crate::workspace_navigation::{NavSession, OTHER, WorkspaceNavigation};
use eframe::egui::{self, CornerRadius, CursorIcon, Key, Pos2, Rect, RichText, Sense, Stroke, StrokeKind, Vec2};
use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

struct SnapshotRequest {
    sessions: Vec<SessionPollInput>,
    workspace_cwds: Vec<(String, String)>,
}

struct SessionPollInput {
    id: String,
    pty_pid: Option<u32>,
    descendant_pids: HashSet<u32>,
}

struct SnapshotUpdate {
    attributed: HashMap<String, Vec<Listener>>,
    external: Vec<Listener>,
    resources: HashMap<String, ResourceSample>,
    git_branches: HashMap<String, Option<String>>,
}

struct ProbeMsg {
    key: String,
    result: ProbeResult,
}

pub struct PortsApp {
    egui_ctx: egui::Context,
    config: Config,
    nav: WorkspaceNavigation,
    theme_mode: ThemeMode,
    terminal_color_scheme: TerminalColorScheme,
    available_mono_fonts: Vec<String>,
    last_applied_chrome_state: Option<(bool, bool, (u8, u8, u8))>,
    brand_textures: BrandTextures,
    window_icon: Option<Arc<egui::IconData>>,

    sessions: Vec<TerminalSession>,
    split_pane_ids: Vec<String>,
    popped_out_ids: HashSet<String>,
    external_listeners: Vec<Listener>,
    cached_conflicts: Vec<PortConflict>,
    known_managed_ports: HashSet<(String, u16)>,
    probe_results: HashMap<String, ProbeResult>,
    probe_history: HashMap<String, ProbeHistory>,
    resource_history: HashMap<String, ResourceHistory>,
    git_branches: HashMap<String, Option<String>>,
    service_map_open: bool,
    probe_rx: Receiver<ProbeMsg>,
    probe_pool: ProbePool,

    // UI state
    selected_load_profile_idx: usize,
    port_search_query: String,
    search_open: bool,
    search_just_opened: bool,
    search_needle: String,
    focus_terminal_next_frame: bool,
    terminal_has_focus: bool,
    palette_open: bool,
    palette_just_opened: bool,
    palette_query: String,
    shortcuts_open: bool,
    prefs_open: bool,
    about_open: bool,
    update_modal_open: bool,
    manage_profiles_open: bool,
    profile_draft: Option<ProfileDraft>,
    editing_label: Option<(String, u16, String)>,
    pending_kill: Option<PendingKill>,
    pending_close_session: Option<String>,
    pending_stop_workspace: Option<PendingStopWorkspace>,
    pending_review: Option<PendingReview>,
    pending_workspace_review: Option<PendingWorkspaceReview>,
    pending_cmd_restart: Option<String>,
    toast: Option<(String, Instant)>,

    // Background polling
    poll_req_tx: Sender<SnapshotRequest>,
    poll_res_rx: Receiver<SnapshotUpdate>,
    poll_stop: Arc<AtomicBool>,
    poll_thread: Option<JoinHandle<()>>,
    last_poll_sent: Option<Instant>,
    last_auto_probe: Instant,
    last_age_tick: Instant,
    available_shells_cache: Vec<(&'static str, std::path::PathBuf)>,

    // Background / tray & auto-update state
    tray: Option<TrayController>,
    tray_rx: Receiver<TrayEvent>,
    main_hwnd: Option<isize>,
    window_visible: bool,
    force_quit: bool,
    tray_balloon_shown: bool,
    updater: UpdateManager,
    update_state: UpdateState,
    startup_update_check_due: Option<Instant>,
    last_update_check: Option<Instant>,
}

impl PortsApp {
    pub fn new(cc: &eframe::CreationContext<'_>, start_hidden: bool) -> Self {
        let mut config = load();
        install_fonts(&cc.egui_ctx, &config.terminal_font_family);
        // Sync persisted startup flag with actual Windows HKCU Run registry state
        let actual_startup = is_startup_enabled();
        if config.launch_at_startup != actual_startup {
            config.launch_at_startup = actual_startup;
        }
        let theme_mode = ThemeMode::from_str_lossy(&config.theme_mode);
        let terminal_color_scheme =
            TerminalColorScheme::from_str_lossy(&config.terminal_color_scheme);
        let available_mono_fonts = available_mono_fonts();
        apply_theme(&cc.egui_ctx, theme_mode);

        let (tray_tx, tray_rx) = mpsc::channel::<TrayEvent>();
        let tray = TrayController::start(cc.egui_ctx.clone(), tray_tx, !start_hidden);
        let main_hwnd = hwnd_from_handle(cc);
        if let (Some(t), Some(hwnd)) = (&tray, main_hwnd) {
            t.set_main_hwnd(hwnd);
        }
        let updater = UpdateManager::new(cc.egui_ctx.clone());
        let startup_update_check_due = if config.auto_check_updates {
            Some(Instant::now() + Duration::from_secs(5))
        } else {
            None
        };

        let loaded = config
            .loaded_workspace_ids
            .clone()
            .unwrap_or_else(|| config.profiles.iter().map(|p| p.id.clone()).collect());
        if config.loaded_workspace_ids.is_none() {
            config.loaded_workspace_ids = Some(loaded.clone());
            save(&mut config);
        }
        let nav = WorkspaceNavigation::new(loaded, &config.selected_workspace_id);

        let (probe_tx, probe_rx) = mpsc::channel::<ProbeMsg>();
        let ctx_probe = cc.egui_ctx.clone();
        let probe_pool = ProbePool::new(move |key, result| {
            let _ = probe_tx.send(ProbeMsg { key, result });
            ctx_probe.request_repaint();
        });

        let (poll_req_tx, poll_req_rx) = mpsc::channel::<SnapshotRequest>();
        let (poll_res_tx, poll_res_rx) = mpsc::channel::<SnapshotUpdate>();
        let poll_stop = Arc::new(AtomicBool::new(false));
        let stop_flag = Arc::clone(&poll_stop);
        let ctx_poll = cc.egui_ctx.clone();
        let poll_thread = thread::Builder::new()
            .name("ports-poll-bg".to_owned())
            .spawn(move || {
                let mut cpu_sampler = CpuSampler::new();
                while !stop_flag.load(Ordering::Relaxed) {
                    match poll_req_rx.recv_timeout(Duration::from_millis(300)) {
                        Ok(mut req) => {
                            while let Ok(newer) = poll_req_rx.try_recv() {
                                req = newer;
                            }
                            let windows = collect_windows_listeners();
                            let mut members = HashMap::new();
                            let mut roots = HashMap::new();
                            let mut resources = HashMap::new();
                            let mut all_active_pids = HashSet::new();

                            for s in &req.sessions {
                                let mut pids = s.descendant_pids.clone();
                                if let Some(pid) = s.pty_pid {
                                    roots.insert(s.id.clone(), pid);
                                    pids.insert(pid);
                                }
                                all_active_pids.extend(&pids);
                                resources.insert(s.id.clone(), cpu_sampler.sample_group(&pids));
                                members.insert(s.id.clone(), s.descendant_pids.clone());
                            }
                            cpu_sampler.retain_pids(&all_active_pids);

                            let mut git_branches = HashMap::new();
                            for (ws_id, cwd) in &req.workspace_cwds {
                                if !cwd.is_empty() {
                                    git_branches.insert(
                                        ws_id.clone(),
                                        read_git_branch(std::path::Path::new(cwd)),
                                    );
                                }
                            }

                            let (attributed, external) =
                                map_ports(&members, &windows, Some(&roots));
                            let _ = poll_res_tx.send(SnapshotUpdate {
                                attributed,
                                external,
                                resources,
                                git_branches,
                            });
                            ctx_poll.request_repaint();
                        }
                        Err(mpsc::RecvTimeoutError::Timeout) => {}
                        Err(mpsc::RecvTimeoutError::Disconnected) => break,
                    }
                }
            })
            .ok();

        let toast = if !config.warning.is_empty() {
            Some((config.warning.clone(), Instant::now()))
        } else {
            None
        };

        Self {
            egui_ctx: cc.egui_ctx.clone(),
            config,
            nav,
            theme_mode,
            terminal_color_scheme,
            available_mono_fonts,
            last_applied_chrome_state: None,
            brand_textures: BrandTextures::default(),
            window_icon: window_icon().map(Arc::new),
            sessions: Vec::new(),
            split_pane_ids: Vec::new(),
            popped_out_ids: HashSet::new(),
            external_listeners: Vec::new(),
            cached_conflicts: Vec::new(),
            known_managed_ports: HashSet::new(),
            probe_results: HashMap::new(),
            probe_history: HashMap::new(),
            resource_history: HashMap::new(),
            git_branches: HashMap::new(),
            service_map_open: false,
            probe_rx,
            probe_pool,
            selected_load_profile_idx: 0,
            port_search_query: String::new(),
            search_open: false,
            search_just_opened: false,
            search_needle: String::new(),
            focus_terminal_next_frame: false,
            terminal_has_focus: false,
            palette_open: false,
            palette_just_opened: false,
            palette_query: String::new(),
            shortcuts_open: false,
            prefs_open: false,
            about_open: false,
            update_modal_open: false,
            manage_profiles_open: false,
            profile_draft: None,
            editing_label: None,
            pending_kill: None,
            pending_close_session: None,
            pending_stop_workspace: None,
            pending_review: None,
            pending_workspace_review: None,
            pending_cmd_restart: None,
            toast,
            poll_req_tx,
            poll_res_rx,
            poll_stop,
            poll_thread,
            last_poll_sent: None,
            last_auto_probe: Instant::now(),
            last_age_tick: Instant::now(),
            available_shells_cache: available_shells(),
            tray,
            tray_rx,
            main_hwnd,
            window_visible: !start_hidden,
            force_quit: false,
            tray_balloon_shown: false,
            updater,
            update_state: UpdateState::Idle,
            startup_update_check_due,
            last_update_check: None,
        }
    }

    fn set_toast(&mut self, msg: impl Into<String>) {
        self.toast = Some((msg.into(), Instant::now()));
    }

    fn set_theme_mode(&mut self, ctx: &egui::Context, mode: ThemeMode) {
        self.theme_mode = mode;
        self.config.theme_mode = mode.as_str().to_owned();
        apply_theme(ctx, mode);
        save(&mut self.config);
        self.set_toast(format!("Theme: {}", mode.label()));
    }

    fn nav_sessions(&self) -> Vec<NavSession> {
        self.sessions
            .iter()
            .map(|s| NavSession {
                id: s.id.clone(),
                profile_id: s.profile_id.clone(),
                definition_id: s.definition_id.clone(),
                instance_id: s.instance_id.clone(),
                state: s.state.as_str().to_owned(),
            })
            .collect()
    }

    fn active_session_id(&self) -> Option<String> {
        let nav_list = self.nav_sessions();
        self.nav.active(&nav_list).map(|s| s.id.clone())
    }

    fn selected_workspace_name(&self) -> &str {
        self.config
            .profiles
            .iter()
            .find(|p| p.id == self.nav.selected)
            .map(|p| p.name.as_str())
            .unwrap_or("Other terminals")
    }

    fn select_session(&mut self, id: &str) {
        let nav_list = self.nav_sessions();
        if let Some(s) = nav_list.iter().find(|s| s.id == id) {
            let scope = self.nav.scope(&s.profile_id);
            self.nav.select(&scope);
            self.nav.remember(Some(s));
            self.sync_nav_to_config();
            self.focus_terminal_next_frame = true;
        }
    }

    fn sync_nav_to_config(&mut self) {
        self.config.loaded_workspace_ids = Some(self.nav.loaded.clone());
        self.config.selected_workspace_id = self.nav.selected.clone();
        save(&mut self.config);
    }

    fn load_workspace(&mut self, profile_id: &str) {
        self.nav.load(profile_id);
        if !self
            .config
            .expanded_workspace_ids
            .iter()
            .any(|id| id == profile_id)
        {
            self.config
                .expanded_workspace_ids
                .push(profile_id.to_owned());
        }
        self.sync_nav_to_config();
        self.recompute_conflicts();
    }

    fn create_adhoc_session(&mut self, shell: &str) -> String {
        let profile_id = if self.nav.selected == OTHER {
            String::new()
        } else {
            self.nav.selected.clone()
        };
        let count = self.sessions.len() + 1;
        let mut session = TerminalSession::new(
            format!("Terminal {count}"),
            shell,
            "",
            "",
            "",
            self.config.scrollback_lines as usize,
        );
        session.profile_id = profile_id;
        let wake_ctx = self.egui_ctx.clone();
        session.set_wakeup(move || wake_ctx.request_repaint());
        session.start(120, 30);
        let id = session.id.clone();
        self.sessions.push(session);
        self.select_session(&id);
        id
    }

    fn max_split_panes(&self) -> usize {
        usize::from(self.config.max_split_panes.clamp(2, 4))
    }

    fn prune_split_and_popouts(&mut self) {
        let live_ids: HashSet<&str> = self.sessions.iter().map(|s| s.id.as_str()).collect();
        self.popped_out_ids
            .retain(|id| live_ids.contains(id.as_str()));
        self.split_pane_ids
            .retain(|id| live_ids.contains(id.as_str()) && !self.popped_out_ids.contains(id));
        let max_panes = self.max_split_panes();
        if self.split_pane_ids.len() > max_panes {
            self.split_pane_ids.truncate(max_panes);
        }
        if self.split_pane_ids.len() <= 1 {
            self.split_pane_ids.clear();
        }
    }

    fn split_with_new_default(&mut self) {
        self.prune_split_and_popouts();
        let max_panes = self.max_split_panes();
        if self.split_pane_ids.is_empty()
            && let Some(active) = self.active_session_id()
            && !self.popped_out_ids.contains(&active)
        {
            self.split_pane_ids.push(active);
        }
        if self.split_pane_ids.len() >= max_panes {
            self.set_toast(format!(
                "Maximum split limit ({max_panes} panes) reached — adjust in Preferences"
            ));
            return;
        }
        let new_sid = self.create_adhoc_session(self.default_shell());
        if !self.split_pane_ids.contains(&new_sid) {
            self.split_pane_ids.push(new_sid);
        }
    }

    fn toggle_split_session(&mut self, session_id: &str) {
        self.prune_split_and_popouts();
        self.popped_out_ids.remove(session_id);
        if let Some(pos) = self.split_pane_ids.iter().position(|id| id == session_id) {
            self.split_pane_ids.remove(pos);
            if self.split_pane_ids.len() <= 1 {
                self.split_pane_ids.clear();
            }
            return;
        }
        let max_panes = self.max_split_panes();
        if self.split_pane_ids.is_empty()
            && let Some(active) = self.active_session_id()
            && active != session_id
            && !self.popped_out_ids.contains(&active)
        {
            self.split_pane_ids.push(active);
        }
        if self.split_pane_ids.len() >= max_panes {
            self.set_toast(format!(
                "Maximum split limit ({max_panes} panes) reached — adjust in Preferences"
            ));
            return;
        }
        self.split_pane_ids.push(session_id.to_owned());
        self.select_session(session_id);
    }

    fn pop_out_or_dock_session(&mut self, session_id: &str) {
        if self.popped_out_ids.remove(session_id) {
            self.select_session(session_id);
            self.set_toast("Docked terminal back to main window");
        } else {
            self.split_pane_ids.retain(|id| id != session_id);
            if self.split_pane_ids.len() <= 1 {
                self.split_pane_ids.clear();
            }
            self.popped_out_ids.insert(session_id.to_owned());
            self.set_toast("Opened terminal in separate window");
        }
    }

    fn launch_definition(
        &mut self,
        profile_id: &str,
        def: &TerminalProfile,
        instance_id: &str,
        force_approved: bool,
    ) {
        if let Some(existing) = self.sessions.iter().find(|s| {
            s.profile_id == profile_id
                && s.definition_id == def.id
                && s.instance_id == instance_id
                && !matches!(s.state, SessionState::Exited | SessionState::Failed)
        }) {
            let id = existing.id.clone();
            self.select_session(&id);
            return;
        }

        if !force_approved
            && (!def.startup_cmd.is_empty() || !def.restart_cmd.is_empty())
            && self
                .config
                .profiles
                .iter()
                .find(|p| p.id == profile_id)
                .is_some_and(|p| p.needs_review())
        {
            self.pending_review = Some(PendingReview {
                profile_id: profile_id.to_owned(),
                definition: def.clone(),
                instance_id: instance_id.to_owned(),
            });
            return;
        }

        self.sessions.retain(|s| {
            !(s.profile_id == profile_id
                && s.definition_id == def.id
                && s.instance_id == instance_id)
        });

        let mut session = TerminalSession::new(
            def.name.clone(),
            def.shell.clone(),
            def.cwd.clone(),
            def.startup_cmd.clone(),
            def.distro.clone(),
            self.config.scrollback_lines as usize,
        );
        session.definition_id = def.id.clone();
        session.profile_id = profile_id.to_owned();
        session.instance_id = if instance_id.is_empty() {
            new_id()
        } else {
            instance_id.to_owned()
        };
        session.restart_cmd = def.restart_cmd.clone();
        session.accent = def.accent.clone();
        session.expected_ports = def.expected_ports.clone();
        session.auto_restart = def.auto_restart;
        let wake_ctx = self.egui_ctx.clone();
        session.set_wakeup(move || wake_ctx.request_repaint());
        session.start(120, 30);
        let id = session.id.clone();
        self.sessions.push(session);
        self.select_session(&id);
    }

    fn start_workspace_all(&mut self, profile_id: &str, force_approved: bool) {
        let Some(profile) = self
            .config
            .profiles
            .iter()
            .find(|p| p.id == profile_id)
            .cloned()
        else {
            return;
        };

        self.load_workspace(profile_id);

        if !force_approved
            && profile.needs_review()
            && profile
                .terminals
                .iter()
                .any(|t| !t.startup_cmd.is_empty() || !t.restart_cmd.is_empty())
        {
            self.pending_workspace_review = Some(PendingWorkspaceReview {
                profile_id: profile.id,
                profile_name: profile.name,
                definitions: profile.terminals,
            });
            return;
        }

        // Reuse existing active instance if one exists, otherwise generate one shared instance ID.
        let instance_id = self
            .sessions
            .iter()
            .find(|s| s.profile_id == profile_id && !s.instance_id.is_empty())
            .map(|s| s.instance_id.clone())
            .unwrap_or_else(new_id);

        let mut started = 0usize;
        for def in &profile.terminals {
            let already_live = self.sessions.iter().any(|s| {
                s.profile_id == profile_id
                    && s.definition_id == def.id
                    && s.instance_id == instance_id
                    && !matches!(s.state, SessionState::Exited | SessionState::Failed)
            });
            if !already_live {
                self.launch_definition(profile_id, def, &instance_id, true);
                started += 1;
            }
        }
        if started > 0 {
            self.set_toast(format!("Started {started} terminal(s) in {}", profile.name));
        } else {
            self.set_toast(format!("All terminals in {} are already running", profile.name));
        }
    }

    fn request_stop_workspace_all(&mut self, profile_id: &str) {
        let running_count = self
            .sessions
            .iter()
            .filter(|s| {
                s.profile_id == profile_id
                    && !matches!(s.state, SessionState::Exited | SessionState::Failed)
            })
            .count();
        if running_count == 0 {
            return;
        }
        let profile_name = self
            .config
            .profiles
            .iter()
            .find(|p| p.id == profile_id)
            .map(|p| p.name.clone())
            .unwrap_or_else(|| "Workspace".to_owned());
        self.pending_stop_workspace = Some(PendingStopWorkspace {
            profile_id: profile_id.to_owned(),
            profile_name,
            running_count,
        });
    }

    fn stop_workspace_now(&mut self, profile_id: &str) {
        let mut stopped = 0usize;
        let ids: Vec<String> = self
            .sessions
            .iter()
            .filter(|s| {
                s.profile_id == profile_id
                    && !matches!(s.state, SessionState::Exited | SessionState::Failed)
            })
            .map(|s| s.id.clone())
            .collect();
        for sid in ids {
            self.close_session_now(&sid);
            stopped += 1;
        }
        self.set_toast(format!("Stopped {stopped} terminal(s)"));
    }

    fn restart_workspace_all(&mut self, profile_id: &str) {
        let mut restarted = 0usize;
        let mut skipped_cmd = 0usize;
        for s in &mut self.sessions {
            if s.profile_id == profile_id && s.can_restart() {
                if s.shell == "cmd" {
                    skipped_cmd += 1;
                } else {
                    s.restart(false);
                    restarted += 1;
                }
            }
        }
        if restarted > 0 && skipped_cmd == 0 {
            self.set_toast(format!("Restarting {restarted} terminal(s)"));
        } else if skipped_cmd > 0 {
            self.set_toast(format!(
                "Restarted {restarted} terminal(s); CMD terminals require individual confirmation"
            ));
        }
    }

    fn probe_all_managed(&mut self) {
        let mut count = 0usize;
        for s in &self.sessions {
            for lst in &s.listeners {
                let host = if lst.address == "0.0.0.0" {
                    "127.0.0.1".to_owned()
                } else if lst.address == "::" {
                    "::1".to_owned()
                } else {
                    lst.address.clone()
                };
                let key = format!("m:{}:{}", s.id, lst.port);
                if self.probe_pool.request(key, lst.port, host) {
                    count += 1;
                }
            }
        }
        self.last_auto_probe = Instant::now();
        if count > 0 {
            self.set_toast(format!("Probing {count} managed port(s)…"));
        }
    }

    fn recompute_conflicts(&mut self) {
        let managed_ports: HashSet<u16> = self
            .sessions
            .iter()
            .flat_map(|s| s.listeners.iter().map(|l| l.port))
            .collect();

        let mut specs = Vec::new();
        for pid in &self.nav.loaded {
            if let Some(prof) = self.config.profiles.iter().find(|p| &p.id == pid) {
                for def in &prof.terminals {
                    if !def.expected_ports.is_empty() {
                        specs.push(ExpectedPortSpec {
                            workspace_id: &prof.id,
                            terminal_name: &def.name,
                            expected_ports: &def.expected_ports,
                        });
                    }
                }
            }
        }

        self.cached_conflicts =
            detect_expected_port_conflicts(&specs, &managed_ports, &self.external_listeners);
    }

    fn request_close_session(&mut self, session_id: &str) {
        let is_live = self.sessions.iter().any(|s| {
            s.id == session_id && !matches!(s.state, SessionState::Exited | SessionState::Failed)
        });
        if is_live {
            self.pending_close_session = Some(session_id.to_owned());
        } else {
            self.close_session_now(session_id);
        }
    }

    fn close_session_now(&mut self, session_id: &str) {
        if let Some(pos) = self.sessions.iter().position(|s| s.id == session_id) {
            let mut removed = self.sessions.remove(pos);
            removed.close();
        }
        self.split_pane_ids.retain(|id| id != session_id);
        if self.split_pane_ids.len() <= 1 {
            self.split_pane_ids.clear();
        }
        self.popped_out_ids.remove(session_id);
        self.known_managed_ports
            .retain(|(id, _)| id != session_id);
        let probe_prefix = format!("m:{session_id}:");
        self.probe_results
            .retain(|k, _| !k.starts_with(&probe_prefix));
        self.recompute_conflicts();
    }

    fn any_modal_open(&self) -> bool {
        self.palette_open
            || self.shortcuts_open
            || self.prefs_open
            || self.about_open
            || self.update_modal_open
            || self.manage_profiles_open
            || self.profile_draft.is_some()
            || self.editing_label.is_some()
            || self.pending_kill.is_some()
            || self.pending_close_session.is_some()
            || self.pending_stop_workspace.is_some()
            || self.pending_review.is_some()
            || self.pending_workspace_review.is_some()
            || self.pending_cmd_restart.is_some()
    }

    fn default_shell(&self) -> &'static str {
        self.available_shells_cache
            .first()
            .map(|(k, _)| *k)
            .unwrap_or("cmd")
    }

    fn handle_shortcuts(&mut self, ctx: &egui::Context) {
        if self.any_modal_open() {
            return;
        }

        let ui_text_focused = ctx.wants_keyboard_input() && !self.terminal_has_focus;
        let mut actions = Vec::new();
        let mut jump_target: Option<String> = None;
        let mut launch_shell_idx: Option<usize> = None;

        ctx.input(|i| {
            let mods = i.modifiers;
            if mods.ctrl && mods.shift && i.key_pressed(Key::T) {
                actions.push("new_term");
            }
            if mods.ctrl && mods.shift && i.key_pressed(Key::D) {
                actions.push("split_new");
            }
            if mods.ctrl && mods.shift && i.key_pressed(Key::B) {
                actions.push("toggle_sidebar");
            }
            if mods.ctrl && mods.shift && i.key_pressed(Key::E) {
                actions.push("toggle_inspector");
            }
            if mods.ctrl && mods.shift && i.key_pressed(Key::M) {
                actions.push("toggle_service_map");
            }
            for (idx, k) in [Key::Num1, Key::Num2, Key::Num3, Key::Num4]
                .into_iter()
                .enumerate()
            {
                if mods.ctrl && mods.shift && i.key_pressed(k) {
                    launch_shell_idx = Some(idx);
                }
            }
            if mods.ctrl && !mods.shift && i.key_pressed(Key::K) {
                actions.push("palette");
            }
            if mods.ctrl && !mods.shift && i.key_pressed(Key::F) {
                actions.push("search");
            }
            if !ui_text_focused {
                if mods.ctrl && !mods.shift && i.key_pressed(Key::W) {
                    actions.push("close_tab");
                }
                if mods.ctrl && i.key_pressed(Key::Slash) {
                    actions.push("shortcuts");
                }
                if mods.ctrl && (i.key_pressed(Key::Equals) || i.key_pressed(Key::Plus)) {
                    actions.push("font_up");
                }
                if mods.ctrl && i.key_pressed(Key::Minus) {
                    actions.push("font_down");
                }
                if mods.ctrl && i.key_pressed(Key::Tab) {
                    if mods.shift {
                        actions.push("prev_tab");
                    } else {
                        actions.push("next_tab");
                    }
                }
                for (idx, k) in [
                    Key::Num1,
                    Key::Num2,
                    Key::Num3,
                    Key::Num4,
                    Key::Num5,
                    Key::Num6,
                    Key::Num7,
                    Key::Num8,
                    Key::Num9,
                ]
                .into_iter()
                .enumerate()
                {
                    if mods.ctrl && !mods.shift && i.key_pressed(k) {
                        let nav_list = self.nav_sessions();
                        let vis = self.nav.visible(&nav_list);
                        if let Some(target) = vis.get(idx) {
                            jump_target = Some(target.id.clone());
                        }
                    }
                }
            }
        });

        if let Some(id) = jump_target {
            self.select_session(&id);
        }
        if let Some(idx) = launch_shell_idx
            && let Some((shell_key, _)) = self.available_shells_cache.get(idx)
        {
            let key = *shell_key;
            let _ = self.create_adhoc_session(key);
        }

        for act in actions {
            match act {
                "new_term" => {
                    let _ = self.create_adhoc_session(self.default_shell());
                }
                "split_new" => self.split_with_new_default(),
                "toggle_sidebar" => {
                    self.config.left_sidebar_visible = !self.config.left_sidebar_visible;
                    save(&mut self.config);
                }
                "toggle_inspector" => {
                    self.config.ports_inspector_visible = !self.config.ports_inspector_visible;
                    save(&mut self.config);
                }
                "palette" => {
                    self.palette_open = !self.palette_open;
                    self.palette_just_opened = self.palette_open;
                    self.palette_query.clear();
                }
                "search" => {
                    self.search_open = !self.search_open;
                    if self.search_open {
                        self.search_just_opened = true;
                    } else {
                        self.search_needle.clear();
                        self.focus_terminal_next_frame = true;
                    }
                }
                "close_tab" => {
                    if let Some(active) = self.active_session_id() {
                        self.request_close_session(&active);
                    }
                }
                "shortcuts" => {
                    self.shortcuts_open = !self.shortcuts_open;
                }
                "toggle_service_map" => {
                    self.service_map_open = !self.service_map_open;
                }
                "font_up" => {
                    self.config.terminal_font_size = (self.config.terminal_font_size + 1).min(20);
                    save(&mut self.config);
                }
                "font_down" => {
                    self.config.terminal_font_size = (self.config.terminal_font_size - 1).max(9);
                    save(&mut self.config);
                }
                "next_tab" | "prev_tab" => {
                    let nav_list = self.nav_sessions();
                    let vis = self.nav.visible(&nav_list);
                    if !vis.is_empty() {
                        let cur_id = self.active_session_id();
                        let cur_idx = vis
                            .iter()
                            .position(|s| Some(&s.id) == cur_id.as_ref())
                            .unwrap_or(0);
                        let next_idx = if act == "next_tab" {
                            (cur_idx + 1) % vis.len()
                        } else if cur_idx == 0 {
                            vis.len() - 1
                        } else {
                            cur_idx - 1
                        };
                        let target = vis[next_idx].id.clone();
                        self.select_session(&target);
                    }
                }
                _ => {}
            }
        }
    }

    fn show_main_window(&mut self, ctx: &egui::Context) {
        self.window_visible = true;
        if let Some(hwnd) = self.main_hwnd {
            show_and_focus_hwnd(hwnd);
        }
        ctx.send_viewport_cmd(egui::ViewportCommand::Visible(true));
        ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(false));
        ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
        ctx.request_repaint();
    }

    fn hide_main_window(&mut self, ctx: &egui::Context) {
        self.window_visible = false;
        ctx.send_viewport_cmd(egui::ViewportCommand::Visible(false));
        if let Some(hwnd) = self.main_hwnd {
            hide_hwnd(hwnd);
        }
        if !self.tray_balloon_shown {
            self.tray_balloon_shown = true;
            if let Some(ref tray) = self.tray {
                tray.show_balloon(
                    "Ports is running in the background",
                    "Terminals and port monitoring remain active. Click the tray icon to reopen or right-click to quit.",
                );
            }
        }
    }

    fn quit_app_now(&mut self, ctx: &egui::Context) {
        self.force_quit = true;
        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
    }

    fn visible_update_version(&self) -> Option<&str> {
        match &self.update_state {
            UpdateState::Available(rel)
            | UpdateState::Downloading { release: rel, .. }
            | UpdateState::ReadyToInstall { release: rel, .. }
                if rel.version != self.config.skipped_update_version =>
            {
                Some(rel.version.as_str())
            }
            _ => None,
        }
    }

    fn poll_tray_and_updater(&mut self, ctx: &egui::Context) {
        let mut events = Vec::new();
        while let Ok(ev) = self.tray_rx.try_recv() {
            events.push(ev);
        }
        for ev in events {
            match ev {
                TrayEvent::ShowWindow => self.show_main_window(ctx),
                TrayEvent::HideWindow => self.hide_main_window(ctx),
                TrayEvent::OpenPrefs => {
                    self.show_main_window(ctx);
                    self.prefs_open = true;
                }
                TrayEvent::CheckUpdates => {
                    self.show_main_window(ctx);
                    self.update_modal_open = true;
                    if !matches!(
                        self.update_state,
                        UpdateState::Checking { .. }
                            | UpdateState::Downloading { .. }
                            | UpdateState::ReadyToInstall { .. }
                    ) {
                        self.last_update_check = Some(Instant::now());
                        self.updater.check_now(true);
                    }
                }
                TrayEvent::Quit => self.quit_app_now(ctx),
            }
        }

        if let Some(next_state) = self.updater.poll() {
            match &next_state {
                UpdateState::UpToDate { manual: true } => {
                    self.set_toast(format!("Ports v{} is up to date", env!("CARGO_PKG_VERSION")));
                }
                UpdateState::Available(rel) => {
                    if rel.version != self.config.skipped_update_version {
                        self.set_toast(format!("Ports v{} is available", rel.version));
                    }
                }
                UpdateState::ReadyToInstall { release, .. } => {
                    self.set_toast(format!(
                        "Ports v{} downloaded — ready to install",
                        release.version
                    ));
                    self.update_modal_open = true;
                }
                UpdateState::Error {
                    message,
                    manual: true,
                } => {
                    self.set_toast(format!("Update check failed: {message}"));
                }
                _ => {}
            }
            self.update_state = next_state;
        }

        // Scheduled background update checks (5s after startup, then every 6 hours)
        if self.config.auto_check_updates
            && matches!(
                self.update_state,
                UpdateState::Idle | UpdateState::UpToDate { .. } | UpdateState::Error { .. }
            )
        {
            let due = self
                .startup_update_check_due
                .is_some_and(|t| Instant::now() >= t)
                || self
                    .last_update_check
                    .is_some_and(|t| t.elapsed() >= Duration::from_secs(6 * 3600));
            if due {
                self.startup_update_check_due = None;
                self.last_update_check = Some(Instant::now());
                self.updater.check_now(false);
            }
        }
    }

    fn poll_background(&mut self, ctx: &egui::Context) {
        let mut any_session_changed = false;
        let mut any_watchdog_pending = false;
        for s in &mut self.sessions {
            if s.poll_events() {
                any_session_changed = true;
            }
            if s.tick_watchdog() {
                any_session_changed = true;
            }
            if s.watchdog_next_restart.is_some() {
                any_watchdog_pending = true;
            }
        }
        if any_session_changed {
            ctx.request_repaint();
        } else if any_watchdog_pending {
            ctx.request_repaint_after(Duration::from_millis(500));
        }

        while let Ok(msg) = self.probe_rx.try_recv() {
            self.probe_history
                .entry(msg.key.clone())
                .or_default()
                .push(&msg.result);
            self.probe_results.insert(msg.key, msg.result);
        }

        let mut snapshot_updated = false;
        while let Ok(update) = self.poll_res_rx.try_recv() {
            snapshot_updated = true;
            let mut new_ports = Vec::new();
            for s in &mut self.sessions {
                let list = update
                    .attributed
                    .get(&s.id)
                    .cloned()
                    .unwrap_or_default();
                for l in &list {
                    if self.known_managed_ports.insert((s.id.clone(), l.port)) {
                        new_ports.push((s.name.clone(), l.port));
                    }
                }
                s.listeners = list;
                if let Some(&sample) = update.resources.get(&s.id) {
                    self.resource_history
                        .entry(s.id.clone())
                        .or_default()
                        .push(sample);
                }
            }
            for (ws_id, branch) in update.git_branches {
                self.git_branches.insert(ws_id, branch);
            }
            self.external_listeners = update.external;
            if let Some((name, port)) = new_ports.first() {
                self.set_toast(format!("{name} is listening on :{port}"));
            }
        }
        if snapshot_updated {
            self.recompute_conflicts();
        }

        let due_poll = self
            .last_poll_sent
            .is_none_or(|t| t.elapsed() >= Duration::from_millis(1500));
        if due_poll {
            self.last_poll_sent = Some(Instant::now());
            let mut req_sessions = Vec::with_capacity(self.sessions.len());
            for s in &mut self.sessions {
                if !matches!(s.state, SessionState::Exited | SessionState::Failed) {
                    s.refresh_descendants();
                    req_sessions.push(SessionPollInput {
                        id: s.id.clone(),
                        pty_pid: s.pty_pid(),
                        descendant_pids: s.descendant_pids(),
                    });
                }
            }
            let mut workspace_cwds = Vec::new();
            for prof in &self.config.profiles {
                if let Some(cwd) = prof
                    .terminals
                    .iter()
                    .map(|t| t.cwd.as_str())
                    .find(|c| !c.is_empty())
                {
                    workspace_cwds.push((prof.id.clone(), cwd.to_owned()));
                }
            }
            if let Some(active_id) = self.active_session_id()
                && let Some(s) = self.sessions.iter().find(|x| x.id == active_id)
            {
                let cwd = if !s.current_cwd.is_empty() {
                    &s.current_cwd
                } else {
                    &s.cwd
                };
                if !cwd.is_empty() {
                    workspace_cwds.push((self.nav.selected.clone(), cwd.to_owned()));
                }
            }
            let _ = self.poll_req_tx.send(SnapshotRequest {
                sessions: req_sessions,
                workspace_cwds,
            });
        }

        // Opt-in automatic HTTP health probing for Managed ports only
        let probe_period = Duration::from_secs(u64::from(self.config.probe_interval.max(2)));
        if self.config.auto_probe_managed && self.last_auto_probe.elapsed() >= probe_period {
            self.last_auto_probe = Instant::now();
            for s in &self.sessions {
                for lst in &s.listeners {
                    let host = if lst.address == "0.0.0.0" {
                        "127.0.0.1".to_owned()
                    } else if lst.address == "::" {
                        "::1".to_owned()
                    } else {
                        lst.address.clone()
                    };
                    let key = format!("m:{}:{}", s.id, lst.port);
                    self.probe_pool.request(key, lst.port, host);
                }
            }
        }

        if self.last_age_tick.elapsed() >= Duration::from_secs(1) {
            self.last_age_tick = Instant::now();
            ctx.request_repaint_after(Duration::from_secs(1));
        }

        if let Some((_, since)) = &self.toast
            && since.elapsed() > Duration::from_secs(4)
        {
            self.toast = None;
        }
    }

    fn dispatch_sidebar_actions(&mut self, actions: Vec<SidebarAction>) {
        for act in actions {
            match act {
                SidebarAction::Collapse => {
                    self.config.left_sidebar_visible = false;
                    save(&mut self.config);
                }
                SidebarAction::NewProfile => {
                    self.profile_draft = Some(ProfileDraft::new_blank());
                }
                SidebarAction::OpenManageProfiles => {
                    self.manage_profiles_open = true;
                }
                SidebarAction::LoadProfile(pid) => {
                    self.load_workspace(&pid);
                }
                SidebarAction::ToggleExpand(id) => {
                    if let Some(pos) = self
                        .config
                        .expanded_workspace_ids
                        .iter()
                        .position(|x| x == &id)
                    {
                        self.config.expanded_workspace_ids.remove(pos);
                    } else {
                        self.config.expanded_workspace_ids.push(id);
                    }
                    save(&mut self.config);
                }
                SidebarAction::SelectWorkspace(id) => {
                    self.nav.select(&id);
                    self.sync_nav_to_config();
                }
                SidebarAction::Unpin(id) => {
                    self.nav.unpin(&id);
                    self.sync_nav_to_config();
                    self.recompute_conflicts();
                }
                SidebarAction::EditProfile(p) => {
                    self.profile_draft = Some(ProfileDraft::from_profile(&p));
                }
                SidebarAction::StartAll(pid) => {
                    self.start_workspace_all(&pid, false);
                }
                SidebarAction::StopAll(pid) => {
                    self.request_stop_workspace_all(&pid);
                }
                SidebarAction::RestartAll(pid) => {
                    self.restart_workspace_all(&pid);
                }
                SidebarAction::StartDef(pid, def, inst) => {
                    self.launch_definition(&pid, &def, &inst, false);
                }
                SidebarAction::StartCopy(pid, def) => {
                    let new_inst = new_id();
                    self.launch_definition(&pid, &def, &new_inst, false);
                }
                SidebarAction::RestartSession(sid) => {
                    if let Some(s) = self.sessions.iter_mut().find(|x| x.id == sid) {
                        if s.shell == "cmd" {
                            self.pending_cmd_restart = Some(sid);
                        } else {
                            s.restart(false);
                        }
                    }
                }
                SidebarAction::SelectSession(sid) => {
                    self.select_session(&sid);
                }
                SidebarAction::CloseSession(sid) => {
                    self.request_close_session(&sid);
                }
                SidebarAction::CreateAdhoc(shell) => {
                    let _ = self.create_adhoc_session(&shell);
                }
                SidebarAction::OpenPort(port) => {
                    let _ = open::that(format!("http://127.0.0.1:{port}"));
                }
                SidebarAction::FocusInspector => {
                    self.config.ports_inspector_visible = true;
                    save(&mut self.config);
                }
                SidebarAction::OpenRepo => {
                    let _ = open::that(REPO_URL);
                }
            }
        }
    }

    fn dispatch_inspector_actions(&mut self, ctx: &egui::Context, actions: Vec<InspectorAction>) {
        for act in actions {
            match act {
                InspectorAction::Close => {
                    self.config.ports_inspector_visible = false;
                    save(&mut self.config);
                }
                InspectorAction::SetScope(scope) => {
                    self.config.managed_ports_scope = scope;
                    save(&mut self.config);
                }
                InspectorAction::ToggleExternalGroup => {
                    self.config.external_group_open = !self.config.external_group_open;
                    save(&mut self.config);
                }
                InspectorAction::ToggleAutoProbe => {
                    self.config.auto_probe_managed = !self.config.auto_probe_managed;
                    save(&mut self.config);
                    self.set_toast(if self.config.auto_probe_managed {
                        format!(
                            "Auto-probe enabled ({}s interval)",
                            self.config.probe_interval
                        )
                    } else {
                        "Auto-probe disabled".to_owned()
                    });
                }
                InspectorAction::ProbeAllManaged => {
                    self.probe_all_managed();
                }
                InspectorAction::JumpToSession(sid) => {
                    self.select_session(&sid);
                }
                InspectorAction::OpenUrl(port) => {
                    let _ = open::that(format!("http://127.0.0.1:{port}"));
                }
                InspectorAction::CopyUrl(port) => {
                    let url = format!("http://127.0.0.1:{port}");
                    ctx.copy_text(url.clone());
                    self.set_toast(format!("Copied {url}"));
                }
                InspectorAction::CopyPid(pid) => {
                    ctx.copy_text(pid.to_string());
                    self.set_toast(format!("Copied PID {pid}"));
                }
                InspectorAction::ProbePort { key, port, host } => {
                    self.probe_pool.request(key, port, host);
                }
                InspectorAction::RequestKill(pk) => {
                    self.pending_kill = Some(pk);
                }
                InspectorAction::EditLabel {
                    scope,
                    port,
                    current,
                } => {
                    self.editing_label = Some((scope, port, current));
                }
            }
        }
    }

    fn render_center(&mut self, ctx: &egui::Context) {
        let palette = palette_with_terminal_scheme(self.theme_mode, self.terminal_color_scheme);
        let nav_list = self.nav_sessions();
        let visible_ids: Vec<String> = self
            .nav
            .visible(&nav_list)
            .into_iter()
            .map(|s| s.id.clone())
            .collect();
        let active_id = self.active_session_id();
        let total_live_ports: usize = self.sessions.iter().map(|s| s.listeners.len()).sum();
        let current_git_branch = self
            .git_branches
            .get(&self.nav.selected)
            .and_then(|b| b.as_deref())
            .map(str::to_owned);

        let mut header_actions = Vec::new();
        let mut service_map_actions = Vec::new();
        let mut empty_action: Option<EmptyStateAction> = None;

        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(palette.canvas))
            .show(ctx, |ui| {
                let visible_sessions: Vec<&TerminalSession> = visible_ids
                    .iter()
                    .filter_map(|id| self.sessions.iter().find(|s| &s.id == id))
                    .collect();
                let active_session = active_id
                    .as_ref()
                    .and_then(|sid| self.sessions.iter().find(|s| &s.id == sid));

                let hview = HeaderView {
                    palette: &palette,
                    active_session,
                    workspace_name: self.selected_workspace_name(),
                    visible_sessions: &visible_sessions,
                    total_live_ports,
                    sidebar_visible: self.config.left_sidebar_visible,
                    inspector_visible: self.config.ports_inspector_visible,
                    conflicts: &self.cached_conflicts,
                    available_shells: &self.available_shells_cache,
                    split_session_ids: &self.split_pane_ids,
                    max_split_panes: self.max_split_panes(),
                    popped_out_ids: &self.popped_out_ids,
                    service_map_open: self.service_map_open,
                    git_branch: current_git_branch.as_deref(),
                };
                header_actions = render_header_and_tabs(ui, &hview);

                if self.service_map_open {
                    self.terminal_has_focus = false;
                    let sm_view = ServiceMapView {
                        palette: &palette,
                        config: &self.config,
                        workspace_id: &self.nav.selected,
                        workspace_name: self.selected_workspace_name(),
                        git_branch: current_git_branch.as_deref(),
                        visible_sessions: &visible_sessions,
                        conflicts: &self.cached_conflicts,
                        resource_history: &self.resource_history,
                        probe_results: &self.probe_results,
                        probe_history: &self.probe_history,
                    };
                    service_map_actions = render_service_map(ui, &sm_view);
                    return;
                }

                // Floating Ctrl+F search bar
                let mut search_closed_this_frame = false;
                if self.search_open && !self.any_modal_open() && ctx.input(|i| i.key_pressed(Key::Escape)) {
                    self.search_open = false;
                    self.search_needle.clear();
                    self.focus_terminal_next_frame = true;
                    search_closed_this_frame = true;
                }
                let search_dur = motion_duration(&self.config.reduced_motion, DURATION_FAST);
                animated_accordion(
                    ui,
                    egui::Id::new("buffer_search_bar"),
                    self.search_open,
                    search_dur,
                    |ui| {
                        egui::Frame::new()
                            .fill(palette.panel)
                            .stroke(Stroke::new(1.0_f32, palette.border))
                            .inner_margin(SPACE_1)
                            .show(ui, |ui| {
                                ui.horizontal(|ui| {
                                    let (sr, _) =
                                        ui.allocate_exact_size(Vec2::splat(14.0), Sense::hover());
                                    paint_icon(ui.painter(), sr, Icon::Search, palette.text_muted);
                                    ui.label(
                                        RichText::new("Find in buffer:")
                                            .size(11.5)
                                            .color(palette.text_secondary),
                                    );
                                    let ed = ui.add(
                                        egui::TextEdit::singleline(&mut self.search_needle)
                                            .hint_text("Search output...")
                                            .desired_width(220.0),
                                    );
                                    if self.search_just_opened {
                                        ed.request_focus();
                                        self.search_just_opened = false;
                                    }
                                    if danger_icon_button(
                                        ui,
                                        &palette,
                                        Icon::Close,
                                        "Close search (Esc)",
                                    )
                                    .clicked()
                                    {
                                        self.search_open = false;
                                        self.search_needle.clear();
                                        self.focus_terminal_next_frame = true;
                                    }
                                });
                            });
                    },
                );

                // Terminal canvas (multi-split auto grid, single docked, popped-out notice, or Empty State)
                let suppress = self.any_modal_open() || self.search_open || search_closed_this_frame;
                let req_focus = std::mem::take(&mut self.focus_terminal_next_frame);
                let font_size = self.config.terminal_font_size;
                let needle = self.search_needle.clone();
                let mut pane_select: Option<String> = None;
                let mut pane_unsplit: Option<String> = None;
                let mut pane_popout: Option<String> = None;
                let mut pane_close: Option<String> = None;

                let showing_split = self.split_pane_ids.len() >= 2
                    && active_id
                        .as_deref()
                        .is_some_and(|aid| self.split_pane_ids.iter().any(|p| p == aid));

                if showing_split {
                    let pane_ids = self.split_pane_ids.clone();
                    let area = ui.available_rect_before_wrap();
                    let _ = ui.allocate_rect(area, Sense::hover());
                    // Paint dark thin gray grid backdrop so 1px gaps render as crisp thin grid lines
                    ui.painter()
                        .rect_filled(area, CornerRadius::ZERO, palette.divider);
                    let rects = compute_split_grid_rects(area, pane_ids.len(), 1.0);
                    let mut any_focused = false;

                    for (pane_id, pane_rect) in pane_ids.into_iter().zip(rects) {
                        let is_active_pane = active_id.as_deref() == Some(pane_id.as_str());
                        let mut pane_ui = ui.new_child(
                            egui::UiBuilder::new()
                                .max_rect(pane_rect)
                                .layout(egui::Layout::top_down(egui::Align::Min)),
                        );
                        pane_ui.set_clip_rect(pane_rect);
                        pane_ui
                            .painter()
                            .rect_filled(pane_rect, CornerRadius::ZERO, palette.terminal_bg);

                        if let Some(session) =
                            self.sessions.iter_mut().find(|x| x.id == pane_id)
                        {
                            // Compact pane title bar
                            let bar_rect = Rect::from_min_size(
                                pane_rect.min,
                                Vec2::new(pane_rect.width(), 24.0),
                            );
                            pane_ui
                                .painter()
                                .rect_filled(bar_rect, CornerRadius::ZERO, palette.panel);
                            if is_active_pane {
                                pane_ui.painter().line_segment(
                                    [bar_rect.left_top(), bar_rect.right_top()],
                                    Stroke::new(2.0_f32, palette.accent.gamma_multiply(0.75)),
                                );
                            }
                            pane_ui.painter().line_segment(
                                [bar_rect.left_bottom(), bar_rect.right_bottom()],
                                Stroke::new(1.0_f32, palette.divider),
                            );

                            let mut bar_ui = pane_ui.new_child(
                                egui::UiBuilder::new()
                                    .max_rect(bar_rect.shrink2(Vec2::new(6.0, 1.0)))
                                    .layout(egui::Layout::left_to_right(egui::Align::Center)),
                            );
                            egui::Sides::new().show(
                                &mut bar_ui,
                                |ui| {
                                    let dot_col = match session.state {
                                        SessionState::Ready | SessionState::Running => {
                                            palette.listening
                                        }
                                        SessionState::Starting | SessionState::Stopping => {
                                            palette.waiting
                                        }
                                        SessionState::Failed => palette.destructive,
                                        SessionState::Exited => palette.text_muted,
                                    };
                                    let (dr, _) =
                                        ui.allocate_exact_size(Vec2::splat(8.0), Sense::hover());
                                    ui.painter().circle_filled(dr.center(), 3.0, dot_col);
                                    let lbl = ui
                                        .add(
                                            egui::Label::new(
                                                RichText::new(&session.name)
                                                    .strong()
                                                    .size(11.5)
                                                    .color(if is_active_pane {
                                                        palette.text
                                                    } else {
                                                        palette.text_secondary
                                                    }),
                                            )
                                            .sense(Sense::click()),
                                        )
                                        .on_hover_cursor(CursorIcon::PointingHand);
                                    if lbl.clicked() {
                                        pane_select = Some(pane_id.clone());
                                    }
                                    ui.label(
                                        RichText::new(&session.shell)
                                            .monospace()
                                            .size(10.0)
                                            .color(palette.text_muted),
                                    );
                                },
                                |ui| {
                                    if danger_icon_button(
                                        ui,
                                        &palette,
                                        Icon::Close,
                                        "Close terminal",
                                    )
                                    .clicked()
                                    {
                                        pane_close = Some(pane_id.clone());
                                    }
                                    if icon_button(
                                        ui,
                                        &palette,
                                        Icon::Columns,
                                        "Remove pane from split grid",
                                    )
                                    .clicked()
                                    {
                                        pane_unsplit = Some(pane_id.clone());
                                    }
                                    if icon_button(
                                        ui,
                                        &palette,
                                        Icon::PopOut,
                                        "Open in separate window",
                                    )
                                    .clicked()
                                    {
                                        pane_popout = Some(pane_id.clone());
                                    }
                                },
                            );

                            let term_rect = Rect::from_min_max(
                                Pos2::new(pane_rect.left(), bar_rect.bottom()),
                                pane_rect.max,
                            );
                            let mut term_ui = pane_ui.new_child(
                                egui::UiBuilder::new()
                                    .max_rect(term_rect)
                                    .layout(egui::Layout::top_down(egui::Align::Min)),
                            );
                            let focused = render_terminal(
                                &mut term_ui,
                                session,
                                font_size,
                                &needle,
                                suppress,
                                req_focus && is_active_pane,
                                &palette,
                            );
                            if focused {
                                any_focused = true;
                                if !is_active_pane {
                                    pane_select = Some(pane_id.clone());
                                }
                            }
                        }

                        pane_ui.painter().rect_stroke(
                            pane_rect.shrink(0.5),
                            CornerRadius::ZERO,
                            Stroke::new(
                                1.0_f32,
                                if is_active_pane {
                                    palette.border
                                } else {
                                    palette.divider
                                },
                            ),
                            StrokeKind::Inside,
                        );
                    }
                    self.terminal_has_focus = any_focused;
                } else if let Some(ref sid) = active_id
                    && self.popped_out_ids.contains(sid)
                {
                    self.terminal_has_focus = false;
                    let sname = self
                        .sessions
                        .iter()
                        .find(|s| &s.id == sid)
                        .map(|s| s.name.clone())
                        .unwrap_or_else(|| "Terminal".to_owned());
                    ui.vertical_centered(|ui| {
                        let pad = ((ui.available_height() - 160.0) * 0.4).max(40.0);
                        ui.add_space(pad);
                        let (ir, _) = ui.allocate_exact_size(Vec2::splat(32.0), Sense::hover());
                        paint_icon(ui.painter(), ir, Icon::PopOut, palette.text_muted);
                        ui.add_space(8.0);
                        ui.label(
                            RichText::new(format!("{sname} is open in a separate window"))
                                .strong()
                                .size(15.0)
                                .color(palette.text),
                        );
                        ui.add_space(4.0);
                        ui.label(
                            RichText::new(
                                "Closing that window automatically docks it back here without stopping processes.",
                            )
                            .size(12.0)
                            .color(palette.text_muted),
                        );
                        ui.add_space(12.0);
                        if action_button(
                            ui,
                            &palette,
                            Icon::DockIn,
                            "Dock to Main Window",
                            ButtonStyle::Primary,
                        )
                        .clicked()
                        {
                            pane_popout = Some(sid.clone());
                        }
                    });
                } else if let Some(ref sid) = active_id
                    && let Some(session) = self.sessions.iter_mut().find(|x| &x.id == sid)
                {
                    if let Some(secs) = session.watchdog_countdown_secs() {
                        let sid_cancel = session.id.clone();
                        egui::Frame::new()
                            .fill(palette.waiting_bg)
                            .stroke(Stroke::new(1.0_f32, palette.waiting_border))
                            .inner_margin(6.0)
                            .show(ui, |ui| {
                                ui.horizontal(|ui| {
                                    let (ar, _) =
                                        ui.allocate_exact_size(Vec2::splat(14.0), Sense::hover());
                                    paint_icon(ui.painter(), ar, Icon::Restart, palette.waiting);
                                    ui.label(
                                        RichText::new(format!(
                                            "Auto-Restart Watchdog: restarting in {secs}s…"
                                        ))
                                        .size(12.0)
                                        .color(palette.waiting),
                                    );
                                    ui.with_layout(
                                        egui::Layout::right_to_left(egui::Align::Center),
                                        |ui| {
                                            if action_button(
                                                ui,
                                                &palette,
                                                Icon::Close,
                                                "Cancel",
                                                ButtonStyle::Ghost,
                                            )
                                            .clicked()
                                            {
                                                header_actions
                                                    .push(HeaderAction::CancelWatchdog(sid_cancel));
                                            }
                                        },
                                    );
                                });
                            });
                    }
                    if !session.last_error.is_empty() {
                        egui::Frame::new()
                            .fill(palette.destructive_bg)
                            .stroke(Stroke::new(1.0_f32, palette.destructive_border))
                            .inner_margin(6.0)
                            .show(ui, |ui| {
                                ui.horizontal(|ui| {
                                    let (ar, _) =
                                        ui.allocate_exact_size(Vec2::splat(14.0), Sense::hover());
                                    paint_icon(
                                        ui.painter(),
                                        ar,
                                        Icon::AlertTriangle,
                                        palette.destructive,
                                    );
                                    ui.label(
                                        RichText::new(&session.last_error)
                                            .size(12.0)
                                            .color(palette.destructive),
                                    );
                                    ui.with_layout(
                                        egui::Layout::right_to_left(egui::Align::Center),
                                        |ui| {
                                            if action_button(
                                                ui,
                                                &palette,
                                                Icon::Close,
                                                "Dismiss",
                                                ButtonStyle::Ghost,
                                            )
                                            .clicked()
                                            {
                                                session.last_error.clear();
                                            }
                                        },
                                    );
                                });
                            });
                    }
                    self.terminal_has_focus = render_terminal(
                        ui,
                        session,
                        font_size,
                        &needle,
                        suppress,
                        req_focus,
                        &palette,
                    );
                } else {
                    self.terminal_has_focus = false;
                    let default_sh = self.default_shell();
                    empty_action = render_empty_state(
                        ui,
                        &palette,
                        &mut self.brand_textures,
                        &self.config.profiles,
                        default_sh,
                    );
                }

                if let Some(sid) = pane_select {
                    self.select_session(&sid);
                }
                if let Some(sid) = pane_unsplit {
                    self.toggle_split_session(&sid);
                }
                if let Some(sid) = pane_popout {
                    self.pop_out_or_dock_session(&sid);
                }
                if let Some(sid) = pane_close {
                    self.request_close_session(&sid);
                }
            });

        for act in header_actions {
            match act {
                HeaderAction::ToggleSidebar => {
                    self.config.left_sidebar_visible = !self.config.left_sidebar_visible;
                    save(&mut self.config);
                }
                HeaderAction::ToggleInspector => {
                    self.config.ports_inspector_visible = !self.config.ports_inspector_visible;
                    save(&mut self.config);
                }
                HeaderAction::ToggleServiceMap => {
                    self.service_map_open = !self.service_map_open;
                }
                HeaderAction::CancelWatchdog(sid) => {
                    if let Some(s) = self.sessions.iter_mut().find(|x| x.id == sid) {
                        s.cancel_watchdog();
                        self.set_toast("Cancelled auto-restart watchdog");
                    }
                }
                HeaderAction::RestartSession(sid) => {
                    if let Some(s) = self.sessions.iter_mut().find(|x| x.id == sid) {
                        if s.shell == "cmd" {
                            self.pending_cmd_restart = Some(sid);
                        } else {
                            s.restart(false);
                        }
                    }
                }
                HeaderAction::InterruptSession(sid) => {
                    if let Some(s) = self.sessions.iter().find(|x| x.id == sid) {
                        s.send_ctrl_c();
                    }
                }
                HeaderAction::ClearSession(sid) => {
                    if let Some(s) = self.sessions.iter_mut().find(|x| x.id == sid) {
                        s.clear_scrollback();
                    }
                }
                HeaderAction::CloseSession(sid) => {
                    self.request_close_session(&sid);
                }
                HeaderAction::SelectSession(sid) => {
                    self.select_session(&sid);
                }
                HeaderAction::CreateAdhocDefault => {
                    let _ = self.create_adhoc_session(self.default_shell());
                }
                HeaderAction::CreateAdhocShell(shell) => {
                    let _ = self.create_adhoc_session(&shell);
                }
                HeaderAction::SplitNewDefault => {
                    self.split_with_new_default();
                }
                HeaderAction::ToggleSplitSession(sid) => {
                    self.toggle_split_session(&sid);
                }
                HeaderAction::PopOutSession(sid) => {
                    self.pop_out_or_dock_session(&sid);
                }
                HeaderAction::CopyText(text, toast) => {
                    ctx.copy_text(text);
                    self.set_toast(toast);
                }
                HeaderAction::OpenPort(port) => {
                    let _ = open::that(format!("http://127.0.0.1:{port}"));
                }
                HeaderAction::FocusInspector => {
                    self.config.ports_inspector_visible = true;
                    save(&mut self.config);
                }
            }
        }

        for act in service_map_actions {
            match act {
                ServiceMapAction::CloseMap => {
                    self.service_map_open = false;
                    self.focus_terminal_next_frame = true;
                }
                ServiceMapAction::SelectSession(sid) => {
                    self.service_map_open = false;
                    self.select_session(&sid);
                }
                ServiceMapAction::StartAllWorkspace(pid) => {
                    self.start_workspace_all(&pid, false);
                }
                ServiceMapAction::StopAllWorkspace(pid) => {
                    self.request_stop_workspace_all(&pid);
                }
                ServiceMapAction::StartDefinition(pid, def, inst) => {
                    self.launch_definition(&pid, &def, &inst, false);
                }
                ServiceMapAction::OpenPort(port) => {
                    let _ = open::that(format!("http://127.0.0.1:{port}"));
                }
            }
        }

        if let Some(ea) = empty_action {
            match ea {
                EmptyStateAction::NewTerminal => {
                    let _ = self.create_adhoc_session(self.default_shell());
                }
                EmptyStateAction::NewWorkspace => {
                    self.profile_draft = Some(ProfileDraft::new_blank());
                }
                EmptyStateAction::StartWorkspace(pid) => {
                    self.start_workspace_all(&pid, false);
                }
                EmptyStateAction::OpenRepo => {
                    let _ = open::that(REPO_URL);
                }
            }
        }
    }

    fn render_popped_out_windows(&mut self, ctx: &egui::Context) {
        if self.popped_out_ids.is_empty() {
            return;
        }
        let palette = self.theme_mode.palette();
        let font_size = self.config.terminal_font_size;
        let window_icon = self.window_icon.clone();
        let mut ids: Vec<String> = self.popped_out_ids.iter().cloned().collect();
        ids.sort();

        let mut dock_ids = Vec::new();
        let mut restart_cmd_ids = Vec::new();
        let mut open_ports = Vec::new();

        for sid in ids {
            let Some(pos) = self.sessions.iter().position(|s| s.id == sid) else {
                continue;
            };
            let title = format!("{} — Ports", self.sessions[pos].name);
            let mut builder = egui::ViewportBuilder::default()
                .with_title(title)
                .with_inner_size([960.0, 620.0])
                .with_min_inner_size([480.0, 320.0]);
            if let Some(ref icon) = window_icon {
                builder = builder.with_icon(Arc::clone(icon));
            }

            let vp_id = egui::ViewportId::from_hash_of(("ports_popout_window", &sid));
            let mut dock_this = false;
            let mut want_cmd_restart = false;
            let mut clicked_port: Option<u16> = None;

            let session = &mut self.sessions[pos];
            ctx.show_viewport_immediate(vp_id, builder, |vctx, _class| {
                if vctx.input(|i| i.viewport().close_requested()) {
                    dock_this = true;
                }

                egui::TopBottomPanel::top(egui::Id::new(("popout_toolbar", &sid)))
                    .frame(
                        egui::Frame::new()
                            .fill(palette.panel)
                            .inner_margin(egui::Margin::symmetric(10, 6)),
                    )
                    .show(vctx, |ui| {
                        let r = ui.max_rect().expand2(Vec2::new(10.0, 6.0));
                        ui.painter().line_segment(
                            [r.left_bottom(), r.right_bottom()],
                            Stroke::new(1.0_f32, palette.divider),
                        );
                        let mut want_clear = false;
                        let mut want_interrupt = false;
                        let mut want_restart = false;
                        let can_rst = session.can_restart();
                        egui::Sides::new().show(
                            ui,
                            |ui| {
                                let (icon, fg, bg, border) = match session.state {
                                    SessionState::Ready => (
                                        Icon::CheckCircle,
                                        palette.listening,
                                        palette.listening_bg,
                                        palette.listening_border,
                                    ),
                                    SessionState::Running => (
                                        Icon::Activity,
                                        palette.listening,
                                        palette.listening_bg,
                                        palette.listening_border,
                                    ),
                                    SessionState::Starting | SessionState::Stopping => (
                                        Icon::Radio,
                                        palette.waiting,
                                        palette.waiting_bg,
                                        palette.waiting_border,
                                    ),
                                    SessionState::Failed => (
                                        Icon::AlertTriangle,
                                        palette.destructive,
                                        palette.destructive_bg,
                                        palette.destructive_border,
                                    ),
                                    SessionState::Exited => (
                                        Icon::Stop,
                                        palette.text_muted,
                                        palette.surface,
                                        palette.border,
                                    ),
                                };
                                status_pill(ui, bg, fg, border, Some(icon), session.state.as_str());
                                ui.label(
                                    RichText::new(&session.name)
                                        .strong()
                                        .size(13.5)
                                        .color(palette.text),
                                );
                                ui.label(
                                    RichText::new(&session.shell)
                                        .monospace()
                                        .size(11.0)
                                        .color(palette.text_muted),
                                );
                                for lst in &session.listeners {
                                    if port_chip(
                                        ui,
                                        &palette,
                                        lst.port,
                                        PortChipState::Live,
                                        &format!("Open http://127.0.0.1:{} in browser", lst.port),
                                    )
                                    .clicked()
                                    {
                                        clicked_port = Some(lst.port);
                                    }
                                }
                            },
                            |ui| {
                                if action_button(
                                    ui,
                                    &palette,
                                    Icon::DockIn,
                                    "Dock",
                                    ButtonStyle::Primary,
                                )
                                .on_hover_text("Dock terminal back into main window")
                                .clicked()
                                {
                                    dock_this = true;
                                }
                                ui.separator();
                                if action_button(
                                    ui,
                                    &palette,
                                    Icon::Clear,
                                    "Clear",
                                    ButtonStyle::Secondary,
                                )
                                .clicked()
                                {
                                    want_clear = true;
                                }
                                if action_button(
                                    ui,
                                    &palette,
                                    Icon::Zap,
                                    "Interrupt",
                                    ButtonStyle::Secondary,
                                )
                                .clicked()
                                {
                                    want_interrupt = true;
                                }
                                if enabled_action_button(
                                    ui,
                                    &palette,
                                    can_rst,
                                    Icon::Restart,
                                    "Restart",
                                    ButtonStyle::Secondary,
                                )
                                .clicked()
                                {
                                    want_restart = true;
                                }
                            },
                        );
                        if want_clear {
                            session.clear_scrollback();
                        }
                        if want_interrupt {
                            session.send_ctrl_c();
                        }
                        if want_restart {
                            if session.shell == "cmd" {
                                want_cmd_restart = true;
                            } else {
                                session.restart(false);
                            }
                        }
                    });

                egui::CentralPanel::default()
                    .frame(egui::Frame::new().fill(palette.terminal_bg))
                    .show(vctx, |ui| {
                        let _ = render_terminal(ui, session, font_size, "", false, false, &palette);
                    });
            });

            if dock_this {
                dock_ids.push(sid.clone());
            }
            if want_cmd_restart {
                restart_cmd_ids.push(sid);
            }
            if let Some(p) = clicked_port {
                open_ports.push(p);
            }
        }

        for port in open_ports {
            let _ = open::that(format!("http://127.0.0.1:{port}"));
        }
        for sid in restart_cmd_ids {
            self.pending_cmd_restart = Some(sid);
        }
        for sid in dock_ids {
            if self.popped_out_ids.remove(&sid) {
                self.select_session(&sid);
                self.set_toast("Docked terminal back to main window");
            }
        }
    }
}

impl eframe::App for PortsApp {
    fn update(&mut self, ctx: &egui::Context, frame: &mut eframe::Frame) {
        if self.main_hwnd.is_none()
            && let Some(hwnd) = hwnd_from_handle(frame)
        {
            self.main_hwnd = Some(hwnd);
            if let Some(ref tray) = self.tray {
                tray.set_main_hwnd(hwnd);
            }
        }

        // Intercept window Close (X / Alt+F4) to hide to the system tray when enabled
        if ctx.input(|i| i.viewport().close_requested())
            && !self.force_quit
            && self.config.close_to_tray
            && self.tray.is_some()
        {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            self.hide_main_window(ctx);
        }

        self.poll_tray_and_updater(ctx);

        let palette = palette_with_terminal_scheme(self.theme_mode, self.terminal_color_scheme);
        let target_anim = motion_duration(&self.config.reduced_motion, DURATION_FAST);
        if (ctx.style().animation_time - target_anim).abs() > f32::EPSILON {
            ctx.style_mut(|s| s.animation_time = target_anim);
        }
        let is_dark = self.theme_mode.is_dark();
        let is_maximized = ctx.input(|i| i.viewport().maximized.unwrap_or(false));
        let border_rgb = (palette.border.r(), palette.border.g(), palette.border.b());
        let chrome_state = (is_dark, is_maximized, border_rgb);
        if self.last_applied_chrome_state != Some(chrome_state) {
            apply_window_chrome_for_frame(frame, is_dark, is_maximized, border_rgb);
            self.last_applied_chrome_state = Some(chrome_state);
        }

        self.poll_background(ctx);
        self.handle_shortcuts(ctx);

        handle_borderless_resize(ctx, &palette, self.any_modal_open());

        // 0. Custom icon-free Material title bar at very top of window
        let active_session_name = self.active_session_id().and_then(|sid| {
            self.sessions
                .iter()
                .find(|s| s.id == sid)
                .map(|s| s.name.clone())
        });
        let tb_view = TitleBarView {
            palette: &palette,
            workspace_name: self.selected_workspace_name(),
            active_session_name: active_session_name.as_deref(),
        };
        if let Some(TitleBarAction::OpenPalette) = render_title_bar(ctx, &tb_view) {
            self.palette_open = !self.palette_open;
            self.palette_just_opened = self.palette_open;
            self.palette_query.clear();
        }

        // 1. Bottom status bar MUST come before SidePanels to span full window width
        let running_sessions = self
            .sessions
            .iter()
            .filter(|s| !matches!(s.state, SessionState::Exited | SessionState::Failed))
            .count();
        let live_ports: usize = self.sessions.iter().map(|s| s.listeners.len()).sum();
        let update_badge = self.visible_update_version().map(|v| format!("v{v}"));
        if let Some(ref tray) = self.tray {
            let status_line = format!("{running_sessions} running · {live_ports} ports");
            let tooltip = if running_sessions > 0 || live_ports > 0 {
                format!("Ports — {status_line}")
            } else {
                "Ports".to_owned()
            };
            tray.update_status(tooltip, status_line, self.window_visible, update_badge);
        }
        let sb_view = StatusBarView {
            palette: &palette,
            theme_mode: self.theme_mode,
            workspace_name: self.selected_workspace_name(),
            running_sessions,
            live_ports,
            conflict_count: self.cached_conflicts.len(),
            sidebar_visible: self.config.left_sidebar_visible,
            inspector_visible: self.config.ports_inspector_visible,
            font_size: self.config.terminal_font_size,
            update_available: self.visible_update_version(),
        };
        if let Some(sb_action) = render_status_bar(ctx, &sb_view) {
            match sb_action {
                StatusBarAction::ToggleSidebar => {
                    self.config.left_sidebar_visible = !self.config.left_sidebar_visible;
                    save(&mut self.config);
                }
                StatusBarAction::ToggleInspector => {
                    self.config.ports_inspector_visible = !self.config.ports_inspector_visible;
                    save(&mut self.config);
                }
                StatusBarAction::OpenInspector => {
                    self.config.ports_inspector_visible = true;
                    save(&mut self.config);
                }
                StatusBarAction::FontDown => {
                    self.config.terminal_font_size = (self.config.terminal_font_size - 1).max(9);
                    save(&mut self.config);
                }
                StatusBarAction::FontUp => {
                    self.config.terminal_font_size = (self.config.terminal_font_size + 1).min(20);
                    save(&mut self.config);
                }
                StatusBarAction::CycleTheme => {
                    self.set_theme_mode(ctx, self.theme_mode.next());
                }
                StatusBarAction::OpenPalette => {
                    self.palette_open = !self.palette_open;
                    self.palette_just_opened = self.palette_open;
                    self.palette_query.clear();
                }
                StatusBarAction::OpenShortcuts => {
                    self.shortcuts_open = !self.shortcuts_open;
                }
                StatusBarAction::OpenPrefs => {
                    self.prefs_open = !self.prefs_open;
                }
                StatusBarAction::OpenAbout => {
                    self.about_open = !self.about_open;
                }
                StatusBarAction::OpenUpdateModal => {
                    self.update_modal_open = !self.update_modal_open;
                }
                StatusBarAction::OpenRepo => {
                    let _ = open::that(REPO_URL);
                }
            }
        }

        // 2. Left workspace sidebar
        let (sidebar_actions, sidebar_width) = {
            let mut sview = SidebarView {
                palette: &palette,
                config: &self.config,
                nav: &self.nav,
                sessions: &self.sessions,
                conflicts: &self.cached_conflicts,
                available_shells: &self.available_shells_cache,
                selected_load_profile_idx: &mut self.selected_load_profile_idx,
            };
            render_sidebar(ctx, &mut self.brand_textures, &mut sview)
        };
        self.dispatch_sidebar_actions(sidebar_actions);

        // 3. Right Ports Inspector
        let (inspector_actions, inspector_width) = {
            let mut iview = InspectorView {
                palette: &palette,
                config: &self.config,
                nav: &self.nav,
                sessions: &self.sessions,
                external_listeners: &self.external_listeners,
                conflicts: &self.cached_conflicts,
                probe_results: &self.probe_results,
                probe_history: &self.probe_history,
                resource_history: &self.resource_history,
                port_search_query: &mut self.port_search_query,
            };
            render_inspector(ctx, &mut iview)
        };
        self.dispatch_inspector_actions(ctx, inspector_actions);

        // Persist resized sidebar / inspector widths once pointer drag finishes
        if !ctx.input(|i| i.pointer.any_down()) {
            let mut widths_changed = false;
            if self.config.left_sidebar_visible
                && let Some(w) = sidebar_width
            {
                let clamped = (w.round() as i32).clamp(240, 420);
                if (clamped - self.config.left_sidebar_width).abs() >= 2 {
                    self.config.left_sidebar_width = clamped;
                    widths_changed = true;
                }
            }
            if self.config.ports_inspector_visible
                && let Some(w) = inspector_width
            {
                let clamped = (w.round() as i32).clamp(220, 440);
                if (clamped - self.config.ports_inspector_width).abs() >= 2 {
                    self.config.ports_inspector_width = clamped;
                    widths_changed = true;
                }
            }
            if widths_changed {
                save(&mut self.config);
            }
        }

        // 4. Central terminal canvas / empty state
        self.render_center(ctx);

        // 5. Floating modals & toast
        let had_draft = self.profile_draft.is_some();
        let prev_profile_count = self.config.profiles.len();
        let default_shell = self.default_shell();
        let modal_cmds = {
            let mut mstate = ModalState {
                palette: &palette,
                theme_mode: self.theme_mode,
                terminal_color_scheme: self.terminal_color_scheme,
                available_mono_fonts: &self.available_mono_fonts,
                config: &mut self.config,
                sessions: &mut self.sessions,
                brand_textures: &mut self.brand_textures,
                default_shell,
                palette_open: &mut self.palette_open,
                palette_just_opened: &mut self.palette_just_opened,
                palette_query: &mut self.palette_query,
                shortcuts_open: &mut self.shortcuts_open,
                prefs_open: &mut self.prefs_open,
                about_open: &mut self.about_open,
                update_modal_open: &mut self.update_modal_open,
                update_state: &self.update_state,
                manage_profiles_open: &mut self.manage_profiles_open,
                profile_draft: &mut self.profile_draft,
                editing_label: &mut self.editing_label,
                pending_kill: &mut self.pending_kill,
                pending_close_session: &mut self.pending_close_session,
                pending_stop_workspace: &mut self.pending_stop_workspace,
                pending_review: &mut self.pending_review,
                pending_workspace_review: &mut self.pending_workspace_review,
                pending_cmd_restart: &mut self.pending_cmd_restart,
                toast: &self.toast,
            };
            render_modals(ctx, &mut mstate)
        };

        if (had_draft && self.profile_draft.is_none())
            || self.config.profiles.len() != prev_profile_count
        {
            self.recompute_conflicts();
        }

        for cmd in modal_cmds {
            match cmd {
                ModalCommand::OpenPrefs => self.prefs_open = true,
                ModalCommand::OpenShortcuts => self.shortcuts_open = true,
                ModalCommand::OpenAbout => self.about_open = true,
                ModalCommand::NewProfile => {
                    self.profile_draft = Some(ProfileDraft::new_blank());
                }
                ModalCommand::SetTheme(mode) => self.set_theme_mode(ctx, mode),
                ModalCommand::SetTerminalColorScheme(scheme) => {
                    self.terminal_color_scheme = scheme;
                    self.config.terminal_color_scheme = scheme.as_str().to_owned();
                    save(&mut self.config);
                    self.set_toast(format!("Terminal scheme: {}", scheme.label()));
                }
                ModalCommand::SetTerminalFontFamily(family) => {
                    self.config.terminal_font_family = family.clone();
                    install_fonts(ctx, &family);
                    save(&mut self.config);
                    self.set_toast(format!("Terminal font: {family}"));
                }
                ModalCommand::CycleTheme => self.set_theme_mode(ctx, self.theme_mode.next()),
                ModalCommand::ToggleServiceMap => {
                    self.service_map_open = !self.service_map_open;
                }
                ModalCommand::CreateAdhocDefault => {
                    let _ = self.create_adhoc_session(self.default_shell());
                }
                ModalCommand::SplitNewDefault => {
                    self.split_with_new_default();
                }
                ModalCommand::PopOutActive => {
                    if let Some(sid) = self.active_session_id() {
                        self.pop_out_or_dock_session(&sid);
                    }
                }
                ModalCommand::ToggleSidebar => {
                    self.config.left_sidebar_visible = !self.config.left_sidebar_visible;
                    save(&mut self.config);
                }
                ModalCommand::ToggleInspector => {
                    self.config.ports_inspector_visible = !self.config.ports_inspector_visible;
                    save(&mut self.config);
                }
                ModalCommand::ProbeAllManaged => self.probe_all_managed(),
                ModalCommand::SelectSession(sid) => self.select_session(&sid),
                ModalCommand::CloseSessionNow(sid) => self.close_session_now(&sid),
                ModalCommand::StopWorkspaceNow(pid) => self.stop_workspace_now(&pid),
                ModalCommand::LaunchApprovedDef(pid, def, inst) => {
                    self.launch_definition(&pid, &def, &inst, true);
                }
                ModalCommand::StartWorkspaceApproved(pid) => {
                    self.start_workspace_all(&pid, true);
                }
                ModalCommand::LoadWorkspace(pid) => self.load_workspace(&pid),
                ModalCommand::StartWorkspace(pid) => self.start_workspace_all(&pid, false),
                ModalCommand::UnpinWorkspace(pid) => {
                    self.nav.unpin(&pid);
                    self.sync_nav_to_config();
                    self.recompute_conflicts();
                }
                ModalCommand::OpenUrl(port) => {
                    let _ = open::that(format!("http://127.0.0.1:{port}"));
                }
                ModalCommand::OpenRepo => {
                    let _ = open::that(REPO_URL);
                }
                ModalCommand::CheckForUpdates => {
                    self.update_modal_open = true;
                    self.last_update_check = Some(Instant::now());
                    self.updater.check_now(true);
                }
                ModalCommand::DownloadUpdate(release) => {
                    self.updater.start_download(*release);
                }
                ModalCommand::CancelUpdateDownload => {
                    self.updater.cancel_download();
                }
                ModalCommand::InstallUpdateNow(path) => match launch_installer(&path) {
                    Ok(()) => {
                        self.quit_app_now(ctx);
                    }
                    Err(e) => {
                        self.set_toast(e);
                    }
                },
                ModalCommand::SkipUpdateVersion(ver) => {
                    self.config.skipped_update_version = ver.clone();
                    save(&mut self.config);
                    self.set_toast(format!("Skipped update v{ver}"));
                }
                ModalCommand::OpenReleaseUrl(url) => {
                    let _ = open::that(url);
                }
                ModalCommand::SetStartup {
                    enabled,
                    start_in_background,
                } => match set_startup_enabled(enabled, start_in_background) {
                    Ok(()) => {
                        self.config.launch_at_startup = enabled;
                        self.config.start_in_background = start_in_background;
                        save(&mut self.config);
                        self.set_toast(if enabled {
                            "Enabled launch on Windows startup"
                        } else {
                            "Disabled launch on Windows startup"
                        });
                    }
                    Err(e) => {
                        self.set_toast(e);
                    }
                },
                ModalCommand::HideToTray => {
                    self.hide_main_window(ctx);
                }
                ModalCommand::QuitApp => {
                    self.quit_app_now(ctx);
                }
                ModalCommand::Toast(msg) => self.set_toast(msg),
            }
        }

        // 6. Pop-out separate terminal windows
        self.prune_split_and_popouts();
        self.render_popped_out_windows(ctx);
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        if let Some(ref mut tray) = self.tray {
            tray.shutdown();
        }
        self.poll_stop.store(true, Ordering::Relaxed);
        self.probe_pool.close();
        for s in &mut self.sessions {
            s.close();
        }
        if let Some(h) = self.poll_thread.take() {
            let _ = h.join();
        }
    }
}

/// Partition `area` into 1..=4 non-overlapping split-screen pane rectangles.
pub(crate) fn compute_split_grid_rects(area: Rect, count: usize, gap: f32) -> Vec<Rect> {
    match count {
        0 => Vec::new(),
        1 => vec![area],
        2 => {
            let half_w = ((area.width() - gap) * 0.5).max(1.0);
            vec![
                Rect::from_min_max(area.min, Pos2::new(area.left() + half_w, area.bottom())),
                Rect::from_min_max(Pos2::new(area.left() + half_w + gap, area.top()), area.max),
            ]
        }
        3 => {
            let half_w = ((area.width() - gap) * 0.5).max(1.0);
            let half_h = ((area.height() - gap) * 0.5).max(1.0);
            vec![
                Rect::from_min_max(area.min, Pos2::new(area.left() + half_w, area.top() + half_h)),
                Rect::from_min_max(
                    Pos2::new(area.left() + half_w + gap, area.top()),
                    Pos2::new(area.right(), area.top() + half_h),
                ),
                Rect::from_min_max(Pos2::new(area.left(), area.top() + half_h + gap), area.max),
            ]
        }
        _ => {
            let half_w = ((area.width() - gap) * 0.5).max(1.0);
            let half_h = ((area.height() - gap) * 0.5).max(1.0);
            vec![
                Rect::from_min_max(area.min, Pos2::new(area.left() + half_w, area.top() + half_h)),
                Rect::from_min_max(
                    Pos2::new(area.left() + half_w + gap, area.top()),
                    Pos2::new(area.right(), area.top() + half_h),
                ),
                Rect::from_min_max(
                    Pos2::new(area.left(), area.top() + half_h + gap),
                    Pos2::new(area.left() + half_w, area.bottom()),
                ),
                Rect::from_min_max(
                    Pos2::new(area.left() + half_w + gap, area.top() + half_h + gap),
                    area.max,
                ),
            ]
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn split_grid_rects_partition_area_without_overlap() {
        let area = Rect::from_min_size(Pos2::new(10.0, 20.0), Vec2::new(1000.0, 600.0));
        for count in 1..=4 {
            let rects = compute_split_grid_rects(area, count, 4.0);
            assert_eq!(rects.len(), count);
            for (i, r) in rects.iter().enumerate() {
                assert!(r.width() > 0.0 && r.height() > 0.0);
                assert!(r.left() >= area.left() - 0.01 && r.right() <= area.right() + 0.01);
                assert!(r.top() >= area.top() - 0.01 && r.bottom() <= area.bottom() + 0.01);
                for other in &rects[i + 1..] {
                    assert!(!r.intersects(*other), "pane {i} overlapped another pane for count={count}");
                }
            }
        }
    }
}
