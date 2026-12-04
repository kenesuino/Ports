//! Identity-safe process control for Windows.

use crate::port_monitor::{
    OwnerIdentity, PROTECTED_NAMES, collect_windows_listeners, windows_owner,
};
use std::collections::HashSet;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KillResult {
    pub ok: bool,
    pub message: String,
}

impl KillResult {
    pub fn new(ok: bool, message: impl Into<String>) -> Self {
        Self {
            ok,
            message: message.into(),
        }
    }
}

/// Scrub sensitive flag values from displayed command lines.
#[cfg_attr(not(test), allow(dead_code))]
pub fn redact_cmdline(cmdline: &str) -> String {
    const KEYS: &[&str] = &[
        "password",
        "passwd",
        "token",
        "secret",
        "api-key",
        "api_key",
        "apikey",
        "auth",
    ];
    let mut out = String::with_capacity(cmdline.len());
    let mut rest = cmdline;

    while let Some(dash_idx) = rest.find('-') {
        out.push_str(&rest[..dash_idx]);
        rest = &rest[dash_idx..];

        let after_dashes = if let Some(s) = rest.strip_prefix("--") {
            out.push_str("--");
            s
        } else if let Some(s) = rest.strip_prefix('-') {
            out.push('-');
            s
        } else {
            continue;
        };

        let lower = after_dashes.to_ascii_lowercase();
        let mut matched_len = None;
        for key in KEYS {
            if lower.starts_with(key) {
                let next_byte = after_dashes.as_bytes().get(key.len()).copied();
                if matches!(next_byte, Some(b'=' | b' ' | b'\t')) {
                    matched_len = Some(key.len());
                    break;
                }
            }
        }

        if let Some(klen) = matched_len {
            out.push_str(&after_dashes[..klen + 1]); // include delimiter '=' or space
            let val_rest = &after_dashes[klen + 1..];
            let val_end = val_rest
                .find(|c: char| c.is_whitespace())
                .unwrap_or(val_rest.len());
            if val_end > 0 {
                out.push_str("***");
                rest = &val_rest[val_end..];
            } else {
                rest = val_rest;
            }
        } else {
            out.push_str(&after_dashes[..after_dashes.chars().next().map_or(0, char::len_utf8)]);
            rest = &after_dashes[after_dashes.chars().next().map_or(0, char::len_utf8)..];
        }
    }
    out.push_str(rest);
    out
}

#[allow(dead_code)]
pub fn current_owner_of_port(port: u16) -> Option<OwnerIdentity> {
    collect_windows_listeners()
        .into_iter()
        .find(|l| l.port == port && l.owner.is_some())
        .and_then(|l| l.owner)
}

#[cfg(windows)]
pub fn kill_windows(
    owner: &OwnerIdentity,
    force_after_ms: u32,
    port: Option<u16>,
    address: Option<&str>,
    protected_pids: &HashSet<u32>,
) -> KillResult {
    use windows_sys::Win32::Foundation::{CloseHandle, WAIT_OBJECT_0};
    use windows_sys::Win32::System::Threading::{
        OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_SYNCHRONIZE, PROCESS_TERMINATE,
        TerminateProcess, WaitForSingleObject,
    };

    if owner.env != "windows"
        || owner.pid <= 4
        || owner.pid == std::process::id()
        || protected_pids.contains(&owner.pid)
    {
        return KillResult::new(false, "refusing protected or invalid process target");
    }

    let lower_name = owner.name.to_lowercase();
    if PROTECTED_NAMES.contains(&lower_name.as_str()) {
        return KillResult::new(false, format!("refusing to kill protected process {lower_name}"));
    }

    let Some(live) = windows_owner(owner.pid) else {
        return KillResult::new(false, "process already exited");
    };
    if live.create_time != owner.create_time {
        return KillResult::new(false, "process identity changed (PID reused); aborted");
    }
    if PROTECTED_NAMES.contains(&live.name.to_lowercase().as_str()) {
        return KillResult::new(false, "refusing protected process");
    }

    if let Some(target_port) = port {
        let current = collect_windows_listeners();
        let still_owns = current.iter().any(|l| {
            l.port == target_port
                && address.is_none_or(|addr| l.address == addr)
                && l.owner.as_ref().is_some_and(|o| {
                    o.pid == owner.pid && o.create_time == owner.create_time
                })
        });
        if !still_owns {
            return KillResult::new(false, "socket ownership changed; aborted");
        }
    }

    // SAFETY: Opening the verified PID with terminate/query/wait rights and closing before return.
    let handle = unsafe {
        OpenProcess(
            PROCESS_TERMINATE | PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_SYNCHRONIZE,
            0,
            owner.pid,
        )
    };
    if handle.is_null() {
        return KillResult::new(false, "access denied or process already exited");
    }

    // Re-verify identity once the handle is held to avoid PID reuse between check and terminate.
    let still_matches = windows_owner(owner.pid)
        .is_some_and(|o| o.create_time == owner.create_time);
    if !still_matches {
        // SAFETY: Closing opened handle.
        unsafe { CloseHandle(handle) };
        return KillResult::new(false, "process identity changed (PID reused); aborted");
    }

    // SAFETY: Terminating the verified target process handle.
    let term_ok = unsafe { TerminateProcess(handle, 1) != 0 };
    if !term_ok {
        // SAFETY: Closing opened handle.
        unsafe { CloseHandle(handle) };
        return KillResult::new(false, "access denied (process may be elevated)");
    }

    // SAFETY: Waiting for termination with bounded timeout on the valid handle.
    let wait = unsafe { WaitForSingleObject(handle, force_after_ms.max(500)) };
    // SAFETY: Closing opened handle.
    unsafe { CloseHandle(handle) };

    if wait == WAIT_OBJECT_0 {
        KillResult::new(true, "terminated")
    } else {
        KillResult::new(true, "termination signaled")
    }
}

#[cfg(not(windows))]
pub fn kill_windows(
    _owner: &OwnerIdentity,
    _force_after_ms: u32,
    _port: Option<u16>,
    _address: Option<&str>,
    _protected_pids: &HashSet<u32>,
) -> KillResult {
    KillResult::new(false, "Windows only")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn redact_cmdline_masks_secrets() {
        assert_eq!(
            redact_cmdline("node app.js --token=abc123 --port 3000"),
            "node app.js --token=*** --port 3000"
        );
        assert_eq!(
            redact_cmdline("cmd --password secret123 --API_KEY=xyz"),
            "cmd --password *** --API_KEY=***"
        );
    }

    #[test]
    fn kill_refuses_protected_and_self() {
        let self_owner = OwnerIdentity {
            env: "windows".into(),
            pid: std::process::id(),
            create_time: 1,
            name: "ports-rust.exe".into(),
            distro: String::new(),
        };
        let res = kill_windows(&self_owner, 1000, None, None, &HashSet::new());
        assert!(!res.ok);

        let sys_owner = OwnerIdentity {
            env: "windows".into(),
            pid: 4,
            create_time: 1,
            name: "System".into(),
            distro: String::new(),
        };
        let res = kill_windows(&sys_owner, 1000, None, None, &HashSet::new());
        assert!(!res.ok);
    }
}
