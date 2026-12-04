//! Versioned config (`%APPDATA%/Ports/config.json`) with atomic writes and corrupt-file recovery.

use crate::profiles::{ACCENTS, WorkspaceProfile, new_id, validate_identifier, validate_text};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashSet};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

pub const SCHEMA_VERSION: u32 = 2;
pub const MAX_SESSIONS: usize = 64;
pub const MAX_LABEL_LEN: usize = 120;

pub const DEFAULT_PROCESS_DENYLIST: &[&str] = &[
    "system",
    "registry",
    "smss.exe",
    "csrss.exe",
    "wininit.exe",
    "services.exe",
    "lsass.exe",
    "svchost.exe",
    "winlogon.exe",
    "dwm.exe",
    "spoolsv.exe",
    "searchhost.exe",
    "sihost.exe",
    "fontdrvhost.exe",
    "memory compression",
];

pub fn config_dir() -> PathBuf {
    let base = std::env::var_os("APPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            let home = std::env::var_os("USERPROFILE")
                .or_else(|| std::env::var_os("HOME"))
                .map(PathBuf::from)
                .unwrap_or_else(|| PathBuf::from("."));
            home.join("AppData").join("Roaming")
        });
    base.join("Ports")
}

pub fn config_path() -> PathBuf {
    config_dir().join("config.json")
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SavedSession {
    pub name: String,
    pub shell: String,
    pub cwd: String,
    pub startup_cmd: String,
    pub distro: String,
    pub id: String,
    pub restart_cmd: String,
    pub workspace_profile_id: String,
    pub terminal_profile_id: String,
    pub instance_id: String,
    pub accent: String,
}

impl Default for SavedSession {
    fn default() -> Self {
        Self {
            name: "Terminal".to_owned(),
            shell: "pwsh".to_owned(),
            cwd: String::new(),
            startup_cmd: String::new(),
            distro: String::new(),
            id: new_id(),
            restart_cmd: String::new(),
            workspace_profile_id: String::new(),
            terminal_profile_id: String::new(),
            instance_id: String::new(),
            accent: ACCENTS[0].to_owned(),
        }
    }
}

impl SavedSession {
    pub fn from_json_value(val: &serde_json::Value) -> Result<Self, String> {
        let obj = val
            .as_object()
            .ok_or_else(|| "Invalid saved terminal".to_owned())?;
        let mut shell = obj
            .get("shell")
            .and_then(|v| v.as_str())
            .unwrap_or("pwsh")
            .to_owned();
        if !matches!(shell.as_str(), "pwsh" | "powershell" | "cmd" | "wsl") {
            shell = "pwsh".to_owned();
        }
        let name = validate_text(
            obj.get("name")
                .and_then(|v| v.as_str())
                .unwrap_or("Terminal"),
            120,
        )?;
        let cwd = validate_text(obj.get("cwd").and_then(|v| v.as_str()).unwrap_or(""), 4096)?;

        let mut res = Self {
            name,
            shell,
            cwd,
            id: match obj.get("id") {
                None | Some(serde_json::Value::Null) => new_id(),
                Some(serde_json::Value::String(s)) => validate_identifier(Some(s))?,
                Some(_) => return Err("ID must be a UUID string".to_owned()),
            },
            ..Default::default()
        };

        for (key, target) in [
            ("startup_cmd", &mut res.startup_cmd),
            ("restart_cmd", &mut res.restart_cmd),
            ("distro", &mut res.distro),
            ("workspace_profile_id", &mut res.workspace_profile_id),
            ("terminal_profile_id", &mut res.terminal_profile_id),
            ("instance_id", &mut res.instance_id),
            ("accent", &mut res.accent),
        ] {
            if let Some(v) = obj.get(key) {
                let s = v
                    .as_str()
                    .ok_or_else(|| "Invalid or oversized text field".to_owned())?;
                *target = validate_text(s, 4096)?;
            }
        }
        if !crate::profiles::valid_accent(&res.accent) {
            res.accent = ACCENTS[0].to_owned();
        }
        Ok(res)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Config {
    pub port_labels: BTreeMap<String, String>,
    pub process_denylist: Vec<String>,
    pub process_allowlist: Vec<String>,
    pub saved_sessions: Vec<SavedSession>,
    pub profiles: Vec<WorkspaceProfile>,
    pub scrollback_lines: u32,
    pub terminal_font_size: u16,
    pub copy_on_select: bool,
    pub rail_collapsed: bool,
    pub external_group_open: bool,
    pub workspace_panel_visible: bool,
    pub workspace_panel_width: i32,
    pub restore_layout: bool,
    pub probe_interval: u32,
    pub geometry: String,
    pub splitter: String,
    pub view_mode: String,
    pub reduced_motion: String,
    pub loaded_workspace_ids: Option<Vec<String>>,
    pub expanded_workspace_ids: Vec<String>,
    pub selected_workspace_id: String,
    pub left_sidebar_visible: bool,
    pub left_sidebar_width: i32,
    pub ports_inspector_visible: bool,
    pub ports_inspector_width: i32,
    pub managed_ports_scope: String,
    pub theme_mode: String,
    pub terminal_color_scheme: String,
    pub terminal_font_family: String,
    pub auto_probe_managed: bool,
    pub max_split_panes: u8,
    pub close_to_tray: bool,
    pub launch_at_startup: bool,
    pub start_in_background: bool,
    pub auto_check_updates: bool,
    pub skipped_update_version: String,
    pub warning: String,
    pub last_error: String,
    pub read_only: bool,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            port_labels: BTreeMap::new(),
            process_denylist: DEFAULT_PROCESS_DENYLIST
                .iter()
                .map(|s| (*s).to_owned())
                .collect(),
            process_allowlist: Vec::new(),
            saved_sessions: Vec::new(),
            profiles: Vec::new(),
            scrollback_lines: 10_000,
            terminal_font_size: 13,
            copy_on_select: true,
            rail_collapsed: false,
            external_group_open: false,
            workspace_panel_visible: true,
            workspace_panel_width: 240,
            restore_layout: false,
            probe_interval: 5,
            geometry: String::new(),
            splitter: String::new(),
            view_mode: "tabs".to_owned(),
            reduced_motion: "system".to_owned(),
            loaded_workspace_ids: None,
            expanded_workspace_ids: Vec::new(),
            selected_workspace_id: "@other".to_owned(),
            left_sidebar_visible: true,
            left_sidebar_width: 260,
            ports_inspector_visible: true,
            ports_inspector_width: 280,
            managed_ports_scope: "selected".to_owned(),
            theme_mode: "material_black".to_owned(),
            terminal_color_scheme: "match_ui".to_owned(),
            terminal_font_family: "Default".to_owned(),
            auto_probe_managed: false,
            max_split_panes: 4,
            close_to_tray: true,
            launch_at_startup: false,
            start_in_background: true,
            auto_check_updates: true,
            skipped_update_version: String::new(),
            warning: String::new(),
            last_error: String::new(),
            read_only: false,
        }
    }
}

impl Config {
    pub fn label_key(&self, scope: &str, port: u16) -> String {
        format!("{scope}:{port}")
    }

    pub fn get_label(&self, scope: &str, port: u16) -> &str {
        self.port_labels
            .get(&self.label_key(scope, port))
            .map(|s| s.as_str())
            .unwrap_or("")
    }

    pub fn set_label(&mut self, scope: &str, port: u16, label: &str) {
        let key = self.label_key(scope, port);
        let trimmed: String = label.trim().chars().take(MAX_LABEL_LEN).collect();
        if trimmed.is_empty() {
            self.port_labels.remove(&key);
        } else {
            self.port_labels.insert(key, trimmed);
        }
    }
}

pub fn load() -> Config {
    load_from(&config_path())
}

pub fn load_from(path: &Path) -> Config {
    match try_load(path) {
        Ok(cfg) => cfg,
        Err(err) => Config {
            warning: format!("Config retained for recovery: {err}"),
            read_only: true,
            ..Default::default()
        },
    }
}

fn dedup_preserve(items: Vec<String>) -> Vec<String> {
    let mut seen = HashSet::new();
    let mut out = Vec::with_capacity(items.len());
    for item in items {
        if seen.insert(item.clone()) {
            out.push(item);
        }
    }
    out
}

fn parse_id_list(val: &serde_json::Value) -> Result<Vec<String>, String> {
    let arr = val
        .as_array()
        .ok_or_else(|| "Invalid workspace navigation IDs".to_owned())?;
    if arr.len() > 128 {
        return Err("Invalid workspace navigation IDs".to_owned());
    }
    let mut out = Vec::with_capacity(arr.len());
    for item in arr {
        let s = item
            .as_str()
            .ok_or_else(|| "Invalid workspace navigation IDs".to_owned())?;
        out.push(s.to_owned());
    }
    Ok(dedup_preserve(out))
}

fn try_load(path: &Path) -> Result<Config, String> {
    let mut cfg = Config::default();
    if !path.exists() {
        return Ok(cfg);
    }
    let meta = std::fs::metadata(path).map_err(|e| e.to_string())?;
    if meta.len() > 2 * 1024 * 1024 {
        return Err("Config exceeds 2 MiB".to_owned());
    }
    let raw_text = std::fs::read_to_string(path).map_err(|e| e.to_string())?;
    let data: serde_json::Value = serde_json::from_str(&raw_text).map_err(|e| e.to_string())?;
    let obj = data
        .as_object()
        .ok_or_else(|| "Unsupported config version".to_owned())?;
    let version = obj
        .get("version")
        .and_then(|v| v.as_i64())
        .filter(|v| *v == 1 || *v == 2)
        .ok_or_else(|| "Unsupported config version".to_owned())?;
    let _ = version;

    for (key, target) in [
        ("process_denylist", &mut cfg.process_denylist),
        ("process_allowlist", &mut cfg.process_allowlist),
    ] {
        if let Some(val) = obj.get(key) {
            let arr = val.as_array().ok_or_else(|| format!("Invalid {key}"))?;
            if arr.len() > 256 {
                return Err(format!("Invalid {key}"));
            }
            let mut cleaned = Vec::new();
            for item in arr {
                let s = item.as_str().ok_or_else(|| format!("Invalid {key}"))?;
                if s.chars().count() > 120 {
                    return Err(format!("Invalid {key}"));
                }
                let t = s.trim().to_lowercase();
                if !t.is_empty() {
                    cleaned.push(t);
                }
            }
            *target = cleaned;
        }
    }

    if let Some(val) = obj.get("port_labels") {
        let map = val
            .as_object()
            .ok_or_else(|| "Invalid labels".to_owned())?;
        if map.len() > 4096 {
            return Err("Invalid labels".to_owned());
        }
        for (k, v) in map {
            let v_str = v.as_str().ok_or_else(|| "Invalid labels".to_owned())?;
            cfg.port_labels
                .insert(validate_text(k, 4096)?, validate_text(v_str, 120)?);
        }
    }

    if let Some(val) = obj.get("saved_sessions") {
        let arr = val
            .as_array()
            .ok_or_else(|| "Invalid saved sessions".to_owned())?;
        if arr.len() > MAX_SESSIONS {
            return Err("Invalid saved sessions".to_owned());
        }
        for item in arr {
            if item.is_object() {
                cfg.saved_sessions
                    .push(SavedSession::from_json_value(item)?);
            }
        }
    }

    if let Some(val) = obj.get("profiles") {
        let arr = val
            .as_array()
            .ok_or_else(|| "Invalid workspace count".to_owned())?;
        if arr.len() > 128 {
            return Err("Invalid workspace count".to_owned());
        }
        let mut seen = HashSet::new();
        for item in arr {
            let profile = WorkspaceProfile::from_json_value(item)?;
            if !seen.insert(profile.id.clone()) {
                return Err("Duplicate workspace IDs".to_owned());
            }
            cfg.profiles.push(profile);
        }
    }

    if let Some(val) = obj.get("scrollback_lines") {
        let lines = val
            .as_i64()
            .filter(|_| !val.is_f64() && !val.is_boolean())
            .ok_or_else(|| "Invalid scrollback limit".to_owned())?;
        if !(100..=100_000).contains(&lines) {
            return Err("Invalid scrollback limit".to_owned());
        }
        cfg.scrollback_lines = lines as u32;
    }

    if let Some(val) = obj.get("terminal_font_size")
        && let Some(sz) = val.as_i64()
    {
        cfg.terminal_font_size = sz.clamp(9, 20) as u16;
    }

    if let Some(val) = obj.get("copy_on_select").and_then(|v| v.as_bool()) {
        cfg.copy_on_select = val;
    }
    if let Some(val) = obj.get("external_group_open").and_then(|v| v.as_bool()) {
        cfg.external_group_open = val;
    }
    if let Some(val) = obj.get("workspace_panel_visible").and_then(|v| v.as_bool()) {
        cfg.workspace_panel_visible = val;
    }
    if let Some(val) = obj.get("workspace_panel_width").and_then(|v| v.as_i64()) {
        cfg.workspace_panel_width = val.clamp(180, 420) as i32;
    }
    if let Some(val) = obj.get("probe_interval").and_then(|v| v.as_i64()) {
        cfg.probe_interval = val.clamp(2, 60) as u32;
    }

    for (key, target) in [
        ("geometry", &mut cfg.geometry),
        ("splitter", &mut cfg.splitter),
    ] {
        if let Some(val) = obj.get(key) {
            let s = val
                .as_str()
                .ok_or_else(|| "Invalid or oversized text field".to_owned())?;
            *target = validate_text(s, 65536)?;
        }
    }

    if let Some(val) = obj.get("view_mode") {
        let mode = val
            .as_str()
            .ok_or_else(|| "Invalid legacy view mode".to_owned())?;
        if !matches!(mode, "sidebar" | "tabs") {
            return Err("Invalid legacy view mode".to_owned());
        }
    }
    cfg.view_mode = "tabs".to_owned();

    let known: HashSet<String> = cfg.profiles.iter().map(|p| p.id.clone()).collect();
    let requested = match obj.get("loaded_workspace_ids") {
        None | Some(serde_json::Value::Null) => {
            let mut ids: Vec<String> = cfg.profiles.iter().map(|p| p.id.clone()).collect();
            for s in &cfg.saved_sessions {
                if !s.workspace_profile_id.is_empty() {
                    ids.push(s.workspace_profile_id.clone());
                }
            }
            dedup_preserve(ids)
        }
        Some(v) => parse_id_list(v)?,
    };

    let mut pruned = false;
    let loaded: Vec<String> = requested
        .into_iter()
        .filter(|id| {
            let keep = known.contains(id);
            if !keep {
                pruned = true;
            }
            keep
        })
        .collect();
    if pruned {
        cfg.warning =
            "Some remembered workspaces no longer exist and were removed from navigation."
                .to_owned();
    }

    let expanded = match obj.get("expanded_workspace_ids") {
        None => loaded.clone(),
        Some(v) => parse_id_list(v)?
            .into_iter()
            .filter(|id| known.contains(id) || id == "@other")
            .collect(),
    };
    cfg.loaded_workspace_ids = Some(loaded);
    cfg.expanded_workspace_ids = expanded;

    let selected = match obj.get("selected_workspace_id") {
        None => "@other".to_owned(),
        Some(v) => v
            .as_str()
            .ok_or_else(|| "Invalid selected workspace".to_owned())?
            .to_owned(),
    };
    cfg.selected_workspace_id = if known.contains(&selected) {
        selected
    } else {
        "@other".to_owned()
    };

    if let Some(val) = obj.get("left_sidebar_visible") {
        cfg.left_sidebar_visible = val
            .as_bool()
            .ok_or_else(|| "Invalid left sidebar visibility".to_owned())?;
    }

    if let Some(val) = obj.get("left_sidebar_width") {
        let w = val
            .as_i64()
            .filter(|_| !val.is_f64() && !val.is_boolean())
            .ok_or_else(|| "Invalid left_sidebar_width".to_owned())?;
        cfg.left_sidebar_width = w.clamp(220, 420) as i32;
    }

    cfg.ports_inspector_width = cfg.workspace_panel_width.clamp(220, 440);
    if let Some(val) = obj.get("ports_inspector_width") {
        let w = val
            .as_i64()
            .filter(|_| !val.is_f64() && !val.is_boolean())
            .ok_or_else(|| "Invalid ports_inspector_width".to_owned())?;
        cfg.ports_inspector_width = w.clamp(220, 440) as i32;
    }

    cfg.ports_inspector_visible = cfg.workspace_panel_visible;
    if let Some(val) = obj.get("ports_inspector_visible") {
        cfg.ports_inspector_visible = val
            .as_bool()
            .ok_or_else(|| "Invalid inspector visibility".to_owned())?;
    }

    if let Some(val) = obj.get("max_split_panes") {
        let m = val
            .as_u64()
            .filter(|_| !val.is_f64() && !val.is_boolean())
            .ok_or_else(|| "Invalid max_split_panes".to_owned())?;
        cfg.max_split_panes = m.clamp(2, 4) as u8;
    }

    if let Some(val) = obj.get("managed_ports_scope") {
        let scope = val
            .as_str()
            .ok_or_else(|| "Invalid ports scope".to_owned())?;
        if !matches!(scope, "selected" | "all") {
            return Err("Invalid ports scope".to_owned());
        }
        cfg.managed_ports_scope = scope.to_owned();
    }

    if let Some(val) = obj.get("theme_mode") {
        let mode = val
            .as_str()
            .ok_or_else(|| "Invalid theme mode".to_owned())?;
        cfg.theme_mode = match mode {
            "material_black" | "slate_dark" => "material_black".to_owned(),
            "material_gray" | "neutral_dark" => "material_gray".to_owned(),
            "crisp_light" => "crisp_light".to_owned(),
            _ => return Err("Invalid theme mode".to_owned()),
        };
    }

    if let Some(val) = obj.get("auto_probe_managed").and_then(|v| v.as_bool()) {
        cfg.auto_probe_managed = val;
    }
    if let Some(val) = obj.get("terminal_color_scheme").and_then(|v| v.as_str()) {
        cfg.terminal_color_scheme =
            crate::theme::TerminalColorScheme::from_str_lossy(val).as_str().to_owned();
    }
    if let Some(val) = obj.get("terminal_font_family").and_then(|v| v.as_str()) {
        cfg.terminal_font_family = validate_text(val, 80)?;
    }
    if let Some(val) = obj.get("close_to_tray").and_then(|v| v.as_bool()) {
        cfg.close_to_tray = val;
    }
    if let Some(val) = obj.get("launch_at_startup").and_then(|v| v.as_bool()) {
        cfg.launch_at_startup = val;
    }
    if let Some(val) = obj.get("start_in_background").and_then(|v| v.as_bool()) {
        cfg.start_in_background = val;
    }
    if let Some(val) = obj.get("auto_check_updates").and_then(|v| v.as_bool()) {
        cfg.auto_check_updates = val;
    }
    if let Some(val) = obj.get("skipped_update_version").and_then(|v| v.as_str()) {
        cfg.skipped_update_version = validate_text(val, 64)?;
    }

    if let Some(val) = obj.get("reduced_motion") {
        let motion = val
            .as_str()
            .ok_or_else(|| "Invalid motion setting".to_owned())?;
        if !matches!(motion, "system" | "on" | "off") {
            return Err("Invalid motion setting".to_owned());
        }
        cfg.reduced_motion = motion.to_owned();
    }

    cfg.rail_collapsed = false;
    cfg.restore_layout = false;

    Ok(cfg)
}

#[derive(Serialize)]
struct SerializedConfig<'a> {
    version: u32,
    port_labels: &'a BTreeMap<String, String>,
    process_denylist: &'a [String],
    process_allowlist: &'a [String],
    scrollback_lines: u32,
    terminal_font_size: u16,
    copy_on_select: bool,
    rail_collapsed: bool,
    external_group_open: bool,
    workspace_panel_visible: bool,
    workspace_panel_width: i32,
    restore_layout: bool,
    probe_interval: u32,
    reduced_motion: &'a str,
    geometry: &'a str,
    splitter: &'a str,
    loaded_workspace_ids: Vec<String>,
    expanded_workspace_ids: &'a [String],
    selected_workspace_id: &'a str,
    left_sidebar_visible: bool,
    left_sidebar_width: i32,
    ports_inspector_visible: bool,
    ports_inspector_width: i32,
    managed_ports_scope: &'a str,
    theme_mode: &'a str,
    terminal_color_scheme: &'a str,
    terminal_font_family: &'a str,
    auto_probe_managed: bool,
    max_split_panes: u8,
    close_to_tray: bool,
    launch_at_startup: bool,
    start_in_background: bool,
    auto_check_updates: bool,
    skipped_update_version: &'a str,
    saved_sessions: &'a [SavedSession],
    profiles: &'a [WorkspaceProfile],
}

pub fn save(config: &mut Config) -> bool {
    save_to(config, &config_path())
}

pub fn save_to(config: &mut Config, path: &Path) -> bool {
    if config.read_only {
        config.last_error = "Recovery required; original config retained".to_owned();
        return false;
    }

    let loaded_ids = config
        .loaded_workspace_ids
        .clone()
        .unwrap_or_else(|| config.profiles.iter().map(|p| p.id.clone()).collect());

    let payload = SerializedConfig {
        version: SCHEMA_VERSION,
        port_labels: &config.port_labels,
        process_denylist: &config.process_denylist,
        process_allowlist: &config.process_allowlist,
        scrollback_lines: config.scrollback_lines,
        terminal_font_size: config.terminal_font_size,
        copy_on_select: config.copy_on_select,
        rail_collapsed: config.rail_collapsed,
        external_group_open: config.external_group_open,
        workspace_panel_visible: config.workspace_panel_visible,
        workspace_panel_width: config.workspace_panel_width,
        restore_layout: config.restore_layout,
        probe_interval: config.probe_interval,
        reduced_motion: &config.reduced_motion,
        geometry: &config.geometry,
        splitter: &config.splitter,
        loaded_workspace_ids: loaded_ids,
        expanded_workspace_ids: &config.expanded_workspace_ids,
        selected_workspace_id: &config.selected_workspace_id,
        left_sidebar_visible: config.left_sidebar_visible,
        left_sidebar_width: config.left_sidebar_width,
        ports_inspector_visible: config.ports_inspector_visible,
        ports_inspector_width: config.ports_inspector_width,
        managed_ports_scope: &config.managed_ports_scope,
        theme_mode: &config.theme_mode,
        terminal_color_scheme: &config.terminal_color_scheme,
        terminal_font_family: &config.terminal_font_family,
        auto_probe_managed: config.auto_probe_managed,
        max_split_panes: config.max_split_panes.clamp(2, 4),
        close_to_tray: config.close_to_tray,
        launch_at_startup: config.launch_at_startup,
        start_in_background: config.start_in_background,
        auto_check_updates: config.auto_check_updates,
        skipped_update_version: &config.skipped_update_version,
        saved_sessions: &config.saved_sessions,
        profiles: &config.profiles,
    };

    let Some(parent) = path.parent() else {
        config.last_error = "Invalid config path".to_owned();
        return false;
    };
    if let Err(e) = std::fs::create_dir_all(parent) {
        config.last_error = e.to_string();
        return false;
    }

    let json_bytes = match serde_json::to_vec_pretty(&payload) {
        Ok(b) => b,
        Err(e) => {
            config.last_error = e.to_string();
            return false;
        }
    };

    let tmp_path = parent.join(format!("config.{}.tmp", new_id()));
    let write_res = (|| -> std::io::Result<()> {
        use std::io::Write;
        let mut f = std::fs::File::create(&tmp_path)?;
        f.write_all(&json_bytes)?;
        f.sync_all()?;
        drop(f);
        if path.exists() {
            let _ = std::fs::remove_file(path);
        }
        std::fs::rename(&tmp_path, path)?;
        Ok(())
    })();

    if let Err(e) = write_res {
        let _ = std::fs::remove_file(&tmp_path);
        config.last_error = e.to_string();
        return false;
    }
    config.last_error.clear();
    true
}

pub fn recover(config: &mut Config) -> bool {
    recover_at(config, &config_path())
}

pub fn recover_at(config: &mut Config, path: &Path) -> bool {
    if path.exists() {
        let ns = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let backup = path.with_extension(format!("recovery-{ns}.json"));
        if let Err(e) = std::fs::copy(path, backup) {
            config.last_error = e.to_string();
            return false;
        }
    }
    config.read_only = false;
    config.warning.clear();
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::profiles::TerminalProfile;

    fn temp_config_file(name: &str) -> PathBuf {
        std::env::temp_dir().join(format!("ports-rust-test-{name}-{}.json", new_id()))
    }

    #[test]
    fn corrupt_config_sets_read_only_and_refuses_save() {
        let path = temp_config_file("corrupt");
        std::fs::write(&path, "{not-valid-json").unwrap();
        let mut cfg = load_from(&path);
        assert!(cfg.read_only);
        assert!(!cfg.warning.is_empty());
        assert!(!save_to(&mut cfg, &path));
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn save_and_reload_roundtrip_with_empty_remembered_list() {
        let path = temp_config_file("roundtrip");
        let p = WorkspaceProfile {
            name: "Web".into(),
            terminals: vec![TerminalProfile {
                name: "Server".into(),
                shell: "cmd".into(),
                ..Default::default()
            }],
            ..Default::default()
        };
        let mut cfg = Config {
            profiles: vec![p],
            loaded_workspace_ids: Some(vec![]),
            ..Default::default()
        };
        cfg.theme_mode = "crisp_light".into();
        cfg.terminal_color_scheme = "tokyo_night".into();
        cfg.terminal_font_family = "Consolas".into();
        cfg.auto_probe_managed = true;
        cfg.left_sidebar_visible = false;
        cfg.max_split_panes = 3;
        cfg.close_to_tray = false;
        cfg.launch_at_startup = true;
        cfg.start_in_background = false;
        cfg.auto_check_updates = false;
        cfg.skipped_update_version = "0.2.0".into();
        cfg.set_label("global", 3000, "API");
        assert!(save_to(&mut cfg, &path));

        let reloaded = load_from(&path);
        assert!(!reloaded.read_only);
        assert_eq!(reloaded.profiles.len(), 1);
        assert_eq!(reloaded.loaded_workspace_ids, Some(vec![]));
        assert_eq!(reloaded.get_label("global", 3000), "API");
        assert_eq!(reloaded.theme_mode, "crisp_light");
        assert_eq!(reloaded.terminal_color_scheme, "tokyo_night");
        assert_eq!(reloaded.terminal_font_family, "Consolas");
        assert!(reloaded.auto_probe_managed);
        assert!(!reloaded.left_sidebar_visible);
        assert_eq!(reloaded.max_split_panes, 3);
        assert!(!reloaded.close_to_tray);
        assert!(reloaded.launch_at_startup);
        assert!(!reloaded.start_in_background);
        assert!(!reloaded.auto_check_updates);
        assert_eq!(reloaded.skipped_update_version, "0.2.0");
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn legacy_config_without_new_fields_loads_defaults() {
        let path = temp_config_file("legacy");
        let legacy = serde_json::json!({
            "version": 2,
            "terminal_font_size": 14,
            "profiles": []
        });
        std::fs::write(&path, serde_json::to_string(&legacy).unwrap()).unwrap();
        let reloaded = load_from(&path);
        assert!(!reloaded.read_only);
        assert_eq!(reloaded.terminal_font_size, 14);
        assert_eq!(reloaded.theme_mode, "material_black");
        assert_eq!(reloaded.terminal_color_scheme, "match_ui");
        assert_eq!(reloaded.terminal_font_family, "Default");
        assert!(!reloaded.auto_probe_managed);
        assert!(reloaded.left_sidebar_visible);
        assert_eq!(reloaded.max_split_panes, 4);
        assert!(reloaded.close_to_tray);
        assert!(!reloaded.launch_at_startup);
        assert!(reloaded.start_in_background);
        assert!(reloaded.auto_check_updates);
        assert!(reloaded.skipped_update_version.is_empty());
        let _ = std::fs::remove_file(&path);
    }
}
