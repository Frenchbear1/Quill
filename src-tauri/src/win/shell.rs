//! Opening files, "Open with" handlers and the Properties sheet.
//!
//! These run on the main (STA) thread because shell handlers expect it.

use super::{from_wide_ptr, wide};
use serde::Serialize;
use std::cell::RefCell;
use windows::core::{Interface, PCWSTR, PWSTR};
use windows::Win32::Foundation::HWND;
use windows::Win32::System::Com::{CoTaskMemFree, IDataObject};
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct Handler {
    pub id: u32,
    pub name: String,
    pub icon_file: String,
    pub icon_index: i32,
    /// the app's program (or packaged-app id), used when the icon location doesn't work
    pub exe: String,
    pub recommended: bool,
}

thread_local! {
    // Handlers from the last enumeration, so `invoke` can reuse the COM objects.
    static HANDLERS: RefCell<(String, Vec<IAssocHandler>)> = RefCell::new((String::new(), Vec::new()));
}

fn shell_exec(hwnd: Option<HWND>, file: &str, verb: Option<&str>, params: Option<&str>, dir: Option<&str>) -> Result<(), String> {
    let f = wide(file);
    let v = verb.map(wide);
    let p = params.map(wide);
    let d = dir.map(wide);
    let mut info = SHELLEXECUTEINFOW {
        cbSize: std::mem::size_of::<SHELLEXECUTEINFOW>() as u32,
        fMask: SEE_MASK_INVOKEIDLIST | SEE_MASK_NOASYNC,
        hwnd: hwnd.unwrap_or_default(),
        lpVerb: v.as_ref().map(|v| PCWSTR(v.as_ptr())).unwrap_or(PCWSTR::null()),
        lpFile: PCWSTR(f.as_ptr()),
        lpParameters: p.as_ref().map(|v| PCWSTR(v.as_ptr())).unwrap_or(PCWSTR::null()),
        lpDirectory: d.as_ref().map(|v| PCWSTR(v.as_ptr())).unwrap_or(PCWSTR::null()),
        nShow: SW_SHOWNORMAL.0,
        ..Default::default()
    };
    unsafe { ShellExecuteExW(&mut info) }.map_err(|e| super::friendly_error(&e))
}

pub fn open(hwnd: Option<HWND>, path: &str) -> Result<(), String> {
    super::com_init();
    shell_exec(hwnd, path, None, None, None)
}

pub fn run_as_admin(hwnd: Option<HWND>, path: &str) -> Result<(), String> {
    super::com_init();
    shell_exec(hwnd, path, Some("runas"), None, None)
}

pub fn launch(hwnd: Option<HWND>, file: &str, params: &str, dir: &str) -> Result<(), String> {
    super::com_init();
    shell_exec(hwnd, file, None, Some(params), Some(dir))
}

pub fn launch_verb(hwnd: Option<HWND>, file: &str, params: &str, dir: &str, verb: &str) -> Result<(), String> {
    super::com_init();
    shell_exec(hwnd, file, Some(verb), Some(params), Some(dir))
}

fn extension_of(path: &str) -> String {
    let name = path.rsplit(['\\', '/']).next().unwrap_or(path);
    match name.rfind('.') {
        Some(i) if i > 0 => name[i..].to_string(),
        _ => String::new(),
    }
}

pub fn list_handlers(path: &str) -> Result<Vec<Handler>, String> {
    super::com_init();
    let ext = extension_of(path);
    if ext.is_empty() {
        return Ok(Vec::new());
    }
    let wext = wide(&ext);
    let mut out = Vec::new();
    let mut objs = Vec::new();
    unsafe {
        let en = SHAssocEnumHandlers(PCWSTR(wext.as_ptr()), ASSOC_FILTER_RECOMMENDED)
            .map_err(|e| super::friendly_error(&e))?;
        loop {
            let mut slot: [Option<IAssocHandler>; 1] = [None];
            let mut fetched = 0u32;
            if en.Next(&mut slot, Some(&mut fetched)).is_err() || fetched == 0 {
                break;
            }
            let Some(h) = slot[0].take() else { break };
            let name = h.GetUIName().map(take_pwstr).unwrap_or_default();
            let exe = h.GetName().map(take_pwstr).unwrap_or_default();
            if name.is_empty() {
                continue;
            }
            let mut icon_path = PWSTR::null();
            let mut icon_index = 0i32;
            let _ = h.GetIconLocation(&mut icon_path, &mut icon_index);
            let icon_file = take_pwstr(icon_path);
            let recommended = h.IsRecommended().is_ok();
            // de-duplicate by display name
            if out.iter().any(|x: &Handler| x.name == name) {
                continue;
            }
            out.push(Handler {
                id: objs.len() as u32,
                name,
                icon_file,
                icon_index,
                exe,
                recommended,
            });
            objs.push(h);
            if objs.len() >= 24 {
                break;
            }
        }
    }
    HANDLERS.with(|c| *c.borrow_mut() = (ext, objs));
    Ok(out)
}

fn take_pwstr(p: PWSTR) -> String {
    let s = from_wide_ptr(p);
    if !p.is_null() {
        unsafe { CoTaskMemFree(Some(p.0 as *const _)) };
    }
    s
}

fn data_object_for(path: &str) -> Result<IDataObject, String> {
    let w = wide(path);
    unsafe {
        let item: IShellItem = SHCreateItemFromParsingName(PCWSTR(w.as_ptr()), None)
            .map_err(|e| super::friendly_error(&e))?;
        item.BindToHandler(None, &BHID_DataObject).map_err(|e| super::friendly_error(&e))
    }
}

pub fn invoke_handler(id: u32, paths: &[String]) -> Result<(), String> {
    super::com_init();
    let handler = HANDLERS.with(|c| c.borrow().1.get(id as usize).cloned());
    let Some(h) = handler else {
        return Err("That app isn't available anymore. Try again.".into());
    };
    for p in paths {
        let dobj = data_object_for(p)?;
        unsafe { h.Invoke(&dobj) }.map_err(|e| super::friendly_error(&e))?;
    }
    Ok(())
}

pub fn open_with_dialog(hwnd: Option<HWND>, path: &str) -> Result<(), String> {
    super::com_init();
    let w = wide(path);
    let info = OPENASINFO {
        pcszFile: PCWSTR(w.as_ptr()),
        pcszClass: PCWSTR::null(),
        oaifInFlags: OAIF_ALLOW_REGISTRATION | OAIF_EXEC,
    };
    unsafe { SHOpenWithDialog(hwnd, &info) }.map_err(|e| super::friendly_error(&e))
}

pub fn properties(hwnd: Option<HWND>, path: &str) -> Result<(), String> {
    super::com_init();
    let w = wide(path);
    let ok = unsafe { SHObjectProperties(hwnd, SHOP_FILEPATH, PCWSTR(w.as_ptr()), PCWSTR::null()) };
    if ok.as_bool() {
        Ok(())
    } else {
        Err("Couldn't open Windows properties.".into())
    }
}

#[allow(dead_code)]
fn _assert_interface() {
    let _ = IAssocHandler::IID;
}

#[cfg(test)]
mod tests {
    #[test]
    fn open_with_apps_have_icons() {
        let f = std::env::temp_dir().join("quill-openwith.txt");
        std::fs::write(&f, b"hi").unwrap();
        let handlers = super::list_handlers(&f.to_string_lossy()).unwrap();
        assert!(!handlers.is_empty(), "Windows should know at least one app for .txt");
        let mut ok = 0;
        for h in &handlers {
            let png = crate::win::icons::app_icon(&h.icon_file, h.icon_index, &h.exe, 32);
            eprintln!("{:40} icon={} ({} #{} / {})", h.name, png.as_ref().map(|p| p.len()).unwrap_or(0), h.icon_file, h.icon_index, h.exe);
            if png.map(|p| p.len() > 100).unwrap_or(false) {
                ok += 1;
            }
        }
        assert_eq!(ok, handlers.len(), "every app should get a real icon");
    }
}
