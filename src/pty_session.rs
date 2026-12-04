//! ConPTY session wrapper (`portable-pty`) with Windows Job Object descendant tracking.

use crate::port_monitor::windows_owner;
use portable_pty::{CommandBuilder, MasterPty, PtySize, native_pty_system};
use std::collections::HashSet;
use std::io::{Read, Write};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};

pub struct ShellSpec {
    pub key: &'static str,
    pub exe: &'static str,
}

pub const SHELLS: &[ShellSpec] = &[
    ShellSpec {
        key: "pwsh",
        exe: "pwsh.exe",
    },
    ShellSpec {
        key: "powershell",
        exe: "powershell.exe",
    },
    ShellSpec {
        key: "cmd",
        exe: "cmd.exe",
    },
    ShellSpec {
        key: "wsl",
        exe: "wsl.exe",
    },
];

pub fn find_in_path(exe: &str) -> Option<PathBuf> {
    let p = PathBuf::from(exe);
    if p.is_absolute() && p.is_file() {
        return Some(p);
    }
    let path_env = std::env::var_os("PATH")?;
    for dir in std::env::split_paths(&path_env) {
        let candidate = dir.join(exe);
        if candidate.is_file() {
            return Some(candidate);
        }
    }
    None
}

pub fn available_shells() -> Vec<(&'static str, PathBuf)> {
    SHELLS
        .iter()
        .filter_map(|spec| find_in_path(spec.exe).map(|path| (spec.key, path)))
        .collect()
}

pub fn shell_exe(key: &str) -> Option<&'static str> {
    SHELLS.iter().find(|s| s.key == key).map(|s| s.exe)
}

#[cfg(windows)]
pub struct JobTracker {
    job: windows_sys::Win32::Foundation::HANDLE,
}

#[cfg(windows)]
// SAFETY: Windows Job Object handles are kernel handles safe to query/close from any thread.
unsafe impl Send for JobTracker {}
#[cfg(windows)]
// SAFETY: Windows Job Object handles are safe for concurrent kernel API queries.
unsafe impl Sync for JobTracker {}

#[cfg(windows)]
impl JobTracker {
    pub fn new(pid: u32) -> Result<Self, String> {
        use windows_sys::Win32::Foundation::CloseHandle;
        use windows_sys::Win32::System::JobObjects::{
            AssignProcessToJobObject, CreateJobObjectW,
        };
        use windows_sys::Win32::System::Threading::{
            OpenProcess, PROCESS_QUERY_INFORMATION, PROCESS_SET_QUOTA, PROCESS_TERMINATE,
        };

        // SAFETY: Creating an unnamed Job Object with default security attributes.
        let job = unsafe { CreateJobObjectW(std::ptr::null(), std::ptr::null()) };
        if job.is_null() {
            return Err("CreateJobObjectW failed".to_owned());
        }

        // SAFETY: Opening process to assign it to the newly created job object.
        let proc_handle = unsafe {
            OpenProcess(
                PROCESS_SET_QUOTA | PROCESS_TERMINATE | PROCESS_QUERY_INFORMATION,
                0,
                pid,
            )
        };
        if proc_handle.is_null() {
            // SAFETY: Closing job handle on failure.
            unsafe { CloseHandle(job) };
            return Err(format!("OpenProcess({pid}) failed"));
        }

        // SAFETY: Both handles are valid and freshly opened.
        let assigned = unsafe { AssignProcessToJobObject(job, proc_handle) != 0 };
        // SAFETY: Process handle no longer needed after assignment attempt.
        unsafe { CloseHandle(proc_handle) };

        if !assigned {
            // SAFETY: Closing job handle on failure.
            unsafe { CloseHandle(job) };
            return Err("AssignProcessToJobObject failed".to_owned());
        }

        Ok(Self { job })
    }

    pub fn pids(&self) -> HashSet<u32> {
        use windows_sys::Win32::System::JobObjects::{
            JOBOBJECT_BASIC_PROCESS_ID_LIST, JobObjectBasicProcessIdList, QueryInformationJobObject,
        };

        let mut size: usize = 64 + 8 * 256;
        for _ in 0..4 {
            let words = size.div_ceil(std::mem::size_of::<usize>());
            let mut buf = vec![0usize; words];
            let byte_len = words * std::mem::size_of::<usize>();
            let mut needed: u32 = 0;
            // SAFETY: Buffer `buf` is `usize`-aligned (satisfies `JOBOBJECT_BASIC_PROCESS_ID_LIST`)
            // and `byte_len` bytes long; `needed` receives the required size.
            let ok = unsafe {
                QueryInformationJobObject(
                    self.job,
                    JobObjectBasicProcessIdList,
                    buf.as_mut_ptr().cast(),
                    byte_len as u32,
                    &mut needed,
                ) != 0
            };
            if ok && byte_len >= std::mem::size_of::<JOBOBJECT_BASIC_PROCESS_ID_LIST>() {
                // SAFETY: `buf` is `usize`-aligned and large enough for `JOBOBJECT_BASIC_PROCESS_ID_LIST`.
                let header = unsafe { &*(buf.as_ptr() as *const JOBOBJECT_BASIC_PROCESS_ID_LIST) };
                let count = header.NumberOfProcessIdsInList as usize;
                let max_count = (byte_len - 8) / std::mem::size_of::<usize>();
                let safe_count = count.min(max_count);
                let list_ptr = header.ProcessIdList.as_ptr();
                // SAFETY: `safe_count` is bounds-checked against `byte_len`.
                let slice = unsafe { std::slice::from_raw_parts(list_ptr, safe_count) };
                return slice.iter().map(|&p| p as u32).collect();
            }
            size = 64 + ((needed as usize) / 8 + 64) * 8;
        }
        HashSet::new()
    }
}

#[cfg(windows)]
impl Drop for JobTracker {
    fn drop(&mut self) {
        if !self.job.is_null() {
            // SAFETY: Closing owned Job Object handle.
            unsafe {
                windows_sys::Win32::Foundation::CloseHandle(self.job);
            }
            self.job = std::ptr::null_mut();
        }
    }
}

#[derive(Debug, Clone)]
pub struct DescendantInfo {
    pub pid: u32,
    pub create_time: u64,
}

pub struct PtySession {
    pub pid: Option<u32>,
    pub attribution_error: String,
    master: Mutex<Option<Box<dyn MasterPty + Send>>>,
    writer: Arc<Mutex<Option<Box<dyn Write + Send>>>>,
    child: Mutex<Box<dyn portable_pty::Child + Send + Sync>>,
    job: Option<JobTracker>,
    closed: Arc<AtomicBool>,
    reader_handle: Mutex<Option<JoinHandle<()>>>,
}

impl PtySession {
    #[allow(clippy::too_many_arguments)]
    pub fn spawn<FData, FExit>(
        shell: &str,
        cwd: &str,
        _distro: &str,
        args: &[String],
        cols: u16,
        rows: u16,
        on_data: FData,
        on_exit: FExit,
    ) -> Result<Self, String>
    where
        FData: Fn(&[u8]) + Send + 'static,
        FExit: Fn() + Send + 'static,
    {
        let exe = shell_exe(shell).ok_or_else(|| format!("Unknown shell: {shell}"))?;
        let exe_path = find_in_path(exe).ok_or_else(|| format!("Shell unavailable: {shell}"))?;

        let pty_system = native_pty_system();
        let pair = pty_system
            .openpty(PtySize {
                rows: rows.max(2),
                cols: cols.max(2),
                pixel_width: 0,
                pixel_height: 0,
            })
            .map_err(|e| format!("openpty failed: {e}"))?;

        let mut cmd = CommandBuilder::new(exe_path);
        for arg in args {
            cmd.arg(arg);
        }
        if shell != "wsl" && !cwd.is_empty() {
            cmd.cwd(cwd);
        }

        let child = pair
            .slave
            .spawn_command(cmd)
            .map_err(|e| format!("spawn failed: {e}"))?;
        drop(pair.slave);

        let pid = child.process_id();

        let mut attribution_error = String::new();
        let job = if shell != "wsl" {
            if let Some(p) = pid {
                match JobTracker::new(p) {
                    Ok(j) => Some(j),
                    Err(e) => {
                        attribution_error = format!("Job tracking unavailable: {e}");
                        None
                    }
                }
            } else {
                None
            }
        } else {
            None
        };

        let mut reader = pair
            .master
            .try_clone_reader()
            .map_err(|e| format!("clone reader failed: {e}"))?;
        let writer = Arc::new(Mutex::new(Some(
            pair.master
                .take_writer()
                .map_err(|e| format!("take writer failed: {e}"))?,
        )));

        let closed = Arc::new(AtomicBool::new(false));
        let closed_clone = Arc::clone(&closed);
        let writer_clone = Arc::clone(&writer);
        let reader_handle = thread::Builder::new()
            .name(format!("pty-reader-{}", pid.unwrap_or(0)))
            .spawn(move || {
                let mut buf = [0u8; 8192];
                let mut tail: Vec<u8> = Vec::new();
                while !closed_clone.load(Ordering::Relaxed) {
                    match reader.read(&mut buf) {
                        Ok(0) => break,
                        Ok(n) => {
                            let chunk = &buf[..n];
                            if scan_dsr_query(&mut tail, chunk)
                                && let Ok(mut guard) = writer_clone.lock()
                                && let Some(ref mut w) = *guard
                            {
                                let _ = w.write_all(b"\x1b[1;1R");
                                let _ = w.flush();
                            }
                            on_data(chunk);
                        }
                        Err(_) => break,
                    }
                }
                on_exit();
            })
            .map_err(|e| format!("spawn reader failed: {e}"))?;

        Ok(Self {
            pid,
            attribution_error,
            master: Mutex::new(Some(pair.master)),
            writer,
            child: Mutex::new(child),
            job,
            closed,
            reader_handle: Mutex::new(Some(reader_handle)),
        })
    }

    pub fn write_str(&self, text: &str) {
        if self.closed.load(Ordering::Relaxed) {
            return;
        }
        if let Ok(mut guard) = self.writer.lock()
            && let Some(ref mut w) = *guard
        {
            let _ = w.write_all(text.as_bytes());
            let _ = w.flush();
        }
    }

    pub fn send_ctrl_c(&self) {
        self.write_str("\x03");
    }

    pub fn resize(&self, cols: u16, rows: u16) {
        if let Ok(guard) = self.master.lock()
            && let Some(ref m) = *guard
        {
            let _ = m.resize(PtySize {
                rows: rows.max(2),
                cols: cols.max(2),
                pixel_width: 0,
                pixel_height: 0,
            });
        }
    }

    pub fn descendant_infos(&self) -> Vec<DescendantInfo> {
        let Some(ref job) = self.job else {
            return Vec::new();
        };
        let mut out = Vec::new();
        for pid in job.pids() {
            if Some(pid) == self.pid {
                continue;
            }
            if let Some(owner) = windows_owner(pid) {
                if owner.name.eq_ignore_ascii_case("conhost.exe") {
                    continue;
                }
                out.push(DescendantInfo {
                    pid,
                    create_time: owner.create_time,
                });
            }
        }
        out
    }

    pub fn close(&self) {
        if self.closed.swap(true, Ordering::SeqCst) {
            return;
        }
        // Kill job descendants first so orphaned child processes do not linger.
        let descendants = self.descendant_infos();
        #[cfg(windows)]
        {
            use windows_sys::Win32::Foundation::CloseHandle;
            use windows_sys::Win32::System::Threading::{
                OpenProcess, PROCESS_TERMINATE, TerminateProcess,
            };
            for d in descendants {
                if let Some(live) = windows_owner(d.pid)
                    && live.create_time == d.create_time
                {
                    // SAFETY: Terminating verified job descendant process.
                    unsafe {
                        let h = OpenProcess(PROCESS_TERMINATE, 0, d.pid);
                        if !h.is_null() {
                            let _ = TerminateProcess(h, 1);
                            CloseHandle(h);
                        }
                    }
                }
            }
        }
        if let Ok(mut child) = self.child.lock() {
            let _ = child.kill();
            let _ = child.wait();
        }
        if let Ok(mut w) = self.writer.lock() {
            *w = None;
        }
        if let Ok(mut m) = self.master.lock() {
            *m = None;
        }
        if let Ok(mut handle) = self.reader_handle.lock() {
            drop(handle.take());
        }
    }
}

impl Drop for PtySession {
    fn drop(&mut self) {
        self.close();
    }
}

pub(crate) fn scan_dsr_query(tail: &mut Vec<u8>, chunk: &[u8]) -> bool {
    const DSR_QUERY: &[u8] = b"\x1b[6n";
    tail.extend_from_slice(chunk);
    if tail.windows(DSR_QUERY.len()).any(|w| w == DSR_QUERY) {
        tail.clear();
        true
    } else {
        if tail.len() >= DSR_QUERY.len() {
            let drain = tail.len() - (DSR_QUERY.len() - 1);
            tail.drain(..drain);
        }
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{Duration, Instant};

    #[test]
    fn available_shells_includes_cmd() {
        let shells = available_shells();
        assert!(shells.iter().any(|(k, _)| *k == "cmd"));
    }

    #[test]
    fn cmd_echo_roundtrip_via_conpty() {
        let captured = Arc::new(Mutex::new(Vec::<u8>::new()));
        let cap2 = Arc::clone(&captured);
        let pty = PtySession::spawn(
            "cmd",
            "",
            "",
            &["/Q".into()],
            100,
            30,
            move |bytes| {
                if let Ok(mut g) = cap2.lock() {
                    g.extend_from_slice(bytes);
                }
            },
            || {},
        )
        .unwrap();

        pty.write_str("echo PORTS_RUST_OK\r\n");
        let start = Instant::now();
        let mut found = false;
        while start.elapsed() < Duration::from_secs(6) {
            if let Ok(g) = captured.lock() {
                let text = String::from_utf8_lossy(&g);
                if text.contains("PORTS_RUST_OK") {
                    found = true;
                    break;
                }
            }
            thread::sleep(Duration::from_millis(50));
        }
        let text_out = String::from_utf8_lossy(&captured.lock().unwrap()).into_owned();
        pty.close();
        assert!(found, "did not observe echo output from ConPTY cmd.exe; got: {text_out:?}");
    }

    #[test]
    fn dsr_query_triggers_once_and_handles_split_escape() {
        let mut tail = Vec::new();
        assert!(!scan_dsr_query(&mut tail, b"prefix "));
        assert!(!scan_dsr_query(&mut tail, b"\x1b["));
        assert!(scan_dsr_query(&mut tail, b"6n suffix"));
        assert!(!scan_dsr_query(&mut tail, b"trailing data"));
        assert!(scan_dsr_query(&mut tail, b"\x1b[6n"));
        assert!(!scan_dsr_query(&mut tail, b"after clear"));
    }
}
