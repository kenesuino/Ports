//! Native Windows DWM helpers (adaptive dark/light chrome, rounded corners, border color),
//! single-instance mutex guard, window show/hide helpers, and path formatting.

/// Custom window message sent to the existing instance's hidden tray window to restore/focus it.
#[cfg(windows)]
pub const WM_PORTS_ACTIVATE: u32 = 0x8000 + 42; // WM_APP + 42

/// Hidden tray window class name used both by `tray.rs` and `SingleInstanceGuard`.
#[cfg(windows)]
pub const TRAY_WINDOW_CLASS: &str = "PortsTrayMessageWindow";

/// Process-wide single-instance guard backed by a Windows named mutex.
pub struct SingleInstanceGuard {
    #[cfg(windows)]
    handle: windows_sys::Win32::Foundation::HANDLE,
}

impl SingleInstanceGuard {
    /// Attempt to acquire the single-instance lock.
    ///
    /// Returns `Some(guard)` if this is the primary instance, or `None` if another instance
    /// is already running (in which case the running instance is signaled to show its window).
    #[cfg(windows)]
    pub fn try_acquire() -> Option<Self> {
        use windows_sys::Win32::Foundation::{CloseHandle, ERROR_ALREADY_EXISTS, GetLastError};
        use windows_sys::Win32::System::Threading::CreateMutexW;

        let name: Vec<u16> = "Local\\PortsDesktopApp_8E9F4E2D\0".encode_utf16().collect();
        // SAFETY: `name` is NUL-terminated UTF-16; null security attrs and bInitialOwner=0 are valid.
        let handle = unsafe { CreateMutexW(std::ptr::null(), 0, name.as_ptr()) };
        if handle.is_null() {
            // If mutex creation unexpectedly failed, allow launch rather than blocking the user.
            return Some(Self { handle });
        }
        // SAFETY: `GetLastError` is always safe to call immediately after `CreateMutexW`.
        let err = unsafe { GetLastError() };
        if err == ERROR_ALREADY_EXISTS {
            // SAFETY: Valid mutex handle returned by `CreateMutexW`.
            unsafe {
                CloseHandle(handle);
            }
            signal_existing_instance();
            return None;
        }
        Some(Self { handle })
    }

    #[cfg(not(windows))]
    pub fn try_acquire() -> Option<Self> {
        Some(Self {})
    }
}

impl Drop for SingleInstanceGuard {
    fn drop(&mut self) {
        #[cfg(windows)]
        if !self.handle.is_null() {
            // SAFETY: `self.handle` is an owned mutex handle from `CreateMutexW`.
            unsafe {
                windows_sys::Win32::Foundation::CloseHandle(self.handle);
            }
        }
    }
}

/// Ask an already-running Ports instance to restore and focus its main window.
#[cfg(windows)]
pub fn signal_existing_instance() {
    use windows_sys::Win32::UI::WindowsAndMessaging::{FindWindowW, PostMessageW};

    let class_name: Vec<u16> = format!("{TRAY_WINDOW_CLASS}\0").encode_utf16().collect();
    // SAFETY: `class_name` is NUL-terminated UTF-16.
    let hwnd = unsafe { FindWindowW(class_name.as_ptr(), std::ptr::null()) };
    if !hwnd.is_null() {
        // SAFETY: `hwnd` is a valid window handle returned by `FindWindowW`.
        unsafe {
            let _ = PostMessageW(hwnd, WM_PORTS_ACTIVATE, 0, 0);
        }
    }
}

/// Extract the Win32 `HWND` as an `isize` from any `HasWindowHandle` (`eframe::Frame` or `CreationContext`).
#[cfg(windows)]
pub fn hwnd_from_handle(handle: &impl raw_window_handle::HasWindowHandle) -> Option<isize> {
    use raw_window_handle::RawWindowHandle;
    let Ok(wh) = handle.window_handle() else {
        return None;
    };
    match wh.as_raw() {
        RawWindowHandle::Win32(win32) => Some(win32.hwnd.get()),
        _ => None,
    }
}

#[cfg(not(windows))]
pub fn hwnd_from_handle(_handle: &impl raw_window_handle::HasWindowHandle) -> Option<isize> {
    None
}

/// Show, restore (if minimized), and bring a Win32 window to the foreground.
#[cfg(windows)]
pub fn show_and_focus_hwnd(hwnd_raw: isize) {
    use windows_sys::Win32::Foundation::HWND;
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        IsIconic, SW_RESTORE, SW_SHOW, SetForegroundWindow, ShowWindow,
    };

    if hwnd_raw == 0 {
        return;
    }
    let hwnd = hwnd_raw as HWND;
    // SAFETY: `hwnd` is the main application window handle.
    unsafe {
        if IsIconic(hwnd) != 0 {
            ShowWindow(hwnd, SW_RESTORE);
        } else {
            ShowWindow(hwnd, SW_SHOW);
        }
        let _ = SetForegroundWindow(hwnd);
    }
}

#[cfg(not(windows))]
pub fn show_and_focus_hwnd(_hwnd_raw: isize) {}

/// Hide a Win32 window (used when minimizing/closing to the system tray).
#[cfg(windows)]
pub fn hide_hwnd(hwnd_raw: isize) {
    use windows_sys::Win32::Foundation::HWND;
    use windows_sys::Win32::UI::WindowsAndMessaging::{SW_HIDE, ShowWindow};

    if hwnd_raw == 0 {
        return;
    }
    let hwnd = hwnd_raw as HWND;
    // SAFETY: `hwnd` is the main application window handle.
    unsafe {
        ShowWindow(hwnd, SW_HIDE);
    }
}

#[cfg(not(windows))]
pub fn hide_hwnd(_hwnd_raw: isize) {}

#[cfg(windows)]
pub fn apply_window_chrome_for_frame(
    frame: &eframe::Frame,
    dark: bool,
    maximized: bool,
    border_rgb: (u8, u8, u8),
) {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    use windows_sys::Win32::Graphics::Dwm::{DWMWA_USE_IMMERSIVE_DARK_MODE, DwmSetWindowAttribute};

    let Ok(handle) = frame.window_handle() else {
        return;
    };
    let RawWindowHandle::Win32(win32) = handle.as_raw() else {
        return;
    };
    let hwnd = win32.hwnd.get() as windows_sys::Win32::Foundation::HWND;

    let enabled: i32 = i32::from(dark);
    // Win32 SDK DWMWA_WINDOW_CORNER_PREFERENCE = 33 (DWMWCP_DONOTROUND = 1, DWMWCP_ROUND = 2)
    const DWMWA_WINDOW_CORNER_PREFERENCE_ATTR: u32 = 33;
    let corner_pref: i32 = if maximized { 1 } else { 2 };
    // Win32 SDK DWMWA_BORDER_COLOR = 34, COLORREF = 0x00BBGGRR
    const DWMWA_BORDER_COLOR_ATTR: u32 = 34;
    let (r, g, b) = border_rgb;
    let border_colorref: u32 = u32::from(r) | (u32::from(g) << 8) | (u32::from(b) << 16);

    // SAFETY: `hwnd` is the active Win32 window handle and each attribute value is a 4-byte integer.
    unsafe {
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_USE_IMMERSIVE_DARK_MODE as u32,
            (&raw const enabled).cast(),
            std::mem::size_of::<i32>() as u32,
        );
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_WINDOW_CORNER_PREFERENCE_ATTR,
            (&raw const corner_pref).cast(),
            std::mem::size_of::<i32>() as u32,
        );
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_BORDER_COLOR_ATTR,
            (&raw const border_colorref).cast(),
            std::mem::size_of::<u32>() as u32,
        );
    }
}

#[cfg(not(windows))]
pub fn apply_window_chrome_for_frame(
    _frame: &eframe::Frame,
    _dark: bool,
    _maximized: bool,
    _border_rgb: (u8, u8, u8),
) {
}

pub fn elide_middle(text: &str, parts: usize) -> String {
    let cleaned = text.replace('\\', "/");
    let cleaned = cleaned.trim_end_matches('/');
    let segments: Vec<&str> = cleaned.split('/').filter(|s| !s.is_empty()).collect();
    if segments.is_empty() {
        return text.to_owned();
    }
    if segments.len() <= parts {
        return segments.join("/");
    }
    let start = segments.len() - parts;
    format!("…/{}", segments[start..].join("/"))
}
