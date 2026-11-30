//! Windows-only helpers and shell integration.

pub mod clipboard;
pub mod default_app;
pub mod icons;
pub mod links;
pub mod menu;
pub mod shell;
pub mod system;

use windows::Win32::System::Com::{CoInitializeEx, COINIT_APARTMENTTHREADED};

/// UTF-16, NUL-terminated.
pub fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

pub fn from_wide_ptr(p: windows::core::PWSTR) -> String {
    if p.is_null() {
        return String::new();
    }
    unsafe { p.to_string().unwrap_or_default() }
}

/// Add the `\\?\` prefix to very long paths so Win32 calls accept them.
pub fn long_path(path: &str) -> String {
    if path.len() < 240 || path.starts_with(r"\\?\") {
        return path.to_string();
    }
    if let Some(rest) = path.strip_prefix(r"\\") {
        format!(r"\\?\UNC\{rest}")
    } else {
        format!(r"\\?\{path}")
    }
}

/// Initialise COM on the current thread (safe to call repeatedly).
pub fn com_init() {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
    }
}

pub fn friendly_error(e: &windows::core::Error) -> String {
    let code = (e.code().0 as u32) & 0xFFFF;
    match code {
        2 | 3 => "That folder doesn't exist anymore.".into(),
        5 => "Access denied. You don't have permission to open this.".into(),
        21 => "The drive isn't ready.".into(),
        53 | 67 => "The network path couldn't be found.".into(),
        123 => "That path isn't valid.".into(),
        267 => "That's not a folder.".into(),
        _ => {
            let m = e.message();
            if m.is_empty() {
                format!("Windows error {code}")
            } else {
                m.trim().to_string()
            }
        }
    }
}

pub fn hwnd_of(window: &tauri::WebviewWindow) -> Option<windows::Win32::Foundation::HWND> {
    window.hwnd().ok().map(|h| windows::Win32::Foundation::HWND(h.0 as _))
}
