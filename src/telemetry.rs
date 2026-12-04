//! Pure-Rust Windows process resource telemetry (CPU % & Working Set RAM MB across
//! Job Object descendants) and zero-spawn `.git/HEAD` branch detection.

use std::collections::{HashMap, HashSet, VecDeque};
use std::path::{Path, PathBuf};
use std::time::Instant;

pub const MAX_RESOURCE_SAMPLES: usize = 30;

/// Single point-in-time resource measurement for a terminal session's process tree.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct ResourceSample {
    pub cpu_percent: f32,
    pub memory_mb: f32,
}

/// Bounded ring buffer of recent resource samples for sparkline rendering.
#[derive(Debug, Clone, Default)]
pub struct ResourceHistory {
    samples: VecDeque<ResourceSample>,
}

impl ResourceHistory {
    pub fn push(&mut self, sample: ResourceSample) {
        if self.samples.len() >= MAX_RESOURCE_SAMPLES {
            self.samples.pop_front();
        }
        self.samples.push_back(sample);
    }

    pub fn latest(&self) -> ResourceSample {
        self.samples.back().copied().unwrap_or_default()
    }

    pub fn cpu_series(&self) -> Vec<f32> {
        self.samples.iter().map(|s| s.cpu_percent).collect()
    }

    pub fn mem_series(&self) -> Vec<f32> {
        self.samples.iter().map(|s| s.memory_mb).collect()
    }

    pub fn is_empty(&self) -> bool {
        self.samples.is_empty()
    }
}

/// Stateful per-PID CPU time delta tracker for computing normalized CPU %.
pub struct CpuSampler {
    prev_times: HashMap<u32, (u64, Instant)>,
    logical_cores: f64,
}

impl Default for CpuSampler {
    fn default() -> Self {
        Self::new()
    }
}

impl CpuSampler {
    pub fn new() -> Self {
        let cores = std::thread::available_parallelism()
            .map(|n| n.get() as f64)
            .unwrap_or(1.0)
            .max(1.0);
        Self {
            prev_times: HashMap::new(),
            logical_cores: cores,
        }
    }

    /// Sample aggregated CPU % and Working Set RAM (MB) across all PIDs in a process group.
    pub fn sample_group(&mut self, pids: &HashSet<u32>) -> ResourceSample {
        let now = Instant::now();
        let mut total_cpu = 0.0_f64;
        let mut total_mem_bytes = 0_u64;

        for &pid in pids {
            if let Some((cpu_100ns, mem_bytes)) = query_process_stats(pid) {
                total_mem_bytes = total_mem_bytes.saturating_add(mem_bytes);
                if let Some((prev_100ns, prev_at)) = self.prev_times.insert(pid, (cpu_100ns, now)) {
                    let wall_secs = now.saturating_duration_since(prev_at).as_secs_f64();
                    if wall_secs >= 0.05 {
                        let delta_cpu_secs = cpu_100ns.saturating_sub(prev_100ns) as f64 * 1e-7;
                        let pct = (delta_cpu_secs / (wall_secs * self.logical_cores)) * 100.0;
                        if pct.is_finite() && pct >= 0.0 {
                            total_cpu += pct;
                        }
                    }
                }
            }
        }

        ResourceSample {
            cpu_percent: (total_cpu as f32).clamp(0.0, 100.0),
            memory_mb: (total_mem_bytes as f64 / (1024.0 * 1024.0)) as f32,
        }
    }

    /// Remove stale PID entries that are no longer part of any active session.
    pub fn retain_pids(&mut self, active: &HashSet<u32>) {
        self.prev_times.retain(|pid, _| active.contains(pid));
    }
}

#[cfg(windows)]
fn query_process_stats(pid: u32) -> Option<(u64, u64)> {
    use windows_sys::Win32::Foundation::{CloseHandle, FILETIME};
    use windows_sys::Win32::System::ProcessStatus::{
        K32GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS,
    };
    use windows_sys::Win32::System::Threading::{
        GetProcessTimes, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION,
    };

    if pid == 0 {
        return None;
    }

    // SAFETY: `OpenProcess` with `PROCESS_QUERY_LIMITED_INFORMATION` is read-only.
    let handle = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid) };
    if handle.is_null() {
        return None;
    }

    let mut creation = FILETIME {
        dwLowDateTime: 0,
        dwHighDateTime: 0,
    };
    let mut exit = creation;
    let mut kernel = creation;
    let mut user = creation;
    // SAFETY: Valid process handle and out-pointers.
    let times_ok = unsafe {
        GetProcessTimes(
            handle,
            &raw mut creation,
            &raw mut exit,
            &raw mut kernel,
            &raw mut user,
        )
    };

    // SAFETY: Zero-initialized `PROCESS_MEMORY_COUNTERS` with `cb` set.
    let mut mem: PROCESS_MEMORY_COUNTERS = unsafe { std::mem::zeroed() };
    mem.cb = std::mem::size_of::<PROCESS_MEMORY_COUNTERS>() as u32;
    // SAFETY: Valid process handle and properly sized `PROCESS_MEMORY_COUNTERS`.
    let mem_ok = unsafe { K32GetProcessMemoryInfo(handle, &raw mut mem, mem.cb) };

    // SAFETY: Close handle returned by `OpenProcess`.
    unsafe {
        CloseHandle(handle);
    }

    let cpu_100ns = if times_ok != 0 {
        filetime_to_u64(kernel).saturating_add(filetime_to_u64(user))
    } else {
        0
    };
    let mem_bytes = if mem_ok != 0 {
        mem.WorkingSetSize as u64
    } else {
        0
    };
    if times_ok == 0 && mem_ok == 0 {
        return None;
    }
    Some((cpu_100ns, mem_bytes))
}

#[cfg(windows)]
fn filetime_to_u64(ft: windows_sys::Win32::Foundation::FILETIME) -> u64 {
    ((ft.dwHighDateTime as u64) << 32) | (ft.dwLowDateTime as u64)
}

#[cfg(not(windows))]
fn query_process_stats(_pid: u32) -> Option<(u64, u64)> {
    None
}

/// Read the active Git branch (or short detached commit hash) by walking upward from `cwd`
/// and reading `.git/HEAD` directly—zero `git.exe` process spawn overhead.
pub fn read_git_branch(cwd: &Path) -> Option<String> {
    if cwd.as_os_str().is_empty() {
        return None;
    }
    let mut current: Option<&Path> = Some(cwd);
    let mut depth = 0usize;
    while let Some(dir) = current {
        if depth > 24 {
            break;
        }
        depth += 1;

        let dot_git = dir.join(".git");
        if dot_git.is_dir() {
            return parse_head_file(&dot_git.join("HEAD"));
        } else if dot_git.is_file() {
            // Worktree or submodule: `.git` file contains `gitdir: <path>`
            let content = std::fs::read_to_string(&dot_git).ok()?;
            let gitdir_raw = content.trim().strip_prefix("gitdir:")?.trim();
            let gitdir_path = PathBuf::from(gitdir_raw);
            let resolved = if gitdir_path.is_absolute() {
                gitdir_path
            } else {
                dir.join(gitdir_path)
            };
            return parse_head_file(&resolved.join("HEAD"));
        }

        current = dir.parent();
    }
    None
}

fn parse_head_file(head_path: &Path) -> Option<String> {
    let raw = std::fs::read_to_string(head_path).ok()?;
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    if let Some(rest) = trimmed.strip_prefix("ref:") {
        let ref_name = rest.trim();
        let branch = ref_name
            .strip_prefix("refs/heads/")
            .or_else(|| ref_name.strip_prefix("refs/tags/"))
            .unwrap_or(ref_name);
        if branch.is_empty() {
            None
        } else {
            Some(branch.chars().take(48).collect())
        }
    } else if trimmed.len() >= 7 && trimmed.bytes().all(|b| b.is_ascii_hexdigit()) {
        Some(trimmed[..7].to_owned())
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::profiles::new_id;

    #[test]
    fn resource_history_caps_at_max_samples() {
        let mut hist = ResourceHistory::default();
        assert!(hist.is_empty());
        for i in 0..(MAX_RESOURCE_SAMPLES + 10) {
            hist.push(ResourceSample {
                cpu_percent: i as f32,
                memory_mb: (i * 2) as f32,
            });
        }
        assert_eq!(hist.cpu_series().len(), MAX_RESOURCE_SAMPLES);
        assert_eq!(hist.mem_series().len(), MAX_RESOURCE_SAMPLES);
        assert_eq!(hist.latest().cpu_percent, (MAX_RESOURCE_SAMPLES + 9) as f32);
    }

    #[test]
    fn read_git_branch_handles_normal_nested_detached_and_worktree() {
        let root = std::env::temp_dir().join(format!("ports-git-test-{}", new_id()));
        let git_dir = root.join(".git");
        let nested = root.join("apps").join("web");
        std::fs::create_dir_all(&git_dir).unwrap();
        std::fs::create_dir_all(&nested).unwrap();

        std::fs::write(git_dir.join("HEAD"), "ref: refs/heads/feat/service-map\n").unwrap();
        assert_eq!(read_git_branch(&nested).as_deref(), Some("feat/service-map"));

        std::fs::write(
            git_dir.join("HEAD"),
            "bb19cb41234567890abcdef1234567890abcdef0\n",
        )
        .unwrap();
        assert_eq!(read_git_branch(&root).as_deref(), Some("bb19cb4"));

        // Worktree `.git` file pointing to an external gitdir
        let wt = root.join("worktree_sub");
        let real_git = root.join("real_gitdir");
        std::fs::create_dir_all(&wt).unwrap();
        std::fs::create_dir_all(&real_git).unwrap();
        std::fs::write(real_git.join("HEAD"), "ref: refs/heads/main\n").unwrap();
        std::fs::write(wt.join(".git"), format!("gitdir: {}\n", real_git.display())).unwrap();
        assert_eq!(read_git_branch(&wt).as_deref(), Some("main"));

        let _ = std::fs::remove_dir_all(&root);
    }
}
