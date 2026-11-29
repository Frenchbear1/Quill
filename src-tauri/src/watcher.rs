//! Watches each tab's open folder (ReadDirectoryChangesW under the hood on
//! Windows) and tells the UI to refresh, debounced so a big copy doesn't
//! cause hundreds of reloads.

use notify::{RecommendedWatcher, RecursiveMode, Watcher};
use std::collections::HashMap;
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter};

const DEBOUNCE: Duration = Duration::from_millis(180);

#[derive(Default)]
pub struct Watchers {
    active: Mutex<HashMap<u32, (String, RecommendedWatcher)>>,
    pending: Arc<Mutex<HashMap<u32, Instant>>>,
}

#[derive(Clone, serde::Serialize)]
struct Changed {
    view: u32,
}

impl Watchers {
    pub fn start_pump(&self, app: AppHandle) {
        let pending = self.pending.clone();
        std::thread::Builder::new()
            .name("quill-watch".into())
            .spawn(move || loop {
                std::thread::sleep(Duration::from_millis(60));
                let due: Vec<u32> = {
                    let mut p = pending.lock().unwrap();
                    let now = Instant::now();
                    let due: Vec<u32> = p.iter().filter(|(_, t)| now.duration_since(**t) >= DEBOUNCE).map(|(v, _)| *v).collect();
                    for v in &due {
                        p.remove(v);
                    }
                    due
                };
                for view in due {
                    let _ = app.emit("fs-changed", Changed { view });
                }
            })
            .ok();
    }

    pub fn watch(&self, view: u32, path: &str) -> Result<(), String> {
        let mut active = self.active.lock().unwrap();
        if let Some((p, _)) = active.get(&view) {
            if p == path {
                return Ok(());
            }
        }
        active.remove(&view);
        let pending = self.pending.clone();
        let mut w = notify::recommended_watcher(move |res: notify::Result<notify::Event>| {
            if let Ok(ev) = res {
                if matches!(ev.kind, notify::EventKind::Access(_)) {
                    return;
                }
                // Keep the first timestamp so a long copy refreshes a few
                // times per second instead of never.
                pending.lock().unwrap().entry(view).or_insert_with(Instant::now);
            }
        })
        .map_err(|e| e.to_string())?;
        w.watch(Path::new(path), RecursiveMode::NonRecursive).map_err(|e| e.to_string())?;
        active.insert(view, (path.to_string(), w));
        Ok(())
    }

    pub fn unwatch(&self, view: u32) {
        self.active.lock().unwrap().remove(&view);
        self.pending.lock().unwrap().remove(&view);
    }
}
