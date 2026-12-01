//! Streamline, built into Quill: your GitHub projects folder as a project
//! manager (status, Play, Update Local GitHub, GitHub sign-in). No server,
//! no browser tab: git and gh run quietly only while you use it.

pub mod auth;
pub mod chat;
pub mod editors;
pub mod exclusions;
pub mod upload;
pub mod links;
pub mod play;
pub mod proc;
pub mod scan;
pub mod serve;
pub mod share;
pub mod sync;

use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Serialize, Deserialize, Clone, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct Config {
    /// your GitHub projects folder
    pub root: String,
    /// which account Update Local GitHub updates; blank = whoever is signed in
    pub owner: String,
    /// repositories Update Local GitHub skips
    pub excluded: Vec<String>,
    /// how many projects to update at once
    pub parallel: usize,
    /// what Play does per project: local | homepage | pages | release
    pub targets: std::collections::HashMap<String, String>,
}

pub fn data_dir() -> PathBuf {
    let d = dirs::data_local_dir().unwrap_or_else(std::env::temp_dir).join("Quill").join("projects");
    let _ = std::fs::create_dir_all(&d);
    d
}

/// Streamline's own data (desktop app first, then the browser version's folder).
fn streamline_dirs() -> Vec<PathBuf> {
    let mut v = Vec::new();
    if let Some(a) = dirs::config_dir() {
        v.push(a.join("Streamline"));
    }
    if let Some(h) = dirs::home_dir() {
        v.push(h.join("Streamline").join("data"));
        v.push(PathBuf::from(r"C:\Streamline\data"));
    }
    v
}

fn streamline_json(name: &str) -> serde_json::Value {
    for d in streamline_dirs() {
        if let Ok(b) = std::fs::read(d.join(name)) {
            if let Ok(v) = serde_json::from_slice(&b) {
                return v;
            }
        }
    }
    serde_json::Value::Null
}

/// Custom Play setups: Streamline's (from its ChatGPT fix flow) with Quill's own on top.
/// A null in Quill's file means "reset this project's Play".
pub fn custom_plays() -> serde_json::Value {
    let mut all = streamline_json("custom-plays.json").as_object().cloned().unwrap_or_default();
    for (k, v) in chat::quill_setups() {
        if v.is_null() {
            all.remove(&k);
        } else {
            all.insert(k, v);
        }
    }
    serde_json::Value::Object(all)
}

fn detect_root() -> String {
    let home = dirs::home_dir().unwrap_or_default();
    let cands = [
        home.join("Downloads").join("Codex Only").join("GitHub Projects"),
        home.join("Documents").join("GitHub Projects"),
        home.join("GitHub Projects"),
        home.join("Documents").join("GitHub"),
        home.join("source").join("repos"),
    ];
    cands.iter().find(|c| c.is_dir()).map(|c| c.to_string_lossy().into_owned()).unwrap_or_default()
}

fn file() -> PathBuf {
    data_dir().join("settings.json")
}

pub fn load() -> Config {
    if let Some(c) = std::fs::read(file()).ok().and_then(|b| serde_json::from_slice::<Config>(&b).ok()) {
        return Config { parallel: if c.parallel == 0 { 8 } else { c.parallel }, ..c };
    }
    // First time: bring over Streamline's settings.
    let s = streamline_json("settings.json");
    let str_of = |k: &str| s[k].as_str().unwrap_or("").to_string();
    let root = Some(str_of("projectsRoot")).filter(|r| !r.is_empty() && std::path::Path::new(r).is_dir()).unwrap_or_else(detect_root);
    let targets = streamline_json("play-targets.json");
    let projects = streamline_json("projects.json");
    // Streamline keys Play choices by project id; map them to folder names.
    let mut by_name = std::collections::HashMap::new();
    for p in projects.as_array().into_iter().flatten() {
        if let (Some(id), Some(path)) = (p["id"].as_str(), p["localPath"].as_str()) {
            if let Some(t) = targets[id].as_str() {
                let name = std::path::Path::new(path).file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                by_name.insert(name, t.to_string());
            }
        }
    }
    Config {
        root,
        owner: str_of("syncOwner"),
        excluded: s["syncExcluded"].as_array().map(|a| a.iter().filter_map(|x| x.as_str().map(String::from)).collect()).unwrap_or_default(),
        parallel: s["syncParallel"].as_u64().map(|n| n as usize).filter(|n| *n > 0).unwrap_or(8),
        targets: by_name,
    }
}

pub fn save(c: &Config) -> Result<(), String> {
    let tmp = file().with_extension("tmp");
    std::fs::write(&tmp, serde_json::to_vec_pretty(c).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
    std::fs::rename(tmp, file()).map_err(|e| e.to_string())
}
