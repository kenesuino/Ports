//! Modular desktop UI panels and shared view/action types for `Ports`.

pub mod empty_state;
pub mod header;
pub mod inspector;
pub mod modals;
pub mod motion;
pub mod service_map;
pub mod sidebar;
pub mod status_bar;
pub mod title_bar;

pub const REPO_URL: &str = "https://github.com/kenesuino/Ports";
pub const REPO_LABEL: &str = "github.com/kenesuino/Ports";

pub fn shell_display_name(key: &str) -> &'static str {
    match key {
        "pwsh" => "PowerShell 7",
        "powershell" => "Windows PowerShell",
        "cmd" => "Command Prompt",
        "wsl" => "WSL",
        _ => "Terminal",
    }
}

pub fn shell_icon(key: &str) -> crate::icons::Icon {
    match key {
        "pwsh" | "powershell" => crate::icons::Icon::ShellPwsh,
        "cmd" => crate::icons::Icon::ShellCmd,
        "wsl" => crate::icons::Icon::ShellWsl,
        _ => crate::icons::Icon::Terminal,
    }
}

use crate::port_monitor::OwnerIdentity;
use crate::profiles::{TerminalProfile, WorkspaceProfile, format_expected_ports_csv};
use crate::pty_session::available_shells;
use std::collections::HashSet;

#[derive(Clone)]
pub struct PendingKill {
    pub owner: OwnerIdentity,
    pub port: u16,
    pub address: String,
    pub protected_pids: HashSet<u32>,
}

#[derive(Clone)]
pub struct PendingReview {
    pub profile_id: String,
    pub definition: TerminalProfile,
    pub instance_id: String,
}

#[derive(Clone)]
pub struct PendingWorkspaceReview {
    pub profile_id: String,
    pub profile_name: String,
    pub definitions: Vec<TerminalProfile>,
}

#[derive(Clone)]
pub struct PendingStopWorkspace {
    pub profile_id: String,
    pub profile_name: String,
    pub running_count: usize,
}

pub struct TerminalDraft {
    pub profile: TerminalProfile,
    pub expected_ports_text: String,
    pub ports_error: Option<String>,
}

impl TerminalDraft {
    pub fn from_terminal(t: TerminalProfile) -> Self {
        let expected_ports_text = format_expected_ports_csv(&t.expected_ports);
        Self {
            profile: t,
            expected_ports_text,
            ports_error: None,
        }
    }
}

pub struct ProfileDraft {
    pub editing_id: Option<String>,
    pub name: String,
    pub terminals: Vec<TerminalDraft>,
}

impl ProfileDraft {
    pub fn new_blank() -> Self {
        let default_shell = available_shells()
            .first()
            .map(|(k, _)| (*k).to_owned())
            .unwrap_or_else(|| "cmd".to_owned());
        Self {
            editing_id: None,
            name: "New Workspace".to_owned(),
            terminals: vec![TerminalDraft::from_terminal(TerminalProfile {
                name: "Terminal".to_owned(),
                shell: default_shell,
                ..Default::default()
            })],
        }
    }

    pub fn from_profile(p: &WorkspaceProfile) -> Self {
        Self {
            editing_id: Some(p.id.clone()),
            name: p.name.clone(),
            terminals: p
                .terminals
                .iter()
                .cloned()
                .map(TerminalDraft::from_terminal)
                .collect(),
        }
    }
}

pub enum SidebarAction {
    Collapse,
    NewProfile,
    OpenManageProfiles,
    LoadProfile(String),
    ToggleExpand(String),
    SelectWorkspace(String),
    Unpin(String),
    EditProfile(WorkspaceProfile),
    StartAll(String),
    StopAll(String),
    RestartAll(String),
    StartDef(String, TerminalProfile, String),
    StartCopy(String, TerminalProfile),
    RestartSession(String),
    SelectSession(String),
    CloseSession(String),
    CreateAdhoc(String),
    OpenPort(u16),
    FocusInspector,
    OpenRepo,
}

pub enum HeaderAction {
    ToggleSidebar,
    ToggleInspector,
    ToggleServiceMap,
    CancelWatchdog(String),
    RestartSession(String),
    InterruptSession(String),
    ClearSession(String),
    CloseSession(String),
    SelectSession(String),
    CreateAdhocDefault,
    CreateAdhocShell(String),
    SplitNewDefault,
    ToggleSplitSession(String),
    PopOutSession(String),
    CopyText(String, String),
    OpenPort(u16),
    FocusInspector,
}

pub enum InspectorAction {
    Close,
    SetScope(String),
    ToggleExternalGroup,
    ToggleAutoProbe,
    ProbeAllManaged,
    JumpToSession(String),
    OpenUrl(u16),
    CopyUrl(u16),
    CopyPid(u32),
    ProbePort {
        key: String,
        port: u16,
        host: String,
    },
    RequestKill(PendingKill),
    EditLabel {
        scope: String,
        port: u16,
        current: String,
    },
}

pub enum StatusBarAction {
    ToggleSidebar,
    ToggleInspector,
    OpenInspector,
    FontDown,
    FontUp,
    CycleTheme,
    OpenPalette,
    OpenShortcuts,
    OpenPrefs,
    OpenAbout,
    OpenUpdateModal,
    OpenRepo,
}

pub enum EmptyStateAction {
    NewTerminal,
    NewWorkspace,
    StartWorkspace(String),
    OpenRepo,
}

pub enum ServiceMapAction {
    CloseMap,
    SelectSession(String),
    StartAllWorkspace(String),
    StopAllWorkspace(String),
    StartDefinition(String, Box<TerminalProfile>, String),
    OpenPort(u16),
}
