//! Strict, versioned workspace definitions separate from running processes.

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::HashSet;
use uuid::Uuid;

pub const ACCENTS: [&str; 8] = [
    "#9e9e9e", "#6ba888", "#c7a562", "#cf767a", "#7c9bb8", "#a28db8", "#c48e6a", "#78a8a3",
];

pub const VALID_SHELLS: [&str; 4] = ["pwsh", "powershell", "cmd", "wsl"];

/// Parse a comma/whitespace-separated port list (e.g. `"3000, 5173"` or `":8080"`).
pub fn parse_expected_ports_csv(input: &str) -> Result<Vec<u16>, String> {
    let mut out = Vec::new();
    let mut seen = HashSet::new();
    for raw in input.split(|c: char| c == ',' || c.is_whitespace()) {
        let token = raw.trim().trim_start_matches(':');
        if token.is_empty() {
            continue;
        }
        let port = token
            .parse::<u16>()
            .ok()
            .filter(|&p| p >= 1)
            .ok_or_else(|| format!("Invalid port '{token}': expected 1–65535"))?;
        if seen.insert(port) {
            if out.len() >= 64 {
                return Err("Maximum of 64 expected ports per terminal".to_owned());
            }
            out.push(port);
        }
    }
    Ok(out)
}

/// Format expected ports as a compact comma-separated list for editing.
pub fn format_expected_ports_csv(ports: &[u16]) -> String {
    ports
        .iter()
        .map(|p| p.to_string())
        .collect::<Vec<_>>()
        .join(", ")
}

/// Accept any `#RRGGBB` hex accent so profiles saved with older palettes still load.
pub fn valid_accent(value: &str) -> bool {
    let bytes = value.as_bytes();
    bytes.len() == 7 && bytes[0] == b'#' && bytes[1..].iter().all(|b| b.is_ascii_hexdigit())
}

pub fn new_id() -> String {
    Uuid::new_v4().simple().to_string()
}

pub fn validate_identifier(value: Option<&str>) -> Result<String, String> {
    match value {
        None => Ok(new_id()),
        Some(raw) => {
            let parsed = Uuid::parse_str(raw).map_err(|_| "Invalid UUID identifier".to_owned())?;
            Ok(parsed.simple().to_string())
        }
    }
}

pub fn validate_text(value: &str, limit: usize) -> Result<String, String> {
    if value.chars().count() > limit || value.contains('\0') {
        return Err("Invalid or oversized text field".to_owned());
    }
    Ok(value.to_owned())
}

pub fn is_valid_shell(shell: &str) -> bool {
    VALID_SHELLS.contains(&shell)
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TerminalProfile {
    pub id: String,
    pub name: String,
    pub shell: String,
    pub cwd: String,
    pub startup_cmd: String,
    pub restart_cmd: String,
    pub distro: String,
    pub accent: String,
    pub expected_ports: Vec<u16>,
    #[serde(default)]
    pub auto_restart: bool,
}

impl Default for TerminalProfile {
    fn default() -> Self {
        Self {
            id: new_id(),
            name: "Terminal".to_owned(),
            shell: "pwsh".to_owned(),
            cwd: String::new(),
            startup_cmd: String::new(),
            restart_cmd: String::new(),
            distro: String::new(),
            accent: ACCENTS[0].to_owned(),
            expected_ports: Vec::new(),
            auto_restart: false,
        }
    }
}

impl TerminalProfile {
    pub fn from_json_value(val: &serde_json::Value) -> Result<Self, String> {
        let obj = val
            .as_object()
            .ok_or_else(|| "Terminal must be an object".to_owned())?;
        let id = match obj.get("id") {
            None | Some(serde_json::Value::Null) => new_id(),
            Some(serde_json::Value::String(s)) => validate_identifier(Some(s))?,
            Some(_) => return Err("ID must be a UUID string".to_owned()),
        };

        let get_str = |key: &str, default: &str, limit: usize| -> Result<String, String> {
            match obj.get(key) {
                None => Ok(default.to_owned()),
                Some(serde_json::Value::String(s)) => validate_text(s, limit),
                Some(_) => Err("Invalid or oversized text field".to_owned()),
            }
        };

        let name = get_str("name", "Terminal", 120)?;
        let shell = get_str("shell", "pwsh", 4096)?;
        let cwd = get_str("cwd", "", 4096)?;
        let startup_cmd = get_str("startup_cmd", "", 4096)?;
        let restart_cmd = get_str("restart_cmd", "", 4096)?;
        let distro = get_str("distro", "", 120)?;
        let accent = get_str("accent", ACCENTS[0], 4096)?;

        if name.is_empty() || !is_valid_shell(&shell) || !valid_accent(&accent) {
            return Err("Invalid terminal name, shell, or accent".to_owned());
        }

        let mut expected_ports = Vec::new();
        let mut seen_ports = HashSet::new();
        if let Some(raw_ports) = obj.get("expected_ports") {
            let arr = raw_ports
                .as_array()
                .ok_or_else(|| "Expected ports must be integers 1–65535".to_owned())?;
            if arr.len() > 64 {
                return Err("Expected ports must be integers 1–65535".to_owned());
            }
            for item in arr {
                let p = item
                    .as_i64()
                    .filter(|_| !item.is_f64() && !item.is_boolean())
                    .ok_or_else(|| "Expected ports must be integers 1–65535".to_owned())?;
                if !(1..=65535).contains(&p) {
                    return Err("Expected ports must be integers 1–65535".to_owned());
                }
                let port = p as u16;
                if seen_ports.insert(port) {
                    expected_ports.push(port);
                }
            }
        }

        let auto_restart = obj
            .get("auto_restart")
            .and_then(|v| v.as_bool())
            .unwrap_or(false);

        Ok(Self {
            id,
            name,
            shell,
            cwd,
            startup_cmd,
            restart_cmd,
            distro,
            accent,
            expected_ports,
            auto_restart,
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorkspaceProfile {
    pub id: String,
    pub name: String,
    pub terminals: Vec<TerminalProfile>,
    pub revision: u32,
    pub reviewed_fingerprint: String,
}

impl Default for WorkspaceProfile {
    fn default() -> Self {
        Self {
            id: new_id(),
            name: "Workspace".to_owned(),
            terminals: Vec::new(),
            revision: 1,
            reviewed_fingerprint: String::new(),
        }
    }
}

impl WorkspaceProfile {
    /// Deterministic SHA-256 fingerprint matching Python's `json.dumps(content, sort_keys=True)`.
    pub fn execution_fingerprint(&self) -> String {
        #[derive(Serialize)]
        struct FingerprintEntry<'a> {
            cwd: &'a str,
            distro: &'a str,
            id: &'a str,
            restart_cmd: &'a str,
            shell: &'a str,
            startup_cmd: &'a str,
        }
        let entries: Vec<FingerprintEntry<'_>> = self
            .terminals
            .iter()
            .map(|t| FingerprintEntry {
                cwd: &t.cwd,
                distro: &t.distro,
                id: &t.id,
                restart_cmd: &t.restart_cmd,
                shell: &t.shell,
                startup_cmd: &t.startup_cmd,
            })
            .collect();
        // Python json.dumps default separators are ", " and ": ".
        let mut json_text = String::from("[");
        for (i, entry) in entries.iter().enumerate() {
            if i > 0 {
                json_text.push_str(", ");
            }
            let s = |k: &str, v: &str| {
                let quoted = serde_json::to_string(v).unwrap_or_else(|_| "\"\"".to_owned());
                format!("\"{k}\": {quoted}")
            };
            json_text.push('{');
            json_text.push_str(&s("cwd", entry.cwd));
            json_text.push_str(", ");
            json_text.push_str(&s("distro", entry.distro));
            json_text.push_str(", ");
            json_text.push_str(&s("id", entry.id));
            json_text.push_str(", ");
            json_text.push_str(&s("restart_cmd", entry.restart_cmd));
            json_text.push_str(", ");
            json_text.push_str(&s("shell", entry.shell));
            json_text.push_str(", ");
            json_text.push_str(&s("startup_cmd", entry.startup_cmd));
            json_text.push('}');
        }
        json_text.push(']');

        let mut hasher = Sha256::new();
        hasher.update(json_text.as_bytes());
        format!("{:x}", hasher.finalize())
    }

    pub fn needs_review(&self) -> bool {
        self.reviewed_fingerprint != self.execution_fingerprint()
    }

    pub fn approve(&mut self) {
        self.reviewed_fingerprint = self.execution_fingerprint();
    }

    pub fn from_json_value(val: &serde_json::Value) -> Result<Self, String> {
        let obj = val
            .as_object()
            .ok_or_else(|| "Workspace must be an object".to_owned())?;
        let raw_terminals = obj
            .get("terminals")
            .and_then(|v| v.as_array())
            .ok_or_else(|| "Workspace requires 1–32 terminals".to_owned())?;
        if raw_terminals.is_empty() || raw_terminals.len() > 32 {
            return Err("Workspace requires 1–32 terminals".to_owned());
        }
        let mut terminals = Vec::with_capacity(raw_terminals.len());
        let mut seen_ids = HashSet::new();
        for raw_t in raw_terminals {
            let t = TerminalProfile::from_json_value(raw_t)?;
            if !seen_ids.insert(t.id.clone()) {
                return Err("Duplicate terminal ID".to_owned());
            }
            terminals.push(t);
        }

        let revision = match obj.get("revision") {
            None => 1,
            Some(v) => {
                let r = v
                    .as_i64()
                    .filter(|_| !v.is_f64() && !v.is_boolean())
                    .ok_or_else(|| "Invalid profile revision".to_owned())?;
                if !(1..=1_000_000).contains(&r) {
                    return Err("Invalid profile revision".to_owned());
                }
                r as u32
            }
        };

        let name = match obj.get("name") {
            None => "Workspace".to_owned(),
            Some(serde_json::Value::String(s)) => validate_text(s, 120)?,
            Some(_) => return Err("Invalid or oversized text field".to_owned()),
        };
        if name.trim().is_empty() {
            return Err("Workspace name is empty".to_owned());
        }

        let id = match obj.get("id") {
            None | Some(serde_json::Value::Null) => new_id(),
            Some(serde_json::Value::String(s)) => validate_identifier(Some(s))?,
            Some(_) => return Err("ID must be a UUID string".to_owned()),
        };

        let reviewed_fingerprint = match obj.get("reviewed_fingerprint") {
            None => String::new(),
            Some(serde_json::Value::String(s)) => validate_text(s, 64)?,
            Some(_) => return Err("Invalid or oversized text field".to_owned()),
        };

        Ok(Self {
            id,
            name,
            terminals,
            revision,
            reviewed_fingerprint,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn valid_accent_checks_hex() {
        assert!(valid_accent("#4fd18b"));
        assert!(valid_accent("#ABCDEF"));
        assert!(!valid_accent("red"));
        assert!(!valid_accent("#12345"));
    }

    #[test]
    fn execution_fingerprint_changes_on_command_edit() {
        let mut p = WorkspaceProfile {
            name: "Dev".into(),
            terminals: vec![TerminalProfile {
                name: "API".into(),
                shell: "cmd".into(),
                startup_cmd: "python -m http.server".into(),
                ..Default::default()
            }],
            ..Default::default()
        };
        assert!(p.needs_review());
        p.approve();
        assert!(!p.needs_review());
        p.terminals[0].startup_cmd = "calc.exe".into();
        assert!(p.needs_review());
    }

    #[test]
    fn duplicate_terminal_id_rejected() {
        let tid = new_id();
        let val = serde_json::json!({
            "name": "W",
            "terminals": [
                {"id": tid, "name": "A", "shell": "cmd"},
                {"id": tid, "name": "B", "shell": "cmd"}
            ]
        });
        assert!(WorkspaceProfile::from_json_value(&val).is_err());
    }

    #[test]
    fn expected_ports_csv_parses_dedups_and_validates() {
        assert_eq!(parse_expected_ports_csv("").unwrap(), Vec::<u16>::new());
        assert_eq!(
            parse_expected_ports_csv(":3000, 5173 3000, 8080").unwrap(),
            vec![3000, 5173, 8080]
        );
        assert_eq!(format_expected_ports_csv(&[3000, 5173]), "3000, 5173");
        assert!(parse_expected_ports_csv("0").is_err());
        assert!(parse_expected_ports_csv("70000").is_err());
        assert!(parse_expected_ports_csv("abc").is_err());
    }
}
