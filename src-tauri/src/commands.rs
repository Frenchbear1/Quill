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
                icon: if h.icon_file.is_empty() { None } else { Some(format!("{}#{}", h.icon_file, h.icon_index)) },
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
