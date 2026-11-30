//! The Projects view: every repository in your projects folder with its status.

use super::proc::git;
use serde::Serialize;
use std::path::{Path, PathBuf};

#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct Project {
    pub name: String,
    pub path: String,
    pub url: String,
    /// owner/name on GitHub, when the origin is a GitHub address
    pub slug: Option<String>,
    pub branch: String,
    /// files with local edits or not yet in Git
    pub changed: usize,
    /// commits here that GitHub doesn't have, and the reverse (as of the last fetch)
    pub ahead: usize,
    pub behind: usize,
    /// newest edit (ms), ignoring dependency and build folders
    pub edited: i64,
    pub play: super::play::Summary,
}

/// origin URL and branch straight from .git (no process).
pub fn quick_info(dir: &Path) -> Option<(String, String)> {
    let g = dir.join(".git");
    if !g.is_dir() {
        return None;
    }
    let cfg = std::fs::read_to_string(g.join("config")).ok()?;
    let mut url = String::new();
    let mut in_origin = false;
    for line in cfg.lines() {
        let l = line.trim();
        if l.starts_with('[') {
            in_origin = l == "[remote \"origin\"]";
        } else if in_origin {
            if let Some(v) = l.strip_prefix("url") {
                url = v.trim_start().trim_start_matches('=').trim().to_string();
            }
        }
    }
    let head = std::fs::read_to_string(g.join("HEAD")).ok()?;
    let branch = head.trim().strip_prefix("ref: refs/heads/").unwrap_or("main").to_string();
    Some((url, branch))
}

pub fn slug_from_url(url: &str) -> Option<String> {
    let u = url.trim().trim_end_matches('/');
    let u = u.strip_suffix(".git").unwrap_or(u);
    let rest = u
        .strip_prefix("https://github.com/")
        .or_else(|| u.strip_prefix("http://github.com/"))
        .or_else(|| u.strip_prefix("git@github.com:"))
        .or_else(|| u.strip_prefix("ssh://git@github.com/"))?;
    let mut it = rest.split('/');
    let (o, n) = (it.next()?, it.next()?);
    if it.next().is_some() || o.is_empty() || n.is_empty() {
        return None;
    }
    Some(format!("{o}/{n}"))
}

const SKIP: &[&str] = &["node_modules", ".git", ".venv", "venv", "target", "dist", "build", ".next", "obj", "bin", "__pycache__", ".expo", "out"];

fn newest_edit(dir: &Path) -> i64 {
    use std::time::UNIX_EPOCH;
    let ms = |m: std::fs::Metadata| m.modified().ok().and_then(|t| t.duration_since(UNIX_EPOCH).ok()).map(|d| d.as_millis() as i64).unwrap_or(0);
    let mut best = 0;
    let mut stack = vec![(dir.to_path_buf(), 0)];
    let mut seen = 0;
    while let Some((d, depth)) = stack.pop() {
        let Ok(rd) = std::fs::read_dir(&d) else { continue };
        for e in rd.flatten() {
            seen += 1;
            if seen > 4000 {
                return best;
            }
            let name = e.file_name();
            let name = name.to_string_lossy();
            let Ok(ft) = e.file_type() else { continue };
            if ft.is_dir() {
                if depth < 4 && !SKIP.iter().any(|s| name.eq_ignore_ascii_case(s)) && !name.starts_with('.') {
                    stack.push((e.path(), depth + 1));
                }
            } else if let Ok(m) = e.metadata() {
                best = best.max(ms(m));
            }
        }
    }
    best
}

fn status(dir: &Path) -> (usize, usize, usize) {
    let r = git(dir, &["-c", "core.fsmonitor=false", "status", "--porcelain=v1", "-b", "--untracked-files=normal"], 60, None);
    if !r.ok() {
        return (0, 0, 0);
    }
    let mut lines = r.out.lines();
    let head = lines.next().unwrap_or("");
    let num = |key: &str| -> usize {
        head.find(key)
            .map(|i| head[i + key.len()..].chars().take_while(|c| c.is_ascii_digit()).collect::<String>())
            .and_then(|s| s.parse().ok())
            .unwrap_or(0)
    };
    (lines.filter(|l| !l.is_empty()).count(), num("ahead "), num("behind "))
}

pub fn scan(root: &Path, custom: &serde_json::Value) -> Vec<Project> {
    let Ok(rd) = std::fs::read_dir(root) else { return Vec::new() };
    let dirs: Vec<PathBuf> = rd
        .flatten()
        .filter(|e| e.file_type().map(|t| t.is_dir()).unwrap_or(false))
        .map(|e| e.path())
        .filter(|p| {
            let n = p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            !n.starts_with('.') && !n.starts_with('_') && p.join(".git").is_dir()
        })
        .collect();
    let out = std::sync::Mutex::new(Vec::with_capacity(dirs.len()));
    let next = std::sync::atomic::AtomicUsize::new(0);
    std::thread::scope(|s| {
        for _ in 0..8.min(dirs.len().max(1)) {
            s.spawn(|| loop {
                let i = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                let Some(dir) = dirs.get(i) else { break };
                let name = dir.file_name().unwrap_or_default().to_string_lossy().into_owned();
                let (url, branch) = quick_info(dir).unwrap_or_default();
                let (changed, ahead, behind) = status(dir);
                let path = dir.to_string_lossy().into_owned();
                let play = super::play::detect(dir, &name, super::play::custom_for(custom, &path)).summary();
                out.lock().unwrap().push(Project {
                    slug: slug_from_url(&url),
                    name,
                    path,
                    url,
                    branch,
                    changed,
                    ahead,
                    behind,
                    edited: newest_edit(dir),
                    play,
                });
            });
        }
    });
    let mut v = out.into_inner().unwrap();
    v.sort_by(|a, b| b.edited.cmp(&a.edited));
    v
}

#[cfg(test)]
mod tests {
    #[test]
    fn github_slugs() {
        use super::slug_from_url as s;
        assert_eq!(s("https://github.com/Frenchbear1/Quill.git").as_deref(), Some("Frenchbear1/Quill"));
        assert_eq!(s("git@github.com:a/b").as_deref(), Some("a/b"));
        assert_eq!(s("https://gitlab.com/a/b"), None);
    }
}
