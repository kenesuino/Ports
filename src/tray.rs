//! Pure-Rust Windows system tray icon (`Shell_NotifyIconW`) and context menu.
//!
//! Runs on a dedicated lightweight Win32 message-loop thread so the tray icon stays
//! responsive even while the main `eframe` window is hidden in the background.

#[cfg(not(windows))]
use eframe::egui;
#[cfg(not(windows))]
use std::sync::mpsc::Sender;

/// Events emitted by the system tray back to `PortsApp`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TrayEvent {
    ShowWindow,
    HideWindow,
    OpenPrefs,
    CheckUpdates,
    Quit,
}

#[cfg(windows)]
mod win_tray {
    use super::TrayEvent;
    use crate::native::{TRAY_WINDOW_CLASS, WM_PORTS_ACTIVATE, show_and_focus_hwnd};
    use eframe::egui;
    use std::sync::atomic::{AtomicBool, AtomicIsize, AtomicU32, Ordering};
    use std::sync::mpsc::Sender;
    use std::sync::{Arc, Mutex};
    use std::thread::{self, JoinHandle};
    use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, WPARAM};
    use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows_sys::Win32::UI::Shell::{
        NIF_ICON, NIF_INFO, NIF_MESSAGE, NIF_TIP, NIIF_INFO, NIM_ADD, NIM_DELETE, NIM_MODIFY,
        NOTIFYICONDATAW, Shell_NotifyIconW,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        AppendMenuW, CreatePopupMenu, CreateWindowExW, DefWindowProcW, DestroyMenu, DestroyWindow,
        DispatchMessageW, GetCursorPos, GetMessageW, HICON, IDI_APPLICATION, IMAGE_ICON,
        LR_DEFAULTSIZE, LR_SHARED, LoadIconW, LoadImageW, MF_GRAYED, MF_SEPARATOR, MF_STRING, MSG,
        PostMessageW, PostQuitMessage, RegisterClassW, RegisterWindowMessageW, SetForegroundWindow,
        TPM_BOTTOMALIGN, TPM_LEFTALIGN, TPM_RIGHTBUTTON, TrackPopupMenu, TranslateMessage, WM_APP,
        WM_CLOSE, WM_COMMAND, WM_CONTEXTMENU, WM_DESTROY, WM_LBUTTONDBLCLK, WM_LBUTTONUP, WM_NULL,
        WM_RBUTTONUP, WNDCLASSW,
    };

    const TRAY_UID: u32 = 1;
    const WM_TRAYICON: u32 = WM_APP + 1;
    const WM_TRAY_UPDATE_TIP: u32 = WM_APP + 2;
    const WM_TRAY_BALLOON: u32 = WM_APP + 3;

    const MENU_SHOW_HIDE: usize = 1001;
    const MENU_STATUS: usize = 1002;
    const MENU_CHECK_UPDATES: usize = 1003;
    const MENU_PREFS: usize = 1004;
    const MENU_QUIT: usize = 1005;

    struct TrayMeta {
        tooltip: String,
        status_line: String,
        window_visible: bool,
        update_label: Option<String>,
        pending_balloon: Option<(String, String)>,
    }

    struct TrayShared {
        tx: Sender<TrayEvent>,
        egui_ctx: egui::Context,
        main_hwnd: AtomicIsize,
        tray_hwnd: AtomicIsize,
        taskbar_created_msg: AtomicU32,
        meta: Mutex<TrayMeta>,
        active: AtomicBool,
    }

    static TRAY_STATE: Mutex<Option<Arc<TrayShared>>> = Mutex::new(None);

    pub struct TrayController {
        shared: Arc<TrayShared>,
        thread: Option<JoinHandle<()>>,
    }

    impl TrayController {
        pub fn start(
            egui_ctx: egui::Context,
            tx: Sender<TrayEvent>,
            initial_visible: bool,
        ) -> Option<Self> {
            let shared = Arc::new(TrayShared {
                tx,
                egui_ctx,
                main_hwnd: AtomicIsize::new(0),
                tray_hwnd: AtomicIsize::new(0),
                taskbar_created_msg: AtomicU32::new(0),
                meta: Mutex::new(TrayMeta {
                    tooltip: "Ports".to_owned(),
                    status_line: "0 running · 0 ports".to_owned(),
                    window_visible: initial_visible,
                    update_label: None,
                    pending_balloon: None,
                }),
                active: AtomicBool::new(true),
            });

            if let Ok(mut slot) = TRAY_STATE.lock() {
                *slot = Some(Arc::clone(&shared));
            }

            let thread_shared = Arc::clone(&shared);
            let handle = thread::Builder::new()
                .name("ports-tray".to_owned())
                .spawn(move || run_tray_loop(thread_shared))
                .ok()?;

            Some(Self {
                shared,
                thread: Some(handle),
            })
        }

        pub fn set_main_hwnd(&self, hwnd: isize) {
            self.shared.main_hwnd.store(hwnd, Ordering::Relaxed);
        }

        pub fn update_status(
            &self,
            tooltip: String,
            status_line: String,
            window_visible: bool,
            update_label: Option<String>,
        ) {
            let changed = if let Ok(mut meta) = self.shared.meta.lock() {
                let diff = meta.tooltip != tooltip
                    || meta.status_line != status_line
                    || meta.window_visible != window_visible
                    || meta.update_label != update_label;
                if diff {
                    meta.tooltip = tooltip;
                    meta.status_line = status_line;
                    meta.window_visible = window_visible;
                    meta.update_label = update_label;
                }
                diff
            } else {
                false
            };
            if changed {
                let hwnd = self.shared.tray_hwnd.load(Ordering::Relaxed) as HWND;
                if !hwnd.is_null() {
                    // SAFETY: `hwnd` is the tray thread's hidden window.
                    unsafe {
                        let _ = PostMessageW(hwnd, WM_TRAY_UPDATE_TIP, 0, 0);
                    }
                }
            }
        }

        pub fn show_balloon(&self, title: &str, message: &str) {
            if let Ok(mut meta) = self.shared.meta.lock() {
                meta.pending_balloon = Some((title.to_owned(), message.to_owned()));
            }
            let hwnd = self.shared.tray_hwnd.load(Ordering::Relaxed) as HWND;
            if !hwnd.is_null() {
                // SAFETY: `hwnd` is the tray thread's hidden window.
                unsafe {
                    let _ = PostMessageW(hwnd, WM_TRAY_BALLOON, 0, 0);
                }
            }
        }

        pub fn shutdown(&mut self) {
            self.shared.active.store(false, Ordering::Relaxed);
            let hwnd = self.shared.tray_hwnd.load(Ordering::Relaxed) as HWND;
            if !hwnd.is_null() {
                // SAFETY: `hwnd` is the tray thread's hidden window; posting `WM_CLOSE` tears it down cleanly.
                unsafe {
                    let _ = PostMessageW(hwnd, WM_CLOSE, 0, 0);
                }
            }
            if let Some(h) = self.thread.take() {
                let _ = h.join();
            }
            if let Ok(mut slot) = TRAY_STATE.lock() {
                *slot = None;
            }
        }
    }

    impl Drop for TrayController {
        fn drop(&mut self) {
            self.shutdown();
        }
    }

    fn run_tray_loop(shared: Arc<TrayShared>) {
        // SAFETY: Win32 window registration and message loop owned exclusively by this thread.
        unsafe {
            let hinstance = GetModuleHandleW(std::ptr::null());
            let class_name = to_wide_null(TRAY_WINDOW_CLASS);
            let taskbar_msg_name = to_wide_null("TaskbarCreated");
            let taskbar_msg = RegisterWindowMessageW(taskbar_msg_name.as_ptr());
            shared
                .taskbar_created_msg
                .store(taskbar_msg, Ordering::Relaxed);

            let wc = WNDCLASSW {
                style: 0,
                lpfnWndProc: Some(tray_wnd_proc),
                cbClsExtra: 0,
                cbWndExtra: 0,
                hInstance: hinstance,
                hIcon: std::ptr::null_mut(),
                hCursor: std::ptr::null_mut(),
                hbrBackground: std::ptr::null_mut(),
                lpszMenuName: std::ptr::null(),
                lpszClassName: class_name.as_ptr(),
            };
            RegisterClassW(&raw const wc);

            let hwnd = CreateWindowExW(
                0,
                class_name.as_ptr(),
                class_name.as_ptr(),
                0,
                0,
                0,
                0,
                0,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                hinstance,
                std::ptr::null(),
            );
            if hwnd.is_null() {
                return;
            }
            shared.tray_hwnd.store(hwnd as isize, Ordering::Relaxed);
            add_or_update_tray_icon(hwnd, &shared, true);

            let mut msg: MSG = std::mem::zeroed();
            while GetMessageW(&raw mut msg, std::ptr::null_mut(), 0, 0) > 0 {
                TranslateMessage(&raw const msg);
                DispatchMessageW(&raw const msg);
            }

            remove_tray_icon(hwnd);
            shared.tray_hwnd.store(0, Ordering::Relaxed);
        }
    }

    unsafe fn load_app_icon() -> HICON {
        // SAFETY: `GetModuleHandleW(null)` returns the current executable module handle.
        let hinstance = unsafe { GetModuleHandleW(std::ptr::null()) };
        // `winresource` embeds the primary icon at resource ID 1.
        // SAFETY: Integer resource ID `1` is a standard `MAKEINTRESOURCEW(1)` pointer.
        let icon = unsafe {
            LoadImageW(
                hinstance,
                std::ptr::without_provenance::<u16>(1),
                IMAGE_ICON,
                0,
                0,
                LR_DEFAULTSIZE | LR_SHARED,
            )
        };
        if !icon.is_null() {
            icon
        } else {
            // SAFETY: Fallback to standard system application icon.
            unsafe { LoadIconW(std::ptr::null_mut(), IDI_APPLICATION) }
        }
    }

    unsafe fn add_or_update_tray_icon(hwnd: HWND, shared: &TrayShared, add: bool) {
        // SAFETY: Zero-initialized `NOTIFYICONDATAW` is valid; `cbSize` is set immediately.
        let mut nid: NOTIFYICONDATAW = unsafe { std::mem::zeroed() };
        nid.cbSize = std::mem::size_of::<NOTIFYICONDATAW>() as u32;
        nid.hWnd = hwnd;
        nid.uID = TRAY_UID;
        nid.uFlags = NIF_MESSAGE | NIF_ICON | NIF_TIP;
        nid.uCallbackMessage = WM_TRAYICON;
        // SAFETY: `load_app_icon` returns a shared icon handle.
        nid.hIcon = unsafe { load_app_icon() };

        let tooltip = shared
            .meta
            .lock()
            .map(|m| m.tooltip.clone())
            .unwrap_or_else(|_| "Ports".to_owned());
        write_wide_buf(&tooltip, &mut nid.szTip);

        let action = if add { NIM_ADD } else { NIM_MODIFY };
        // SAFETY: `nid` is properly initialized for `Shell_NotifyIconW`.
        unsafe {
            Shell_NotifyIconW(action, &raw const nid);
        }
    }

    unsafe fn show_tray_balloon(hwnd: HWND, title: &str, message: &str) {
        // SAFETY: Zero-initialized `NOTIFYICONDATAW` with `cbSize` set.
        let mut nid: NOTIFYICONDATAW = unsafe { std::mem::zeroed() };
        nid.cbSize = std::mem::size_of::<NOTIFYICONDATAW>() as u32;
        nid.hWnd = hwnd;
        nid.uID = TRAY_UID;
        nid.uFlags = NIF_INFO;
        nid.dwInfoFlags = NIIF_INFO;
        write_wide_buf(title, &mut nid.szInfoTitle);
        write_wide_buf(message, &mut nid.szInfo);
        // SAFETY: `nid` is valid for `NIM_MODIFY`.
        unsafe {
            Shell_NotifyIconW(NIM_MODIFY, &raw const nid);
        }
    }

    unsafe fn remove_tray_icon(hwnd: HWND) {
        // SAFETY: Zero-initialized `NOTIFYICONDATAW` with matching `hWnd` and `uID`.
        let mut nid: NOTIFYICONDATAW = unsafe { std::mem::zeroed() };
        nid.cbSize = std::mem::size_of::<NOTIFYICONDATAW>() as u32;
        nid.hWnd = hwnd;
        nid.uID = TRAY_UID;
        // SAFETY: Removes the tray icon registered for `(hwnd, TRAY_UID)`.
        unsafe {
            Shell_NotifyIconW(NIM_DELETE, &raw const nid);
        }
    }

    unsafe fn show_context_menu(hwnd: HWND, shared: &TrayShared) {
        let (window_visible, status_line, update_label) = shared
            .meta
            .lock()
            .map(|m| {
                (
                    m.window_visible,
                    m.status_line.clone(),
                    m.update_label.clone(),
                )
            })
            .unwrap_or_else(|_| (true, "Ports".to_owned(), None));

        // SAFETY: Standard Win32 popup menu construction and tracking.
        unsafe {
            let menu = CreatePopupMenu();
            if menu.is_null() {
                return;
            }
            let toggle_text = if window_visible {
                to_wide_null("Hide Ports")
            } else {
                to_wide_null("Show Ports")
            };
            let status_wide = to_wide_null(&status_line);
            let update_text = match update_label {
                Some(ver) => to_wide_null(&format!("Update Available ({ver})…")),
                None => to_wide_null("Check for Updates…"),
            };
            let prefs_wide = to_wide_null("Preferences");
            let quit_wide = to_wide_null("Quit Ports");

            AppendMenuW(menu, MF_STRING, MENU_SHOW_HIDE, toggle_text.as_ptr());
            AppendMenuW(menu, MF_SEPARATOR, 0, std::ptr::null());
            AppendMenuW(
                menu,
                MF_STRING | MF_GRAYED,
                MENU_STATUS,
                status_wide.as_ptr(),
            );
            AppendMenuW(menu, MF_STRING, MENU_CHECK_UPDATES, update_text.as_ptr());
            AppendMenuW(menu, MF_STRING, MENU_PREFS, prefs_wide.as_ptr());
            AppendMenuW(menu, MF_SEPARATOR, 0, std::ptr::null());
            AppendMenuW(menu, MF_STRING, MENU_QUIT, quit_wide.as_ptr());

            let mut pt = POINT { x: 0, y: 0 };
            let _ = GetCursorPos(&raw mut pt);
            let _ = SetForegroundWindow(hwnd);
            let _ = TrackPopupMenu(
                menu,
                TPM_LEFTALIGN | TPM_BOTTOMALIGN | TPM_RIGHTBUTTON,
                pt.x,
                pt.y,
                0,
                hwnd,
                std::ptr::null(),
            );
            let _ = PostMessageW(hwnd, WM_NULL, 0, 0);
            DestroyMenu(menu);
        }
    }

    fn emit_event(shared: &TrayShared, ev: TrayEvent) {
        // When restoring or opening UI from tray, bring the native HWND forward right away
        // so `eframe` wakes even if its window was hidden.
        if matches!(
            ev,
            TrayEvent::ShowWindow | TrayEvent::OpenPrefs | TrayEvent::CheckUpdates
        ) {
            let main_hwnd = shared.main_hwnd.load(Ordering::Relaxed);
            if main_hwnd != 0 {
                show_and_focus_hwnd(main_hwnd);
            }
        }
        let _ = shared.tx.send(ev);
        shared.egui_ctx.request_repaint();
    }

    unsafe extern "system" fn tray_wnd_proc(
        hwnd: HWND,
        msg: u32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> LRESULT {
        let shared = TRAY_STATE.lock().ok().and_then(|s| s.clone());

        if let Some(ref s) = shared {
            let taskbar_msg = s.taskbar_created_msg.load(Ordering::Relaxed);
            if taskbar_msg != 0 && msg == taskbar_msg {
                // SAFETY: Re-register tray icon after Explorer restarts.
                unsafe {
                    add_or_update_tray_icon(hwnd, s, true);
                }
                return 0;
            }
        }

        match msg {
            WM_TRAYICON => {
                let mouse_msg = (lparam as u32) & 0xFFFF;
                if let Some(ref s) = shared {
                    match mouse_msg {
                        WM_LBUTTONUP | WM_LBUTTONDBLCLK => {
                            emit_event(s, TrayEvent::ShowWindow);
                        }
                        WM_RBUTTONUP | WM_CONTEXTMENU => {
                            // SAFETY: `hwnd` is our tray window.
                            unsafe {
                                show_context_menu(hwnd, s);
                            }
                        }
                        _ => {}
                    }
                }
                0
            }
            WM_PORTS_ACTIVATE => {
                if let Some(ref s) = shared {
                    emit_event(s, TrayEvent::ShowWindow);
                }
                0
            }
            WM_TRAY_UPDATE_TIP => {
                if let Some(ref s) = shared {
                    // SAFETY: Updates tooltip on our registered tray icon.
                    unsafe {
                        add_or_update_tray_icon(hwnd, s, false);
                    }
                }
                0
            }
            WM_TRAY_BALLOON => {
                if let Some(ref s) = shared {
                    let balloon = s.meta.lock().ok().and_then(|mut m| m.pending_balloon.take());
                    if let Some((title, body)) = balloon {
                        // SAFETY: Displays balloon notification on our registered tray icon.
                        unsafe {
                            show_tray_balloon(hwnd, &title, &body);
                        }
                    }
                }
                0
            }
            WM_COMMAND => {
                let cmd_id = wparam & 0xFFFF;
                if let Some(ref s) = shared {
                    match cmd_id {
                        MENU_SHOW_HIDE => {
                            let visible = s
                                .meta
                                .lock()
                                .map(|m| m.window_visible)
                                .unwrap_or(false);
                            if visible {
                                emit_event(s, TrayEvent::HideWindow);
                            } else {
                                emit_event(s, TrayEvent::ShowWindow);
                            }
                        }
                        MENU_CHECK_UPDATES => emit_event(s, TrayEvent::CheckUpdates),
                        MENU_PREFS => emit_event(s, TrayEvent::OpenPrefs),
                        MENU_QUIT => {
                            // Make sure the main window wakes to process Quit cleanly.
                            let main_hwnd = s.main_hwnd.load(Ordering::Relaxed);
                            if main_hwnd != 0 {
                                show_and_focus_hwnd(main_hwnd);
                            }
                            emit_event(s, TrayEvent::Quit);
                        }
                        _ => {}
                    }
                }
                0
            }
            WM_CLOSE => {
                // SAFETY: Destroys our hidden message window cleanly.
                unsafe {
                    DestroyWindow(hwnd);
                }
                0
            }
            WM_DESTROY => {
                // SAFETY: Signals the tray message loop to exit.
                unsafe {
                    PostQuitMessage(0);
                }
                0
            }
            _ => {
                // SAFETY: Default window procedure for unhandled messages.
                unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
            }
        }
    }

    fn to_wide_null(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }

    fn write_wide_buf(s: &str, dest: &mut [u16]) {
        dest.fill(0);
        if dest.is_empty() {
            return;
        }
        let max_chars = dest.len() - 1;
        for (dst, ch) in dest.iter_mut().take(max_chars).zip(s.encode_utf16()) {
            *dst = ch;
        }
    }
}

#[cfg(windows)]
pub use win_tray::TrayController;

#[cfg(not(windows))]
pub struct TrayController;

#[cfg(not(windows))]
impl TrayController {
    pub fn start(
        _egui_ctx: egui::Context,
        _tx: Sender<TrayEvent>,
        _initial_visible: bool,
    ) -> Option<Self> {
        None
    }

    pub fn set_main_hwnd(&self, _hwnd: isize) {}

    pub fn update_status(
        &self,
        _tooltip: String,
        _status_line: String,
        _window_visible: bool,
        _update_label: Option<String>,
    ) {
    }

    pub fn show_balloon(&self, _title: &str, _message: &str) {}

    pub fn shutdown(&mut self) {}
}
