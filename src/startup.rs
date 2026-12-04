//! Windows user-level startup registration via `HKCU\Software\Microsoft\Windows\CurrentVersion\Run`.

use std::path::Path;

pub const RUN_KEY_PATH: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Run";
pub const RUN_VALUE_NAME: &str = "Ports";
pub const BACKGROUND_ARG: &str = "--background";

/// Format the quoted command line stored in the Windows `Run` registry value.
pub fn format_startup_command(exe_path: &Path, start_in_background: bool) -> String {
    let exe = exe_path.to_string_lossy();
    if start_in_background {
        format!("\"{exe}\" {BACKGROUND_ARG}")
    } else {
        format!("\"{exe}\"")
    }
}

/// Check whether `Ports` is currently registered to launch at Windows sign-in.
#[cfg(windows)]
pub fn is_startup_enabled() -> bool {
    use windows_sys::Win32::Foundation::ERROR_SUCCESS;
    use windows_sys::Win32::System::Registry::{
        HKEY, HKEY_CURRENT_USER, KEY_QUERY_VALUE, RegCloseKey, RegOpenKeyExW, RegQueryValueExW,
    };

    let subkey = to_wide_null(RUN_KEY_PATH);
    let value_name = to_wide_null(RUN_VALUE_NAME);
    let mut hkey: HKEY = std::ptr::null_mut();

    // SAFETY: `subkey` is NUL-terminated UTF-16 and `hkey` is a valid out-pointer.
    let open_res = unsafe {
        RegOpenKeyExW(
            HKEY_CURRENT_USER,
            subkey.as_ptr(),
            0,
            KEY_QUERY_VALUE,
            &raw mut hkey,
        )
    };
    if open_res != ERROR_SUCCESS {
        return false;
    }

    let mut data_type: u32 = 0;
    let mut data_len: u32 = 0;
    // SAFETY: `hkey` is open; querying size with null data buffer is valid.
    let query_res = unsafe {
        RegQueryValueExW(
            hkey,
            value_name.as_ptr(),
            std::ptr::null(),
            &raw mut data_type,
            std::ptr::null_mut(),
            &raw mut data_len,
        )
    };
    // SAFETY: `hkey` was opened by `RegOpenKeyExW`.
    unsafe {
        RegCloseKey(hkey);
    }
    query_res == ERROR_SUCCESS && data_len > 2
}

#[cfg(not(windows))]
pub fn is_startup_enabled() -> bool {
    false
}

/// Enable or disable Windows sign-in launch for the current `ports-rust.exe` binary.
#[cfg(windows)]
pub fn set_startup_enabled(enabled: bool, start_in_background: bool) -> Result<(), String> {
    use windows_sys::Win32::Foundation::{ERROR_FILE_NOT_FOUND, ERROR_SUCCESS};
    use windows_sys::Win32::System::Registry::{
        HKEY, HKEY_CURRENT_USER, KEY_SET_VALUE, REG_SZ, RegCloseKey, RegDeleteValueW,
        RegOpenKeyExW, RegSetValueExW,
    };

    let subkey = to_wide_null(RUN_KEY_PATH);
    let value_name = to_wide_null(RUN_VALUE_NAME);
    let mut hkey: HKEY = std::ptr::null_mut();

    // SAFETY: `subkey` is NUL-terminated UTF-16 and `hkey` is a valid out-pointer.
    let open_res = unsafe {
        RegOpenKeyExW(
            HKEY_CURRENT_USER,
            subkey.as_ptr(),
            0,
            KEY_SET_VALUE,
            &raw mut hkey,
        )
    };
    if open_res != ERROR_SUCCESS {
        return Err(format!(
            "Failed to open Windows Run registry key (error {open_res})"
        ));
    }

    let result = if enabled {
        let exe_path = std::env::current_exe()
            .map_err(|e| format!("Could not resolve current executable path: {e}"))?;
        let cmd = format_startup_command(&exe_path, start_in_background);
        let wide_cmd = to_wide_null(&cmd);
        let byte_len = (wide_cmd.len() * std::mem::size_of::<u16>()) as u32;
        // SAFETY: `hkey` is open with `KEY_SET_VALUE`; `wide_cmd` is NUL-terminated UTF-16.
        let set_res = unsafe {
            RegSetValueExW(
                hkey,
                value_name.as_ptr(),
                0,
                REG_SZ,
                wide_cmd.as_ptr().cast::<u8>(),
                byte_len,
            )
        };
        if set_res == ERROR_SUCCESS {
            Ok(())
        } else {
            Err(format!(
                "Failed to write Windows startup entry (error {set_res})"
            ))
        }
    } else {
        // SAFETY: `hkey` is open with `KEY_SET_VALUE`; `value_name` is NUL-terminated UTF-16.
        let del_res = unsafe { RegDeleteValueW(hkey, value_name.as_ptr()) };
        if del_res == ERROR_SUCCESS || del_res == ERROR_FILE_NOT_FOUND {
            Ok(())
        } else {
            Err(format!(
                "Failed to remove Windows startup entry (error {del_res})"
            ))
        }
    };

    // SAFETY: `hkey` was opened by `RegOpenKeyExW`.
    unsafe {
        RegCloseKey(hkey);
    }
    result
}

#[cfg(not(windows))]
pub fn set_startup_enabled(_enabled: bool, _start_in_background: bool) -> Result<(), String> {
    Ok(())
}

#[cfg(windows)]
fn to_wide_null(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    #[test]
    fn formats_startup_command_with_and_without_background_flag() {
        let path = PathBuf::from(r"C:\Users\Dev\AppData\Local\Programs\Ports\ports-rust.exe");
        assert_eq!(
            format_startup_command(&path, true),
            r#""C:\Users\Dev\AppData\Local\Programs\Ports\ports-rust.exe" --background"#
        );
        assert_eq!(
            format_startup_command(&path, false),
            r#""C:\Users\Dev\AppData\Local\Programs\Ports\ports-rust.exe""#
        );
    }

    #[test]
    fn quotes_paths_containing_spaces() {
        let path = PathBuf::from(r"C:\Program Files\Ports\ports-rust.exe");
        let cmd = format_startup_command(&path, true);
        assert!(cmd.starts_with('"'));
        assert!(cmd.ends_with("\" --background"));
    }
}
