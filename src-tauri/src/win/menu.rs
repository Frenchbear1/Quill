//! The full native Windows context menu, as a fallback behind Quill's own
//! menu ("More Windows options"). This is what exposes shell extensions
//! such as 7-Zip, Git, antivirus scanners and so on.

use super::wide;
use std::cell::RefCell;
use windows::core::{Interface, PCSTR, PCWSTR};
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, WPARAM};
use windows::Win32::System::Com::CoTaskMemFree;
use windows::Win32::UI::Shell::Common::ITEMIDLIST;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;

const CMIC_MASK_UNICODE: u32 = 0x0000_4000;
const FIRST_ID: u32 = 1;
const LAST_ID: u32 = 0x7FFF;
const SUBCLASS_ID: usize = 0x5155_494C; // "QUIL"

thread_local! {
    static ACTIVE: RefCell<Option<IContextMenu>> = const { RefCell::new(None) };
}

unsafe extern "system" fn subclass_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    _id: usize,
    _data: usize,
) -> LRESULT {
    if matches!(msg, WM_INITMENUPOPUP | WM_DRAWITEM | WM_MEASUREITEM | WM_MENUCHAR) {
        let handled = ACTIVE.with(|a| {
            let a = a.borrow();
            let Some(cm) = a.as_ref() else { return None };
            if let Ok(cm3) = cm.cast::<IContextMenu3>() {
                let mut res = LRESULT(0);
                if cm3.HandleMenuMsg2(msg, wparam, lparam, Some(&mut res)).is_ok() {
                    return Some(res);
                }
            } else if let Ok(cm2) = cm.cast::<IContextMenu2>() {
                if cm2.HandleMenuMsg(msg, wparam, lparam).is_ok() {
                    return Some(LRESULT(0));
                }
            }
            None
        });
        if let Some(r) = handled {
            return r;
        }
    }
    DefSubclassProc(hwnd, msg, wparam, lparam)
}

/// Install once on the main window so owner-drawn submenus (Send to, Open with…) populate.
pub fn install(hwnd: HWND) {
    unsafe {
        let _ = SetWindowSubclass(hwnd, Some(subclass_proc), SUBCLASS_ID, 0);
    }
}

struct Pidls(Vec<*mut ITEMIDLIST>);
impl Drop for Pidls {
    fn drop(&mut self) {
        for p in &self.0 {
            unsafe { CoTaskMemFree(Some(*p as *const _)) };
        }
    }
}

pub fn show(hwnd: HWND, paths: &[String], extended: bool) -> Result<(), String> {
    super::com_init();
    if paths.is_empty() {
        return Ok(());
    }
    unsafe {
        let mut pidls = Pidls(Vec::new());
        for p in paths {
            let w = wide(p);
            let mut pidl: *mut ITEMIDLIST = std::ptr::null_mut();
            SHParseDisplayName(PCWSTR(w.as_ptr()), None, &mut pidl, 0, None)
                .map_err(|e| super::friendly_error(&e))?;
            pidls.0.push(pidl);
        }
        let mut child: *mut ITEMIDLIST = std::ptr::null_mut();
        let folder: IShellFolder = SHBindToParent(pidls.0[0], Some(&mut child)).map_err(|e| super::friendly_error(&e))?;
        let children: Vec<*const ITEMIDLIST> = pidls
            .0
            .iter()
            .map(|&p| ILFindLastID(p) as *const ITEMIDLIST)
            .collect();
        let cm: IContextMenu = folder
            .GetUIObjectOf(hwnd, &children, None)
            .map_err(|e| super::friendly_error(&e))?;

        let menu = CreatePopupMenu().map_err(|e| e.message())?;
        let mut flags = CMF_NORMAL;
        if extended {
            flags |= CMF_EXTENDEDVERBS;
        }
        let hr = cm.QueryContextMenu(menu, 0, FIRST_ID, LAST_ID, flags);
        if hr.is_err() {
            let _ = DestroyMenu(menu);
            return Err("Couldn't build the Windows menu.".into());
        }

        let mut pt = POINT::default();
        let _ = GetCursorPos(&mut pt);
        ACTIVE.with(|a| *a.borrow_mut() = Some(cm.clone()));
        let cmd = TrackPopupMenuEx(menu, (TPM_RETURNCMD | TPM_RIGHTBUTTON).0, pt.x, pt.y, hwnd, None);
        ACTIVE.with(|a| *a.borrow_mut() = None);

        let id = cmd.0 as u32;
        if id >= FIRST_ID {
            let offset = (id - FIRST_ID) as usize;
            let info = CMINVOKECOMMANDINFOEX {
                cbSize: std::mem::size_of::<CMINVOKECOMMANDINFOEX>() as u32,
                fMask: CMIC_MASK_UNICODE | CMIC_MASK_PTINVOKE,
                hwnd,
                lpVerb: PCSTR(offset as *const u8),
                lpVerbW: PCWSTR(offset as *const u16),
                nShow: SW_SHOWNORMAL.0,
                ptInvoke: pt,
                ..Default::default()
            };
            let r = cm.InvokeCommand(&info as *const _ as *const CMINVOKECOMMANDINFO);
            let _ = DestroyMenu(menu);
            r.map_err(|e| super::friendly_error(&e))?;
        } else {
            let _ = DestroyMenu(menu);
        }
    }
    Ok(())
}
