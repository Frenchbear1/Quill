//! Windows' own "Recent items" list (%APPDATA%\Microsoft\Windows\Recent).
//! Every app that opens files through the shell adds a shortcut here, so it's
//! a free, scan-free record of what you've opened anywhere on the PC.

use super::wide;
use windows::core::{Interface, PCWSTR};
use windows::Win32::System::Com::{CoCreateInstance, IPersistFile, CLSCTX_INPROC_SERVER, STGM_READ};
use windows::Win32::UI::Shell::{IShellLinkW, ShellLink, SLGP_UNCPRIORITY};

/// Resolve a .lnk file to its target path.
pub fn resolve(lnk: &str) -> Option<String> {
    super::com_init();
    unsafe {
        let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).ok()?;
        let file: IPersistFile = link.cast().ok()?;
        let w = wide(lnk);
        file.Load(PCWSTR(w.as_ptr()), STGM_READ).ok()?;
        let mut buf = [0u16; 1024];
        link.GetPath(&mut buf, std::ptr::null_mut(), SLGP_UNCPRIORITY.0 as u32).ok()?;
        let len = buf.iter().position(|&c| c == 0).unwrap_or(0);
        if len == 0 {
            return None;
        }
        Some(String::from_utf16_lossy(&buf[..len]))
    }
}

/// (target path, when it was opened in unix ms), newest first.
pub fn recent_items(limit: usize) -> Vec<(String, i64)> {
    let Some(dir) = dirs::data_dir().map(|d| d.join(r"Microsoft\Windows\Recent")) else { return Vec::new() };
    let Ok(rd) = std::fs::read_dir(&dir) else { return Vec::new() };
    let mut links: Vec<(std::path::PathBuf, i64)> = rd
        .flatten()
        .filter(|e| e.path().extension().map(|x| x.eq_ignore_ascii_case("lnk")).unwrap_or(false))
        .filter_map(|e| {
            let t = e.metadata().ok()?.modified().ok()?;
            let ms = t.duration_since(std::time::UNIX_EPOCH).ok()?.as_millis() as i64;
            Some((e.path(), ms))
        })
        .collect();
    links.sort_by(|a, b| b.1.cmp(&a.1));
    links
        .into_iter()
        .take(limit)
        .filter_map(|(p, t)| resolve(&p.to_string_lossy()).map(|target| (target, t)))
        .collect()
}
