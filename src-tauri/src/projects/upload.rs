//! Upload to GitHub (ported from Streamline): copy files or folders into a project,
//! then commit and push them. Smart exclusions keep out dependencies, build output
//! and secrets. It never sweeps other staged work into the commit, fast-forwards
//! first when GitHub is ahead, and stops (changing nothing) when it can't.

use super::exclusions::Matcher;
use super::proc::{git, Out};
use serde::Serialize;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Path, PathBuf};

const MAX_BYTES: u64 = 95 * 1024 * 1024; // GitHub rejects files over 100 MB
const MAX_LIST: usize = 3000;

#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct PlanFile {
    pub path: String,
    /// new | modified | unchanged
    pub status: String,
    pub size: u64,
}

#[derive(Serialize, Clone, Default)]
#[serde(rename_all = "camelCase")]
pub struct Plan {
    pub branch: String,
    pub web: String,
    pub files: Vec<PlanFile>,
    pub files_truncated: bool,
    pub new: usize,
    pub modified: usize,
    pub unchanged: usize,
    pub bytes: u64,
    pub excluded: Vec<String>,
    pub excluded_count: usize,
    pub too_large: Vec<String>,
    pub ignored_count: usize,
    pub warnings: Vec<String>,
    pub ahead: usize,
    pub behind: usize,
}

struct Entry {
    src: PathBuf,
    dest: PathBuf,
    rel: String,
    size: u64,
    in_place: bool,
    status: String,
}

fn g(dir: &Path, args: &[&str]) -> Out {
    git(dir, &[&["-c", "core.fsmonitor=false"][..], args].concat(), 300, None)
}

fn chunked(dir: &Path, head: &[&str], paths: &[String]) -> Vec<Out> {
    paths
        .chunks(150)
        .map(|c| {
            let mut a: Vec<&str> = head.to_vec();
            a.push("--");
            a.extend(c.iter().map(String::as_str));
            g(dir, &a)
        })
        .collect()
}

fn walk(root: &Path, rel: &str, m: &Matcher, out: &mut Vec<(PathBuf, String, u64)>, excluded: &mut Vec<String>, big: &mut Vec<String>) {
    let Ok(rd) = std::fs::read_dir(root.join(rel)) else { return };
    for e in rd.flatten() {
        let name = e.file_name().to_string_lossy().into_owned();
        let r = if rel.is_empty() { name.clone() } else { format!("{rel}/{name}") };
        let Ok(ft) = e.file_type() else { continue };
        if ft.is_symlink() || name == ".git" {
            continue;
        }
        if ft.is_dir() {
            if m.excluded(&r, true) {
                excluded.push(format!("{r}/"));
            } else {
                walk(root, &r, m, out, excluded, big);
            }
        } else if ft.is_file() {
            if m.excluded(&r, false) {
                excluded.push(r);
                continue;
            }
            let size = e.metadata().map(|m| m.len()).unwrap_or(0);
            if size > MAX_BYTES {
                big.push(r);
            } else {
                out.push((e.path(), r, size));
            }
        }
    }
}

fn inside(dir: &Path, p: &Path) -> bool {
    let (a, b) = (std::fs::canonicalize(dir).ok(), std::fs::canonicalize(p).ok());
    matches!((a, b), (Some(a), Some(b)) if b.starts_with(&a))
}

fn same_content(a: &Path, b: &Path, size: u64) -> bool {
    std::fs::metadata(b).map(|m| m.len() == size).unwrap_or(false)
        && size <= 64 * 1024 * 1024
        && std::fs::read(a).ok().zip(std::fs::read(b).ok()).is_some_and(|(x, y)| x == y)
}

fn branch(dir: &Path) -> Option<String> {
    let r = g(dir, &["symbolic-ref", "--quiet", "--short", "HEAD"]);
    (r.ok() && !r.out.is_empty()).then_some(r.out)
}

fn ahead_behind(dir: &Path, branch: &str) -> (usize, usize) {
    let target = format!("refs/remotes/origin/{branch}");
    if !g(dir, &["rev-parse", "--verify", "--quiet", &target]).ok() {
        return (0, 0);
    }
    let r = g(dir, &["rev-list", "--left-right", "--count", &format!("HEAD...{target}")]);
    let mut it = r.out.split_whitespace().map(|n| n.parse().unwrap_or(0));
    (it.next().unwrap_or(0), it.next().unwrap_or(0))
}

pub fn web_url(remote: &str) -> String {
    super::scan::slug_from_url(remote).map(|s| format!("https://github.com/{s}")).unwrap_or_default()
}

fn clean_sub(s: &str) -> Result<String, String> {
    let t = s.trim().replace('\\', "/").trim_matches('/').to_string();
    if t.split('/').any(|p| p == ".." || p == "." || p.eq_ignore_ascii_case(".git")) || t.contains(':') {
        return Err("The folder inside the project must be a simple path like docs/images.".into());
    }
    Ok(t)
}

fn build(dir: &Path, items: &[String], sub: &str) -> Result<(Plan, Vec<Entry>), String> {
    if !dir.join(".git").exists() {
        return Err("This folder isn't a Git project.".into());
    }
    if items.is_empty() {
        return Err("Pick at least one file or folder.".into());
    }
    let sub = clean_sub(sub)?;
    let m = Matcher::new(&[]);
    let mut plan = Plan::default();
    let mut entries: BTreeMap<String, Entry> = BTreeMap::new();
    for raw in items {
        let abs = PathBuf::from(raw);
        let Ok(meta) = std::fs::symlink_metadata(&abs) else {
            plan.warnings.push(format!("Not found: {raw}"));
            continue;
        };
        if meta.file_type().is_symlink() {
            plan.warnings.push(format!("Skipped a link: {raw}"));
            continue;
        }
        let in_repo = inside(dir, &abs);
        let mut found = Vec::new();
        if meta.is_file() {
            let base = abs.file_name().unwrap_or_default().to_string_lossy().into_owned();
            if m.excluded(&base, false) {
                plan.excluded.push(base);
            } else if meta.len() > MAX_BYTES {
                plan.too_large.push(base);
            } else {
                found.push((abs.clone(), base, meta.len()));
            }
        } else if meta.is_dir() {
            let mut ex = Vec::new();
            let mut big = Vec::new();
            walk(&abs, "", &m, &mut found, &mut ex, &mut big);
            plan.excluded.extend(ex);
            plan.too_large.extend(big);
        }
        for (src, rel, size) in found {
            let dest_rel = if in_repo {
                let canon_dir = std::fs::canonicalize(dir).map_err(|e| e.to_string())?;
                let canon_src = std::fs::canonicalize(&src).map_err(|e| e.to_string())?;
                canon_src.strip_prefix(&canon_dir).map(|p| p.to_string_lossy().replace('\\', "/")).unwrap_or(rel.clone())
            } else {
                let tail = if meta.is_dir() { rel.clone() } else { src.file_name().unwrap_or_default().to_string_lossy().into_owned() };
                if sub.is_empty() { tail } else { format!("{sub}/{tail}") }
            };
            if dest_rel.split('/').any(|s| s == ".." || s.eq_ignore_ascii_case(".git")) {
                continue;
            }
            let dest = dir.join(&dest_rel);
            entries.insert(dest_rel.clone(), Entry { src, dest, rel: dest_rel, size, in_place: in_repo, status: String::new() });
        }
    }
    let status = g(dir, &["status", "--porcelain=v1", "-z", "--untracked-files=all"]);
    let changed: HashSet<String> = super::sync::parse_status(&status.out).into_iter().map(|f| f.path).collect();
    let tracked: HashSet<String> = g(dir, &["ls-files", "-z"]).out.split('\0').filter(|s| !s.is_empty()).map(String::from).collect();
    let untracked: Vec<String> = entries.keys().filter(|k| !tracked.contains(*k)).cloned().collect();
    let ignored: HashSet<String> = chunked(dir, &["check-ignore"], &untracked)
        .into_iter()
        .flat_map(|o| o.out.lines().map(String::from).collect::<Vec<_>>())
        .collect();
    let mut kept = Vec::new();
    for (_, mut e) in entries {
        if ignored.contains(&e.rel) {
            plan.ignored_count += 1;
            continue;
        }
        e.status = if tracked.contains(&e.rel) {
            let unchanged = if e.in_place { !changed.contains(&e.rel) } else { same_content(&e.src, &e.dest, e.size) };
            if unchanged { "unchanged" } else { "modified" }
        } else {
            "new"
        }
        .into();
        match e.status.as_str() {
            "new" => plan.new += 1,
            "modified" => plan.modified += 1,
            _ => plan.unchanged += 1,
        }
        if e.status != "unchanged" {
            plan.bytes += e.size;
        }
        kept.push(e);
    }
    plan.branch = branch(dir).unwrap_or_else(|| "main".into());
    let (ahead, behind) = ahead_behind(dir, &plan.branch);
    plan.ahead = ahead;
    plan.behind = behind;
    let origin = g(dir, &["remote", "get-url", "origin"]);
    if !origin.ok() {
        plan.warnings.push("This project has no \"origin\" on GitHub, so nothing can be uploaded.".into());
    }
    plan.web = web_url(&origin.out);
    if behind > 0 {
        plan.warnings.push(format!(
            "GitHub has {behind} newer commit{}. Quill brings those in first{}.",
            if behind == 1 { "" } else { "s" },
            if ahead > 0 { " (blocked: you also have local commits)" } else { "" }
        ));
    }
    if !plan.too_large.is_empty() {
        plan.warnings.push(format!("{} file(s) over 95 MB were left out (GitHub rejects files over 100 MB).", plan.too_large.len()));
    }
    let mut shown: Vec<&Entry> = kept.iter().filter(|e| e.status != "unchanged").collect();
    shown.extend(kept.iter().filter(|e| e.status == "unchanged"));
    plan.files_truncated = shown.len() > MAX_LIST;
    plan.files = shown.into_iter().take(MAX_LIST).map(|e| PlanFile { path: e.rel.clone(), status: e.status.clone(), size: e.size }).collect();
    plan.excluded_count = plan.excluded.len();
    plan.excluded.truncate(40);
    plan.too_large.truncate(20);
    Ok((plan, kept))
}

pub fn preview(dir: &Path, items: &[String], sub: &str) -> Result<Plan, String> {
    Ok(build(dir, items, sub)?.0)
}

fn hint(err: &str) -> String {
    let e = err.to_lowercase();
    if e.contains("authentication") || e.contains("403") || e.contains("permission") || e.contains("could not read username") {
        " Sign in to GitHub from the account button in Projects, then try again.".into()
    } else {
        String::new()
    }
}

/// Uploads; `log` gets progress lines. Returns the summary (and the commit link).
pub fn run(dir: &Path, items: &[String], sub: &str, message: &str, log: impl Fn(String)) -> Result<(String, String), String> {
    let br = branch(dir).ok_or("This project isn't on a branch right now.")?;
    log("Checking GitHub for newer commits…".into());
    let f = g(dir, &["fetch", "--quiet", "origin"]);
    if !f.ok() {
        let e = f.err.to_lowercase();
        let empty = (e.contains("couldn't find remote ref") || e.contains("could not read from remote")) && !e.contains("authentication") && !e.contains("denied");
        if !empty {
            return Err(format!("Couldn't reach GitHub.{}", hint(&f.err)));
        }
    }
    let (ahead, behind) = ahead_behind(dir, &br);
    if behind > 0 {
        if ahead > 0 {
            return Err("Your copy and GitHub have both changed. Sort that out in Git first; nothing was uploaded.".into());
        }
        log(format!("Bringing in {behind} newer commit(s) from GitHub…"));
        if !g(dir, &["merge", "--ff-only", &format!("origin/{br}")]).ok() {
            return Err("Couldn't bring in GitHub's newer commits (your changes would be overwritten). Nothing was uploaded.".into());
        }
    }
    let (plan, entries) = build(dir, items, sub)?;
    let changed: Vec<&Entry> = entries.iter().filter(|e| e.status != "unchanged").collect();
    log(format!("{} new, {} changed, {} unchanged, {} left out", plan.new, plan.modified, plan.unchanged, plan.excluded_count));
    if changed.is_empty() {
        return Ok(("Nothing to upload. Everything is already up to date.".into(), String::new()));
    }
    // Never sweep unrelated staged work into this commit.
    let planned: HashSet<&str> = changed.iter().map(|e| e.rel.as_str()).collect();
    let staged = g(dir, &["diff", "--cached", "--name-only", "-z"]);
    let stray: Vec<&str> = staged.out.split('\0').filter(|p| !p.is_empty() && !planned.contains(p)).collect();
    if !stray.is_empty() {
        return Err(format!(
            "This project already has {} other staged change(s) (like {}). Commit or unstage them first; nothing was uploaded.",
            stray.len(),
            stray[0]
        ));
    }
    let mut copied = 0;
    for e in &changed {
        if e.in_place {
            continue;
        }
        if let Some(p) = e.dest.parent() {
            std::fs::create_dir_all(p).map_err(|x| x.to_string())?;
        }
        std::fs::copy(&e.src, &e.dest).map_err(|x| format!("Couldn't copy {}: {x}", e.rel))?;
        copied += 1;
    }
    if copied > 0 {
        log(format!("Copied {copied} file(s) into the project."));
    }
    log("Adding files…".into());
    let paths: Vec<String> = changed.iter().map(|e| e.rel.clone()).collect();
    for o in chunked(dir, &["add"], &paths) {
        if !o.ok() {
            return Err(format!("git add failed: {}", o.line()));
        }
    }
    let msg = if message.trim().is_empty() {
        format!("Upload {} file{} via Quill", changed.len(), if changed.len() == 1 { "" } else { "s" })
    } else {
        message.trim().to_string()
    };
    log("Committing…".into());
    let c = g(dir, &["commit", "-m", &msg]);
    if !c.ok() {
        let e = c.err.to_lowercase();
        return Err(if e.contains("tell me who you are") || e.contains("user.email") || e.contains("empty ident") {
            "Git doesn't know your name and email yet. Run: git config --global user.name \"Your Name\" and git config --global user.email \"you@example.com\"".into()
        } else {
            format!("Commit failed: {}", c.line())
        });
    }
    log(format!("Pushing to GitHub ({br})…"));
    let p = g(dir, &["push", "-u", "origin", "HEAD"]);
    let hash = g(dir, &["rev-parse", "--short", "HEAD"]).out;
    if !p.ok() {
        let e = p.err.to_lowercase();
        let rejected = e.contains("rejected") || e.contains("non-fast-forward") || e.contains("fetch first");
        return Err(format!(
            "{}{}",
            if rejected { "GitHub has newer commits, so it refused the push. Your commit is saved here; pull, then upload again." } else { "Push failed. Your commit is saved here." },
            hint(&p.err)
        ));
    }
    let link = if plan.web.is_empty() { String::new() } else { format!("{}/commit/{hash}", plan.web) };
    Ok((format!("Uploaded {} file{} ({} new, {} changed) · {br} · {hash}", changed.len(), if changed.len() == 1 { "" } else { "s" }, plan.new, plan.modified), link))
}

/// "Clone from a link": accepts https://github.com/owner/name(.git), owner/name or git@github.com:owner/name.
pub fn parse_repo(url: &str) -> Result<(String, String), String> {
    let t = url.trim().trim_end_matches('/');
    let slug = super::scan::slug_from_url(t).or_else(|| {
        let mut it = t.split('/');
        match (it.next(), it.next(), it.next()) {
            (Some(o), Some(n), None) if !o.contains(':') && !o.contains('.') => Some(format!("{o}/{}", n.trim_end_matches(".git"))),
            _ => None,
        }
    });
    let slug = slug.ok_or("Paste a GitHub link like https://github.com/owner/name.")?;
    let (o, n) = slug.split_once('/').unwrap();
    let ok = |s: &str| !s.is_empty() && s.chars().all(|c| c.is_ascii_alphanumeric() || "_.-".contains(c)) && s != "." && s != "..";
    if !ok(o) || !ok(n) {
        return Err("That doesn't look like a GitHub repository.".into());
    }
    Ok((format!("https://github.com/{o}/{n}.git"), n.to_string()))
}

pub fn clone(root: &Path, url: &str) -> Result<String, String> {
    let (url, name) = parse_repo(url)?;
    let dest = root.join(&name);
    if dest.exists() && std::fs::read_dir(&dest).map(|mut d| d.next().is_some()).unwrap_or(true) {
        return Err(format!("{name} is already in your projects folder."));
    }
    std::fs::create_dir_all(root).map_err(|e| e.to_string())?;
    let d = dest.to_string_lossy().into_owned();
    let r = git(root, &["-c", "protocol.ext.allow=never", "clone", "--quiet", "--", &url, &d], 1800, None);
    if !r.ok() {
        let _ = std::fs::remove_dir_all(&dest);
        return Err(format!("Couldn't download it. {}{}", r.line(), hint(&r.err)));
    }
    Ok(d)
}

/// Your GitHub repositories that aren't in the projects folder yet (from the list Update Local GitHub saved).
pub fn not_downloaded(root: &Path, owner: &str) -> Result<Vec<super::sync::Repo>, String> {
    let list = super::sync::list_repos(owner, &Default::default())?;
    let have: HashMap<String, ()> = std::fs::read_dir(root)
        .map(|rd| rd.flatten().map(|e| (e.file_name().to_string_lossy().to_lowercase(), ())).collect())
        .unwrap_or_default();
    Ok(list.into_iter().filter(|r| !have.contains_key(&r.name.to_lowercase())).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn links_parse() {
        assert_eq!(parse_repo("https://github.com/Frenchbear1/Quill").unwrap().1, "Quill");
        assert_eq!(parse_repo("Frenchbear1/Quill.git").unwrap().0, "https://github.com/Frenchbear1/Quill.git");
        assert!(parse_repo("https://evil.com/a/b").is_err());
        assert!(parse_repo("a/..").is_err());
    }

    #[test]
    fn uploads_new_and_changed_files_only() {
        let base = std::env::temp_dir().join(format!("quill-up-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let remote = base.join("remote.git");
        let dir = base.join("proj");
        let src = base.join("stuff");
        std::fs::create_dir_all(&remote).unwrap();
        std::fs::create_dir_all(src.join("node_modules")).unwrap();
        let sh = |cwd: &Path, args: &[&str]| assert!(git(cwd, args, 60, None).ok(), "git {args:?}");
        sh(&remote, &["init", "-q", "--bare", "-b", "main"]);
        sh(&base, &["clone", "-q", &remote.to_string_lossy(), &dir.to_string_lossy()]);
        sh(&dir, &["config", "user.email", "t@t"]);
        sh(&dir, &["config", "user.name", "t"]);
        std::fs::write(dir.join("readme.md"), "hi").unwrap();
        sh(&dir, &["add", "."]);
        sh(&dir, &["commit", "-qm", "one"]);
        sh(&dir, &["push", "-q", "origin", "main"]);
        std::fs::write(src.join("a.txt"), "a").unwrap();
        std::fs::write(src.join(".env"), "SECRET=1").unwrap();
        std::fs::write(src.join("node_modules/x.js"), "x").unwrap();
        let items = vec![src.to_string_lossy().to_string()];
        let p = preview(&dir, &items, "docs").unwrap();
        assert_eq!((p.new, p.modified), (1, 0));
        assert_eq!(p.files[0].path, "docs/a.txt");
        assert!(p.excluded.iter().any(|e| e == ".env") && p.excluded.iter().any(|e| e == "node_modules/"));
        let (msg, _) = run(&dir, &items, "docs", "", |_| {}).unwrap();
        assert!(msg.starts_with("Uploaded 1 file"), "{msg}");
        let log = git(&remote, &["log", "--format=%s", "-n", "1"], 30, None);
        assert_eq!(log.out, "Upload 1 file via Quill");
        // nothing changed → nothing to do
        assert!(run(&dir, &items, "docs", "", |_| {}).unwrap().0.starts_with("Nothing to upload"));
        let _ = std::fs::remove_dir_all(&base);
    }
}
