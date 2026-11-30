//! Cross-platform facade. Quill targets Windows, but the core also runs on
//! Linux/macOS so it can be developed and tested anywhere.

use serde::Serialize;

#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct Drive {
    pub path: String,
    pub label: String,
    pub kind: String,
    pub filesystem: String,
    pub free: u64,
    pub total: u64,
    pub ready: bool,
}

#[derive(Serialize, Clone)]
pub struct Place {
    pub id: String,
    pub name: String,
    pub path: String,
}

#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct SysInfo {
    pub platform: &'static str,
    pub mica: bool,
    pub accent: Option<String>,
    pub light: bool,
    pub home: String,
    pub sep: &'static str,
    pub version: &'static str,
}

pub fn drives() -> Vec<Drive> {
    #[cfg(windows)]
    {
        crate::win::system::drives()
    }
    #[cfg(not(windows))]
    {
        vec![Drive {
            path: "/".into(),
            label: "File System".into(),
            kind: "fixed".into(),
            filesystem: String::new(),
            free: 0,
            total: 0,
            ready: true,
        }]
    }
}

pub fn places() -> Vec<Place> {
    let mut out = Vec::new();
    let mut add = |id: &str, name: &str, p: Option<std::path::PathBuf>| {
        if let Some(p) = p {
            if p.is_dir() {
                out.push(Place { id: id.into(), name: name.into(), path: p.to_string_lossy().into_owned() });
            }
        }
    };
    add("home", "Home", dirs::home_dir());
    add("desktop", "Desktop", dirs::desktop_dir());
    add("downloads", "Downloads", dirs::download_dir());
    add("documents", "Documents", dirs::document_dir());
    add("pictures", "Pictures", dirs::picture_dir());
    add("music", "Music", dirs::audio_dir());
    add("videos", "Videos", dirs::video_dir());
    for (i, (name, p)) in crate::places_extra::onedrive_dirs().into_iter().enumerate() {
        let id = if i == 0 { "onedrive".to_string() } else { format!("onedrive{}", i + 1) };
        add(&id, &name, Some(p));
    }
    add("icloud", "iCloud Drive", crate::places_extra::icloud_drive());
    add("icloudphotos", "iCloud Photos", crate::places_extra::icloud_photos());
    out
}

pub fn sys_info(mica: bool) -> SysInfo {
    #[cfg(windows)]
    let (accent, light) = (crate::win::system::accent_color(), crate::win::system::apps_use_light_theme());
    #[cfg(not(windows))]
    let (accent, light) = (None, true);
    SysInfo {
        platform: if cfg!(windows) { "windows" } else if cfg!(target_os = "macos") { "macos" } else { "linux" },
        mica,
        accent,
        light,
        home: dirs::home_dir().map(|p| p.to_string_lossy().into_owned()).unwrap_or_default(),
        sep: if cfg!(windows) { "\\" } else { "/" },
        version: env!("CARGO_PKG_VERSION"),
    }
}

pub fn open_in_terminal(path: &str) -> Result<(), String> {
    use std::process::Command;
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NEW_CONSOLE: u32 = 0x0000_0010;
        if Command::new("wt.exe").args(["-d", path]).spawn().is_ok() {
            return Ok(());
        }
        Command::new("powershell.exe")
            .args(["-NoExit", "-NoLogo"])
            .current_dir(path)
            .creation_flags(CREATE_NEW_CONSOLE)
            .spawn()
            .map(|_| ())
            .map_err(|e| e.to_string())
    }
    #[cfg(target_os = "macos")]
    {
        Command::new("open").args(["-a", "Terminal", path]).spawn().map(|_| ()).map_err(|e| e.to_string())
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        for term in ["x-terminal-emulator", "gnome-terminal", "konsole", "xterm"] {
            if Command::new(term).current_dir(path).spawn().is_ok() {
                return Ok(());
            }
        }
        Err("No terminal found".into())
    }
}

#[cfg(not(windows))]
pub fn open_default(path: &str) -> Result<(), String> {
    let cmd = if cfg!(target_os = "macos") { "open" } else { "xdg-open" };
    std::process::Command::new(cmd).arg(path).spawn().map(|_| ()).map_err(|e| e.to_string())
}
