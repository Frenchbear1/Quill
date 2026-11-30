//! "Make Quill my default": the per-user (no admin needed) setting that
//! alternative file managers use. Folders and drives you double-click, and
//! Win+E / the File Explorer taskbar button, open in Quill. Undone cleanly,
//! and the uninstaller removes it too.

use super::wide;
use windows::core::PCWSTR;
use windows::Win32::System::Registry::{RegDeleteTreeW, RegGetValueW, RegSetKeyValueW, HKEY_CURRENT_USER, REG_SZ, RRF_RT_REG_SZ};

const DIR: &str = r"Software\Classes\Directory\shell\open";
const DRIVE: &str = r"Software\Classes\Drive\shell\open";
/// "This PC" / File Explorer launcher (Win+E, taskbar button).
const WIN_E: &str = r"Software\Classes\CLSID\{52205fd8-5dfb-447d-801a-d0b52f2e83e1}";

fn set_str(key: &str, name: Option<&str>, value: &str) -> Result<(), String> {
    let k = wide(key);
    let n = name.map(wide);
    let v = wide(value);
    let r = unsafe {
        RegSetKeyValueW(
            HKEY_CURRENT_USER,
            PCWSTR(k.as_ptr()),
            n.as_ref().map(|n| PCWSTR(n.as_ptr())).unwrap_or(PCWSTR::null()),
            REG_SZ.0,
            Some(v.as_ptr() as *const _),
            (v.len() * 2) as u32,
        )
    };
    if r.is_ok() {
        Ok(())
    } else {
        Err(format!("Windows refused the change ({}).", r.0))
    }
}

fn get_str(key: &str) -> Option<String> {
    let k = wide(key);
    let mut buf = vec![0u16; 2048];
    let mut size = (buf.len() * 2) as u32;
    let r = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            PCWSTR(k.as_ptr()),
            PCWSTR::null(),
            RRF_RT_REG_SZ,
            None,
            Some(buf.as_mut_ptr() as *mut _),
            Some(&mut size),
        )
    };
    if r.is_err() {
        return None;
    }
    let l = buf.iter().position(|&c| c == 0).unwrap_or(0);
    Some(String::from_utf16_lossy(&buf[..l]))
}

fn delete_tree(key: &str) {
    let k = wide(key);
    unsafe {
        let _ = RegDeleteTreeW(HKEY_CURRENT_USER, PCWSTR(k.as_ptr()));
        // RegDeleteTreeW empties a key; remove the key itself too.
        let _ = windows::Win32::System::Registry::RegDeleteKeyW(HKEY_CURRENT_USER, PCWSTR(k.as_ptr()));
    }
}

fn exe() -> Result<String, String> {
    std::env::current_exe().map(|p| p.to_string_lossy().into_owned()).map_err(|e| e.to_string())
}

fn ours(cmd: &str) -> bool {
    let c = cmd.to_lowercase();
    c.contains("quill") && c.contains(".exe")
}

/// Whether Quill is the default, and whether the registered path is this copy.
pub fn status() -> (bool, bool) {
    match get_str(&format!(r"{DIR}\command")) {
        Some(cmd) if ours(&cmd) => {
            let me = exe().unwrap_or_default().to_lowercase();
            (true, cmd.to_lowercase().contains(&me))
        }
        _ => (false, false),
    }
}

pub fn enable() -> Result<(), String> {
    let exe = exe()?;
    let open = format!("\"{exe}\" \"%1\"");
    for key in [DIR, DRIVE] {
        set_str(&format!(r"{key}\command"), None, &open)?;
        // An empty DelegateExecute makes Windows run our command instead of its own handler.
        set_str(&format!(r"{key}\command"), Some("DelegateExecute"), "")?;
    }
    let win_e = format!(r"{WIN_E}\shell\opennewwindow\command");
    set_str(&win_e, None, &format!("\"{exe}\""))?;
    set_str(&win_e, Some("DelegateExecute"), "")?;
    Ok(())
}

pub fn disable() {
    for key in [DIR, DRIVE] {
        if get_str(&format!(r"{key}\command")).map(|c| ours(&c)).unwrap_or(false) {
            delete_tree(key);
        }
    }
    if get_str(&format!(r"{WIN_E}\shell\opennewwindow\command")).map(|c| ours(&c)).unwrap_or(false) {
        delete_tree(WIN_E);
    }
}

/// If Quill was moved or updated to a new place, point the setting at this copy.
pub fn heal() {
    if let (true, false) = status() {
        let _ = enable();
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn turns_on_and_off_cleanly() {
        super::enable().unwrap();
        assert_eq!(super::status(), (true, true));
        let cmd = super::get_str(&format!(r"{}\command", super::DIR)).unwrap();
        assert!(cmd.ends_with("\"%1\""), "{cmd}");
        super::disable();
        assert_eq!(super::status(), (false, false));
        assert!(super::get_str(&format!(r"{}\shell\opennewwindow\command", super::WIN_E)).is_none());
    }
}
