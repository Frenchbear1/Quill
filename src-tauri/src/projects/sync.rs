//! Update Local GitHub (ported from Streamline, same rules):
//!   - finds your repositories through the GitHub CLI sign-in
//!   - asks GitHub in one bulk request for every branch head and skips projects that already match
//!   - downloads repositories you don't have yet (shallow clone, moved into place only when complete)
//!   - fast-forwards the rest, but ONLY when the project is clean. It never commits, stashes,
//!     resets, cleans, force-updates or deletes anything, and pauses on local edits, other
//!     branches or local commits, listing exactly what is in the way.

use super::proc::{gh, git, Active, Out};
use super::Config;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Repo {
    pub name: String,
    pub full_name: String,
    pub url: String,
    pub branch: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub remote_oid: Option<String>,
}

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct FileInWay {
    pub path: String,
    pub kind: String,
}

#[derive(Serialize, Clone, Debug, Default)]
#[serde(rename_all = "camelCase")]
pub struct PauseInfo {
    pub code: String,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub files: Vec<FileInWay>,
    pub more_files: usize,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub commits: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub on_branch: Option<String>,
}

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Outcome {
    pub name: String,
    pub branch: String,
    /// Updated | Cloned | Current | Skipped | Paused | Error
    pub state: String,
    pub detail: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub info: Option<PauseInfo>,
}

#[derive(Serialize, Clone, Debug)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum Event {
    Phase { text: String },
    Progress { done: usize, total: usize },
    Result { result: Outcome },
    Done { summary: String, warning: Option<String>, cancelled: bool, error: Option<String> },
}

const MARKERS: &[&str] = &["MERGE_HEAD", "REBASE_HEAD", "CHERRY_PICK_HEAD", "REVERT_HEAD", "rebase-merge", "rebase-apply", "index.lock"];
const MAX_FILES: usize = 300;

fn name_ok(s: &str) -> bool {
    !s.is_empty() && s != "." && s != ".." && s.chars().all(|c| c.is_ascii_alphanumeric() || "_.-".contains(c))
}
fn branch_ok(s: &str) -> bool {
    !s.is_empty() && s.chars().all(|c| c.is_ascii_alphanumeric() || "_./-".contains(c))
}
fn owner_ok(s: &str) -> bool {
    !s.is_empty() && s.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
}
fn oid_ok(s: &str) -> bool {
    s.len() == 40 && s.chars().all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase())
}

pub fn same_url(a: &str, b: &str) -> bool {
    let n = |s: &str| {
        let s = s.trim().trim_end_matches('/');
        let s = s.strip_suffix(".git").or_else(|| s.strip_suffix(".GIT")).unwrap_or(s);
        s.to_lowercase()
    };
    n(a) == n(b)
}

fn same_path(a: &str, b: &Path) -> bool {
    // Canonical forms, so 8.3 short names (C:\Users\RUNNER~1) and slashes don't matter.
    let canon = |p: &Path| {
        let c = std::fs::canonicalize(p).unwrap_or_else(|_| p.to_path_buf());
        let s = c.to_string_lossy().replace('\\', "/");
        let s = s.strip_prefix("//?/").unwrap_or(&s).trim_end_matches('/').to_string();
        if cfg!(windows) { s.to_lowercase() } else { s }
    };
    canon(Path::new(a)) == canon(b)
}

/// git with hooks and fsmonitor turned off, so updating can't run anything from a repository.
struct G<'a> {
    hooks: PathBuf,
    active: &'a Active,
}

impl G<'_> {
    fn run(&self, cwd: &Path, args: &[&str], timeout: u64) -> Out {
        let hooks = format!("core.hooksPath={}", self.hooks.to_string_lossy());
        let mut all = vec!["-c", &hooks, "-c", "core.fsmonitor=false"];
        all.extend_from_slice(args);
        git(cwd, &all, timeout, Some(self.active))
    }
    fn must(&self, cwd: &Path, args: &[&str], timeout: u64) -> Result<String, String> {
        let r = self.run(cwd, args, timeout);
        if r.ok() {
            Ok(r.out)
        } else {
            let l = r.line();
            Err(if l.is_empty() { format!("git {} failed (exit {})", args[0], r.code) } else { l })
        }
    }
}

/// `git status --porcelain=v1 -z` into files.
pub fn parse_status(out: &str) -> Vec<FileInWay> {
    let parts: Vec<&str> = out.split('\0').collect();
    let mut files = Vec::new();
    let mut i = 0;
    while i < parts.len() {
        let e = parts[i];
        i += 1;
        if e.len() < 4 {
            continue;
        }
        let b = e.as_bytes();
        let (x, y) = (b[0] as char, b[1] as char);
        let p = &e[3..];
        if x == 'R' || x == 'C' {
            i += 1; // the "from" path
        }
        let kind = if x == '?' && y == '?' {
            "new"
        } else if x == '!' && y == '!' {
            "ignored"
        } else if x == 'U' || y == 'U' || (x == 'A' && y == 'A') || (x == 'D' && y == 'D') {
            "conflict"
        } else if x == 'D' || y == 'D' {
            "deleted"
        } else if x == 'A' {
            "added"
        } else if x == 'R' {
            "renamed"
        } else {
            "edited"
        };
        files.push(FileInWay { path: p.to_string(), kind: kind.into() });
    }
    files
}

/// Files git names when it refuses an update ("...would be overwritten by merge:" then indented paths).
pub fn blocking_files(text: &str) -> Vec<FileInWay> {
    let mut out = Vec::new();
    let mut on = false;
    for line in text.lines() {
        let low = line.to_lowercase();
        if low.contains("would be overwritten") || low.contains("would be removed") {
            on = true;
            continue;
        }
        let t = line.trim();
        let indented = line.starts_with(' ') || line.starts_with('\t');
        if on && indented && !t.is_empty() && !["please", "aborting", "error"].iter().any(|w| t.to_lowercase().starts_with(w)) {
            out.push(FileInWay { path: t.to_string(), kind: "blocking".into() });
        } else if on && !t.is_empty() {
            on = false;
        }
    }
    out
}

fn changed_files(g: &G, folder: &Path) -> Vec<FileInWay> {
    let r = g.run(folder, &["status", "--porcelain=v1", "-z", "--untracked-files=all", "--ignore-submodules=none"], 180);
    if r.ok() { parse_status(&r.out) } else { Vec::new() }
}

fn pause_info(g: &G, folder: &Path, code: &str, target: Option<&str>, err: Option<&str>) -> PauseInfo {
    let mut info = PauseInfo { code: code.into(), ..Default::default() };
    match code {
        "dirty" | "changed" => {
            let all = changed_files(g, folder);
            info.more_files = all.len().saturating_sub(MAX_FILES);
            info.files = all.into_iter().take(MAX_FILES).collect();
        }
        "branch" => {
            let cur = g.run(folder, &["symbolic-ref", "--quiet", "--short", "HEAD"], 30);
            info.on_branch = Some(if cur.ok() { cur.out } else { "(detached)".into() });
        }
        "commits" => {
            if let Some(t) = target {
                let range = format!("{t}..HEAD");
                let log = g.run(folder, &["log", "--format=%h %s", "-n", "20", &range], 60);
                if log.ok() && !log.out.is_empty() {
                    info.commits = log.out.lines().map(String::from).collect();
                }
            }
        }
        "declined" => info.files = blocking_files(err.unwrap_or("")),
        _ => {}
    }
    info
}

fn safety_code(reason: &str) -> &'static str {
    let r = reason.to_lowercase();
    if r.contains("different branch") {
        "branch"
    } else if r.contains("operation is in progress") {
        "operation"
    } else if r.contains("assume-unchanged") {
        "flags"
    } else if r.contains("local edits") {
        "dirty"
    } else if r.contains("not the root") {
        "root"
    } else {
        "other"
    }
}

/// A reason to leave the project alone, or None when it's safe to update.
fn local_safety(g: &G, folder: &Path, branch: &str, target: Option<&str>) -> Result<Option<String>, String> {
    let top = g.must(folder, &["rev-parse", "--show-toplevel"], 30)?;
    if !same_path(&top, folder) {
        return Ok(Some("Folder is not the root of its own repository.".into()));
    }
    let cur = g.run(folder, &["symbolic-ref", "--quiet", "--short", "HEAD"], 30);
    if !cur.ok() || cur.out != branch {
        return Ok(Some(format!("On a different branch (or detached HEAD); expected {branch}.")));
    }
    let git_dir = g.must(folder, &["rev-parse", "--absolute-git-dir"], 30)?;
    for m in MARKERS {
        if Path::new(&git_dir).join(m).exists() {
            return Ok(Some("A Git operation is in progress.".into()));
        }
    }
    let flags = g.must(folder, &["ls-files", "-v"], 120)?;
    if flags.lines().any(|l| {
        let b = l.as_bytes();
        b.len() > 1 && b[1] == b' ' && (b[0].is_ascii_lowercase() || b[0] == b'S')
    }) {
        return Ok(Some("Some files are marked assume-unchanged or skip-worktree.".into()));
    }
    let dirty = g.must(folder, &["status", "--porcelain=v1", "--untracked-files=all", "--ignore-submodules=none"], 180)?;
    if !dirty.is_empty() && !target.is_some_and(|t| matches_target(g, folder, t)) {
        return Ok(Some("You have local edits or untracked files.".into()));
    }
    Ok(None)
}

/// True when every changed file here is already exactly GitHub's version (files you
/// pulled one at a time), so fast-forwarding changes nothing you made.
fn matches_target(g: &G, folder: &Path, target: &str) -> bool {
    let r = g.run(folder, &["status", "--porcelain=v1", "-z", "--untracked-files=all"], 120);
    if !r.ok() {
        return false;
    }
    let files = parse_status(&r.out);
    if files.is_empty() || files.iter().any(|f| f.kind == "new" || f.kind == "conflict") {
        return false;
    }
    let mut args = vec!["diff", "--quiet", target, "--"];
    args.extend(files.iter().map(|f| f.path.as_str()));
    let mut cached = vec!["diff", "--cached", "--quiet", target, "--"];
    cached.extend(files.iter().map(|f| f.path.as_str()));
    g.run(folder, &args, 120).code == 0 && g.run(folder, &cached, 120).code == 0
}

fn already_at_remote(g: &G, r: &Repo, folder: &Path) -> bool {
    let Some(oid) = r.remote_oid.as_deref().filter(|o| oid_ok(o)) else { return false };
    let local = g.run(folder, &["rev-parse", "--show-toplevel", "HEAD", "--symbolic-full-name", "HEAD"], 30);
    if !local.ok() {
        return false;
    }
    let parts: Vec<&str> = local.out.lines().collect();
    if parts.len() != 3 || parts[1] != oid || parts[2] != format!("refs/heads/{}", r.branch) || !same_path(parts[0], folder) {
        return false;
    }
    let origin = g.run(folder, &["remote", "get-url", "origin"], 30);
    origin.ok() && same_url(&origin.out, &r.url)
}

fn sync_one(g: &G, r: &Repo, folder: &Path, staging: &Path) -> Outcome {
    let out = |state: &str, detail: String, info: Option<PauseInfo>| Outcome {
        name: r.name.clone(),
        branch: r.branch.clone(),
        state: state.into(),
        detail,
        info,
    };
    let paused = |detail: String, code: &str, target: Option<&str>, err: Option<&str>| {
        let info = pause_info(g, folder, code, target, err);
        out("Paused", detail, Some(info))
    };
    let go = || -> Result<Outcome, String> {
        if !name_ok(&r.name) || !branch_ok(&r.branch) {
            return Err("Unusual repository or branch name; skipped for safety.".into());
        }
        if !folder.exists() {
            std::fs::create_dir_all(staging).map_err(|e| e.to_string())?;
            let stage = staging.join(format!("{}-{:08x}", r.name, rand32()));
            let stage_s = stage.to_string_lossy().into_owned();
            let res = g.must(staging, &["clone", "--quiet", "--depth", "1", "--single-branch", "--branch", &r.branch, "--", &r.url, &stage_s], 900);
            let res = res.and_then(|_| {
                if folder.exists() {
                    return Err("The folder appeared while downloading; left untouched.".to_string());
                }
                std::fs::rename(&stage, folder).map_err(|e| e.to_string())
            });
            let _ = std::fs::remove_dir_all(&stage);
            res?;
            return Ok(out("Cloned", format!("Downloaded {}.", r.branch), None));
        }
        if std::fs::symlink_metadata(folder).map(|m| m.file_type().is_symlink()).unwrap_or(false) {
            return Err("The folder is a link; left untouched.".into());
        }
        if already_at_remote(g, r, folder) {
            return Ok(out("Skipped", "Already matches GitHub.".into(), None));
        }
        let origin = g.must(folder, &["remote", "get-url", "origin"], 30)?;
        if !same_url(&origin, &r.url) {
            return Err("This folder's origin is a different repository; left untouched.".into());
        }
        let refspec = format!("refs/heads/{0}:refs/remotes/origin/{0}", r.branch);
        if let Some(reason) = local_safety(g, folder, &r.branch, None)? {
            let code = safety_code(&reason);
            // Edits that are just files already pulled from GitHub one at a time are fine.
            let only_pulled = code == "dirty"
                && g.run(folder, &["fetch", "--quiet", "--no-tags", "origin", &refspec], 300).ok()
                && g.run(folder, &["rev-parse", &format!("refs/remotes/origin/{}", r.branch)], 30).out.len() == 40
                && matches_target(g, folder, &format!("refs/remotes/origin/{}", r.branch));
            if !only_pulled {
                return Ok(paused(reason, code, None, None));
            }
        }
        g.must(folder, &["fetch", "--quiet", "--no-tags", "origin", &refspec], 300)?;
        let target = g.must(folder, &["rev-parse", &format!("refs/remotes/origin/{}", r.branch)], 30)?;
        let head = g.must(folder, &["rev-parse", "HEAD"], 30)?;
        if head == target {
            return Ok(out("Current", "Already up to date.".into(), None));
        }
        let anc = g.run(folder, &["merge-base", "--is-ancestor", &head, &target], 60);
        if anc.code == 1 {
            return Ok(paused("You have local commits that GitHub does not (or history diverged).".into(), "commits", Some(&target), None));
        }
        if anc.code != 0 {
            let l = anc.line();
            return Err(if l.is_empty() { "Could not compare with GitHub.".into() } else { l });
        }
        let again = local_safety(g, folder, &r.branch, Some(&target))?;
        let head2 = g.must(folder, &["rev-parse", "HEAD"], 30)?;
        if again.is_some() || head2 != head {
            return Ok(paused("The project changed while checking; left untouched.".into(), "changed", None, None));
        }
        let merged = g.run(folder, &["-c", "merge.autoStash=false", "merge", "--ff-only", "--no-autostash", "--no-overwrite-ignore", &target], 300);
        if merged.ok() {
            return Ok(out("Updated", format!("Updated {}.", r.branch), None));
        }
        let text = if merged.err.is_empty() { merged.out.clone() } else { merged.err.clone() };
        let bf = blocking_files(&text);
        let detail = if bf.is_empty() {
            format!("Git declined the update to protect your files: {}", merged.line())
        } else {
            "These files are not in Git here, but GitHub now has files with the same names. Move them out to update.".into()
        };
        Ok(paused(detail, "declined", None, Some(&text)))
    };
    go().unwrap_or_else(|e| out("Error", e, None))
}

fn rand32() -> u32 {
    use std::time::{SystemTime, UNIX_EPOCH};
    let n = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.subsec_nanos()).unwrap_or(0);
    n ^ std::process::id().rotate_left(16)
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct GhRepo {
    name: String,
    name_with_owner: String,
    is_archived: bool,
    url: String,
    default_branch_ref: Option<GhRef>,
}
#[derive(Deserialize)]
struct GhRef {
    name: String,
}

pub fn list_repos(owner: &str, active: &Active) -> Result<Vec<Repo>, String> {
    let r = gh(&["repo", "list", owner, "--limit", "10000", "--json", "name,nameWithOwner,isArchived,defaultBranchRef,url"], 120, Some(active));
    if !r.ok() {
        return Err(if r.line().is_empty() { "Could not list repositories.".into() } else { r.line() });
    }
    let all: Vec<GhRepo> = serde_json::from_str(&r.out).map_err(|e| e.to_string())?;
    let mut list: Vec<Repo> = all
        .into_iter()
        .filter(|x| !x.is_archived)
        .filter_map(|x| {
            let b = x.default_branch_ref?.name;
            if b.is_empty() {
                return None;
            }
            Some(Repo {
                name: x.name,
                full_name: x.name_with_owner,
                url: format!("{}.git", x.url.trim_end_matches(".git")),
                branch: b,
                remote_oid: None,
            })
        })
        .collect();
    list.sort_by_key(|a| a.name.to_lowercase());
    if list.is_empty() {
        return Err(format!("GitHub returned no repositories for {owner}."));
    }
    Ok(list)
}

/// One request per 100 repositories returns every branch head.
fn branch_heads(list: &[Repo], active: &Active) -> Result<HashMap<String, String>, String> {
    let mut heads = HashMap::new();
    for chunk in list.chunks(100) {
        let batch: Vec<&Repo> = chunk
            .iter()
            .filter(|x| {
                let mut it = x.full_name.split('/');
                matches!((it.next(), it.next(), it.next()), (Some(o), Some(n), None) if owner_ok(o) && name_ok(n)) && branch_ok(&x.branch)
            })
            .collect();
        if batch.is_empty() {
            continue;
        }
        let fields: Vec<String> = batch
            .iter()
            .enumerate()
            .map(|(n, x)| {
                let owner = x.full_name.split('/').next().unwrap_or("");
                format!(
                    "r{n}:repository(owner:{},name:{}){{ref(qualifiedName:{}){{target{{oid}}}}}}",
                    serde_json::to_string(owner).unwrap(),
                    serde_json::to_string(&x.name).unwrap(),
                    serde_json::to_string(&format!("refs/heads/{}", x.branch)).unwrap()
                )
            })
            .collect();
        let q = format!("query=query{{{}}}", fields.join(" "));
        let r = gh(&["api", "graphql", "-f", &q], 120, Some(active));
        if !r.ok() {
            return Err(if r.line().is_empty() { "GitHub did not answer.".into() } else { r.line() });
        }
        let v: serde_json::Value = serde_json::from_str(&r.out).map_err(|e| e.to_string())?;
        if v.get("errors").is_some() {
            return Err("GitHub could not return every branch.".into());
        }
        for (n, x) in batch.iter().enumerate() {
            if let Some(oid) = v.pointer(&format!("/data/r{n}/ref/target/oid")).and_then(|o| o.as_str()) {
                if oid_ok(oid) {
                    heads.insert(x.full_name.clone(), oid.to_string());
                }
            }
        }
    }
    Ok(heads)
}

pub struct Job {
    pub cancel: AtomicBool,
    pub active: Active,
}

fn hooks_dir() -> PathBuf {
    let d = std::env::temp_dir().join("quill-empty-hooks");
    let _ = std::fs::create_dir_all(&d);
    d
}

fn cache_file() -> PathBuf {
    super::data_dir().join("sync-repos.json")
}

/// Runs the whole update, reporting through `emit`.
pub fn run(cfg: &Config, user: Option<String>, job: Arc<Job>, emit: impl Fn(Event) + Send + Sync + 'static) {
    let emit = Arc::new(emit);
    let started = std::time::Instant::now();
    let fail = |e: &dyn Fn(Event), msg: String| e(Event::Done { summary: String::new(), warning: None, cancelled: false, error: Some(msg) });
    let root = PathBuf::from(&cfg.root);
    if !root.is_dir() {
        return fail(&*emit, "Projects folder not found. Set it in Settings → Projects.".into());
    }
    let owner = if cfg.owner.trim().is_empty() { user.unwrap_or_default() } else { cfg.owner.trim().to_string() };
    if !owner_ok(&owner) {
        return fail(&*emit, "Sign in to GitHub first (Projects → your account → Sign in).".into());
    }

    emit(Event::Phase { text: format!("Finding {owner}'s repositories") });
    let mut warning = None;
    let mut list = match list_repos(&owner, &job.active) {
        Ok(l) => {
            let _ = std::fs::write(cache_file(), serde_json::to_vec(&serde_json::json!({ "owner": owner, "list": l })).unwrap_or_default());
            l
        }
        Err(e) => {
            if job.cancel.load(Ordering::Relaxed) {
                return emit(Event::Done { summary: "Update cancelled.".into(), warning: None, cancelled: true, error: None });
            }
            let cached: Option<Vec<Repo>> = std::fs::read(cache_file())
                .ok()
                .and_then(|b| serde_json::from_slice::<serde_json::Value>(&b).ok())
                .filter(|v| v["owner"].as_str() == Some(owner.as_str()))
                .and_then(|v| serde_json::from_value(v["list"].clone()).ok());
            match cached {
                Some(l) if !l.is_empty() => {
                    warning = Some(format!("Couldn't refresh the repository list, so the last known list was used. {e}"));
                    l
                }
                _ => return fail(&*emit, format!("Couldn't get your repository list from GitHub. {e}")),
            }
        }
    };
    let skip: HashSet<String> = cfg.excluded.iter().map(|s| s.to_lowercase()).collect();
    list.retain(|x| !skip.contains(&x.name.to_lowercase()));
    let total = list.len();

    emit(Event::Phase { text: "Asking GitHub what changed".into() });
    if let Ok(heads) = branch_heads(&list, &job.active) {
        for x in &mut list {
            x.remote_oid = heads.get(&x.full_name).cloned();
        }
    }

    emit(Event::Phase { text: "Updating your projects".into() });
    emit(Event::Progress { done: 0, total });
    let staging = root.join(".streamline-staging");
    let queue = Arc::new(Mutex::new(list));
    let seen = Arc::new(Mutex::new(HashSet::<String>::new()));
    let counts = Arc::new(Mutex::new((0usize, [0usize; 5]))); // done, [updated, cloned, current, paused, errors]
    let hooks = hooks_dir();
    let workers = cfg.parallel.clamp(1, 16).min(total.max(1));
    std::thread::scope(|s| {
        for _ in 0..workers {
            let (queue, seen, counts, job, emit, root, staging, hooks) =
                (queue.clone(), seen.clone(), counts.clone(), job.clone(), emit.clone(), root.clone(), staging.clone(), hooks.clone());
            s.spawn(move || {
                let g = G { hooks, active: &job.active };
                loop {
                    if job.cancel.load(Ordering::Relaxed) {
                        break;
                    }
                    let Some(r) = queue.lock().unwrap().pop() else { break };
                    let dup = !seen.lock().unwrap().insert(r.name.to_lowercase());
                    let res = if dup {
                        Outcome {
                            name: r.name.clone(),
                            branch: r.branch.clone(),
                            state: "Error".into(),
                            detail: "Another repository uses the same folder name.".into(),
                            info: None,
                        }
                    } else {
                        sync_one(&g, &r, &root.join(&r.name), &staging)
                    };
                    if job.cancel.load(Ordering::Relaxed) {
                        break;
                    }
                    let done = {
                        let mut c = counts.lock().unwrap();
                        c.0 += 1;
                        let k = match res.state.as_str() {
                            "Updated" => 0,
                            "Cloned" => 1,
                            "Paused" => 3,
                            "Error" => 4,
                            _ => 2,
                        };
                        c.1[k] += 1;
                        c.0
                    };
                    emit(Event::Result { result: res });
                    emit(Event::Progress { done, total });
                }
            });
        }
    });
    let _ = std::fs::remove_dir(&staging); // only if empty
    let (done, c) = *counts.lock().unwrap();
    if job.cancel.load(Ordering::Relaxed) {
        return emit(Event::Done { summary: format!("Update cancelled after {done} of {total} projects."), warning, cancelled: true, error: None });
    }
    let mut bits = Vec::new();
    if c[0] > 0 {
        bits.push(format!("{} updated", c[0]));
    }
    if c[1] > 0 {
        bits.push(format!("{} downloaded", c[1]));
    }
    bits.push(format!("{} up to date", c[2]));
    if c[3] > 0 {
        bits.push(format!("{} paused to protect your work", c[3]));
    }
    if c[4] > 0 {
        bits.push(format!("{} {}", c[4], if c[4] == 1 { "error" } else { "errors" }));
    }
    let secs = (started.elapsed().as_secs_f64() * 10.0).round() / 10.0;
    emit(Event::Done { summary: format!("Checked {done} projects in {secs}s: {}.", bits.join(", ")), warning, cancelled: false, error: None });
}

/// Check one project again (after moving files out of the way), or pull one project.
pub fn retry_one(cfg: &Config, name: &str) -> Result<Outcome, String> {
    let root = PathBuf::from(&cfg.root);
    let cached: Vec<Repo> = std::fs::read(cache_file())
        .ok()
        .and_then(|b| serde_json::from_slice::<serde_json::Value>(&b).ok())
        .and_then(|v| serde_json::from_value(v["list"].clone()).ok())
        .unwrap_or_default();
    let r = match cached.into_iter().find(|r| r.name.eq_ignore_ascii_case(name)) {
        Some(r) => r,
        None => repo_from_folder(&root.join(name)).ok_or("Run Update Local GitHub once so Quill knows this repository.")?,
    };
    let active = Active::default();
    let g = G { hooks: hooks_dir(), active: &active };
    Ok(sync_one(&g, &r, &root.join(&r.name), &root.join(".streamline-staging")))
}

/// A repository description from a local clone (origin + current branch).
fn repo_from_folder(dir: &Path) -> Option<Repo> {
    let q = super::scan::quick_info(dir)?;
    let slug = super::scan::slug_from_url(&q.0)?;
    Some(Repo { name: dir.file_name()?.to_string_lossy().into_owned(), full_name: slug, url: q.0, branch: q.1, remote_oid: None })
}

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Incoming {
    pub branch: String,
    pub ahead: usize,
    pub behind: usize,
    /// what GitHub changed since your copy: path and A (added) / M (changed) / D (deleted)
    pub files: Vec<(String, String)>,
    pub commits: Vec<String>,
    /// files you've changed here (these can't be pulled on their own)
    pub local: Vec<String>,
}

fn branch_and_target(g: &G, dir: &Path) -> Result<(String, String), String> {
    let b = g.run(dir, &["symbolic-ref", "--quiet", "--short", "HEAD"], 30);
    if !b.ok() || !branch_ok(&b.out) {
        return Err("This project isn't on a branch right now.".into());
    }
    let branch = b.out;
    let refspec = format!("refs/heads/{0}:refs/remotes/origin/{0}", branch);
    g.must(dir, &["fetch", "--quiet", "--no-tags", "origin", &refspec], 300)?;
    Ok((branch.clone(), format!("refs/remotes/origin/{branch}")))
}

/// Ask GitHub about one project only: what's new there and which files changed. Changes nothing here.
pub fn incoming(dir: &Path) -> Result<Incoming, String> {
    let active = Active::default();
    let g = G { hooks: hooks_dir(), active: &active };
    let (branch, target) = branch_and_target(&g, dir)?;
    let counts = g.must(dir, &["rev-list", "--left-right", "--count", &format!("HEAD...{target}")], 60)?;
    let mut it = counts.split_whitespace().map(|n| n.parse().unwrap_or(0));
    let (ahead, behind) = (it.next().unwrap_or(0), it.next().unwrap_or(0));
    let mut files = Vec::new();
    if behind > 0 {
        let d = g.must(dir, &["diff", "--name-status", "--no-renames", "-z", &format!("HEAD...{target}")], 120)?;
        let parts: Vec<&str> = d.split('\0').filter(|x| !x.is_empty()).collect();
        for pair in parts.chunks(2) {
            if let [st, path] = pair {
                files.push((path.to_string(), st.chars().next().unwrap_or('M').to_string()));
            }
        }
    }
    let commits = if behind > 0 {
        g.must(dir, &["log", "--format=%h %s", "-n", "30", &format!("HEAD..{target}")], 60)?.lines().map(String::from).collect()
    } else {
        Vec::new()
    };
    let local = changed_files(&g, dir).into_iter().map(|f| f.path).collect();
    Ok(Incoming { branch, ahead, behind, files, commits, local })
}

/// Bring one file over from GitHub. Refuses if you've changed that file here.
pub fn get_file(dir: &Path, rel: &str) -> Result<(), String> {
    if rel.split(['/', '\\']).any(|p| p == ".." || p.eq_ignore_ascii_case(".git")) || Path::new(rel).is_absolute() || rel.starts_with('-') {
        return Err("That path isn't inside the project.".into());
    }
    let active = Active::default();
    let g = G { hooks: hooks_dir(), active: &active };
    let (_, target) = branch_and_target(&g, dir)?;
    let mine = g.run(dir, &["status", "--porcelain=v1", "--untracked-files=all", "--", rel], 60);
    if !mine.out.trim().is_empty() {
        return Err(format!("You've changed {rel} here, so it wasn't replaced. Move your copy out first."));
    }
    let exists_there = g.run(dir, &["cat-file", "-e", &format!("{target}:{rel}")], 30).ok();
    if exists_there {
        g.must(dir, &["checkout", &target, "--", rel], 120)?;
    } else {
        // GitHub deleted it: remove it here too (only if it's tracked, so nothing of yours is lost).
        g.must(dir, &["rm", "-q", "--", rel], 60)?;
    }
    Ok(())
}

/// Paused-file actions: move out of the way, recycle, or (for edited files) go back to the GitHub version.
pub fn fix_file(cfg: &Config, project: &str, rel: &str, action: &str) -> Result<(), String> {
    if rel.split(['/', '\\']).any(|p| p == "..") || Path::new(rel).is_absolute() {
        return Err("That path isn't inside the project.".into());
    }
    let root = PathBuf::from(&cfg.root);
    let dir = root.join(project);
    let file = dir.join(rel);
    match action {
        "move" => {
            let dest = root.join("_Set aside").join(project).join(rel);
            if let Some(p) = dest.parent() {
                std::fs::create_dir_all(p).map_err(|e| e.to_string())?;
            }
            let mut d = dest.clone();
            let mut n = 2;
            while d.exists() {
                d = dest.with_file_name(format!("{} ({n})", dest.file_name().unwrap_or_default().to_string_lossy()));
                n += 1;
            }
            std::fs::rename(&file, &d).map_err(|e| e.to_string())
        }
        "delete" => trash::delete(&file).map_err(|e| e.to_string()),
        "restore" => {
            let r = git(&dir, &["checkout", "--", rel], 60, None);
            if r.ok() { Ok(()) } else { Err(r.line()) }
        }
        _ => Err("Unknown action.".into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_status_and_blockers() {
        let f = parse_status(" M src/a.js\0?? notes.txt\0R  new.js\0old.js\0");
        assert_eq!(f.len(), 3);
        assert_eq!(f[0].kind, "edited");
        assert_eq!(f[1].kind, "new");
        assert_eq!(f[2].kind, "renamed");
        let b = blocking_files("error: The following untracked working tree files would be overwritten by merge:\n\tdocs/a.md\n\tb.txt\nPlease move or remove them before you merge.\nAborting");
        assert_eq!(b.iter().map(|x| x.path.as_str()).collect::<Vec<_>>(), ["docs/a.md", "b.txt"]);
        assert!(same_url("https://github.com/A/b.git", "https://github.com/a/B/"));
    }

    #[test]
    fn updates_only_clean_projects() {
        // A real repository pair: "remote" and a clone. Update fast-forwards a clean clone,
        // and pauses (touching nothing) when the clone has an edit.
        let base = std::env::temp_dir().join(format!("quill-sync-{}", rand32()));
        let remote = base.join("remote");
        let root = base.join("projects");
        std::fs::create_dir_all(&remote).unwrap();
        std::fs::create_dir_all(&root).unwrap();
        let sh = |cwd: &Path, args: &[&str]| assert!(git(cwd, args, 60, None).ok(), "git {args:?}");
        sh(&remote, &["init", "-q", "-b", "main"]);
        sh(&remote, &["config", "user.email", "t@t"]);
        sh(&remote, &["config", "user.name", "t"]);
        std::fs::write(remote.join("a.txt"), "one").unwrap();
        sh(&remote, &["add", "."]);
        sh(&remote, &["commit", "-qm", "one"]);
        let url = remote.to_string_lossy().to_string();
        let r = Repo { name: "demo".into(), full_name: "me/demo".into(), url: url.clone(), branch: "main".into(), remote_oid: None };
        let active = Active::default();
        let g = G { hooks: hooks_dir(), active: &active };
        let staging = root.join(".streamline-staging");
        // 1. not there yet → cloned
        assert_eq!(sync_one(&g, &r, &root.join("demo"), &staging).state, "Cloned");
        // 2. new commit upstream → updated
        std::fs::write(remote.join("a.txt"), "two").unwrap();
        sh(&remote, &["commit", "-qam", "two"]);
        let up = sync_one(&g, &r, &root.join("demo"), &staging);
        assert_eq!(up.state, "Updated", "{}", up.detail);
        assert_eq!(std::fs::read_to_string(root.join("demo/a.txt")).unwrap(), "two");
        // 3. local edit + upstream change → paused, edit kept
        std::fs::write(root.join("demo/a.txt"), "mine").unwrap();
        std::fs::write(remote.join("a.txt"), "three").unwrap();
        sh(&remote, &["commit", "-qam", "three"]);
        let res = sync_one(&g, &r, &root.join("demo"), &staging);
        assert_eq!(res.state, "Paused");
        assert_eq!(res.info.unwrap().files[0].path, "a.txt");
        assert_eq!(std::fs::read_to_string(root.join("demo/a.txt")).unwrap(), "mine");
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn pull_one_file_then_the_rest() {
        let base = std::env::temp_dir().join(format!("quill-file-{}", rand32()));
        let remote = base.join("remote");
        let root = base.join("projects");
        std::fs::create_dir_all(&remote).unwrap();
        std::fs::create_dir_all(&root).unwrap();
        let sh = |cwd: &Path, args: &[&str]| assert!(git(cwd, args, 60, None).ok(), "git {args:?}");
        sh(&remote, &["init", "-q", "-b", "main"]);
        sh(&remote, &["config", "user.email", "t@t"]);
        sh(&remote, &["config", "user.name", "t"]);
        std::fs::write(remote.join("a.txt"), "a1").unwrap();
        std::fs::write(remote.join("b.txt"), "b1").unwrap();
        sh(&remote, &["add", "."]);
        sh(&remote, &["commit", "-qm", "one"]);
        let r = Repo { name: "demo".into(), full_name: "me/demo".into(), url: remote.to_string_lossy().into(), branch: "main".into(), remote_oid: None };
        let active = Active::default();
        let g = G { hooks: hooks_dir(), active: &active };
        let dir = root.join("demo");
        assert_eq!(sync_one(&g, &r, &dir, &root.join(".s")).state, "Cloned");
        std::fs::write(remote.join("a.txt"), "a2").unwrap();
        std::fs::write(remote.join("b.txt"), "b2").unwrap();
        std::fs::write(remote.join("c.txt"), "c2").unwrap();
        sh(&remote, &["add", "."]);
        sh(&remote, &["commit", "-qm", "two"]);
        let inc = incoming(&dir).unwrap();
        assert_eq!(inc.behind, 1);
        assert_eq!(inc.files.len(), 3);
        // just one file
        get_file(&dir, "a.txt").unwrap();
        get_file(&dir, "c.txt").unwrap();
        assert_eq!(std::fs::read_to_string(dir.join("a.txt")).unwrap(), "a2");
        assert_eq!(std::fs::read_to_string(dir.join("b.txt")).unwrap(), "b1");
        // an edited file is never replaced
        std::fs::write(dir.join("b.txt"), "mine").unwrap();
        assert!(get_file(&dir, "b.txt").is_err());
        std::fs::write(dir.join("b.txt"), "b1").unwrap();
        // then the full pull still works
        let up = sync_one(&g, &r, &dir, &root.join(".s"));
        assert_eq!(up.state, "Updated", "{}", up.detail);
        assert_eq!(std::fs::read_to_string(dir.join("b.txt")).unwrap(), "b2");
        assert!(get_file(&dir, "../x").is_err());
        let _ = std::fs::remove_dir_all(&base);
    }
}
