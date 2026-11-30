//! File operations: copy/move with progress and conflict handling, Recycle
//! Bin delete and restore, rename (single and bulk), new items, folder size.

use crate::listing::read_dir_raw;
use crate::model::A_LINK;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

#[derive(Default)]
pub struct Ops {
    cancels: Mutex<HashMap<u32, Arc<AtomicBool>>>,
}

impl Ops {
    pub fn register(&self, id: u32) -> Arc<AtomicBool> {
        let flag = Arc::new(AtomicBool::new(false));
        self.cancels.lock().unwrap().insert(id, flag.clone());
        flag
    }
    pub fn finish(&self, id: u32) {
        self.cancels.lock().unwrap().remove(&id);
    }
    pub fn cancel(&self, id: u32) {
        if let Some(f) = self.cancels.lock().unwrap().get(&id) {
            f.store(true, Ordering::Relaxed);
        }
    }
}

#[derive(Debug, Clone, Copy, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Mode {
    Copy,
    Move,
}

#[derive(Debug, Clone, Copy, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum Policy {
    Replace,
    Skip,
    KeepBoth,
}

#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct Conflict {
    pub name: String,
    pub src: String,
    pub dest: String,
    pub src_dir: bool,
    pub dest_dir: bool,
    pub src_size: u64,
    pub dest_size: u64,
    pub src_modified: i64,
    pub dest_modified: i64,
}

#[derive(Serialize, Clone, Default)]
#[serde(rename_all = "camelCase")]
pub struct Progress {
    pub phase: &'static str,
    pub done_bytes: u64,
    pub total_bytes: u64,
    pub done_items: u64,
    pub total_items: u64,
    pub current: String,
}

#[derive(Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct TransferResult {
    /// (source, destination) for every top-level item that was transferred
    pub done: Vec<(String, String)>,
    pub skipped: Vec<String>,
    pub errors: Vec<String>,
    pub cancelled: bool,
}

fn mtime(md: &fs::Metadata) -> i64 {
    md.modified()
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

fn file_name(p: &Path) -> String {
    p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| p.to_string_lossy().into_owned())
}

fn same_path(a: &Path, b: &Path) -> bool {
    if cfg!(windows) {
        a.to_string_lossy().trim_end_matches(['\\', '/']).eq_ignore_ascii_case(b.to_string_lossy().trim_end_matches(['\\', '/']))
    } else {
        a == b
    }
}

fn is_inside(child: &Path, parent: &Path) -> bool {
    let c = child.to_string_lossy().to_lowercase();
    let p = parent.to_string_lossy().to_lowercase();
    let p = p.trim_end_matches(['\\', '/']);
    c == p || c.starts_with(&format!("{p}{}", std::path::MAIN_SEPARATOR))
}

/// "report.pdf" -> ("report", ".pdf"); folders keep the whole name.
fn split_name(name: &str, is_dir: bool) -> (&str, &str) {
    if is_dir {
        return (name, "");
    }
    match name.rfind('.') {
        Some(i) if i > 0 => (&name[..i], &name[i..]),
        _ => (name, ""),
    }
}

pub fn unique_path(dir: &Path, name: &str, is_dir: bool, copy_suffix: bool) -> PathBuf {
    let (stem, ext) = split_name(name, is_dir);
    let first = dir.join(name);
    if !copy_suffix && !first.exists() {
        return first;
    }
    for i in 1..10_000 {
        let candidate = match (copy_suffix, i) {
            (true, 1) => format!("{stem} - Copy{ext}"),
            (true, n) => format!("{stem} - Copy ({n}){ext}"),
            (false, 1) => continue,
            (false, n) => format!("{stem} ({n}){ext}"),
        };
        let p = dir.join(candidate);
        if !p.exists() {
            return p;
        }
    }
    first
}

pub fn conflicts(sources: &[String], dest: &str) -> Vec<Conflict> {
    let dest = Path::new(dest);
    let mut out = Vec::new();
    for s in sources {
        let src = Path::new(s);
        if src.parent().map(|p| same_path(p, dest)).unwrap_or(false) {
            continue; // pasting into the same folder makes a "- Copy"
        }
        let target = dest.join(file_name(src));
        if let (Ok(tm), Ok(sm)) = (fs::symlink_metadata(&target), fs::metadata(src)) {
            out.push(Conflict {
                name: file_name(src),
                src: s.clone(),
                dest: target.to_string_lossy().into_owned(),
                src_dir: sm.is_dir(),
                dest_dir: tm.is_dir(),
                src_size: sm.len(),
                dest_size: tm.len(),
                src_modified: mtime(&sm),
                dest_modified: mtime(&tm),
            });
        }
    }
    out
}

struct Ctx<'a> {
    cancel: &'a AtomicBool,
    progress: &'a dyn Fn(&Progress),
    state: Progress,
    last_emit: Instant,
}

impl Ctx<'_> {
    fn cancelled(&self) -> bool {
        self.cancel.load(Ordering::Relaxed)
    }
    fn emit(&mut self, force: bool) {
        if force || self.last_emit.elapsed() >= Duration::from_millis(60) {
            self.last_emit = Instant::now();
            (self.progress)(&self.state);
        }
    }
}

fn scan(path: &Path, bytes: &mut u64, items: &mut u64, cancel: &AtomicBool) {
    if cancel.load(Ordering::Relaxed) {
        return;
    }
    match fs::symlink_metadata(path) {
        Ok(md) if md.is_dir() => {
            *items += 1;
            if let Ok(rd) = fs::read_dir(path) {
                for e in rd.flatten() {
                    scan(&e.path(), bytes, items, cancel);
                }
            }
        }
        Ok(md) => {
            *items += 1;
            *bytes += md.len();
        }
        Err(_) => {}
    }
}

const BIG_FILE: u64 = 4 * 1024 * 1024;

fn copy_file(src: &Path, dst: &Path, ctx: &mut Ctx) -> std::io::Result<()> {
    let md = fs::metadata(src)?;
    ctx.state.current = file_name(src);
    if md.len() < BIG_FILE {
        fs::copy(src, dst)?;
        ctx.state.done_bytes += md.len();
    } else {
        let mut r = fs::File::open(src)?;
        let mut w = fs::File::create(dst)?;
        let mut buf = vec![0u8; 1024 * 1024];
        loop {
            if ctx.cancelled() {
                drop(w);
                let _ = fs::remove_file(dst);
                return Err(std::io::Error::new(std::io::ErrorKind::Interrupted, "cancelled"));
            }
            let n = r.read(&mut buf)?;
            if n == 0 {
                break;
            }
            w.write_all(&buf[..n])?;
            ctx.state.done_bytes += n as u64;
            ctx.emit(false);
        }
        if let Ok(t) = md.modified() {
            let _ = w.set_modified(t);
        }
        let _ = fs::set_permissions(dst, md.permissions());
    }
    ctx.state.done_items += 1;
    ctx.emit(false);
    Ok(())
}

/// Copy `src` to `dst`. When `dst` is an existing folder, merge into it.
fn copy_tree(src: &Path, dst: &Path, ctx: &mut Ctx) -> std::io::Result<()> {
    if ctx.cancelled() {
        return Err(std::io::Error::new(std::io::ErrorKind::Interrupted, "cancelled"));
    }
    let md = fs::symlink_metadata(src)?;
    if md.is_dir() {
        fs::create_dir_all(dst)?;
        ctx.state.done_items += 1;
        for e in fs::read_dir(src)?.flatten() {
            copy_tree(&e.path(), &dst.join(e.file_name()), ctx)?;
        }
        Ok(())
    } else {
        if dst.is_dir() {
            fs::remove_dir_all(dst)?;
        }
        copy_file(src, dst, ctx)
    }
}

fn remove_any(p: &Path) -> std::io::Result<()> {
    match fs::symlink_metadata(p) {
        Ok(md) if md.is_dir() => fs::remove_dir_all(p),
        Ok(_) => fs::remove_file(p),
        Err(e) => Err(e),
    }
}

pub fn transfer(
    sources: &[String],
    dest: &str,
    mode: Mode,
    policy: Policy,
    cancel: &AtomicBool,
    progress: &dyn Fn(&Progress),
) -> TransferResult {
    let dest_dir = PathBuf::from(dest);
    let mut result = TransferResult::default();
    let mut ctx = Ctx { cancel, progress, state: Progress { phase: "scan", ..Default::default() }, last_emit: Instant::now() };
    ctx.emit(true);

    // Work out targets first.
    struct Job {
        src: PathBuf,
        target: PathBuf,
        replace: bool,
    }
    let mut jobs = Vec::new();
    for s in sources {
        let src = PathBuf::from(s);
        let Ok(smd) = fs::symlink_metadata(&src) else {
            result.errors.push(format!("{} no longer exists.", file_name(&src)));
            continue;
        };
        let is_dir = smd.is_dir();
        if is_dir && is_inside(&dest_dir, &src) {
            result.errors.push(format!("Can't put \"{}\" inside itself.", file_name(&src)));
            continue;
        }
        let same_folder = src.parent().map(|p| same_path(p, &dest_dir)).unwrap_or(false);
        if same_folder && mode == Mode::Move {
            result.skipped.push(s.clone());
            continue;
        }
        let name = file_name(&src);
        let mut target = dest_dir.join(&name);
        let mut replace = false;
        if same_folder {
            target = unique_path(&dest_dir, &name, is_dir, true);
        } else if fs::symlink_metadata(&target).is_ok() {
            match policy {
                Policy::Skip => {
                    result.skipped.push(s.clone());
                    continue;
                }
                Policy::KeepBoth => target = unique_path(&dest_dir, &name, is_dir, false),
                Policy::Replace => replace = true,
            }
        }
        jobs.push(Job { src, target, replace });
    }

    // Fast path: moves on the same drive are just renames.
    let mut need_copy = Vec::new();
    for job in jobs {
        if mode == Mode::Move {
            let target_is_dir = job.target.is_dir();
            if job.replace && !(target_is_dir && job.src.is_dir()) {
                let _ = remove_any(&job.target);
            }
            if !job.target.exists() && fs::rename(&job.src, &job.target).is_ok() {
                result.done.push((job.src.to_string_lossy().into_owned(), job.target.to_string_lossy().into_owned()));
                continue;
            }
        }
        need_copy.push(job);
    }

    if !need_copy.is_empty() {
        for j in &need_copy {
            scan(&j.src, &mut ctx.state.total_bytes, &mut ctx.state.total_items, cancel);
        }
        ctx.state.phase = "copy";
        ctx.emit(true);
        for job in need_copy {
            if ctx.cancelled() {
                result.cancelled = true;
                break;
            }
            if job.replace && job.target.exists() && !(job.target.is_dir() && job.src.is_dir()) {
                if let Err(e) = remove_any(&job.target) {
                    result.errors.push(format!("{}: {e}", file_name(&job.target)));
                    continue;
                }
            }
            match copy_tree(&job.src, &job.target, &mut ctx) {
                Ok(()) => {
                    if mode == Mode::Move {
                        if let Err(e) = remove_any(&job.src) {
                            result.errors.push(format!("Copied but couldn't remove {}: {e}", file_name(&job.src)));
                        }
                    }
                    result.done.push((job.src.to_string_lossy().into_owned(), job.target.to_string_lossy().into_owned()));
                }
                Err(e) if e.kind() == std::io::ErrorKind::Interrupted => {
                    result.cancelled = true;
                    break;
                }
                Err(e) => result.errors.push(format!("{}: {}", file_name(&job.src), pretty_io(&e))),
            }
        }
    }
    ctx.state.phase = "done";
    ctx.emit(true);
    result
}

pub fn pretty_io(e: &std::io::Error) -> String {
    match e.kind() {
        std::io::ErrorKind::PermissionDenied => "Access denied".into(),
        std::io::ErrorKind::NotFound => "Not found".into(),
        std::io::ErrorKind::AlreadyExists => "Already exists".into(),
        _ => {
            let s = e.to_string();
            s.split(" (os error").next().unwrap_or(&s).to_string()
        }
    }
}

pub fn delete(paths: &[String], permanent: bool) -> Result<(), String> {
    if permanent {
        let mut errs = Vec::new();
        for p in paths {
            if let Err(e) = remove_any(Path::new(p)) {
                errs.push(format!("{}: {}", file_name(Path::new(p)), pretty_io(&e)));
            }
        }
        return if errs.is_empty() { Ok(()) } else { Err(errs.join("\n")) };
    }
    trash::delete_all(paths).map_err(|e| e.to_string())
}

/// Undo for "delete to Recycle Bin": put the most recent copies back.
pub fn restore(paths: &[String]) -> Result<usize, String> {
    #[cfg(any(windows, all(unix, not(target_os = "macos"), not(target_os = "ios"), not(target_os = "android"))))]
    {
        let items = trash::os_limited::list().map_err(|e| e.to_string())?;
        let mut chosen: HashMap<String, trash::TrashItem> = HashMap::new();
        for item in items {
            let original = item.original_path().to_string_lossy().into_owned();
            let key = if cfg!(windows) { original.to_lowercase() } else { original.clone() };
            if paths.iter().any(|p| if cfg!(windows) { p.to_lowercase() == key } else { *p == key }) {
                let newer = chosen.get(&key).map(|c| item.time_deleted > c.time_deleted).unwrap_or(true);
                if newer {
                    chosen.insert(key, item);
                }
            }
        }
        let n = chosen.len();
        if n > 0 {
            trash::os_limited::restore_all(chosen.into_values()).map_err(|e| e.to_string())?;
        }
        Ok(n)
    }
    #[cfg(not(any(windows, all(unix, not(target_os = "macos"), not(target_os = "ios"), not(target_os = "android")))))]
    {
        let _ = paths;
        Err("Restoring isn't supported on this system.".into())
    }
}

pub fn validate_name(name: &str) -> Result<(), String> {
    let t = name.trim();
    if t.is_empty() {
        return Err("A name can't be empty.".into());
    }
    if t == "." || t == ".." {
        return Err("That name is reserved.".into());
    }
    if cfg!(windows) {
        if let Some(c) = name.chars().find(|c| r#"\/:*?"<>|"#.contains(*c) || (*c as u32) < 32) {
            return Err(format!("Names can't contain {c}"));
        }
        if name.ends_with('.') || name.ends_with(' ') {
            return Err("Names can't end with a dot or a space.".into());
        }
        let stem = t.split('.').next().unwrap_or("").to_ascii_uppercase();
        const RESERVED: [&str; 22] = [
            "CON", "PRN", "AUX", "NUL", "COM1", "COM2", "COM3", "COM4", "COM5", "COM6", "COM7", "COM8", "COM9", "LPT1",
            "LPT2", "LPT3", "LPT4", "LPT5", "LPT6", "LPT7", "LPT8", "LPT9",
        ];
        if RESERVED.contains(&stem.as_str()) {
            return Err(format!("{stem} is a reserved name on Windows."));
        }
    } else if name.contains('/') {
        return Err("Names can't contain /".into());
    }
    Ok(())
}

pub fn rename(path: &str, new_name: &str) -> Result<String, String> {
    validate_name(new_name)?;
    let src = Path::new(path);
    let parent = src.parent().ok_or("Can't rename this item.")?;
    let target = parent.join(new_name);
    let case_only = file_name(src).eq_ignore_ascii_case(new_name);
    if target.exists() && !case_only {
        return Err(format!("\"{new_name}\" already exists here."));
    }
    fs::rename(src, &target).map_err(|e| pretty_io(&e))?;
    Ok(target.to_string_lossy().into_owned())
}

#[derive(Serialize)]
pub struct BulkResult {
    pub done: Vec<(String, String)>,
    pub errors: Vec<String>,
}

/// Rename many items at once. Goes through temporary names so swaps like
/// a→b, b→a work.
pub fn bulk_rename(pairs: &[(String, String)]) -> BulkResult {
    let mut res = BulkResult { done: Vec::new(), errors: Vec::new() };
    let mut staged = Vec::new();
    for (i, (path, new_name)) in pairs.iter().enumerate() {
        let src = Path::new(path);
        if file_name(src) == *new_name {
            continue;
        }
        if let Err(e) = validate_name(new_name) {
            res.errors.push(format!("{new_name}: {e}"));
            continue;
        }
        let parent = src.parent().unwrap_or(Path::new(""));
        let tmp = parent.join(format!(".quill-rename-{}-{i}", std::process::id()));
        match fs::rename(src, &tmp) {
            Ok(()) => staged.push((path.clone(), tmp, parent.join(new_name))),
            Err(e) => res.errors.push(format!("{}: {}", file_name(src), pretty_io(&e))),
        }
    }
    for (orig, tmp, target) in staged {
        if target.exists() {
            res.errors.push(format!("\"{}\" already exists.", file_name(&target)));
            let _ = fs::rename(&tmp, &orig);
            continue;
        }
        match fs::rename(&tmp, &target) {
            Ok(()) => res.done.push((orig, target.to_string_lossy().into_owned())),
            Err(e) => {
                res.errors.push(format!("{}: {}", file_name(&target), pretty_io(&e)));
                let _ = fs::rename(&tmp, &orig);
            }
        }
    }
    res
}

pub fn create(dir: &str, name: &str, folder: bool) -> Result<String, String> {
    validate_name(name)?;
    let target = unique_path(Path::new(dir), name, folder, false);
    if folder {
        fs::create_dir(&target).map_err(|e| pretty_io(&e))?;
    } else {
        let ext = target.extension().map(|e| e.to_string_lossy().into_owned()).unwrap_or_default();
        let mut f = fs::OpenOptions::new().write(true).create_new(true).open(&target).map_err(|e| pretty_io(&e))?;
        let body = crate::newfile::contents(&ext);
        if !body.is_empty() {
            use std::io::Write;
            f.write_all(&body).map_err(|e| pretty_io(&e))?;
        }
    }
    Ok(target.to_string_lossy().into_owned())
}

#[derive(Serialize, Default, Clone)]
#[serde(rename_all = "camelCase")]
pub struct DirSize {
    pub bytes: u64,
    pub files: u64,
    pub folders: u64,
    pub done: bool,
}

/// Recursive size using the fast lister. Skips junctions/symlinks to avoid loops.
pub fn dir_size(path: &str, cancel: &AtomicBool, tick: &dyn Fn(&DirSize)) -> DirSize {
    let mut acc = DirSize::default();
    let mut stack = vec![path.to_string()];
    let sep = std::path::MAIN_SEPARATOR;
    let mut last = Instant::now();
    while let Some(dir) = stack.pop() {
        if cancel.load(Ordering::Relaxed) {
            return acc;
        }
        if let Ok(entries) = read_dir_raw(&dir) {
            for e in entries {
                if e.d {
                    acc.folders += 1;
                    if e.a & A_LINK == 0 {
                        let mut p = dir.clone();
                        if !p.ends_with(sep) {
                            p.push(sep);
                        }
                        p.push_str(&e.n);
                        stack.push(p);
                    }
                } else {
                    acc.files += 1;
                    acc.bytes += e.s;
                }
            }
        }
        if last.elapsed() > Duration::from_millis(120) {
            last = Instant::now();
            tick(&acc);
        }
    }
    acc.done = true;
    acc
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("quill-test-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn copy_into_same_folder_makes_copy() {
        let d = tmp("samecopy");
        fs::write(d.join("a.txt"), b"hi").unwrap();
        let src = d.join("a.txt").to_string_lossy().into_owned();
        let flag = AtomicBool::new(false);
        let r = transfer(&[src.clone()], d.to_str().unwrap(), Mode::Copy, Policy::KeepBoth, &flag, &|_| {});
        assert!(r.errors.is_empty(), "{:?}", r.errors);
        assert!(d.join("a - Copy.txt").exists());
        let r = transfer(&[src], d.to_str().unwrap(), Mode::Copy, Policy::KeepBoth, &flag, &|_| {});
        assert!(r.errors.is_empty());
        assert!(d.join("a - Copy (2).txt").exists());
    }

    #[test]
    fn move_and_conflicts() {
        let d = tmp("move");
        let sub = d.join("sub");
        fs::create_dir_all(sub.join("deep")).unwrap();
        fs::write(sub.join("deep/f.bin"), vec![7u8; 5 * 1024 * 1024]).unwrap();
        let dest = d.join("dest");
        fs::create_dir_all(&dest).unwrap();
        fs::create_dir_all(dest.join("sub")).unwrap();
        let s = sub.to_string_lossy().into_owned();
        let c = conflicts(&[s.clone()], dest.to_str().unwrap());
        assert_eq!(c.len(), 1);
        let flag = AtomicBool::new(false);
        let r = transfer(&[s.clone()], dest.to_str().unwrap(), Mode::Copy, Policy::KeepBoth, &flag, &|_| {});
        assert!(r.errors.is_empty(), "{:?}", r.errors);
        assert_eq!(fs::metadata(dest.join("sub (2)/deep/f.bin")).unwrap().len(), 5 * 1024 * 1024);
        // moving a folder into itself is refused
        let r = transfer(&[s.clone()], sub.join("deep").to_str().unwrap(), Mode::Move, Policy::Replace, &flag, &|_| {});
        assert_eq!(r.errors.len(), 1);
        let r = transfer(&[s], dest.to_str().unwrap(), Mode::Move, Policy::Replace, &flag, &|_| {});
        assert!(r.errors.is_empty(), "{:?}", r.errors);
        assert!(!sub.exists());
        assert!(dest.join("sub/deep/f.bin").exists());
    }

    #[test]
    fn bulk_swap() {
        let d = tmp("bulk");
        fs::write(d.join("a"), b"A").unwrap();
        fs::write(d.join("b"), b"B").unwrap();
        let a = d.join("a").to_string_lossy().into_owned();
        let b = d.join("b").to_string_lossy().into_owned();
        let r = bulk_rename(&[(a, "b".into()), (b, "a".into())]);
        assert!(r.errors.is_empty(), "{:?}", r.errors);
        assert_eq!(fs::read(d.join("a")).unwrap(), b"B");
    }

    #[test]
    fn names() {
        assert!(validate_name("").is_err());
        assert!(validate_name("ok name.txt").is_ok());
        assert!(create(tmp("create").to_str().unwrap(), "New folder", true).is_ok());
    }
}
