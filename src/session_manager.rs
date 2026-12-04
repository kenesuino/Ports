//! Terminal session lifecycle, VT100 state, prompt readiness, and restart logic.

use crate::port_monitor::Listener;
use crate::profiles::{ACCENTS, new_id};
use crate::pty_session::{DescendantInfo, PtySession, available_shells};
use crate::shell_protocol::PromptParser;
use crate::workspace_navigation::SessionAge;
use std::collections::HashSet;
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SessionState {
    Starting,
    Ready,
    Running,
    Stopping,
    Exited,
    Failed,
}

impl SessionState {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Starting => "starting",
            Self::Ready => "ready",
            Self::Running => "running",
            Self::Stopping => "stopping",
            Self::Exited => "exited",
            Self::Failed => "failed",
        }
    }
}

pub struct TerminalSession {
    pub id: String,
    pub definition_id: String,
    pub profile_id: String,
    pub instance_id: String,
    pub name: String,
    pub shell: String,
    pub cwd: String,
    pub startup_cmd: String,
    pub restart_cmd: String,
    pub distro: String,
    pub accent: String,
    pub expected_ports: Vec<u16>,
    pub auto_restart: bool,
    pub watchdog_next_restart: Option<Instant>,
    pub watchdog_crash_times: Vec<Instant>,
    pub watchdog_paused: bool,
    pub user_stopped: bool,
    pub age: SessionAge,
    pub state: SessionState,
    pub current_cwd: String,
    pub last_error: String,
    pub children: Vec<DescendantInfo>,
    pub listeners: Vec<Listener>,
    pub parser: Arc<Mutex<vt100::Parser>>,
    pub scrollback_lines: usize,
    pub scroll_offset: usize,
    pub prompt_seen: bool,
    startup_pending: bool,
    restart_pending: bool,
    restart_command: String,
    deadline: Option<Instant>,
    token: String,
    prompt_parser: Arc<Mutex<PromptParser>>,
    pty: Option<Arc<PtySession>>,
    exited_flag: Arc<Mutex<bool>>,
    prompt_queue: Arc<Mutex<Vec<String>>>,
    wakeup: Option<Arc<dyn Fn() + Send + Sync>>,
}

impl TerminalSession {
    pub fn new(
        name: impl Into<String>,
        shell: impl Into<String>,
        cwd: impl Into<String>,
        startup_cmd: impl Into<String>,
        distro: impl Into<String>,
        scrollback_lines: usize,
    ) -> Self {
        let startup = startup_cmd.into();
        let token = new_id();
        Self {
            id: new_id(),
            definition_id: new_id(),
            profile_id: String::new(),
            instance_id: String::new(),
            name: name.into(),
            shell: shell.into(),
            cwd: cwd.into(),
            startup_cmd: startup.clone(),
            restart_cmd: startup.clone(),
            distro: distro.into(),
            accent: ACCENTS[0].to_owned(),
            expected_ports: Vec::new(),
            auto_restart: false,
            watchdog_next_restart: None,
            watchdog_crash_times: Vec::new(),
            watchdog_paused: false,
            user_stopped: false,
            age: SessionAge::new(),
            state: SessionState::Starting,
            current_cwd: String::new(),
            last_error: String::new(),
            children: Vec::new(),
            listeners: Vec::new(),
            parser: Arc::new(Mutex::new(vt100::Parser::new(30, 120, scrollback_lines))),
            scrollback_lines,
            scroll_offset: 0,
            prompt_seen: false,
            startup_pending: !startup.is_empty(),
            restart_pending: false,
            restart_command: String::new(),
            deadline: None,
            prompt_parser: Arc::new(Mutex::new(PromptParser::new(&token))),
            token,
            pty: None,
            exited_flag: Arc::new(Mutex::new(false)),
            prompt_queue: Arc::new(Mutex::new(Vec::new())),
            wakeup: None,
        }
    }

    /// Registers a UI wake-up callback invoked when PTY output arrives or the session exits.
    pub fn set_wakeup<F: Fn() + Send + Sync + 'static>(&mut self, cb: F) {
        self.wakeup = Some(Arc::new(cb));
    }

    pub fn label_scope(&self) -> String {
        if self.profile_id.is_empty() {
            self.definition_id.clone()
        } else {
            format!("profile/{}/{}", self.profile_id, self.definition_id)
        }
    }

    pub fn pty_pid(&self) -> Option<u32> {
        self.pty.as_ref().and_then(|p| p.pid)
    }

    pub fn descendant_pids(&self) -> HashSet<u32> {
        self.children.iter().map(|c| c.pid).collect()
    }

    pub fn refresh_descendants(&mut self) -> Vec<DescendantInfo> {
        if let Some(ref pty) = self.pty {
            let infos = pty.descendant_infos();
            self.children = infos.clone();
            infos
        } else {
            Vec::new()
        }
    }

    pub fn start(&mut self, cols: u16, rows: u16) {
        self.state = SessionState::Starting;
        self.last_error.clear();
        self.deadline = Some(Instant::now() + Duration::from_secs(30));
        if let Ok(mut g) = self.exited_flag.lock() {
            *g = false;
        }

        let shells = available_shells();
        if !shells.iter().any(|(k, _)| *k == self.shell) {
            self.state = SessionState::Failed;
            self.last_error = format!("Shell unavailable: {}", self.shell);
            self.deadline = None;
            return;
        }
        if self.shell != "wsl" && !self.cwd.is_empty() && !Path::new(&self.cwd).is_dir() {
            self.state = SessionState::Failed;
            self.last_error = format!("Folder not found: {}", self.cwd);
            self.deadline = None;
            return;
        }

        let args = self.build_launch_args();
        let parser = Arc::clone(&self.parser);
        let prompt_parser = Arc::clone(&self.prompt_parser);
        let prompt_queue = Arc::clone(&self.prompt_queue);
        let exited_flag = Arc::clone(&self.exited_flag);
        let wakeup_data = self.wakeup.clone();
        let wakeup_exit = self.wakeup.clone();

        match PtySession::spawn(
            &self.shell,
            &self.cwd,
            &self.distro,
            &args,
            cols,
            rows,
            move |bytes| {
                let (clean, prompts) = if let Ok(mut pp) = prompt_parser.lock() {
                    pp.feed(bytes)
                } else {
                    (bytes.to_vec(), Vec::new())
                };
                if !clean.is_empty()
                    && let Ok(mut vt) = parser.lock()
                {
                    vt.process(&clean);
                }
                if !prompts.is_empty()
                    && let Ok(mut q) = prompt_queue.lock()
                {
                    q.extend(prompts);
                }
                if let Some(ref wake) = wakeup_data {
                    wake();
                }
            },
            move || {
                if let Ok(mut g) = exited_flag.lock() {
                    *g = true;
                }
                if let Some(ref wake) = wakeup_exit {
                    wake();
                }
            },
        ) {
            Ok(pty) => {
                if !pty.attribution_error.is_empty() {
                    self.last_error = pty.attribution_error.clone();
                }
                self.pty = Some(Arc::new(pty));
                self.age.reset();
                self.age.start();
            }
            Err(err) => {
                self.state = SessionState::Failed;
                self.last_error = err;
                self.deadline = None;
            }
        }
    }

    fn build_launch_args(&self) -> Vec<String> {
        match self.shell.as_str() {
            "pwsh" | "powershell" => {
                let fn_def = format!(
                    "$global:PortsPromptToken = '{}'; \
                     $global:PortsOriginalPrompt = $function:prompt; \
                     function global:prompt {{ \
                       $loc = $ExecutionContext.SessionState.Path.CurrentFileSystemLocation.Path; \
                       $enc = [Convert]::ToBase64String([Text.Encoding]::UTF8.GetBytes($loc)); \
                       [Console]::Write(([char]27) + ']777;ports;' + $global:PortsPromptToken + ';ready;' + $enc + ([char]7)); \
                       if ($global:PortsOriginalPrompt) {{ & $global:PortsOriginalPrompt }} else {{ \"PS $loc> \" }} \
                     }}",
                    self.token
                );
                vec!["-NoLogo".into(), "-NoExit".into(), "-Command".into(), fn_def]
            }
            "cmd" => {
                let marker = format!("$E]777;ports;{};ready;\x07", self.token);
                vec!["/Q".into(), "/K".into(), format!("prompt {marker}$P$G")]
            }
            "wsl" => {
                let mut args = Vec::new();
                if !self.distro.is_empty() {
                    args.push("-d".into());
                    args.push(self.distro.clone());
                }
                let cd_cmd = if self.cwd.is_empty() {
                    "cd -- \"$HOME\"".to_owned()
                } else {
                    format!("cd -- '{}'", self.cwd.replace('\'', "'\\''"))
                };
                let bash_cmd = format!(
                    "{cd_cmd} || exit; export PORTS_TOKEN={}; \
                     PROMPT_COMMAND=\"printf '\\033]777;ports;%s;ready;%s\\007' \\\"\\$PORTS_TOKEN\\\" \\\"\\$(printf %s \\\"\\$PWD\\\" | base64 -w0)\\\"${{PROMPT_COMMAND:+; $PROMPT_COMMAND}}\"; \
                     exec bash -i",
                    self.token
                );
                args.push("--".into());
                args.push("bash".into());
                args.push("-c".into());
                args.push(bash_cmd);
                args
            }
            _ => Vec::new(),
        }
    }

    /// Process queued prompt markers, exit events, and readiness timeouts on the UI tick.
    pub fn poll_events(&mut self) -> bool {
        let mut changed = false;

        let exited = self.exited_flag.lock().map(|g| *g).unwrap_or(false);
        if exited && !matches!(self.state, SessionState::Exited | SessionState::Failed) {
            self.age.stop();
            self.state = SessionState::Exited;
            self.startup_pending = false;
            self.restart_pending = false;
            self.deadline = None;
            if self.auto_restart && !self.user_stopped && !self.watchdog_paused {
                self.schedule_watchdog();
            }
            changed = true;
        }

        let prompts = if let Ok(mut q) = self.prompt_queue.lock() {
            std::mem::take(&mut *q)
        } else {
            Vec::new()
        };

        for cwd in prompts {
            changed = true;
            self.prompt_seen = true;
            if !cwd.is_empty() {
                self.current_cwd = cwd;
            }
            self.deadline = None;
            self.state = SessionState::Ready;
            if self.startup_pending {
                self.startup_pending = false;
                let cmd = self.startup_cmd.clone();
                self.execute(&cmd);
            } else if self.restart_pending && self.shell != "cmd" {
                let cmd = self.restart_command.clone();
                self.restart_pending = false;
                self.execute(&cmd);
            }
        }

        if let Some(dl) = self.deadline
            && Instant::now() >= dl
        {
            self.deadline = None;
            self.restart_pending = false;
            self.startup_pending = false;
            self.last_error = "Shell readiness timed out; command was not replayed".to_owned();
            if self.state == SessionState::Starting {
                self.state = SessionState::Failed;
            }
            changed = true;
        }

        changed
    }

    fn execute(&mut self, command: &str) {
        if command.is_empty() {
            return;
        }
        if let Some(ref pty) = self.pty {
            self.state = SessionState::Running;
            pty.write_str(&format!("{command}\r"));
        }
    }

    pub fn write_input(&mut self, text: &str) {
        if self.restart_pending {
            self.restart_pending = false;
            self.last_error = "Restart cancelled by keyboard input".to_owned();
            self.deadline = None;
        }
        if self.startup_pending {
            self.startup_pending = false;
            self.last_error = "Startup command cancelled by keyboard input".to_owned();
        }
        if text.contains('\r') {
            self.state = SessionState::Running;
        }
        if let Some(ref pty) = self.pty {
            pty.write_str(text);
        }
    }

    pub fn resize(&self, cols: u16, rows: u16) {
        if let Ok(mut vt) = self.parser.lock() {
            vt.set_size(rows.max(2), cols.max(2));
        }
        if let Some(ref pty) = self.pty {
            pty.resize(cols, rows);
        }
    }

    pub fn send_ctrl_c(&self) {
        if let Some(ref pty) = self.pty {
            pty.send_ctrl_c();
        }
    }

    pub fn clear_scrollback(&mut self) {
        self.scroll_offset = 0;
        if let Ok(mut vt) = self.parser.lock() {
            vt.process(b"\x1b[3J\x1b[2J\x1b[H");
        }
    }

    pub fn can_restart(&self) -> bool {
        !self.restart_cmd.is_empty()
            && !matches!(
                self.state,
                SessionState::Starting
                    | SessionState::Stopping
                    | SessionState::Exited
                    | SessionState::Failed
            )
            && !self.restart_pending
    }

    pub fn restart_reason(&self) -> String {
        if self.restart_cmd.is_empty() {
            return "Set an explicit restart command in the terminal/profile editor".to_owned();
        }
        if self.restart_pending {
            return "Waiting for shell prompt; keyboard input cancels replay".to_owned();
        }
        if self.shell == "cmd" {
            return "CMD requires confirmation that the shell prompt is ready".to_owned();
        }
        if self.can_restart() {
            String::new()
        } else {
            format!("Session {}", self.state.as_str())
        }
    }

    pub fn restart(&mut self, confirmed: bool) {
        if !self.can_restart() || self.pty.is_none() {
            return;
        }
        if self.shell == "cmd" && !confirmed {
            self.last_error =
                "Send Ctrl+C, then confirm CMD prompt readiness before running".to_owned();
            return;
        }
        let mut command = self.restart_cmd.clone();
        if matches!(self.shell.as_str(), "pwsh" | "powershell") && !self.cwd.is_empty() {
            let folder = self.cwd.replace('\'', "''");
            command = format!("Set-Location -LiteralPath '{folder}'; {command}");
        } else if self.shell == "cmd" && !self.cwd.is_empty() {
            command = format!("cd /d \"{}\" && {command}", self.cwd);
        }

        if self.shell == "cmd" || self.state == SessionState::Ready {
            self.execute(&command);
        } else {
            self.restart_pending = true;
            self.restart_command = command;
            self.state = SessionState::Stopping;
            self.deadline = Some(Instant::now() + Duration::from_secs(10));
            self.send_ctrl_c();
        }
    }

    pub fn protected_pids(&self) -> HashSet<u32> {
        let mut set = HashSet::new();
        if let Some(pid) = self.pty_pid() {
            set.insert(pid);
        }
        set
    }

    pub fn schedule_watchdog(&mut self) {
        let now = Instant::now();
        self.watchdog_crash_times
            .retain(|t| now.saturating_duration_since(*t) < Duration::from_secs(60));
        self.watchdog_crash_times.push(now);
        if self.watchdog_crash_times.len() > 5 {
            self.watchdog_paused = true;
            self.watchdog_next_restart = None;
            return;
        }
        let backoff_secs = match self.watchdog_crash_times.len() {
            1 => 2,
            2 => 5,
            _ => 10,
        };
        self.watchdog_next_restart = Some(now + Duration::from_secs(backoff_secs));
    }

    pub fn cancel_watchdog(&mut self) {
        self.watchdog_next_restart = None;
        self.watchdog_paused = true;
    }

    pub fn watchdog_countdown_secs(&self) -> Option<u64> {
        let target = self.watchdog_next_restart?;
        let now = Instant::now();
        if target <= now {
            Some(0)
        } else {
            Some(target.duration_since(now).as_secs().saturating_add(1))
        }
    }

    /// If the watchdog countdown has elapsed, restart the PTY session cleanly.
    pub fn tick_watchdog(&mut self) -> bool {
        let Some(target) = self.watchdog_next_restart else {
            return false;
        };
        if Instant::now() < target {
            return false;
        }
        self.watchdog_next_restart = None;
        self.user_stopped = false;
        if let Ok(mut f) = self.exited_flag.lock() {
            *f = false;
        }
        self.startup_pending = !self.startup_cmd.is_empty();
        self.restart_pending = false;
        self.prompt_seen = false;
        self.age = SessionAge::new();
        self.state = SessionState::Starting;
        self.start(120, 30);
        true
    }

    pub fn close(&mut self) {
        self.user_stopped = true;
        self.watchdog_next_restart = None;
        self.age.stop();
        self.startup_pending = false;
        self.restart_pending = false;
        self.deadline = None;
        if let Some(pty) = self.pty.take() {
            pty.close();
        }
        self.state = SessionState::Exited;
    }
}

impl Drop for TerminalSession {
    fn drop(&mut self) {
        self.close();
    }
}
