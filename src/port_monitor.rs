//! Port snapshot collection and session attribution (pure Rust + Win32 IP Helper).

use std::collections::{HashMap, HashSet};
use std::net::{Ipv4Addr, Ipv6Addr};

#[cfg_attr(not(test), allow(dead_code))]
pub const WSL_FORWARDERS: &[&str] = &["wslrelay.exe", "wslhost.exe", "wsl.exe"];
pub const PROTECTED_NAMES: &[&str] = &[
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
    "idle",
    "system idle process",
];

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct OwnerIdentity {
    pub env: String, // "windows" | "wsl"
    pub pid: u32,
    pub create_time: u64, // Windows FILETIME 100ns ticks (or Unix secs)
    pub name: String,
    pub distro: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Listener {
    pub address: String,
    pub port: u16,
    pub owner: Option<OwnerIdentity>,
    pub env: String,
    pub distro: String,
}

impl Listener {
    pub fn new(address: impl Into<String>, port: u16, owner: Option<OwnerIdentity>) -> Self {
        Self {
            address: address.into(),
            port,
            owner,
            env: "windows".to_owned(),
            distro: String::new(),
        }
    }

    pub fn display(&self) -> String {
        format!(":{}", self.port)
    }
}

fn check_v4(ip: Ipv4Addr) -> bool {
    ip.is_loopback() || ip.is_unspecified()
}

fn check_v6(ip: Ipv6Addr) -> bool {
    if let Some(v4) = ip.to_ipv4_mapped() {
        return check_v4(v4);
    }
    ip.is_loopback() || ip.is_unspecified()
}

pub fn is_localhost(addr: &str) -> bool {
    if matches!(addr, "127.0.0.1" | "::1" | "0.0.0.0" | "::") {
        return true;
    }
    if let Ok(ip) = addr.parse::<Ipv4Addr>() {
        return check_v4(ip);
    }
    let ip_part = match addr.split_once('%') {
        Some((ip_part, scope_id)) => {
            if scope_id.is_empty() || scope_id.contains('%') {
                return false;
            }
            ip_part
        }
        None => addr,
    };
    match ip_part.parse::<Ipv6Addr>() {
        Ok(ip) => check_v6(ip),
        Err(_) => false,
    }
}

#[cfg(windows)]
pub fn windows_owner(pid: u32) -> Option<OwnerIdentity> {
    use windows_sys::Win32::Foundation::{CloseHandle, FILETIME};
    use windows_sys::Win32::System::Threading::{
        GetProcessTimes, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW,
    };

    if pid == 0 {
        return None;
    }
    // SAFETY: OpenProcess is called with query-limited access for the given PID and always closed.
    let handle = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid) };
    if handle.is_null() {
        return None;
    }

    let mut creation = FILETIME {
        dwLowDateTime: 0,
        dwHighDateTime: 0,
    };
    let mut exit = FILETIME {
        dwLowDateTime: 0,
        dwHighDateTime: 0,
    };
    let mut kernel = FILETIME {
        dwLowDateTime: 0,
        dwHighDateTime: 0,
    };
    let mut user = FILETIME {
        dwLowDateTime: 0,
        dwHighDateTime: 0,
    };

    // SAFETY: Valid process handle and initialized FILETIME structs.
    let times_ok = unsafe {
        GetProcessTimes(
            handle,
            &mut creation,
            &mut exit,
            &mut kernel,
            &mut user,
        ) != 0
    };

    let mut buf = [0u16; 512];
    let mut len = buf.len() as u32;
    // SAFETY: Valid process handle and mutable UTF-16 buffer of length `len`.
    let name_ok = unsafe { QueryFullProcessImageNameW(handle, 0, buf.as_mut_ptr(), &mut len) != 0 };
    // SAFETY: Closing our opened process handle.
    unsafe {
        CloseHandle(handle);
    }

    if !times_ok {
        return None;
    }

    let create_time = ((creation.dwHighDateTime as u64) << 32) | (creation.dwLowDateTime as u64);
    let name = if name_ok && len > 0 {
        let full = String::from_utf16_lossy(&buf[..len as usize]);
        std::path::Path::new(&full)
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or(full)
    } else {
        format!("pid:{pid}")
    };

    Some(OwnerIdentity {
        env: "windows".to_owned(),
        pid,
        create_time,
        name,
        distro: String::new(),
    })
}

#[cfg(not(windows))]
pub fn windows_owner(_pid: u32) -> Option<OwnerIdentity> {
    None
}

#[cfg(windows)]
pub fn collect_windows_listeners() -> Vec<Listener> {
    use windows_sys::Win32::Foundation::{ERROR_INSUFFICIENT_BUFFER, NO_ERROR};
    use windows_sys::Win32::NetworkManagement::IpHelper::{
        GetExtendedTcpTable, MIB_TCP6ROW_OWNER_PID, MIB_TCP6TABLE_OWNER_PID,
        MIB_TCPROW_OWNER_PID, MIB_TCPTABLE_OWNER_PID, TCP_TABLE_OWNER_PID_LISTENER,
    };
    use windows_sys::Win32::Networking::WinSock::{AF_INET, AF_INET6};

    let mut out = Vec::new();
    let mut owner_cache: HashMap<u32, Option<OwnerIdentity>> = HashMap::new();
    let mut get_owner = |pid: u32| -> Option<OwnerIdentity> {
        owner_cache
            .entry(pid)
            .or_insert_with(|| windows_owner(pid))
            .clone()
    };

    // IPv4 listeners
    let mut size: u32 = 4096;
    for _ in 0..4 {
        let words = (size as usize).div_ceil(std::mem::size_of::<u32>());
        let mut buf = vec![0u32; words];
        let byte_len = words * std::mem::size_of::<u32>();
        size = byte_len as u32;
        // SAFETY: `buf` is 4-byte aligned (satisfies `MIB_TCPTABLE_OWNER_PID`) and `size` bytes long.
        let rc = unsafe {
            GetExtendedTcpTable(
                buf.as_mut_ptr().cast(),
                &mut size,
                0,
                AF_INET as u32,
                TCP_TABLE_OWNER_PID_LISTENER,
                0,
            )
        };
        if rc == ERROR_INSUFFICIENT_BUFFER {
            continue;
        }
        if rc == NO_ERROR && byte_len >= std::mem::size_of::<MIB_TCPTABLE_OWNER_PID>() {
            // SAFETY: `buf` is `u32`-aligned and holds a valid `MIB_TCPTABLE_OWNER_PID` header + rows.
            let table = unsafe { &*(buf.as_ptr() as *const MIB_TCPTABLE_OWNER_PID) };
            let count = table.dwNumEntries as usize;
            let rows_ptr = table.table.as_ptr();
            let max_rows = (byte_len - std::mem::size_of::<u32>())
                / std::mem::size_of::<MIB_TCPROW_OWNER_PID>();
            let safe_count = count.min(max_rows);
            // SAFETY: Bounds checked against `byte_len`.
            let rows = unsafe { std::slice::from_raw_parts(rows_ptr, safe_count) };
            for row in rows {
                let addr = Ipv4Addr::from(row.dwLocalAddr.to_ne_bytes()).to_string();
                if !is_localhost(&addr) {
                    continue;
                }
                let port = u16::from_be((row.dwLocalPort & 0xFFFF) as u16);
                out.push(Listener::new(addr, port, get_owner(row.dwOwningPid)));
            }
        }
        break;
    }

    // IPv6 listeners
    let mut size6: u32 = 4096;
    for _ in 0..4 {
        let words = (size6 as usize).div_ceil(std::mem::size_of::<u32>());
        let mut buf = vec![0u32; words];
        let byte_len = words * std::mem::size_of::<u32>();
        size6 = byte_len as u32;
        // SAFETY: `buf` is 4-byte aligned (satisfies `MIB_TCP6TABLE_OWNER_PID`) and `size6` bytes long.
        let rc = unsafe {
            GetExtendedTcpTable(
                buf.as_mut_ptr().cast(),
                &mut size6,
                0,
                AF_INET6 as u32,
                TCP_TABLE_OWNER_PID_LISTENER,
                0,
            )
        };
        if rc == ERROR_INSUFFICIENT_BUFFER {
            continue;
        }
        if rc == NO_ERROR && byte_len >= std::mem::size_of::<MIB_TCP6TABLE_OWNER_PID>() {
            // SAFETY: `buf` is `u32`-aligned and holds a valid `MIB_TCP6TABLE_OWNER_PID` header + rows.
            let table = unsafe { &*(buf.as_ptr() as *const MIB_TCP6TABLE_OWNER_PID) };
            let count = table.dwNumEntries as usize;
            let rows_ptr = table.table.as_ptr();
            let max_rows = (byte_len - std::mem::size_of::<u32>())
                / std::mem::size_of::<MIB_TCP6ROW_OWNER_PID>();
            let safe_count = count.min(max_rows);
            // SAFETY: Bounds checked against `byte_len`.
            let rows = unsafe { std::slice::from_raw_parts(rows_ptr, safe_count) };
            for row in rows {
                let addr = Ipv6Addr::from(row.ucLocalAddr).to_string();
                if !is_localhost(&addr) {
                    continue;
                }
                let port = u16::from_be((row.dwLocalPort & 0xFFFF) as u16);
                out.push(Listener::new(addr, port, get_owner(row.dwOwningPid)));
            }
        }
        break;
    }

    out
}

#[cfg(not(windows))]
pub fn collect_windows_listeners() -> Vec<Listener> {
    Vec::new()
}

pub fn filter_noise(listener: &Listener, denylist: &[String], allowlist: &[String]) -> bool {
    let name = listener
        .owner
        .as_ref()
        .map(|o| o.name.to_lowercase())
        .unwrap_or_default();
    if !name.is_empty() && allowlist.iter().any(|a| a.eq_ignore_ascii_case(&name)) {
        return true;
    }
    if !name.is_empty() && denylist.iter().any(|d| d.eq_ignore_ascii_case(&name)) {
        return false;
    }
    if PROTECTED_NAMES.contains(&name.as_str()) {
        return false;
    }
    true
}

pub fn map_ports(
    session_members: &HashMap<String, HashSet<u32>>,
    listeners: &[Listener],
    session_roots: Option<&HashMap<String, u32>>,
) -> (HashMap<String, Vec<Listener>>, Vec<Listener>) {
    let mut attributed: HashMap<String, Vec<Listener>> = session_members
        .keys()
        .map(|k| (k.clone(), Vec::new()))
        .collect();
    let mut rest = Vec::new();
    let mut ordered_keys: Vec<&String> = session_members.keys().collect();
    ordered_keys.sort();

    for lst in listeners {
        let owner_pid = lst.owner.as_ref().map(|o| o.pid);
        let mut sid_hit = None;
        if let Some(pid) = owner_pid {
            for sid in &ordered_keys {
                let in_members = session_members
                    .get(*sid)
                    .is_some_and(|members| members.contains(&pid));
                let is_root = session_roots
                    .and_then(|roots| roots.get(*sid))
                    .is_some_and(|&r| r == pid);
                if in_members || is_root {
                    sid_hit = Some((*sid).clone());
                    break;
                }
            }
        }
        if let Some(sid) = sid_hit {
            if let Some(list) = attributed.get_mut(&sid) {
                list.push(lst.clone());
            }
        } else {
            rest.push(lst.clone());
        }
    }

    (attributed, rest)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PortConflict {
    pub port: u16,
    pub workspace_id: String,
    pub terminal_name: String,
    pub external_listener: Listener,
}

pub struct ExpectedPortSpec<'a> {
    pub workspace_id: &'a str,
    pub terminal_name: &'a str,
    pub expected_ports: &'a [u16],
}

/// Identify expected workspace ports that are not bound by managed sessions but are
/// currently held by an external process.
pub fn detect_expected_port_conflicts(
    specs: &[ExpectedPortSpec<'_>],
    managed_ports: &HashSet<u16>,
    external: &[Listener],
) -> Vec<PortConflict> {
    let mut conflicts = Vec::new();
    let mut seen = HashSet::new();

    for spec in specs {
        for &port in spec.expected_ports {
            if managed_ports.contains(&port) {
                continue;
            }
            if let Some(ext) = external.iter().find(|l| l.port == port)
                && seen.insert((port, spec.workspace_id.to_owned(), spec.terminal_name.to_owned()))
            {
                conflicts.push(PortConflict {
                    port,
                    workspace_id: spec.workspace_id.to_owned(),
                    terminal_name: spec.terminal_name.to_owned(),
                    external_listener: ext.clone(),
                });
            }
        }
    }

    conflicts
}

/// Multi-field listener search across port, process name, PID, bind address, label,
/// terminal name, and workspace name.
pub fn listener_matches_query(
    lst: &Listener,
    label: &str,
    session_name: &str,
    workspace_name: &str,
    query: &str,
) -> bool {
    let trimmed = query.trim();
    if trimmed.is_empty() {
        return true;
    }
    let q = trimmed.to_lowercase();
    let q_port = q.strip_prefix(':').unwrap_or(&q);

    if !q_port.is_empty() && lst.port.to_string().contains(q_port) {
        return true;
    }
    if lst.address.to_lowercase().contains(&q) {
        return true;
    }
    if !label.is_empty() && label.to_lowercase().contains(&q) {
        return true;
    }
    if !session_name.is_empty() && session_name.to_lowercase().contains(&q) {
        return true;
    }
    if !workspace_name.is_empty() && workspace_name.to_lowercase().contains(&q) {
        return true;
    }
    if let Some(ref owner) = lst.owner {
        if owner.name.to_lowercase().contains(&q) {
            return true;
        }
        if owner.pid.to_string().contains(q_port) {
            return true;
        }
    }
    false
}

#[cfg_attr(not(test), allow(dead_code))]
pub fn merge_wsl_forwarders(
    windows_listeners: &[Listener],
    wsl_ports: &HashMap<String, Vec<Listener>>,
) -> Vec<Listener> {
    let wsl_port_set: HashSet<u16> = wsl_ports.values().flatten().map(|l| l.port).collect();
    let mut out = Vec::new();
    for l in windows_listeners {
        let name = l
            .owner
            .as_ref()
            .map(|o| o.name.to_lowercase())
            .unwrap_or_default();
        if WSL_FORWARDERS.contains(&name.as_str()) && wsl_port_set.contains(&l.port) {
            continue;
        }
        out.push(l.clone());
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mk_lst(port: u16, pid: Option<u32>, name: &str) -> Listener {
        let owner = pid.map(|p| OwnerIdentity {
            env: "windows".into(),
            pid: p,
            create_time: 100,
            name: name.into(),
            distro: String::new(),
        });
        Listener::new("127.0.0.1", port, owner)
    }

    #[test]
    fn localhost_detection() {
        for a in [
            "127.0.0.1",
            "::1",
            "0.0.0.0",
            "::",
            "127.0.0.55",
            "::1%lo",
            "::ffff:127.0.0.1",
        ] {
            assert!(is_localhost(a), "expected localhost for {a}");
        }
        for a in ["192.168.1.5", "10.0.0.2", "8.8.8.8", "not-an-ip", "::1%"] {
            assert!(!is_localhost(a), "expected non-localhost for {a}");
        }
    }

    #[test]
    fn map_ports_to_session_members() {
        let mut sessions = HashMap::new();
        sessions.insert("s1".into(), HashSet::from([100, 101]));
        sessions.insert("s2".into(), HashSet::from([200]));
        let listeners = vec![
            mk_lst(3000, Some(101), "python.exe"),
            mk_lst(5173, Some(200), "node.exe"),
            mk_lst(8080, Some(999), "other.exe"),
            mk_lst(80, None, ""),
        ];
        let (attributed, rest) = map_ports(&sessions, &listeners, None);
        assert_eq!(
            attributed["s1"].iter().map(|l| l.port).collect::<Vec<_>>(),
            vec![3000]
        );
        assert_eq!(
            attributed["s2"].iter().map(|l| l.port).collect::<Vec<_>>(),
            vec![5173]
        );
        assert_eq!(
            rest.iter().map(|l| l.port).collect::<Vec<_>>(),
            vec![8080, 80]
        );
    }

    #[test]
    fn filter_noise_deny_allow_and_protected() {
        let deny = vec!["svchost.exe".to_owned()];
        assert!(!filter_noise(&mk_lst(135, Some(4), "svchost.exe"), &deny, &[]));
        assert!(filter_noise(&mk_lst(3000, Some(5), "node.exe"), &deny, &[]));
        assert!(filter_noise(
            &mk_lst(135, Some(4), "svchost.exe"),
            &deny,
            &["svchost.exe".to_owned()]
        ));
        assert!(!filter_noise(&mk_lst(445, Some(4), "System"), &[], &[]));
    }

    #[test]
    fn merge_wsl_forwarders_drops_duplicates() {
        let win = vec![
            mk_lst(3000, Some(50), "wslrelay.exe"),
            mk_lst(4000, Some(51), "node.exe"),
        ];
        let mut wsl = HashMap::new();
        wsl.insert(
            "s1".into(),
            vec![Listener {
                address: "0.0.0.0".into(),
                port: 3000,
                owner: None,
                env: "wsl".into(),
                distro: "Ubuntu".into(),
            }],
        );
        let out = merge_wsl_forwarders(&win, &wsl);
        assert_eq!(out.iter().map(|l| l.port).collect::<Vec<_>>(), vec![4000]);
    }

    #[test]
    fn collect_windows_listeners_detects_bound_socket() {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let found = collect_windows_listeners();
        assert!(
            found.iter().any(|l| l.port == port),
            "port {port} not in found (len={}): {:?}",
            found.len(),
            found.iter().map(|l| (&l.address, l.port)).take(10).collect::<Vec<_>>()
        );
    }

    #[test]
    fn expected_port_conflict_detection() {
        let specs = vec![
            ExpectedPortSpec {
                workspace_id: "ws1",
                terminal_name: "API",
                expected_ports: &[3000, 3001],
            },
            ExpectedPortSpec {
                workspace_id: "ws1",
                terminal_name: "Web",
                expected_ports: &[5173],
            },
        ];
        let managed = HashSet::from([3001]);
        let external = vec![
            mk_lst(3000, Some(900), "node.exe"),
            mk_lst(3001, Some(901), "dup.exe"),
            mk_lst(8080, Some(902), "other.exe"),
        ];
        let conflicts = detect_expected_port_conflicts(&specs, &managed, &external);
        assert_eq!(conflicts.len(), 1);
        assert_eq!(conflicts[0].port, 3000);
        assert_eq!(conflicts[0].terminal_name, "API");
    }

    #[test]
    fn smart_listener_query_matches_all_fields() {
        let lst = mk_lst(3000, Some(4812), "node.exe");
        assert!(listener_matches_query(&lst, "Auth API", "Backend", "Core", ""));
        assert!(listener_matches_query(&lst, "Auth API", "Backend", "Core", ":3000"));
        assert!(listener_matches_query(&lst, "Auth API", "Backend", "Core", "300"));
        assert!(listener_matches_query(&lst, "Auth API", "Backend", "Core", "node"));
        assert!(listener_matches_query(&lst, "Auth API", "Backend", "Core", "auth"));
        assert!(listener_matches_query(&lst, "Auth API", "Backend", "Core", "core"));
        assert!(listener_matches_query(&lst, "Auth API", "Backend", "Core", "4812"));
        assert!(!listener_matches_query(&lst, "Auth API", "Backend", "Core", "postgres"));
    }
}
