use crate::model::*;
use crate::ops::{self, Mode, Policy};
use crate::platform;
use crate::AppState;
use serde::Serialize;
use std::sync::atomic::Ordering;
use tauri::ipc::Channel;
use tauri::{Manager, State, WebviewWindow};

type R<T> = Result<T, String>;

#[tauri::command]
pub fn sys_info(state: State<AppState>) -> platform::SysInfo {
    platform::sys_info(state.mica.load(Ordering::Relaxed))
}

#[tauri::command]
pub fn places() -> Vec<platform::Place> {
    platform::places()
}

#[tauri::command]
pub async fn drives() -> Vec<platform::Drive> {
    platform::drives()
}

/// Normalise what the user typed ("c:", "C:/Users/") into a real folder path.
fn normalize(path: &str) -> String {
    let mut p = path.trim().trim_matches('"').to_string();
    if cfg!(windows) {
        p = p.replace('/', "\\");
        if p.len() == 2 && p.ends_with(':') {
            p.push('\\');
        }
        if p.len() > 3 {
            p = p.trim_end_matches('\\').to_string();
        }
        if p.len() >= 2 && p.as_bytes()[1] == b':' {
            p = p[..1].to_ascii_uppercase() + &p[1..];
        }
    } else if p.len() > 1 {
        p = p.trim_end_matches('/').to_string();
    }
    if p.starts_with('~') {
        if let Some(h) = dirs::home_dir() {
            p = format!("{}{}", h.to_string_lossy(), &p[1..]);
        }
    }
    p
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ListMeta {
    pub path: String,
    pub total: usize,
}

#[tauri::command]
pub async fn list_dir(
    state: State<'_, AppState>,
    view: u32,
    path: String,
    opts: ListOpts,
    gen: u64,
    on_batch: Channel<Batch>,
) -> R<ListMeta> {
    let path = normalize(&path);
    let latest = state.latest_gen(view);
    latest.store(gen, Ordering::Relaxed);
    let md = std::fs::metadata(&path).map_err(|e| match e.kind() {
        std::io::ErrorKind::NotFound => "That folder doesn't exist.".to_string(),
        std::io::ErrorKind::PermissionDenied => "Access denied. You don't have permission to open this.".to_string(),
        _ => ops::pretty_io(&e),
    })?;
    if !md.is_dir() {
        return Err("That's not a folder.".into());
    }
    let p2 = path.clone();
    let entries = tauri::async_runtime::spawn_blocking(move || crate::listing::list(&p2, &opts))
        .await
        .map_err(|e| e.to_string())??;
    let total = entries.len();
    // First batch is small so the first screen paints immediately.
    let mut offset = 0;
    let mut it = entries.into_iter();
    let mut size = 300;
    loop {
        if latest.load(Ordering::Relaxed) != gen {
            return Err("superseded".into());
        }
        let chunk: Vec<Entry> = it.by_ref().take(size).collect();
        let n = chunk.len();
        let done = offset + n >= total;
        on_batch
            .send(Batch { gen, total, offset, entries: chunk, done })
            .map_err(|e| e.to_string())?;
        offset += n;
        if done {
            break;
        }
        size = 4000;
    }
    Ok(ListMeta { path, total })
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PathInfo {
    pub path: String,
    pub exists: bool,
    pub is_dir: bool,
    pub size: u64,
    pub modified: i64,
    pub created: i64,
    pub accessed: i64,
    pub readonly: bool,
}

fn ms(t: std::io::Result<std::time::SystemTime>) -> i64 {
    t.ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

#[tauri::command]
pub async fn stat(path: String) -> PathInfo {
    let path = normalize(&path);
    match std::fs::metadata(&path) {
        Ok(md) => PathInfo {
            exists: true,
            is_dir: md.is_dir(),
            size: md.len(),
            modified: ms(md.modified()),
            created: ms(md.created()),
            accessed: ms(md.accessed()),
            readonly: md.permissions().readonly(),
            path,
        },
        Err(_) => PathInfo { path, exists: false, is_dir: false, size: 0, modified: 0, created: 0, accessed: 0, readonly: false },
    }
}

/// Folder suggestions for the address bar.
#[tauri::command]
pub async fn suggest_dirs(input: String, show_hidden: bool) -> Vec<String> {
    let input = normalize(&input);
    let sep = std::path::MAIN_SEPARATOR;
    let (parent, prefix) = match input.rfind(sep) {
        Some(i) => (input[..=i].to_string(), input[i + 1..].to_lowercase()),
        None => return Vec::new(),
    };
    let opts = ListOpts { dirs_only: true, show_hidden, ..Default::default() };
    let Ok(list) = crate::listing::list(&parent, &opts) else { return Vec::new() };
    list.into_iter()
        .filter(|e| e.n.to_lowercase().starts_with(&prefix))
        .take(12)
        .map(|e| format!("{parent}{}", e.n))
        .collect()
}

#[tauri::command]
pub fn watch(state: State<AppState>, view: u32, path: String) -> R<()> {
    state.watchers.watch(view, &normalize(&path))
}

#[tauri::command]
pub fn unwatch(state: State<AppState>, view: u32) {
    state.watchers.unwatch(view);
    state.list_gens.lock().unwrap().remove(&view);
}

#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct SearchBatch {
    pub entries: Vec<Entry>,
    pub done: bool,
    pub scanned: usize,
}

#[tauri::command]
pub async fn search(
    state: State<'_, AppState>,
    id: u32,
    root: String,
    query: String,
    show_hidden: bool,
    on_batch: Channel<SearchBatch>,
) -> R<()> {
    let cancel = state.ops.register(id);
    let root = normalize(&root);
    tauri::async_runtime::spawn_blocking(move || {
        crate::search::run(&root, &query, show_hidden, &cancel, &mut |entries, done, scanned| {
            let _ = on_batch.send(SearchBatch { entries, done, scanned });
        });
    })
    .await
    .map_err(|e| e.to_string())?;
    state.ops.finish(id);
    Ok(())
}

#[tauri::command]
pub fn cancel_op(state: State<AppState>, id: u32) {
    state.ops.cancel(id);
}

#[tauri::command]
pub async fn conflicts(sources: Vec<String>, dest: String) -> Vec<ops::Conflict> {
    ops::conflicts(&sources, &normalize(&dest))
}

#[tauri::command]
pub async fn transfer(
    state: State<'_, AppState>,
    id: u32,
    sources: Vec<String>,
    dest: String,
    mode: Mode,
    policy: Policy,
    on_progress: Channel<ops::Progress>,
) -> R<ops::TransferResult> {
    let cancel = state.ops.register(id);
    let dest = normalize(&dest);
    let res = tauri::async_runtime::spawn_blocking(move || {
        ops::transfer(&sources, &dest, mode, policy, &cancel, &|p| {
            let _ = on_progress.send(p.clone());
        })
    })
    .await
    .map_err(|e| e.to_string())?;
    state.ops.finish(id);
    Ok(res)
}

#[tauri::command]
pub async fn delete_items(paths: Vec<String>, permanent: bool) -> R<()> {
    tauri::async_runtime::spawn_blocking(move || ops::delete(&paths, permanent))
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn restore_items(paths: Vec<String>) -> R<usize> {
    tauri::async_runtime::spawn_blocking(move || ops::restore(&paths))
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn rename_item(path: String, name: String) -> R<String> {
    ops::rename(&path, &name)
}

#[tauri::command]
pub async fn bulk_rename(pairs: Vec<(String, String)>) -> ops::BulkResult {
    ops::bulk_rename(&pairs)
}

#[tauri::command]
pub async fn create_item(dir: String, name: String, folder: bool) -> R<String> {
    ops::create(&normalize(&dir), &name, folder)
}

#[tauri::command]
pub async fn dir_size(state: State<'_, AppState>, id: u32, path: String, on_tick: Channel<ops::DirSize>) -> R<ops::DirSize> {
    let cancel = state.ops.register(id);
    let res = tauri::async_runtime::spawn_blocking(move || {
        ops::dir_size(&path, &cancel, &|d| {
            let _ = on_tick.send(d.clone());
        })
    })
    .await
    .map_err(|e| e.to_string())?;
    state.ops.finish(id);
    Ok(res)
}

#[derive(Serialize)]
pub struct TextPreview {
    pub text: String,
    pub truncated: bool,
    pub binary: bool,
}

#[tauri::command]
pub async fn read_text(path: String, max: usize) -> R<TextPreview> {
    use std::io::Read;
    let max = max.clamp(1024, 2 * 1024 * 1024);
    let mut f = std::fs::File::open(&path).map_err(|e| ops::pretty_io(&e))?;
    let mut buf = vec![0u8; max + 1];
    let mut n = 0;
    while n < buf.len() {
        let k = f.read(&mut buf[n..]).map_err(|e| ops::pretty_io(&e))?;
        if k == 0 {
            break;
        }
        n += k;
    }
    let truncated = n > max;
    buf.truncate(n.min(max));
    let sample = &buf[..buf.len().min(8000)];
    let binary = sample.iter().filter(|&&b| b == 0).count() > 0
        && !(sample.len() >= 2 && (sample[..2] == [0xFF, 0xFE] || sample[..2] == [0xFE, 0xFF]));
    if binary {
        return Ok(TextPreview { text: String::new(), truncated, binary: true });
    }
    let text = if buf.len() >= 2 && buf[..2] == [0xFF, 0xFE] {
        let u: Vec<u16> = buf[2..].chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect();
        String::from_utf16_lossy(&u)
    } else {
        let start = if buf.starts_with(&[0xEF, 0xBB, 0xBF]) { 3 } else { 0 };
        String::from_utf8_lossy(&buf[start..]).into_owned()
    };
    Ok(TextPreview { text, truncated, binary: false })
}

#[tauri::command]
pub async fn write_text(path: String, text: String) -> R<()> {
    std::fs::write(&path, text).map_err(|e| ops::pretty_io(&e))
}

// ---------- shell integration ----------

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Handler {
    pub id: u32,
    pub name: String,
    pub icon: Option<String>,
    pub exe: String,
    pub recommended: bool,
}

#[tauri::command]
pub fn open_path(window: WebviewWindow, path: String) -> R<()> {
    #[cfg(windows)]
    {
        crate::win::shell::open(crate::win::hwnd_of(&window), &path)
    }
    #[cfg(not(windows))]
    {
        let _ = window;
        platform::open_default(&path)
    }
}

#[tauri::command]
pub fn run_as_admin(window: WebviewWindow, path: String) -> R<()> {
    #[cfg(windows)]
    {
        crate::win::shell::run_as_admin(crate::win::hwnd_of(&window), &path)
    }
    #[cfg(not(windows))]
    {
        let _ = (window, path);
        Err("Only available on Windows.".into())
    }
}

#[tauri::command]
pub fn open_with_list(path: String) -> R<Vec<Handler>> {
    #[cfg(windows)]
    {
        let list = crate::win::shell::list_handlers(&path)?;
        Ok(list
            .into_iter()
            .map(|h| Handler {
                id: h.id,
                icon: Some(format!("{}#{}", h.icon_file, h.icon_index)),
                exe: h.exe,
                name: h.name,
                recommended: h.recommended,
            })
            .collect())
    }
    #[cfg(not(windows))]
    {
        let _ = path;
        Ok(Vec::new())
    }
}

#[tauri::command]
pub fn open_with_invoke(id: u32, paths: Vec<String>) -> R<()> {
    #[cfg(windows)]
    {
        crate::win::shell::invoke_handler(id, &paths)
    }
    #[cfg(not(windows))]
    {
        let _ = (id, paths);
        Err("Only available on Windows.".into())
    }
}

#[tauri::command]
pub fn open_with_dialog(window: WebviewWindow, path: String) -> R<()> {
    #[cfg(windows)]
    {
        crate::win::shell::open_with_dialog(crate::win::hwnd_of(&window), &path)
    }
    #[cfg(not(windows))]
    {
        let _ = (window, path);
        Err("Only available on Windows.".into())
    }
}

#[tauri::command]
pub fn native_properties(window: WebviewWindow, path: String) -> R<()> {
    #[cfg(windows)]
    {
        crate::win::shell::properties(crate::win::hwnd_of(&window), &path)
    }
    #[cfg(not(windows))]
    {
        let _ = (window, path);
        Err("Only available on Windows.".into())
    }
}

#[tauri::command]
pub fn native_menu(window: WebviewWindow, paths: Vec<String>, extended: bool) -> R<()> {
    #[cfg(windows)]
    {
        let hwnd = crate::win::hwnd_of(&window).ok_or("No window")?;
        crate::win::menu::show(hwnd, &paths, extended)
    }
    #[cfg(not(windows))]
    {
        let _ = (window, paths, extended);
        Err("Only available on Windows.".into())
    }
}

#[tauri::command]
pub async fn open_terminal(path: String) -> R<()> {
    platform::open_in_terminal(&normalize(&path))
}

// ---------- clipboard ----------

#[derive(Serialize)]
pub struct ClipFiles {
    pub paths: Vec<String>,
    pub cut: bool,
}

#[tauri::command]
pub fn clipboard_set(state: State<AppState>, paths: Vec<String>, cut: bool) -> R<()> {
    *state.clip.lock().unwrap() = (paths.clone(), cut);
    #[cfg(windows)]
    {
        crate::win::clipboard::set_files(&paths, cut)?;
    }
    Ok(())
}

#[tauri::command]
pub fn clipboard_get(state: State<AppState>) -> R<ClipFiles> {
    #[cfg(windows)]
    {
        let (paths, cut) = crate::win::clipboard::get_files()?;
        if !paths.is_empty() {
            return Ok(ClipFiles { paths, cut });
        }
    }
    let (paths, cut) = state.clip.lock().unwrap().clone();
    Ok(ClipFiles { paths, cut })
}

#[tauri::command]
pub fn clipboard_clear(state: State<AppState>) {
    *state.clip.lock().unwrap() = (Vec::new(), false);
    #[cfg(windows)]
    crate::win::clipboard::clear();
}

#[tauri::command]
pub fn clipboard_has(state: State<AppState>) -> bool {
    #[cfg(windows)]
    {
        if crate::win::clipboard::has_files() {
            return true;
        }
    }
    !state.clip.lock().unwrap().0.is_empty()
}

// ---------- plugins ----------

#[tauri::command]
pub fn plugins_dir(app: tauri::AppHandle) -> String {
    crate::plugins_dir(&app).to_string_lossy().into_owned()
}

#[tauri::command]
pub async fn list_plugins(app: tauri::AppHandle) -> Vec<serde_json::Value> {
    let dir = crate::plugins_dir(&app);
    let _ = std::fs::create_dir_all(&dir);
    let mut out = Vec::new();
    if let Ok(rd) = std::fs::read_dir(&dir) {
        for e in rd.flatten() {
            let manifest = e.path().join("manifest.json");
            if let Ok(text) = std::fs::read_to_string(&manifest) {
                if let Ok(mut v) = serde_json::from_str::<serde_json::Value>(&text) {
                    v["folder"] = serde_json::Value::String(e.file_name().to_string_lossy().into_owned());
                    out.push(v);
                }
            }
        }
    }
    out
}

#[tauri::command]
pub fn quit(app: tauri::AppHandle) {
    app.exit(0);
}

#[tauri::command]
pub fn show_window(window: WebviewWindow) {
    let _ = window.show();
    let _ = window.set_focus();
    let _ = window.app_handle();
}

// ---------- editor ----------

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EditDoc {
    pub text: String,
    /// "utf8", "utf8bom" or "utf16le"
    pub encoding: &'static str,
    /// "crlf" or "lf"
    pub eol: &'static str,
    pub modified: i64,
    /// why the file can't be edited, if it can't
    pub readonly: Option<String>,
}

const EDIT_LIMIT: u64 = 2 * 1024 * 1024;

#[tauri::command]
pub async fn read_for_edit(path: String) -> R<EditDoc> {
    let md = std::fs::metadata(&path).map_err(|e| ops::pretty_io(&e))?;
    let modified = ms(md.modified());
    let ro = |why: &str| EditDoc { text: String::new(), encoding: "utf8", eol: "lf", modified, readonly: Some(why.into()) };
    if md.len() > EDIT_LIMIT {
        return Ok(ro("This file is over 2 MB, so it opens read-only."));
    }
    let bytes = std::fs::read(&path).map_err(|e| ops::pretty_io(&e))?;
    let (text, encoding) = if bytes.starts_with(&[0xFF, 0xFE]) {
        let u: Vec<u16> = bytes[2..].chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect();
        (String::from_utf16_lossy(&u), "utf16le")
    } else if bytes.starts_with(&[0xEF, 0xBB, 0xBF]) {
        match std::str::from_utf8(&bytes[3..]) {
            Ok(s) => (s.to_string(), "utf8bom"),
            Err(_) => return Ok(ro("This file isn't valid text, so it can't be edited safely.")),
        }
    } else {
        if bytes.iter().take(8000).any(|&b| b == 0) {
            return Ok(ro("This looks like a binary file, so it can't be edited."));
        }
        match std::str::from_utf8(&bytes) {
            Ok(s) => (s.to_string(), "utf8"),
            Err(_) => return Ok(ro("This file uses an older text encoding, so it opens read-only to avoid damaging it.")),
        }
    };
    let crlf = text.matches("\r\n").count();
    let lf = text.matches('\n').count() - crlf;
    let eol = if crlf > 0 && crlf >= lf { "crlf" } else if lf == 0 && cfg!(windows) { "crlf" } else { "lf" };
    let readonly = if md.permissions().readonly() { Some("This file is read-only.".to_string()) } else { None };
    Ok(EditDoc { text: text.replace("\r\n", "\n"), encoding, eol, modified, readonly })
}

#[tauri::command]
pub async fn save_text(path: String, text: String, encoding: String, eol: String, expected: i64, force: bool) -> R<i64> {
    if !force {
        if let Ok(md) = std::fs::metadata(&path) {
            let now = ms(md.modified());
            if expected != 0 && (now - expected).abs() > 1000 {
                return Err("changed-on-disk".into());
            }
        }
    }
    let body = if eol == "crlf" { text.replace("\r\n", "\n").replace('\n', "\r\n") } else { text.replace("\r\n", "\n") };
    let bytes: Vec<u8> = match encoding.as_str() {
        "utf16le" => [0xFFu8, 0xFE].into_iter().chain(body.encode_utf16().flat_map(|u| u.to_le_bytes())).collect(),
        "utf8bom" => [0xEFu8, 0xBB, 0xBF].into_iter().chain(body.into_bytes()).collect(),
        _ => body.into_bytes(),
    };
    // Write in place so the file keeps its attributes, permissions and creation date.
    std::fs::write(&path, bytes).map_err(|e| ops::pretty_io(&e))?;
    Ok(std::fs::metadata(&path).map(|m| ms(m.modified())).unwrap_or(0))
}

// ---------- recents and recommendations ----------

pub fn entry_for(path: &str) -> Option<Entry> {
    let p = std::path::Path::new(path);
    let md = std::fs::metadata(p).ok()?;
    let mut a = 0u8;
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        let fa = md.file_attributes();
        if fa & 0x2 != 0 {
            a |= A_HIDDEN;
        }
        if fa & 0x4 != 0 {
            a |= A_SYSTEM;
        }
    }
    if md.permissions().readonly() {
        a |= A_READONLY;
    }
    Some(Entry {
        n: p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| path.to_string()),
        d: md.is_dir(),
        s: if md.is_dir() { 0 } else { md.len() },
        m: ms(md.modified()),
        c: ms(md.created()),
        a,
        p: p.parent().map(|x| x.to_string_lossy().into_owned()),
        ..Default::default()
    })
}

#[tauri::command]
pub fn track(state: State<AppState>, path: String, dir: bool) {
    state.usage.track(&path, dir);
}

#[tauri::command]
pub async fn recommended(state: State<'_, AppState>, limit: usize, tz: i64, exclude: Vec<String>) -> R<Vec<Entry>> {
    let usage = state.usage.clone();
    tauri::async_runtime::spawn_blocking(move || {
        usage
            .recommend(limit, tz, &exclude)
            .into_iter()
            .filter_map(|r| {
                let mut e = entry_for(&r.path)?;
                e.r = Some(r.reason);
                Some(e)
            })
            .collect()
    })
    .await
    .map_err(|e| e.to_string())
}

/// Everything recent in one list: files Windows says you opened (in any app),
/// things you opened in Quill, and new files that appeared.
#[tauri::command]
pub async fn recent(state: State<'_, AppState>, limit: usize, include_windows: bool) -> R<Vec<Entry>> {
    let usage = state.usage.clone();
    let new_files = state.recents.items.lock().unwrap().clone();
    tauri::async_runtime::spawn_blocking(move || {
        use std::collections::HashMap;
        // path key -> (path, time, note)
        let mut all: HashMap<String, (String, i64, &'static str)> = HashMap::new();
        let mut add = |path: String, t: i64, note: &'static str| {
            let k = if cfg!(windows) { path.to_lowercase() } else { path.clone() };
            let e = all.entry(k).or_insert((path, t, note));
            if t > e.1 {
                e.1 = t;
                e.2 = note;
            }
        };
        for f in new_files {
            add(f.path, f.time, "New");
        }
        for (p, dir, t) in usage.recent(300) {
            if !dir {
                add(p, t, "Opened");
            }
        }
        #[cfg(windows)]
        if include_windows {
            for (p, t) in crate::win::links::recent_items(200) {
                add(p, t, "Opened");
            }
        }
        #[cfg(not(windows))]
        let _ = include_windows;
        let mut v: Vec<_> = all.into_values().collect();
        v.sort_by(|a, b| b.1.cmp(&a.1));
        v.into_iter()
            .filter_map(|(p, t, note)| {
                let mut e = entry_for(&p)?;
                if e.d {
                    return None;
                }
                e.r = Some(note.to_string());
                e.t = Some(t);
                Some(e)
            })
            .take(limit)
            .collect()
    })
    .await
    .map_err(|e| e.to_string())
}

#[tauri::command]
pub fn learning_settings(state: State<AppState>, paused: bool, scope: String) -> R<()> {
    state.usage.paused.store(paused, Ordering::Relaxed);
    if *state.recents.scope.lock().unwrap() != scope {
        state.recents.set_scope(&scope)?;
    }
    Ok(())
}

#[tauri::command]
pub fn forget_item(state: State<AppState>, path: String) {
    state.usage.forget(&path);
    state.recents.items.lock().unwrap().retain(|f| f.path != path);
}

#[tauri::command]
pub fn clear_history(state: State<AppState>) {
    state.usage.clear();
    state.recents.clear();
}

// ---------- terminal ----------

#[tauri::command]
pub async fn term_shells() -> Vec<crate::term::Shell> {
    crate::term::shells()
}

fn pick_shell(id: &str) -> R<crate::term::Shell> {
    let all = crate::term::shells();
    all.iter()
        .find(|s| s.id == id)
        .or_else(|| all.first())
        .cloned()
        .ok_or_else(|| "No shell was found on this computer.".to_string())
}

#[tauri::command]
#[allow(clippy::too_many_arguments)]
pub async fn term_spawn(
    state: State<'_, AppState>,
    id: u32,
    shell: String,
    cwd: String,
    command: Option<String>,
    cols: u16,
    rows: u16,
    on_data: Channel<crate::term::Msg>,
) -> R<String> {
    let sh = pick_shell(&shell)?;
    let cwd = normalize(&cwd);
    state.terms.spawn(id, &sh, &cwd, command.as_deref(), cols, rows, on_data)?;
    Ok(sh.id)
}

#[tauri::command]
pub fn term_write(state: State<AppState>, id: u32, data: String) -> R<()> {
    state.terms.write(id, &data)
}

#[tauri::command]
pub fn term_resize(state: State<AppState>, id: u32, cols: u16, rows: u16) {
    state.terms.resize(id, cols, rows);
}

#[tauri::command]
pub fn term_kill(state: State<AppState>, id: u32) {
    state.terms.kill(id);
}

#[tauri::command]
pub async fn term_admin(shell: String, cwd: String, command: Option<String>) -> R<()> {
    let sh = pick_shell(&shell)?;
    crate::term::open_admin(&sh, &normalize(&cwd), command.as_deref())
}

#[tauri::command]
pub fn restart_as_admin(app: tauri::AppHandle) -> R<()> {
    #[cfg(windows)]
    {
        let exe = std::env::current_exe().map_err(|e| e.to_string())?;
        let dir = exe.parent().map(|p| p.to_string_lossy().into_owned()).unwrap_or_default();
        crate::win::shell::launch_verb(None, &exe.to_string_lossy(), "", &dir, "runas")?;
        app.exit(0);
        Ok(())
    }
    #[cfg(not(windows))]
    {
        let _ = app;
        Err("Only available on Windows.".into())
    }
}

#[tauri::command]
pub fn is_admin() -> bool {
    #[cfg(windows)]
    {
        unsafe { windows::Win32::UI::Shell::IsUserAnAdmin().as_bool() }
    }
    #[cfg(not(windows))]
    {
        false
    }
}

// ---------- search inside files ----------

#[tauri::command]
pub fn index_configure(state: State<AppState>, enabled: bool, extra: Vec<String>) -> Vec<String> {
    let mut roots: Vec<String> = [dirs::document_dir(), dirs::desktop_dir(), dirs::download_dir()]
        .into_iter()
        .flatten()
        .filter(|p| p.is_dir())
        .map(|p| p.to_string_lossy().into_owned())
        .collect();
    for e in extra {
        let lower = e.to_lowercase();
        if !roots.iter().any(|r| r.to_lowercase() == lower) {
            roots.push(e);
        }
    }
    state.index.configure(enabled, roots.clone());
    state.index.warm();
    roots
}

#[tauri::command]
pub fn index_status(state: State<AppState>) -> crate::index::Status {
    state.index.status()
}

#[tauri::command]
pub fn index_rebuild(state: State<AppState>) {
    state.index.rebuild();
}

#[derive(Serialize)]
pub struct ContentResults {
    pub entries: Vec<Entry>,
    pub ms: u64,
    pub terms: Vec<String>,
}

#[tauri::command]
pub async fn content_search(state: State<'_, AppState>, query: crate::index::Query) -> R<ContentResults> {
    let index = state.index.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let r = index.search(&query)?;
        let entries = r
            .hits
            .into_iter()
            .map(|h| {
                // Built from the index (no disk access), so results come back instantly.
                let pth = std::path::Path::new(&h.path);
                let mut e = Entry {
                    n: pth.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default(),
                    s: h.size,
                    m: h.mtime,
                    c: h.mtime,
                    p: pth.parent().map(|x| x.to_string_lossy().into_owned()),
                    ..Default::default()
                };
                e.r = if h.snippet.is_empty() { None } else { Some(h.snippet) };
                e.x = Some(h.rid);
                e.g = if h.page > 0 { Some(h.page) } else { None };
                e.h = Some(h.hits);
                if !h.pages.is_empty() {
                    e.pg = Some(h.pages);
                }
                e
            })
            .collect();
        Ok(ContentResults { entries, ms: r.ms, terms: r.terms })
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn content_snippets(state: State<'_, AppState>, query: crate::index::Query, rids: Vec<i64>) -> R<Vec<(i64, String)>> {
    let index = state.index.clone();
    tauri::async_runtime::spawn_blocking(move || index.snippets(&query, &rids))
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn gallery(limit: usize) -> R<Vec<Entry>> {
    tauri::async_runtime::spawn_blocking(move || crate::places_extra::gallery(limit.clamp(1, 50_000)))
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn bin_list() -> R<Vec<Entry>> {
    tauri::async_runtime::spawn_blocking(crate::places_extra::bin_list).await.map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn bin_restore(keys: Vec<String>) -> R<usize> {
    tauri::async_runtime::spawn_blocking(move || crate::places_extra::bin_restore(&keys)).await.map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn bin_purge(keys: Option<Vec<String>>) -> R<usize> {
    tauri::async_runtime::spawn_blocking(move || crate::places_extra::bin_purge(keys.as_deref())).await.map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn index_peek(state: State<'_, AppState>, paths: Vec<String>) -> R<Vec<(String, String)>> {
    let index = state.index.clone();
    tauri::async_runtime::spawn_blocking(move || index.peek(&paths)).await.map_err(|e| e.to_string())?
}

// ---------- default file manager ----------

#[tauri::command]
pub fn launch_paths(state: State<AppState>) -> Vec<String> {
    std::mem::take(&mut *state.launch.lock().unwrap())
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DefaultStatus {
    pub supported: bool,
    pub enabled: bool,
}

#[tauri::command]
pub fn default_app_status() -> DefaultStatus {
    #[cfg(windows)]
    {
        let (enabled, _) = crate::win::default_app::status();
        DefaultStatus { supported: true, enabled }
    }
    #[cfg(not(windows))]
    {
        DefaultStatus { supported: false, enabled: false }
    }
}

#[tauri::command]
pub fn set_default_app(enable: bool) -> R<()> {
    #[cfg(windows)]
    {
        if enable {
            crate::win::default_app::enable()
        } else {
            crate::win::default_app::disable();
            Ok(())
        }
    }
    #[cfg(not(windows))]
    {
        let _ = enable;
        Err("Only available on Windows.".into())
    }
}
