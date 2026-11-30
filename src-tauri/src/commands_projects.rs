//! Commands for the Projects view (Streamline inside Quill).

use crate::projects::{self, auth, links, play, scan, serve, sync};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::Ordering;
use std::sync::{Arc, Mutex, OnceLock};
use tauri::ipc::Channel;

type R<T> = Result<T, String>;

async fn blocking<T: Send + 'static>(f: impl FnOnce() -> T + Send + 'static) -> R<T> {
    tauri::async_runtime::spawn_blocking(f).await.map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn projects_config() -> R<projects::Config> {
    blocking(projects::load).await
}

#[tauri::command]
pub async fn projects_set_config(config: projects::Config) -> R<()> {
    blocking(move || projects::save(&config)).await?
}

#[tauri::command]
pub async fn projects_scan(root: String) -> R<Vec<scan::Project>> {
    blocking(move || scan::scan(&PathBuf::from(root), &projects::custom_plays())).await
}

#[tauri::command]
pub async fn projects_auth() -> R<auth::AuthStatus> {
    blocking(auth::status).await
}

#[tauri::command]
pub async fn projects_switch(user: String) -> R<auth::AuthStatus> {
    blocking(move || auth::switch(&user)).await?
}

#[tauri::command]
pub async fn projects_logout(user: String) -> R<auth::AuthStatus> {
    blocking(move || auth::logout(&user)).await?
}

fn links_file() -> PathBuf {
    projects::data_dir().join("links.json")
}

/// Last known links straight away; `refresh` asks GitHub (and saves the answer).
#[tauri::command]
pub async fn projects_links(slugs: Vec<String>, refresh: bool) -> R<HashMap<String, links::Links>> {
    blocking(move || {
        let mut cached: HashMap<String, links::Links> =
            std::fs::read(links_file()).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
        if refresh {
            let fresh = links::fetch(&slugs)?;
            cached.extend(fresh);
            let _ = std::fs::write(links_file(), serde_json::to_vec(&cached).unwrap_or_default());
        }
        Ok(cached)
    })
    .await?
}

fn job() -> &'static Mutex<Option<Arc<sync::Job>>> {
    static J: OnceLock<Mutex<Option<Arc<sync::Job>>>> = OnceLock::new();
    J.get_or_init(Default::default)
}

#[tauri::command]
pub async fn projects_sync(on_event: Channel<sync::Event>) -> R<()> {
    let j = {
        let mut slot = job().lock().unwrap();
        if slot.is_some() {
            return Err("An update is already running.".into());
        }
        let j = Arc::new(sync::Job { cancel: Default::default(), active: Default::default() });
        *slot = Some(j.clone());
        j
    };
    std::thread::spawn(move || {
        let cfg = projects::load();
        let user = auth::status().user;
        let ch = on_event.clone();
        sync::run(&cfg, user, j, move |e| {
            let _ = ch.send(e);
        });
        *job().lock().unwrap() = None;
    });
    Ok(())
}

#[tauri::command]
pub fn projects_sync_cancel() {
    if let Some(j) = job().lock().unwrap().as_ref() {
        j.cancel.store(true, Ordering::Relaxed);
        j.active.kill_all();
    }
}

#[tauri::command]
pub async fn projects_retry(name: String) -> R<sync::Outcome> {
    blocking(move || sync::retry_one(&projects::load(), &name)).await?
}

#[tauri::command]
pub async fn projects_fix(project: String, file: String, action: String) -> R<()> {
    blocking(move || sync::fix_file(&projects::load(), &project, &file, &action)).await?
}

#[tauri::command]
pub async fn projects_play(path: String, name: String) -> R<play::Go> {
    blocking(move || {
        let custom = play::custom_for(&projects::custom_plays(), &path);
        play::prepare(&PathBuf::from(&path), &name, custom)
    })
    .await?
}

/// Stop a page Quill is serving for a project.
#[tauri::command]
pub fn projects_stop_serving(path: String) -> bool {
    let p = PathBuf::from(&path);
    serve::running().into_iter().filter(|r| PathBuf::from(r).starts_with(&p)).fold(false, |acc, r| serve::stop(&PathBuf::from(r)) || acc)
}

#[tauri::command]
pub fn projects_serving() -> Vec<String> {
    serve::running()
}

#[tauri::command]
pub async fn projects_editors() -> R<Vec<projects::editors::Editor>> {
    blocking(projects::editors::list).await
}

#[tauri::command]
pub fn projects_open_in(editor: String, folder: String) -> R<()> {
    projects::editors::open(&editor, &folder)
}
