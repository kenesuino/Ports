//! Pure-Rust GitHub Releases auto-updater using native Windows WinHTTP + SHA-256 verification.

use eframe::egui;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread;

pub const LATEST_RELEASE_API_URL: &str =
    "https://api.github.com/repos/kenesuino/Ports/releases/latest";

/// Simple `major.minor.patch` semantic version for comparing releases.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct SemVer {
    pub major: u64,
    pub minor: u64,
    pub patch: u64,
}

impl SemVer {
    /// Parse a version string like `"0.1.0"`, `"v0.2.1"`, or `"v1.0.0-rc1"`.
    /// Pre-release suffixes are rejected when `allow_prerelease` is `false`.
    pub fn parse(raw: &str) -> Option<Self> {
        let trimmed = raw.trim().trim_start_matches(['v', 'V']);
        if trimmed.is_empty() {
            return None;
        }
        // Reject pre-release tags for stable update checks (e.g. "0.2.0-beta.1")
        let core = trimmed.split('+').next()?;
        if core.contains('-') {
            return None;
        }
        let mut parts = core.split('.');
        let major = parts.next()?.parse::<u64>().ok()?;
        let minor = parts.next()?.parse::<u64>().ok()?;
        let patch = parts.next().unwrap_or("0").parse::<u64>().ok()?;
        if parts.next().is_some() {
            return None;
        }
        Some(Self {
            major,
            minor,
            patch,
        })
    }
}

/// Parsed metadata for an available GitHub release.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UpdateRelease {
    pub version: String,
    pub tag_name: String,
    pub release_notes: String,
    pub html_url: String,
    pub installer_url: String,
    pub installer_name: String,
    pub installer_size: u64,
    pub sha256_url: Option<String>,
}

/// Live UI-facing state of the auto-updater.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UpdateState {
    Idle,
    Checking {
        manual: bool,
    },
    UpToDate {
        manual: bool,
    },
    Available(UpdateRelease),
    Downloading {
        release: UpdateRelease,
        downloaded: u64,
        total: u64,
    },
    ReadyToInstall {
        release: UpdateRelease,
        installer_path: PathBuf,
    },
    Error {
        message: String,
        manual: bool,
    },
}

/// Background update coordinator communicating over an `mpsc` channel.
pub struct UpdateManager {
    egui_ctx: egui::Context,
    tx: Sender<UpdateState>,
    rx: Receiver<UpdateState>,
    download_cancel: Arc<AtomicBool>,
}

impl UpdateManager {
    pub fn new(egui_ctx: egui::Context) -> Self {
        let (tx, rx) = mpsc::channel();
        Self {
            egui_ctx,
            tx,
            rx,
            download_cancel: Arc::new(AtomicBool::new(false)),
        }
    }

    /// Drain any pending state transitions from background check/download threads.
    pub fn poll(&self) -> Option<UpdateState> {
        let mut latest = None;
        while let Ok(st) = self.rx.try_recv() {
            latest = Some(st);
        }
        latest
    }

    /// Spawn a background thread to check GitHub Releases for a newer version.
    pub fn check_now(&self, manual: bool) {
        let tx = self.tx.clone();
        let ctx = self.egui_ctx.clone();
        let _ = tx.send(UpdateState::Checking { manual });
        ctx.request_repaint();

        let _ = thread::Builder::new()
            .name("ports-update-check".to_owned())
            .spawn(move || {
                let current = env!("CARGO_PKG_VERSION");
                let next_state = match fetch_latest_release(current) {
                    Ok(Some(release)) => UpdateState::Available(release),
                    Ok(None) => UpdateState::UpToDate { manual },
                    Err(message) => UpdateState::Error { message, manual },
                };
                let _ = tx.send(next_state);
                ctx.request_repaint();
            });
    }

    /// Spawn a background thread to download and SHA-256 verify the installer `.exe`.
    pub fn start_download(&self, release: UpdateRelease) {
        self.download_cancel.store(false, Ordering::Relaxed);
        let cancel = Arc::clone(&self.download_cancel);
        let tx = self.tx.clone();
        let ctx = self.egui_ctx.clone();

        let _ = tx.send(UpdateState::Downloading {
            release: release.clone(),
            downloaded: 0,
            total: release.installer_size,
        });
        ctx.request_repaint();

        let _ = thread::Builder::new()
            .name("ports-update-download".to_owned())
            .spawn(move || {
                let result = download_and_verify(&release, &cancel, |downloaded, total| {
                    let _ = tx.send(UpdateState::Downloading {
                        release: release.clone(),
                        downloaded,
                        total,
                    });
                    ctx.request_repaint();
                });

                let final_state = match result {
                    Ok(installer_path) => UpdateState::ReadyToInstall {
                        release,
                        installer_path,
                    },
                    Err(message) => {
                        if cancel.load(Ordering::Relaxed) {
                            UpdateState::Available(release)
                        } else {
                            UpdateState::Error {
                                message,
                                manual: true,
                            }
                        }
                    }
                };
                let _ = tx.send(final_state);
                ctx.request_repaint();
            });
    }

    pub fn cancel_download(&self) {
        self.download_cancel.store(true, Ordering::Relaxed);
    }
}

/// Directory where downloaded update installers are staged (`%LOCALAPPDATA%\Ports\updates`).
pub fn updates_dir() -> PathBuf {
    let base = std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir);
    base.join("Ports").join("updates")
}

/// Verify that a URL uses HTTPS and points to a trusted GitHub release host.
pub fn is_trusted_update_url(url: &str) -> bool {
    let Ok((host, _port, _path)) = parse_https_url(url) else {
        return false;
    };
    let h = host.to_ascii_lowercase();
    h == "api.github.com" || h == "github.com" || h.ends_with(".githubusercontent.com")
}

/// Parse an `https://host[:port]/path` URL into `(host, port, path_and_query)`.
pub fn parse_https_url(url: &str) -> Result<(String, u16, String), String> {
    let rest = url
        .strip_prefix("https://")
        .ok_or_else(|| "Update URL must use HTTPS".to_owned())?;
    let (authority, path) = match rest.find('/') {
        Some(idx) => (&rest[..idx], rest[idx..].to_owned()),
        None => (rest, "/".to_owned()),
    };
    if authority.is_empty() || authority.contains('@') {
        return Err("Invalid update URL authority".to_owned());
    }
    let (host, port) = match authority.rsplit_once(':') {
        Some((h, p)) if !h.is_empty() => {
            let port = p
                .parse::<u16>()
                .map_err(|_| "Invalid port in update URL".to_owned())?;
            (h.to_owned(), port)
        }
        _ => (authority.to_owned(), 443),
    };
    Ok((host, port, path))
}

/// Parse a GitHub `/releases/latest` JSON payload and return `Some(UpdateRelease)` if newer.
pub fn parse_github_release(
    json_body: &str,
    current_version: &str,
) -> Result<Option<UpdateRelease>, String> {
    let data: serde_json::Value =
        serde_json::from_str(json_body).map_err(|e| format!("Invalid release JSON: {e}"))?;
    let obj = data
        .as_object()
        .ok_or_else(|| "Unexpected GitHub Releases response".to_owned())?;

    if obj.get("draft").and_then(|v| v.as_bool()).unwrap_or(false)
        || obj
            .get("prerelease")
            .and_then(|v| v.as_bool())
            .unwrap_or(false)
    {
        return Ok(None);
    }

    let tag_name = obj
        .get("tag_name")
        .and_then(|v| v.as_str())
        .ok_or_else(|| "Release missing tag_name".to_owned())?
        .to_owned();

    let Some(remote_ver) = SemVer::parse(&tag_name) else {
        return Ok(None);
    };
    let current_ver = SemVer::parse(current_version)
        .ok_or_else(|| format!("Invalid current version: {current_version}"))?;
    if remote_ver <= current_ver {
        return Ok(None);
    }

    let html_url = obj
        .get("html_url")
        .and_then(|v| v.as_str())
        .unwrap_or("https://github.com/kenesuino/Ports/releases")
        .to_owned();
    let release_notes = obj
        .get("body")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim()
        .to_owned();

    let assets = obj
        .get("assets")
        .and_then(|v| v.as_array())
        .ok_or_else(|| "Release has no downloadable assets".to_owned())?;

    let mut installer: Option<(String, String, u64)> = None;
    let mut sha256_url: Option<String> = None;

    for asset in assets {
        let Some(name) = asset.get("name").and_then(|v| v.as_str()) else {
            continue;
        };
        let Some(url) = asset.get("browser_download_url").and_then(|v| v.as_str()) else {
            continue;
        };
        if !is_trusted_update_url(url) {
            continue;
        }
        let lower = name.to_ascii_lowercase();
        if lower.starts_with("ports-setup-") && lower.ends_with(".exe") {
            let size = asset.get("size").and_then(|v| v.as_u64()).unwrap_or(0);
            installer = Some((name.to_owned(), url.to_owned(), size));
        } else if (lower.starts_with("ports-setup-") && lower.ends_with(".exe.sha256"))
            || lower == "sha256sums.txt"
        {
            sha256_url = Some(url.to_owned());
        }
    }

    let Some((installer_name, installer_url, installer_size)) = installer else {
        return Err(format!(
            "Release {tag_name} does not contain a Windows Ports-Setup-*.exe installer"
        ));
    };

    Ok(Some(UpdateRelease {
        version: format!("{}.{}.{}", remote_ver.major, remote_ver.minor, remote_ver.patch),
        tag_name,
        release_notes,
        html_url,
        installer_url,
        installer_name,
        installer_size,
        sha256_url,
    }))
}

/// Extract a 64-char lowercase hex SHA-256 digest for `expected_filename` from a `.sha256` / `SHA256SUMS.txt` file.
pub fn parse_sha256_text(text: &str, expected_filename: &str) -> Option<String> {
    let target_lower = expected_filename.to_ascii_lowercase();
    let mut fallback: Option<String> = None;

    for line in text.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let mut parts = trimmed.split_whitespace();
        let Some(hash) = parts.next() else {
            continue;
        };
        if hash.len() != 64 || !hash.bytes().all(|b| b.is_ascii_hexdigit()) {
            continue;
        }
        let hex = hash.to_ascii_lowercase();
        match parts.next() {
            Some(file_part) => {
                let cleaned = file_part.trim_start_matches('*').to_ascii_lowercase();
                if cleaned == target_lower || cleaned.ends_with(&format!("/{target_lower}")) {
                    return Some(hex);
                }
            }
            None => {
                if fallback.is_none() {
                    fallback = Some(hex);
                }
            }
        }
    }
    fallback
}

/// Launch the verified Inno Setup installer silently and detach it so Ports can exit cleanly.
#[cfg(windows)]
pub fn launch_installer(installer_path: &Path) -> Result<(), String> {
    use std::os::windows::process::CommandExt;
    use std::process::Command;

    const DETACHED_PROCESS: u32 = 0x0000_0008;
    const CREATE_NEW_PROCESS_GROUP: u32 = 0x0000_0200;

    if !installer_path.exists() {
        return Err("Downloaded installer file is missing".to_owned());
    }
    Command::new(installer_path)
        .args(["/SILENT", "/CLOSEAPPLICATIONS", "/RESTARTAPPLICATIONS"])
        .creation_flags(DETACHED_PROCESS | CREATE_NEW_PROCESS_GROUP)
        .spawn()
        .map_err(|e| format!("Failed to launch installer: {e}"))?;
    Ok(())
}

#[cfg(not(windows))]
pub fn launch_installer(_installer_path: &Path) -> Result<(), String> {
    Err("Auto-update installation is only supported on Windows".to_owned())
}

fn fetch_latest_release(current_version: &str) -> Result<Option<UpdateRelease>, String> {
    let body = http_get_string(LATEST_RELEASE_API_URL)?;
    parse_github_release(&body, current_version)
}

fn download_and_verify(
    release: &UpdateRelease,
    cancel: &AtomicBool,
    on_progress: impl Fn(u64, u64),
) -> Result<PathBuf, String> {
    if !is_trusted_update_url(&release.installer_url) {
        return Err("Refusing to download update from untrusted host".to_owned());
    }

    let expected_sha256 = if let Some(ref sha_url) = release.sha256_url {
        if !is_trusted_update_url(sha_url) {
            return Err("Refusing to fetch checksum from untrusted host".to_owned());
        }
        let text = http_get_string(sha_url)?;
        Some(
            parse_sha256_text(&text, &release.installer_name)
                .ok_or_else(|| "Could not parse SHA-256 checksum for installer".to_owned())?,
        )
    } else {
        None
    };

    let dir = updates_dir();
    std::fs::create_dir_all(&dir)
        .map_err(|e| format!("Failed to create updates directory: {e}"))?;

    // Sanitize installer filename to prevent any path traversal.
    let safe_name = Path::new(&release.installer_name)
        .file_name()
        .and_then(|n| n.to_str())
        .ok_or_else(|| "Invalid installer filename".to_owned())?;
    let dest_path = dir.join(safe_name);
    let part_path = dir.join(format!("{safe_name}.part"));

    let actual_hex = http_download_to_file(
        &release.installer_url,
        &part_path,
        release.installer_size,
        cancel,
        on_progress,
    )?;

    if let Some(expected) = expected_sha256
        && actual_hex != expected
    {
        let _ = std::fs::remove_file(&part_path);
        return Err("Installer SHA-256 checksum mismatch; download discarded".to_owned());
    }

    if dest_path.exists() {
        let _ = std::fs::remove_file(&dest_path);
    }
    std::fs::rename(&part_path, &dest_path)
        .map_err(|e| format!("Failed to finalize downloaded installer: {e}"))?;
    Ok(dest_path)
}

#[cfg(windows)]
fn http_get_string(url: &str) -> Result<String, String> {
    let bytes = winhttp::get_bytes(url, 512 * 1024)?;
    String::from_utf8(bytes).map_err(|e| format!("Invalid UTF-8 response: {e}"))
}

#[cfg(not(windows))]
fn http_get_string(_url: &str) -> Result<String, String> {
    Err("Update checks are only supported on Windows".to_owned())
}

#[cfg(windows)]
fn http_download_to_file(
    url: &str,
    dest: &Path,
    expected_size: u64,
    cancel: &AtomicBool,
    on_progress: impl Fn(u64, u64),
) -> Result<String, String> {
    winhttp::download_to_file(url, dest, expected_size, cancel, on_progress)
}

#[cfg(not(windows))]
fn http_download_to_file(
    _url: &str,
    _dest: &Path,
    _expected_size: u64,
    _cancel: &AtomicBool,
    _on_progress: impl Fn(u64, u64),
) -> Result<String, String> {
    Err("Update downloads are only supported on Windows".to_owned())
}

#[cfg(windows)]
mod winhttp {
    use super::{is_trusted_update_url, parse_https_url};
    use sha2::{Digest, Sha256};
    use std::io::Write;
    use std::path::Path;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::time::Instant;
    use windows_sys::Win32::Networking::WinHttp::{
        WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, WINHTTP_DISABLE_REDIRECTS, WINHTTP_FLAG_SECURE,
        WINHTTP_OPTION_DISABLE_FEATURE, WINHTTP_QUERY_CONTENT_LENGTH,
        WINHTTP_QUERY_FLAG_NUMBER, WINHTTP_QUERY_LOCATION, WINHTTP_QUERY_STATUS_CODE,
        WinHttpAddRequestHeaders, WinHttpCloseHandle, WinHttpConnect, WinHttpOpen,
        WinHttpOpenRequest, WinHttpQueryHeaders, WinHttpReadData, WinHttpReceiveResponse,
        WinHttpSendRequest, WinHttpSetOption, WinHttpSetTimeouts,
    };

    struct WinHttpHandle(*mut core::ffi::c_void);

    impl Drop for WinHttpHandle {
        fn drop(&mut self) {
            if !self.0.is_null() {
                // SAFETY: Valid handle created by a `WinHttp*` open/connect/request call.
                unsafe {
                    WinHttpCloseHandle(self.0);
                }
            }
        }
    }

    const MAX_REDIRECTS: usize = 5;

    fn open_request_following_redirects(
        initial_url: &str,
    ) -> Result<(WinHttpHandle, WinHttpHandle, WinHttpHandle, u64), String> {
        let mut current_url = initial_url.to_owned();
        let ua = to_wide_null(&format!("Ports/{}", env!("CARGO_PKG_VERSION")));
        let verb = to_wide_null("GET");
        let headers = to_wide_null("Accept: application/vnd.github+json\r\n");

        for _ in 0..=MAX_REDIRECTS {
            if !is_trusted_update_url(&current_url) {
                return Err("Redirected to untrusted update host".to_owned());
            }
            let (host, port, path) = parse_https_url(&current_url)?;
            let host_w = to_wide_null(&host);
            let path_w = to_wide_null(&path);

            // SAFETY: Standard WinHTTP session, connection, and HTTPS request setup.
            let session = WinHttpHandle(unsafe {
                WinHttpOpen(
                    ua.as_ptr(),
                    WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,
                    std::ptr::null(),
                    std::ptr::null(),
                    0,
                )
            });
            if session.0.is_null() {
                return Err("WinHttpOpen failed".to_owned());
            }

            // SAFETY: Valid session handle.
            unsafe {
                let _ = WinHttpSetTimeouts(session.0, 10_000, 10_000, 15_000, 30_000);
            }

            // SAFETY: Valid session handle and NUL-terminated host.
            let connect = WinHttpHandle(unsafe {
                WinHttpConnect(session.0, host_w.as_ptr(), port, 0)
            });
            if connect.0.is_null() {
                return Err(format!("Failed to connect to {host}"));
            }

            // SAFETY: Valid connect handle; `WINHTTP_FLAG_SECURE` enforces HTTPS/TLS.
            let request = WinHttpHandle(unsafe {
                WinHttpOpenRequest(
                    connect.0,
                    verb.as_ptr(),
                    path_w.as_ptr(),
                    std::ptr::null(),
                    std::ptr::null(),
                    std::ptr::null(),
                    WINHTTP_FLAG_SECURE,
                )
            });
            if request.0.is_null() {
                return Err("WinHttpOpenRequest failed".to_owned());
            }

            // Disable automatic redirects so we validate every redirect target host.
            let disable_redirects: u32 = WINHTTP_DISABLE_REDIRECTS;
            // SAFETY: Passing a 4-byte `u32` option value to `WinHttpSetOption`.
            unsafe {
                let _ = WinHttpSetOption(
                    request.0,
                    WINHTTP_OPTION_DISABLE_FEATURE,
                    (&raw const disable_redirects).cast(),
                    std::mem::size_of::<u32>() as u32,
                );
                let _ = WinHttpAddRequestHeaders(
                    request.0,
                    headers.as_ptr(),
                    u32::MAX,
                    0x2000_0000, // WINHTTP_ADDREQ_FLAG_ADD
                );
            }

            // SAFETY: Valid request handle with no request body.
            let sent = unsafe {
                WinHttpSendRequest(
                    request.0,
                    std::ptr::null(),
                    0,
                    std::ptr::null(),
                    0,
                    0,
                    0,
                )
            };
            if sent == 0 {
                return Err("Could not reach GitHub Releases (network error)".to_owned());
            }

            // SAFETY: Valid request handle after `WinHttpSendRequest`.
            let received = unsafe { WinHttpReceiveResponse(request.0, std::ptr::null_mut()) };
            if received == 0 {
                return Err("No response received from GitHub Releases".to_owned());
            }

            let mut status: u32 = 0;
            let mut status_len = std::mem::size_of::<u32>() as u32;
            // SAFETY: Querying numeric HTTP status code into `status`.
            let ok_status = unsafe {
                WinHttpQueryHeaders(
                    request.0,
                    WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
                    std::ptr::null(),
                    (&raw mut status).cast(),
                    &raw mut status_len,
                    std::ptr::null_mut(),
                )
            };
            if ok_status == 0 {
                return Err("Failed to read HTTP status code".to_owned());
            }

            if matches!(status, 301 | 302 | 303 | 307 | 308) {
                let location = query_header_string(request.0, WINHTTP_QUERY_LOCATION)
                    .ok_or_else(|| format!("Redirect ({status}) missing Location header"))?;
                current_url = location;
                continue;
            }

            if status == 404 {
                return Err("No published GitHub release found yet".to_owned());
            }
            if status != 200 {
                return Err(format!("GitHub returned HTTP {status}"));
            }

            let content_len = query_header_string(request.0, WINHTTP_QUERY_CONTENT_LENGTH)
                .and_then(|s| s.trim().parse::<u64>().ok())
                .unwrap_or(0);

            return Ok((session, connect, request, content_len));
        }

        Err("Too many HTTP redirects".to_owned())
    }

    fn query_header_string(request: *mut core::ffi::c_void, query_flag: u32) -> Option<String> {
        let mut len: u32 = 0;
        // SAFETY: First call queries required buffer byte length.
        unsafe {
            WinHttpQueryHeaders(
                request,
                query_flag,
                std::ptr::null(),
                std::ptr::null_mut(),
                &raw mut len,
                std::ptr::null_mut(),
            );
        }
        if len < 2 {
            return None;
        }
        let mut buf = vec![0u16; (len as usize).div_ceil(2)];
        // SAFETY: `buf` has at least `len` bytes capacity.
        let ok = unsafe {
            WinHttpQueryHeaders(
                request,
                query_flag,
                std::ptr::null(),
                buf.as_mut_ptr().cast(),
                &raw mut len,
                std::ptr::null_mut(),
            )
        };
        if ok == 0 {
            return None;
        }
        let chars = (len as usize) / 2;
        Some(String::from_utf16_lossy(&buf[..chars]))
    }

    pub fn get_bytes(url: &str, max_bytes: usize) -> Result<Vec<u8>, String> {
        let (_session, _connect, request, _len) = open_request_following_redirects(url)?;
        let mut out = Vec::new();
        let mut chunk = [0u8; 8192];

        loop {
            let mut read: u32 = 0;
            // SAFETY: Valid request handle and writable `chunk` buffer.
            let ok = unsafe {
                WinHttpReadData(
                    request.0,
                    chunk.as_mut_ptr().cast(),
                    chunk.len() as u32,
                    &raw mut read,
                )
            };
            if ok == 0 {
                return Err("Error reading HTTP response body".to_owned());
            }
            if read == 0 {
                break;
            }
            if out.len() + (read as usize) > max_bytes {
                return Err("Update metadata response too large".to_owned());
            }
            out.extend_from_slice(&chunk[..read as usize]);
        }
        Ok(out)
    }

    pub fn download_to_file(
        url: &str,
        dest: &Path,
        expected_size: u64,
        cancel: &AtomicBool,
        on_progress: impl Fn(u64, u64),
    ) -> Result<String, String> {
        let (_session, _connect, request, content_len) = open_request_following_redirects(url)?;
        let total = if content_len > 0 {
            content_len
        } else {
            expected_size
        };

        let mut file =
            std::fs::File::create(dest).map_err(|e| format!("Failed to create installer file: {e}"))?;
        let mut hasher = Sha256::new();
        let mut chunk = [0u8; 32 * 1024];
        let mut downloaded: u64 = 0;
        let mut last_report = Instant::now();

        loop {
            if cancel.load(Ordering::Relaxed) {
                drop(file);
                let _ = std::fs::remove_file(dest);
                return Err("Download cancelled".to_owned());
            }
            let mut read: u32 = 0;
            // SAFETY: Valid request handle and writable `chunk` buffer.
            let ok = unsafe {
                WinHttpReadData(
                    request.0,
                    chunk.as_mut_ptr().cast(),
                    chunk.len() as u32,
                    &raw mut read,
                )
            };
            if ok == 0 {
                drop(file);
                let _ = std::fs::remove_file(dest);
                return Err("Connection interrupted while downloading update".to_owned());
            }
            if read == 0 {
                break;
            }
            let slice = &chunk[..read as usize];
            file.write_all(slice)
                .map_err(|e| format!("Failed writing installer to disk: {e}"))?;
            hasher.update(slice);
            downloaded += read as u64;

            if last_report.elapsed().as_millis() >= 100 {
                on_progress(downloaded, total);
                last_report = Instant::now();
            }
        }
        file.sync_all()
            .map_err(|e| format!("Failed flushing installer file: {e}"))?;
        on_progress(downloaded, total.max(downloaded));

        let digest = hasher.finalize();
        Ok(bytes_to_lower_hex(&digest))
    }

    fn to_wide_null(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }

    fn bytes_to_lower_hex(bytes: &[u8]) -> String {
        let mut s = String::with_capacity(bytes.len() * 2);
        for b in bytes {
            use std::fmt::Write;
            let _ = write!(&mut s, "{b:02x}");
        }
        s
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn semver_parsing_and_ordering() {
        assert_eq!(
            SemVer::parse("0.1.0"),
            Some(SemVer {
                major: 0,
                minor: 1,
                patch: 0
            })
        );
        assert_eq!(
            SemVer::parse("v0.2.3"),
            Some(SemVer {
                major: 0,
                minor: 2,
                patch: 3
            })
        );
        assert!(SemVer::parse("v0.2.0") > SemVer::parse("0.1.9"));
        assert!(SemVer::parse("1.0.0") > SemVer::parse("0.9.9"));
        assert_eq!(SemVer::parse("v0.2.0-beta.1"), None);
        assert_eq!(SemVer::parse("not-a-version"), None);
    }

    #[test]
    fn trusted_update_urls_enforced() {
        assert!(is_trusted_update_url(
            "https://api.github.com/repos/kenesuino/Ports/releases/latest"
        ));
        assert!(is_trusted_update_url(
            "https://github.com/kenesuino/Ports/releases/download/v0.2.0/Ports-Setup-0.2.0.exe"
        ));
        assert!(is_trusted_update_url(
            "https://objects.githubusercontent.com/github-production-release-asset/foo"
        ));
        assert!(!is_trusted_update_url("http://github.com/kenesuino/Ports"));
        assert!(!is_trusted_update_url("https://evil.example.com/Ports-Setup-0.2.0.exe"));
    }

    #[test]
    fn parses_newer_github_release_and_checksum_asset() {
        let payload = serde_json::json!({
            "tag_name": "v0.2.0",
            "html_url": "https://github.com/kenesuino/Ports/releases/tag/v0.2.0",
            "body": "## What's New\n- System tray & startup\n- Auto-updater",
            "draft": false,
            "prerelease": false,
            "assets": [
                {
                    "name": "Ports-Setup-0.2.0.exe",
                    "size": 4_200_000,
                    "browser_download_url": "https://github.com/kenesuino/Ports/releases/download/v0.2.0/Ports-Setup-0.2.0.exe"
                },
                {
                    "name": "Ports-Setup-0.2.0.exe.sha256",
                    "size": 90,
                    "browser_download_url": "https://github.com/kenesuino/Ports/releases/download/v0.2.0/Ports-Setup-0.2.0.exe.sha256"
                }
            ]
        })
        .to_string();

        let rel = parse_github_release(&payload, "0.1.0")
            .expect("should parse")
            .expect("should detect newer version");
        assert_eq!(rel.version, "0.2.0");
        assert_eq!(rel.installer_name, "Ports-Setup-0.2.0.exe");
        assert!(rel.sha256_url.is_some());

        // Same version returns None
        assert_eq!(parse_github_release(&payload, "0.2.0").unwrap(), None);
        // Newer local version returns None
        assert_eq!(parse_github_release(&payload, "0.3.0").unwrap(), None);
    }

    #[test]
    fn parses_sha256_file_formats() {
        let digest = "a".repeat(64);
        let multi = format!(
            "{}  other.zip\n{}  Ports-Setup-0.2.0.exe\n",
            "b".repeat(64),
            digest
        );
        assert_eq!(
            parse_sha256_text(&multi, "Ports-Setup-0.2.0.exe"),
            Some(digest.clone())
        );
        assert_eq!(
            parse_sha256_text(&digest, "Ports-Setup-0.2.0.exe"),
            Some(digest)
        );
        assert_eq!(parse_sha256_text("not-a-hash", "Ports-Setup-0.2.0.exe"), None);
    }
}
