//! Optional bounded loopback HTTP response checks; no redirects or proxy use.

use std::collections::{HashSet, VecDeque};
use std::io::{ErrorKind, Read, Write};
use std::net::{IpAddr, SocketAddr, TcpStream};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

pub const MAX_WORKERS: usize = 4;
pub const TIMEOUT_SECS: f64 = 1.0;
pub const MAX_PROBE_HISTORY: usize = 20;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProbeResult {
    pub state: String,
    pub status: u16,
    pub detail: String,
    pub latency_ms: u32,
}

impl ProbeResult {
    pub fn new(state: &str, status: u16, detail: &str) -> Self {
        Self {
            state: state.to_owned(),
            status,
            detail: detail.to_owned(),
            latency_ms: 0,
        }
    }

    pub fn with_latency(mut self, latency_ms: u32) -> Self {
        self.latency_ms = latency_ms;
        self
    }

    pub fn label(&self) -> String {
        if self.state == "responding" {
            if self.latency_ms > 0 {
                format!("HTTP {} · {}ms", self.status, self.latency_ms)
            } else {
                format!("HTTP {}", self.status)
            }
        } else if self.state == "protocol_mismatch" {
            "not HTTP".to_owned()
        } else {
            self.state.clone()
        }
    }
}

/// Bounded ring buffer of recent HTTP probe latencies (ms) for sparklines.
#[derive(Debug, Clone, Default)]
pub struct ProbeHistory {
    samples: VecDeque<(bool, u32)>,
}

impl ProbeHistory {
    pub fn push(&mut self, result: &ProbeResult) {
        if self.samples.len() >= MAX_PROBE_HISTORY {
            self.samples.pop_front();
        }
        let ok = result.state == "responding" && result.status < 500;
        self.samples.push_back((ok, result.latency_ms));
    }

    pub fn latency_series(&self) -> Vec<f32> {
        self.samples.iter().map(|(_, ms)| *ms as f32).collect()
    }

    pub fn is_empty(&self) -> bool {
        self.samples.is_empty()
    }
}

pub fn probe(port: u16, host: &str, timeout_secs: f64) -> ProbeResult {
    let Ok(ip) = host.parse::<IpAddr>() else {
        return ProbeResult::new("refused", 0, "Numeric loopback address required");
    };
    if !ip.is_loopback() || port == 0 {
        return ProbeResult::new("refused", 0, "Invalid loopback endpoint");
    }

    let started = Instant::now();
    let timeout = Duration::from_secs_f64(timeout_secs.max(0.05));
    let deadline = started + timeout;
    let addr = SocketAddr::new(ip, port);

    let mut stream = match TcpStream::connect_timeout(&addr, timeout) {
        Ok(s) => s,
        Err(e) => {
            return match e.kind() {
                ErrorKind::ConnectionRefused => ProbeResult::new("refused", 0, ""),
                ErrorKind::TimedOut | ErrorKind::WouldBlock => {
                    ProbeResult::new("timeout", 0, "")
                }
                _ => ProbeResult::new(
                    "protocol_mismatch",
                    0,
                    &e.to_string().chars().take(120).collect::<String>(),
                ),
            };
        }
    };

    let left = deadline.saturating_duration_since(Instant::now());
    if left.is_zero() {
        return ProbeResult::new("timeout", 0, "");
    }
    let _ = stream.set_write_timeout(Some(left.max(Duration::from_millis(1))));
    if let Err(e) = stream.write_all(b"HEAD / HTTP/1.0\r\nHost: localhost\r\n\r\n") {
        return match e.kind() {
            ErrorKind::TimedOut | ErrorKind::WouldBlock => ProbeResult::new("timeout", 0, ""),
            ErrorKind::ConnectionRefused => ProbeResult::new("refused", 0, ""),
            _ => ProbeResult::new(
                "protocol_mismatch",
                0,
                &e.to_string().chars().take(120).collect::<String>(),
            ),
        };
    }

    let mut data = Vec::new();
    let mut buf = [0u8; 256];
    while !data.windows(2).any(|w| w == b"\r\n") && data.len() < 1024 {
        let left = deadline.saturating_duration_since(Instant::now());
        if left.is_zero() {
            return ProbeResult::new("timeout", 0, "");
        }
        let _ = stream.set_read_timeout(Some(left));
        match stream.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => data.extend_from_slice(&buf[..n]),
            Err(e) => {
                return match e.kind() {
                    ErrorKind::TimedOut | ErrorKind::WouldBlock => {
                        ProbeResult::new("timeout", 0, "")
                    }
                    ErrorKind::ConnectionRefused => ProbeResult::new("refused", 0, ""),
                    _ => ProbeResult::new(
                        "protocol_mismatch",
                        0,
                        &e.to_string().chars().take(120).collect::<String>(),
                    ),
                };
            }
        }
    }

    let first_line = data
        .split(|&b| b == b'\r' || b == b'\n')
        .next()
        .unwrap_or(&[]);
    let text = String::from_utf8_lossy(first_line);
    let mut parts = text.split_whitespace();
    if let (Some(proto), Some(code)) = (parts.next(), parts.next())
        && proto.starts_with("HTTP/")
        && let Ok(status) = code.parse::<u16>()
    {
        let elapsed_ms = started.elapsed().as_millis().clamp(1, u32::MAX as u128) as u32;
        return ProbeResult::new("responding", status, "").with_latency(elapsed_ms);
    }

    ProbeResult::new("protocol_mismatch", 0, "")
}

struct Job {
    key: String,
    port: u16,
    host: String,
}

struct QueueState {
    jobs: Vec<Job>,
    pending: HashSet<String>,
    closed: bool,
}

pub struct ProbePool {
    state: Arc<(Mutex<QueueState>, Condvar)>,
    workers: Vec<JoinHandle<()>>,
    closed: Arc<AtomicBool>,
}

impl ProbePool {
    pub fn new<F>(on_result: F) -> Self
    where
        F: Fn(String, ProbeResult) + Send + Sync + 'static,
    {
        let state = Arc::new((
            Mutex::new(QueueState {
                jobs: Vec::new(),
                pending: HashSet::new(),
                closed: false,
            }),
            Condvar::new(),
        ));
        let closed = Arc::new(AtomicBool::new(false));
        let callback = Arc::new(on_result);
        let mut workers = Vec::with_capacity(MAX_WORKERS);

        for idx in 0..MAX_WORKERS {
            let st = Arc::clone(&state);
            let cl = Arc::clone(&closed);
            let cb = Arc::clone(&callback);
            if let Ok(handle) = thread::Builder::new()
                .name(format!("http-probe-{idx}"))
                .spawn(move || {
                    loop {
                        let job = {
                            let (lock, cv) = &*st;
                            let Ok(mut guard) = lock.lock() else {
                                break;
                            };
                            while guard.jobs.is_empty() && !guard.closed {
                                let Ok(g) = cv.wait(guard) else {
                                    return;
                                };
                                guard = g;
                            }
                            if guard.closed && guard.jobs.is_empty() {
                                break;
                            }
                            guard.jobs.remove(0)
                        };
                        let res = probe(job.port, &job.host, TIMEOUT_SECS);
                        {
                            let (lock, _) = &*st;
                            if let Ok(mut guard) = lock.lock() {
                                guard.pending.remove(&job.key);
                            }
                        }
                        if !cl.load(Ordering::Relaxed) {
                            cb(job.key, res);
                        }
                    }
                })
            {
                workers.push(handle);
            }
        }

        Self {
            state,
            workers,
            closed,
        }
    }

    pub fn request(&self, key: String, port: u16, host: String) -> bool {
        let (lock, cv) = &*self.state;
        let Ok(mut guard) = lock.lock() else {
            return false;
        };
        if guard.closed || guard.pending.contains(&key) || guard.pending.len() >= 32 {
            return false;
        }
        guard.pending.insert(key.clone());
        guard.jobs.push(Job { key, port, host });
        cv.notify_one();
        true
    }

    pub fn close(&self) {
        self.closed.store(true, Ordering::Relaxed);
        let (lock, cv) = &*self.state;
        if let Ok(mut guard) = lock.lock() {
            guard.closed = true;
            guard.jobs.clear();
            cv.notify_all();
        }
    }
}

impl Drop for ProbePool {
    fn drop(&mut self) {
        self.close();
        for handle in self.workers.drain(..) {
            let _ = handle.join();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::TcpListener;

    #[test]
    fn probe_invalid_and_responding() {
        assert_eq!(probe(0, "127.0.0.1", 0.2).state, "refused");
        assert_eq!(probe(80, "not-an-ip", 0.2).state, "refused");

        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let server = thread::spawn(move || {
            if let Ok((mut conn, _)) = listener.accept() {
                let mut buf = [0u8; 256];
                let _ = conn.read(&mut buf);
                let _ = conn.write_all(b"HTTP/1.0 200 OK\r\nContent-Length: 0\r\n\r\n");
            }
        });
        let res = probe(port, "127.0.0.1", 1.0);
        server.join().unwrap();
        assert_eq!(res.state, "responding");
        assert_eq!(res.status, 200);
        assert!(res.latency_ms >= 1);
        assert!(res.label().starts_with("HTTP 200 · "));

        let mut hist = ProbeHistory::default();
        hist.push(&res);
        assert_eq!(hist.latency_series().len(), 1);
    }

    #[test]
    fn probe_pool_bounds_and_callback() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        drop(listener);

        let results = Arc::new(Mutex::new(Vec::new()));
        let r2 = Arc::clone(&results);
        let pool = ProbePool::new(move |k, r| {
            r2.lock().unwrap().push((k, r));
        });
        for i in 0..8 {
            assert!(pool.request(format!("k{i}"), port, "127.0.0.1".into()));
        }
        let start = Instant::now();
        while start.elapsed() < Duration::from_secs(10) {
            if results.lock().unwrap().len() == 8 {
                break;
            }
            thread::sleep(Duration::from_millis(50));
        }
        let collected = results.lock().unwrap();
        assert_eq!(collected.len(), 8);
        assert!(
            collected
                .iter()
                .all(|(_, r)| r.state == "refused" || r.state == "timeout")
        );
    }
}
