//! Quill: a lightweight, polished file explorer.

mod commands;
mod extract;
mod index;
mod listing;
mod model;
mod newfile;
mod places_extra;
mod projects;
mod commands_projects;
mod ops;
mod platform;
mod protocol;
mod recents;
mod search;
mod term;
mod usage;
mod watcher;
#[cfg(windows)]
mod win;

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64};
use std::sync::{Arc, Mutex};
use tauri::{Emitter, Manager};

pub struct AppState {
    pub watchers: watcher::Watchers,
    pub ops: ops::Ops,
    pub list_gens: Mutex<HashMap<u32, Arc<AtomicU64>>>,
    pub mica: AtomicBool,
    pub clip: Mutex<(Vec<String>, bool)>,
    pub usage: Arc<usage::Usage>,
    pub recents: recents::Recents,
    pub terms: term::Terms,
    pub index: Arc<index::Index>,
    /// paths given when Quill started
    pub launch: Mutex<Vec<String>>,
}

impl AppState {
    pub fn latest_gen(&self, view: u32) -> Arc<AtomicU64> {
        self.list_gens.lock().unwrap().entry(view).or_default().clone()
    }
}

/// Folders/files Quill was asked to open (from the command line, or when
/// it's the default file manager). Special shell locations it can't show
/// (Control Panel, Recycle Bin…) are handed to Explorer instead.
pub fn take_paths(args: &[String]) -> Vec<String> {
    let mut out = Vec::new();
    for a in args.iter().skip(1) {
        let a = a.trim().trim_matches('"');
        if a.is_empty() || a.starts_with('-') {
            continue;
        }
        if std::path::Path::new(a).exists() {
            out.push(a.to_string());
        } else if cfg!(windows) && (a.starts_with("::") || a.starts_with("shell:") || a.contains("::{")) {
            let _ = std::process::Command::new("explorer.exe").arg(a).spawn();
        }
    }
    out
}

#[derive(Clone, serde::Serialize)]
struct OpenPaths {
    paths: Vec<String>,
}

pub fn plugins_dir(app: &tauri::AppHandle) -> PathBuf {
    app.path()
        .app_data_dir()
        .unwrap_or_else(|_| std::env::temp_dir().join("Quill"))
        .join("plugins")
}

/// Ask WebView2 to shed memory while Quill is minimized, and to go back to
/// normal when it's brought back.
#[cfg(windows)]
fn set_low_memory(window: &tauri::WebviewWindow, low: bool) {
    let _ = window.with_webview(move |wv| unsafe {
        use webview2_com::Microsoft::Web::WebView2::Win32::*;
        use wcore::Interface;
        if let Ok(core) = wv.controller().CoreWebView2() {
            if let Ok(c19) = core.cast::<ICoreWebView2_19>() {
                let level = if low {
                    COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_LOW
                } else {
                    COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_NORMAL
                };
                let _ = c19.SetMemoryUsageTargetLevel(level);
            }
        }
    });
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let pool = Arc::new(protocol::Pool::new(3));

    let args: Vec<String> = std::env::args().collect();
    let launch = take_paths(&args);
    // Only asked to show a special folder (handed to Explorer): nothing else to do.
    if launch.is_empty() && args.len() > 1 && args.iter().skip(1).any(|a| a.starts_with("::") || a.starts_with("shell:")) {
        return;
    }

    tauri::Builder::default()
        // Must be first: a second launch (double-clicking a folder while Quill
        // is open) opens a tab here instead of a second window.
        .plugin(tauri_plugin_single_instance::init(|app, argv, _cwd| {
            let paths = take_paths(&argv);
            if let Some(w) = app.get_webview_window("main") {
                let _ = w.unminimize();
                let _ = w.show();
                let _ = w.set_focus();
            }
            let _ = app.emit("open-paths", OpenPaths { paths });
        }))
        .manage(AppState {
            watchers: watcher::Watchers::default(),
            ops: ops::Ops::default(),
            list_gens: Mutex::new(HashMap::new()),
            mica: AtomicBool::new(false),
            clip: Mutex::new((Vec::new(), false)),
            usage: Arc::new(usage::Usage::default()),
            recents: recents::Recents::default(),
            terms: term::Terms::default(),
            index: Arc::new(index::Index::default()),
            launch: Mutex::new(Vec::new()),
        })
        .register_asynchronous_uri_scheme_protocol("quill", move |ctx, request, responder| {
            let dir = plugins_dir(ctx.app_handle());
            let pool = pool.clone();
            pool.run(Box::new(move || {
                responder.respond(protocol::handle(&dir, &request));
            }));
        })
        .on_window_event(|_window, _event| {
            #[cfg(windows)]
            {
                use tauri::WindowEvent;
                let Some(wv) = _window.app_handle().get_webview_window(_window.label()) else { return };
                match _event {
                    WindowEvent::Resized(_) if wv.is_minimized().unwrap_or(false) => set_low_memory(&wv, true),
                    WindowEvent::Focused(true) => set_low_memory(&wv, false),
                    _ => {}
                }
            }
        })
        .setup(move |app| {
            let state = app.state::<AppState>();
            *state.launch.lock().unwrap() = launch.clone();
            #[cfg(windows)]
            win::default_app::heal();
            state.watchers.start_pump(app.handle().clone());
            // Learning data lives next to the settings, on this computer only.
            if let Ok(dir) = app.path().app_data_dir() {
                state.usage.open(dir.join("usage.json"));
                state.recents.open(dir.join("recent-new.json"));
                state.index.start(app.handle().clone(), dir.join("search-index.db"));
            }
            if let Some(window) = app.get_webview_window("main") {
                // Fit small screens: never open bigger than ~92% of the monitor.
                if let (Ok(Some(mon)), Ok(size)) = (window.current_monitor(), window.outer_size()) {
                    let area = mon.size();
                    let max_w = (area.width as f64 * 0.92) as u32;
                    let max_h = (area.height as f64 * 0.88) as u32;
                    if size.width > max_w || size.height > max_h {
                        let _ = window.set_size(tauri::PhysicalSize::new(size.width.min(max_w), size.height.min(max_h)));
                        let _ = window.center();
                    }
                }
                // Safety net: the UI shows the window once it has painted, but never
                // leave it hidden if something goes wrong in the page.
                let w = window.clone();
                std::thread::spawn(move || {
                    std::thread::sleep(std::time::Duration::from_millis(2500));
                    if !w.is_visible().unwrap_or(true) {
                        let _ = w.show();
                    }
                });
                #[cfg(windows)]
                {
                    use tauri::window::{Effect, EffectsBuilder};
                    if win::system::build_number() >= 22000
                        && window.set_effects(EffectsBuilder::new().effect(Effect::Mica).build()).is_ok()
                    {
                        state.mica.store(true, std::sync::atomic::Ordering::Relaxed);
                    }
                    if let Some(hwnd) = win::hwnd_of(&window) {
                        win::menu::install(hwnd);
                    }
                }
                #[cfg(not(windows))]
                let _ = &window;
            }
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::sys_info,
            commands::places,
            commands::drives,
            commands::list_dir,
            commands::stat,
            commands::suggest_dirs,
            commands::watch,
            commands::unwatch,
            commands::search,
            commands::cancel_op,
            commands::conflicts,
            commands::transfer,
            commands::delete_items,
            commands::restore_items,
            commands::rename_item,
            commands::bulk_rename,
            commands::create_item,
            commands::dir_size,
            commands::read_text,
            commands::write_text,
            commands::open_path,
            commands::run_as_admin,
            commands::open_with_list,
            commands::open_with_invoke,
            commands::open_with_dialog,
            commands::native_properties,
            commands::native_menu,
            commands::open_terminal,
            commands::clipboard_set,
            commands::clipboard_get,
            commands::clipboard_clear,
            commands::clipboard_has,
            commands::plugins_dir,
            commands::list_plugins,
            commands::read_for_edit,
            commands::save_text,
            commands::track,
            commands::recommended,
            commands::recent,
            commands::learning_settings,
            commands::forget_item,
            commands::clear_history,
            commands::term_shells,
            commands::term_spawn,
            commands::term_write,
            commands::term_resize,
            commands::term_kill,
            commands::term_admin,
            commands::restart_as_admin,
            commands::is_admin,
            commands::index_configure,
            commands::index_status,
            commands::index_rebuild,
            commands::content_search,
            commands::content_snippets,
            commands::index_peek,
            commands::gallery,
            commands::bin_list,
            commands::bin_restore,
            commands::bin_purge,
            commands_projects::projects_config,
            commands_projects::projects_set_config,
            commands_projects::projects_scan,
            commands_projects::projects_auth,
            commands_projects::projects_switch,
            commands_projects::projects_logout,
            commands_projects::projects_links,
            commands_projects::projects_sync,
            commands_projects::projects_sync_cancel,
            commands_projects::projects_retry,
            commands_projects::projects_fix,
            commands_projects::projects_play,
            commands_projects::projects_stop_serving,
            commands_projects::projects_serving,
            commands_projects::projects_editors,
            commands_projects::projects_open_in,
            commands_projects::projects_incoming,
            commands_projects::projects_get_file,
            commands_projects::projects_not_downloaded,
            commands_projects::projects_clone,
            commands_projects::projects_upload_preview,
            commands_projects::projects_upload,
            commands_projects::projects_health,
            commands_projects::projects_ignore,
            commands_projects::projects_check,
            commands_projects::projects_check_cancel,
            commands_projects::projects_fix_prompt,
            commands_projects::projects_fix_batch_prompt,
            commands_projects::projects_apply_reply,
            commands_projects::projects_reset_play,
            commands_projects::projects_share_prompt,
            commands_projects::projects_share_save,
            commands_projects::projects_share_zip,
            commands::launch_paths,
            commands::default_app_status,
            commands::set_default_app,
            commands::quit,
            commands::show_window,
        ])
        .build(tauri::generate_context!())
        .expect("error while starting Quill")
        .run(|app, event| {
            if let tauri::RunEvent::Exit = event {
                // Close every shell Quill started.
                app.state::<AppState>().terms.kill_all();
            }
        });
}
