//! Native Windows DWM helpers (adaptive dark/light chrome, rounded corners, border color)
//! and path formatting.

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
