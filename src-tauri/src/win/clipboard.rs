//! Explorer-compatible file clipboard (CF_HDROP + "Preferred DropEffect"),
//! so copying in Quill and pasting in Explorer (and vice versa) just works.

use super::wide;
use windows::core::PCWSTR;
use windows::Win32::Foundation::{HANDLE, HGLOBAL, POINT};
use windows::Win32::System::DataExchange::*;
use windows::Win32::System::Memory::{GlobalAlloc, GlobalLock, GlobalUnlock, GHND};
use windows::Win32::System::Ole::CF_HDROP;
use windows::Win32::UI::Shell::{DragQueryFileW, DROPFILES, HDROP};

const DROPEFFECT_COPY: u32 = 1;
const DROPEFFECT_MOVE: u32 = 2;

fn drop_effect_format() -> u32 {
    let name = wide("Preferred DropEffect");
    unsafe { RegisterClipboardFormatW(PCWSTR(name.as_ptr())) }
}

struct Opened;
impl Opened {
    fn open() -> Result<Self, String> {
        for _ in 0..10 {
            if unsafe { OpenClipboard(None) }.is_ok() {
                return Ok(Opened);
            }
            std::thread::sleep(std::time::Duration::from_millis(15));
        }
        Err("The clipboard is busy. Try again.".into())
    }
}
impl Drop for Opened {
    fn drop(&mut self) {
        unsafe {
            let _ = CloseClipboard();
        }
    }
}

unsafe fn global_with(bytes: &[u8]) -> Result<HGLOBAL, String> {
    let h = GlobalAlloc(GHND, bytes.len()).map_err(|e| e.message())?;
    let p = GlobalLock(h) as *mut u8;
    if p.is_null() {
        return Err("Out of memory".into());
    }
    std::ptr::copy_nonoverlapping(bytes.as_ptr(), p, bytes.len());
    let _ = GlobalUnlock(h);
    Ok(h)
}

pub fn set_files(paths: &[String], cut: bool) -> Result<(), String> {
    // DROPFILES header followed by a double-NUL-terminated list of wide paths.
    let header = std::mem::size_of::<DROPFILES>();
    let mut list: Vec<u16> = Vec::new();
    for p in paths {
        list.extend(p.encode_utf16());
        list.push(0);
    }
    list.push(0);
    let mut bytes = vec![0u8; header + list.len() * 2];
    let df = DROPFILES {
        pFiles: header as u32,
        pt: POINT { x: 0, y: 0 },
        fNC: false.into(),
        fWide: true.into(),
    };
    unsafe {
        std::ptr::copy_nonoverlapping(&df as *const _ as *const u8, bytes.as_mut_ptr(), header);
        std::ptr::copy_nonoverlapping(list.as_ptr() as *const u8, bytes.as_mut_ptr().add(header), list.len() * 2);
    }
    let effect = if cut { DROPEFFECT_MOVE } else { DROPEFFECT_COPY | 4 };
    let _guard = Opened::open()?;
    unsafe {
        EmptyClipboard().map_err(|e| e.message())?;
        let h = global_with(&bytes)?;
        SetClipboardData(CF_HDROP.0 as u32, Some(HANDLE(h.0))).map_err(|e| e.message())?;
        let h2 = global_with(&effect.to_le_bytes())?;
        SetClipboardData(drop_effect_format(), Some(HANDLE(h2.0))).map_err(|e| e.message())?;
    }
    Ok(())
}

/// Returns (paths, is_cut).
pub fn get_files() -> Result<(Vec<String>, bool), String> {
    if unsafe { IsClipboardFormatAvailable(CF_HDROP.0 as u32) }.is_err() {
        return Ok((Vec::new(), false));
    }
    let _guard = Opened::open()?;
    let mut paths = Vec::new();
    let mut cut = false;
    unsafe {
        if let Ok(h) = GetClipboardData(CF_HDROP.0 as u32) {
            let hdrop = HDROP(h.0);
            let count = DragQueryFileW(hdrop, 0xFFFF_FFFF, None);
            for i in 0..count {
                let len = DragQueryFileW(hdrop, i, None) as usize;
                let mut buf = vec![0u16; len + 1];
                DragQueryFileW(hdrop, i, Some(&mut buf));
                paths.push(String::from_utf16_lossy(&buf[..len]));
            }
        }
        if let Ok(h) = GetClipboardData(drop_effect_format()) {
            let p = GlobalLock(HGLOBAL(h.0)) as *const u32;
            if !p.is_null() {
                cut = (*p & DROPEFFECT_MOVE) != 0 && (*p & DROPEFFECT_COPY) == 0;
                let _ = GlobalUnlock(HGLOBAL(h.0));
            }
        }
    }
    Ok((paths, cut))
}

pub fn has_files() -> bool {
    unsafe { IsClipboardFormatAvailable(CF_HDROP.0 as u32) }.is_ok()
}

pub fn clear() {
    if let Ok(_g) = Opened::open() {
        unsafe {
            let _ = EmptyClipboard();
        }
    }
}
