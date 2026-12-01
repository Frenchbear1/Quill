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

// ------------------------------------------------------------------ one project / single files

#[tauri::command]
pub async fn projects_incoming(path: String) -> R<sync::Incoming> {
    blocking(move || sync::incoming(&PathBuf::from(path))).await?
}

#[tauri::command]
pub async fn projects_get_file(path: String, file: String) -> R<()> {
    blocking(move || sync::get_file(&PathBuf::from(path), &file)).await?
}

// ------------------------------------------------------------------ clone and upload

fn owner() -> String {
    let c = projects::load();
    if c.owner.trim().is_empty() { auth::status().user.unwrap_or_default() } else { c.owner }
}

#[tauri::command]
pub async fn projects_not_downloaded() -> R<Vec<sync::Repo>> {
    blocking(|| {
        let root = projects::load().root;
        projects::upload::not_downloaded(&PathBuf::from(root), &owner())
    })
    .await?
}

#[tauri::command]
pub async fn projects_clone(url: String) -> R<String> {
    blocking(move || {
        let root = projects::load().root;
        if root.is_empty() {
            return Err("Set your GitHub projects folder first (Settings → Projects).".into());
        }
        projects::upload::clone(&PathBuf::from(root), &url)
    })
    .await?
}

#[tauri::command]
pub async fn projects_upload_preview(path: String, items: Vec<String>, sub: String) -> R<projects::upload::Plan> {
    blocking(move || projects::upload::preview(&PathBuf::from(path), &items, &sub)).await?
}

#[tauri::command]
pub async fn projects_upload(path: String, items: Vec<String>, sub: String, message: String, on_log: Channel<String>) -> R<(String, String)> {
    blocking(move || projects::upload::run(&PathBuf::from(path), &items, &sub, &message, |l| drop(on_log.send(l)))).await?
}

// ------------------------------------------------------------------ check all projects

#[derive(serde::Serialize, serde::Deserialize, Default)]
pub struct Health {
    pub results: HashMap<String, play::CheckResult>,
    pub ignored: Vec<String>,
}

fn health_file() -> PathBuf {
    projects::data_dir().join("health.json")
}

fn load_health() -> Health {
    std::fs::read(health_file()).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
}

fn save_health(h: &Health) {
    let _ = std::fs::write(health_file(), serde_json::to_vec(h).unwrap_or_default());
}

#[tauri::command]
pub async fn projects_health() -> R<Health> {
    blocking(load_health).await
}

#[tauri::command]
pub fn projects_ignore(path: String, ignored: bool) -> Health {
    let mut h = load_health();
    h.ignored.retain(|p| p != &path);
    if ignored {
        h.ignored.push(path);
    }
    save_health(&h);
    h
}

#[derive(serde::Serialize, Clone)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum CheckEvent {
    Progress { done: usize, total: usize, name: String },
    Result { result: play::CheckResult },
    Done { ok: usize, fail: usize, warn: usize, skip: usize, cancelled: bool },
}

fn check_cancel() -> &'static std::sync::atomic::AtomicBool {
    static C: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    &C
}

#[tauri::command]
pub async fn projects_check(paths: Vec<String>, on_event: Channel<CheckEvent>) -> R<()> {
    check_cancel().store(false, Ordering::Relaxed);
    std::thread::spawn(move || {
        let custom = projects::custom_plays();
        let total = paths.len();
        let mut tally = [0usize; 4];
        for (i, p) in paths.iter().enumerate() {
            if check_cancel().load(Ordering::Relaxed) {
                let _ = on_event.send(CheckEvent::Done { ok: tally[0], fail: tally[1], warn: tally[2], skip: tally[3], cancelled: true });
                return;
            }
            let dir = PathBuf::from(p);
            let name = dir.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            let _ = on_event.send(CheckEvent::Progress { done: i, total, name: name.clone() });
            let r = play::check(&dir, &name, play::custom_for(&custom, p), &|| check_cancel().load(Ordering::Relaxed));
            tally[match r.status.as_str() {
                "ok" => 0,
                "fail" => 1,
                "warn" => 2,
                _ => 3,
            }] += 1;
            let mut h = load_health();
            h.results.insert(p.clone(), r.clone());
            save_health(&h);
            let _ = on_event.send(CheckEvent::Result { result: r });
        }
        let _ = on_event.send(CheckEvent::Done { ok: tally[0], fail: tally[1], warn: tally[2], skip: tally[3], cancelled: false });
    });
    Ok(())
}

#[tauri::command]
pub fn projects_check_cancel() {
    check_cancel().store(true, Ordering::Relaxed);
}

// ------------------------------------------------------------------ ChatGPT fix

fn failure_of(h: &Health, path: &str) -> Option<projects::chat::Failure> {
    h.results.get(path).filter(|r| r.status == "fail" || r.status == "warn").map(|r| projects::chat::Failure {
        tried: if r.detail.is_empty() { r.label.clone() } else { format!("{} ({})", r.label, r.detail) },
        problem: r.problem.clone(),
        output: r.output.clone(),
    })
}

#[tauri::command]
pub async fn projects_fix_prompt(path: String) -> R<String> {
    blocking(move || {
        let dir = PathBuf::from(&path);
        let name = dir.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        let s = play::detect(&dir, &name, play::custom_for(&projects::custom_plays(), &path)).summary();
        let detected = if s.action == "none" { "it could not tell how to run this project".to_string() } else { format!("{} ({}), but I want to confirm or correct it", s.label, s.detail) };
        projects::chat::prompt_one(&dir, &name, &detected, failure_of(&load_health(), &path).as_ref())
    })
    .await
}

/// One prompt for every failing, not-ignored project (up to 8). Returns (prompt, how many).
#[tauri::command]
pub async fn projects_fix_batch_prompt() -> R<(String, usize)> {
    blocking(|| {
        let h = load_health();
        let list: Vec<(PathBuf, String, projects::chat::Failure)> = h
            .results
            .keys()
            .filter(|p| !h.ignored.contains(p) && PathBuf::from(p).is_dir())
            .filter_map(|p| {
                let dir = PathBuf::from(p);
                let name = dir.file_name()?.to_string_lossy().into_owned();
                Some((dir, name, failure_of(&h, p)?))
            })
            .collect();
        let n = list.len().min(8);
        if n == 0 {
            return (String::new(), 0);
        }
        (projects::chat::prompt_batch(&list), n)
    })
    .await
}

#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Applied {
    pub name: String,
    pub path: String,
    pub ok: bool,
    pub errors: Vec<String>,
    pub warnings: Vec<String>,
    pub cannot_run: Option<String>,
    pub questions: Vec<String>,
    /// what Play will do with it
    pub label: String,
    pub detail: String,
}

/// Check a pasted ChatGPT reply (one project, or the batch format) and, with `save`, store it.
#[tauri::command]
pub async fn projects_apply_reply(reply: String, path: Option<String>, save: bool) -> R<Vec<Applied>> {
    blocking(move || {
        let raw = projects::chat::extract_json(&reply)
            .ok_or("I couldn't find a JSON block in that reply. Ask ChatGPT to answer with only the JSON block.")?;
        let root = PathBuf::from(projects::load().root);
        let mut targets: Vec<(String, PathBuf, serde_json::Value)> = Vec::new();
        if raw["streamline"].as_i64() == Some(2) {
            let Some(list) = raw["projects"].as_object() else { return Err("The reply isn't in the batch format.".into()) };
            for (name, cfg) in list {
                let found = std::fs::read_dir(&root).ok().and_then(|rd| rd.flatten().map(|e| e.path()).find(|p| p.file_name().is_some_and(|n| n.to_string_lossy().eq_ignore_ascii_case(name))));
                targets.push((name.clone(), found.unwrap_or_default(), cfg.clone()));
            }
        } else {
            let p = PathBuf::from(path.ok_or("Which project is this reply for?")?);
            let name = p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            targets.push((name, p, raw));
        }
        let mut out = Vec::new();
        for (name, dir, cfg) in targets {
            if !dir.is_dir() {
                out.push(Applied { name: name.clone(), path: String::new(), ok: false, errors: vec![format!("No project here is named \"{name}\".")], warnings: vec![], cannot_run: None, questions: vec![], label: String::new(), detail: String::new() });
                continue;
            }
            let c = projects::chat::validate(&dir, &cfg);
            let path = dir.to_string_lossy().into_owned();
            let (mut label, mut detail) = (String::new(), String::new());
            if let Some(cfg) = &c.config {
                let s = play::detect(&dir, &name, Some(cfg.clone())).summary();
                label = s.label;
                detail = s.detail;
                if save {
                    projects::chat::save(&path, Some(cfg.clone()))?;
                    let mut h = load_health();
                    h.results.remove(&path);
                    save_health(&h);
                }
            }
            out.push(Applied { name, path, ok: c.config.is_some(), errors: c.errors, warnings: c.warnings, cannot_run: c.cannot_run, questions: c.questions, label, detail });
        }
        Ok(out)
    })
    .await?
}

/// Forget a custom Play setup (back to automatic detection).
#[tauri::command]
pub async fn projects_reset_play(path: String) -> R<()> {
    blocking(move || projects::chat::save(&path, None)).await?
}

// ------------------------------------------------------------------ share

#[tauri::command]
pub async fn projects_share_prompt(path: String, chosen: Vec<(String, String)>, device: String, note: String, private: bool) -> R<String> {
    blocking(move || {
        if chosen.is_empty() {
            return Err("Pick at least one thing to share.".into());
        }
        let dir = PathBuf::from(&path);
        let name = dir.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        let s = play::detect(&dir, &name, play::custom_for(&projects::custom_plays(), &path)).summary();
        let how = format!("How it runs on my computer: {}{}", s.label, if s.detail.is_empty() { String::new() } else { format!(" ({})", s.detail) });
        let ch: Vec<projects::share::Choice> = chosen.into_iter().map(|(key, url)| projects::share::Choice { key, url }).collect();
        Ok(projects::share::prompt(&dir, &name, &ch, &device, &note, &how, private))
    })
    .await?
}

#[tauri::command]
pub async fn projects_share_save(path: String, reply: String) -> R<String> {
    blocking(move || {
        let dir = PathBuf::from(&path);
        let name = dir.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        projects::share::save_page(&PathBuf::from(projects::load().root), &name, &reply)
    })
    .await?
}

#[tauri::command]
pub async fn projects_share_zip(path: String) -> R<String> {
    blocking(move || {
        let dir = PathBuf::from(&path);
        let name = dir.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        projects::share::zip(&dir, &PathBuf::from(projects::load().root), &name)
    })
    .await?
}
