//! "Recents": new files as they appear, without ever scanning the disk.
//!
//! Quill watches the places new files actually land (Downloads, Desktop,
//! Documents, …) or, if you turn it on, every fixed drive. Windows reports
//! changes as they happen (ReadDirectoryChangesW), so this costs next to
//! nothing. The list is kept in a small JSON file so it survives restarts.

use notify::{EventKind, RecommendedWatcher, RecursiveMode, Watcher};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

const MAX_NEW: usize = 400;

#[derive(Serialize, Deserialize, Clone)]
pub struct NewFile {
    pub path: String,
    pub time: i64,
}

#[derive(Default)]
pub struct Recents {
    file: Mutex<Option<PathBuf>>,
    pub items: Arc<Mutex<Vec<NewFile>>>,
    dirty: Arc<AtomicBool>,
    watcher: Mutex<Option<RecommendedWatcher>>,
    pub scope: Mutex<String>,
}

/// Folders and files that change constantly and are never "your new stuff".
fn is_noise(path: &Path) -> bool {
    const SKIP_DIRS: [&str; 22] = [
        "node_modules", ".git", ".svn", "appdata", "$recycle.bin", "windows", "programdata", "program files",
        "program files (x86)", "system volume information", "__pycache__", ".cache", "temp", "tmp", "target",
        ".vs", ".idea", ".gradle", ".nuget", "onedrivetemp", "$windows.~ws", "winsxs",
    ];
    const SKIP_EXT: [&str; 14] = [
        "tmp", "crdownload", "part", "partial", "download", "lock", "log", "etl", "pf", "db-journal", "db-wal",
        "lnk", "ini", "dat",
    ];
    for comp in path.components() {
        let c = comp.as_os_str().to_string_lossy().to_lowercase();
        if SKIP_DIRS.contains(&c.as_str()) {
            return true;
        }
    }
    let name = path.file_name().map(|n| n.to_string_lossy().to_lowercase()).unwrap_or_default();
    if name.starts_with("~$") || name.starts_with('.') || name == "thumbs.db" || name.ends_with('~') {
        return true;
    }
    let ext = path.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
    SKIP_EXT.contains(&ext.as_str())
}

impl Recents {
    pub fn open(&self, file: PathBuf) {
        if let Ok(text) = std::fs::read_to_string(&file) {
            if let Ok(v) = serde_json::from_str::<Vec<NewFile>>(&text) {
                *self.items.lock().unwrap() = v;
            }
        }
        *self.file.lock().unwrap() = Some(file.clone());
        let (items, dirty) = (self.items.clone(), self.dirty.clone());
        std::thread::Builder::new()
            .name("quill-recents".into())
            .spawn(move || loop {
                std::thread::sleep(Duration::from_secs(4));
                if dirty.swap(false, Ordering::Relaxed) {
                    let json = serde_json::to_string(&*items.lock().unwrap()).unwrap_or_default();
                    let _ = std::fs::write(&file, json);
                }
            })
            .ok();
    }

    fn roots(scope: &str) -> Vec<PathBuf> {
        if scope == "drives" {
            let drives: Vec<PathBuf> = crate::platform::drives()
                .into_iter()
                .filter(|d| d.kind == "fixed" && d.ready)
                .map(|d| PathBuf::from(d.path))
                .collect();
            if cfg!(windows) && !drives.is_empty() {
                return drives;
            }
        }
        [dirs::download_dir(), dirs::desktop_dir(), dirs::document_dir(), dirs::picture_dir(), dirs::video_dir(), dirs::audio_dir()]
            .into_iter()
            .flatten()
            .filter(|p| p.is_dir())
            .collect()
    }

    /// scope: "folders" (default), "drives" (every fixed drive) or "off".
    pub fn set_scope(&self, scope: &str) -> Result<(), String> {
        *self.scope.lock().unwrap() = scope.to_string();
        *self.watcher.lock().unwrap() = None;
        if scope == "off" {
            return Ok(());
        }
        let (items, dirty) = (self.items.clone(), self.dirty.clone());
        let mut w = notify::recommended_watcher(move |res: notify::Result<notify::Event>| {
            let Ok(ev) = res else { return };
            let created = matches!(
                ev.kind,
                EventKind::Create(_) | EventKind::Modify(notify::event::ModifyKind::Name(notify::event::RenameMode::To))
                    | EventKind::Modify(notify::event::ModifyKind::Name(notify::event::RenameMode::Both))
            );
            if !created {
                return;
            }
            // For renames reported as a pair, the new name is the last path.
            let Some(path) = ev.paths.last() else { return };
            if is_noise(path) || !path.is_file() {
                return;
            }
            let p = path.to_string_lossy().into_owned();
            let mut v = items.lock().unwrap();
            v.retain(|f| f.path != p);
            v.insert(0, NewFile { path: p, time: crate::usage::now_ms() });
            v.truncate(MAX_NEW);
            dirty.store(true, Ordering::Relaxed);
        })
        .map_err(|e| e.to_string())?;
        for root in Self::roots(scope) {
            let _ = w.watch(&root, RecursiveMode::Recursive);
        }
        *self.watcher.lock().unwrap() = Some(w);
        Ok(())
    }

    pub fn clear(&self) {
        self.items.lock().unwrap().clear();
        self.dirty.store(true, Ordering::Relaxed);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn filters_noise() {
        assert!(is_noise(Path::new("C:/Users/d/project/node_modules/x/index.js")));
        assert!(is_noise(Path::new("C:/Users/d/Downloads/movie.mp4.crdownload")));
        assert!(is_noise(Path::new("C:/Users/d/Documents/~$report.docx")));
        assert!(!is_noise(Path::new("C:/Users/d/Downloads/movie.mp4")));
        assert!(!is_noise(Path::new("C:/Users/d/Documents/Taxes/2026.pdf")));
    }
}
