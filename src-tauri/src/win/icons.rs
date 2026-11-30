//! Native icons and thumbnails, converted to PNG for the web view.

use super::wide;
use windows::core::PCWSTR;
use windows::Win32::Foundation::SIZE;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::{DestroyIcon, GetIconInfo, HICON, ICONINFO};

/// Read a 32-bit HBITMAP into straight (non-premultiplied) RGBA.
unsafe fn bitmap_rgba(hbm: HBITMAP) -> Option<(u32, u32, Vec<u8>)> {
    let mut bm = BITMAP::default();
    if GetObjectW(hbm.into(), std::mem::size_of::<BITMAP>() as i32, Some(&mut bm as *mut _ as *mut _)) == 0 {
        return None;
    }
    let (w, h) = (bm.bmWidth.max(1) as u32, bm.bmHeight.unsigned_abs().max(1));
    let mut info = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: w as i32,
            biHeight: -(h as i32), // top-down
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            ..Default::default()
        },
        ..Default::default()
    };
    let mut buf = vec![0u8; (w * h * 4) as usize];
    let dc = CreateCompatibleDC(None);
    let lines = GetDIBits(dc, hbm, 0, h, Some(buf.as_mut_ptr() as *mut _), &mut info, DIB_RGB_COLORS);
    let _ = DeleteDC(dc);
    if lines == 0 {
        return None;
    }
    let has_alpha = buf.chunks_exact(4).any(|p| p[3] != 0);
    for p in buf.chunks_exact_mut(4) {
        p.swap(0, 2); // BGRA -> RGBA
        if !has_alpha {
            p[3] = 255;
        } else if p[3] != 0 && p[3] != 255 {
            // un-premultiply
            let a = p[3] as u32;
            for c in &mut p[..3] {
                *c = ((*c as u32 * 255 + a / 2) / a).min(255) as u8;
            }
        }
    }
    Some((w, h, buf))
}

fn encode_png(w: u32, h: u32, rgba: &[u8]) -> Option<Vec<u8>> {
    let mut out = Vec::with_capacity(rgba.len() / 3);
    {
        let mut enc = png::Encoder::new(&mut out, w, h);
        enc.set_color(png::ColorType::Rgba);
        enc.set_depth(png::BitDepth::Eight);
        enc.set_compression(png::Compression::Fast);
        let mut wr = enc.write_header().ok()?;
        wr.write_image_data(rgba).ok()?;
    }
    Some(out)
}

/// Thumbnail (or icon when `icon_only`) for any path via the shell, as PNG.
pub fn shell_image(path: &str, size: i32, icon_only: bool) -> Option<Vec<u8>> {
    super::com_init();
    let w = wide(path);
    unsafe {
        let factory: IShellItemImageFactory = SHCreateItemFromParsingName(PCWSTR(w.as_ptr()), None).ok()?;
        let flags = if icon_only { SIIGBF_ICONONLY } else { SIIGBF_THUMBNAILONLY | SIIGBF_BIGGERSIZEOK };
        let hbm = factory.GetImage(SIZE { cx: size, cy: size }, flags).ok()?;
        let res = bitmap_rgba(hbm);
        let _ = DeleteObject(hbm.into());
        let (bw, bh, rgba) = res?;
        encode_png(bw, bh, &rgba)
    }
}

unsafe fn icon_png(icon: HICON) -> Option<Vec<u8>> {
    let mut ii = ICONINFO::default();
    GetIconInfo(icon, &mut ii).ok()?;
    let res = if !ii.hbmColor.is_invalid() { bitmap_rgba(ii.hbmColor) } else { None };
    if !ii.hbmColor.is_invalid() {
        let _ = DeleteObject(ii.hbmColor.into());
    }
    if !ii.hbmMask.is_invalid() {
        let _ = DeleteObject(ii.hbmMask.into());
    }
    let (w, h, rgba) = res?;
    encode_png(w, h, &rgba)
}

fn expand_env(s: &str) -> String {
    if !s.contains('%') {
        return s.to_string();
    }
    use windows::Win32::System::Environment::ExpandEnvironmentStringsW;
    let w = wide(s);
    let mut buf = vec![0u16; 1024];
    let n = unsafe { ExpandEnvironmentStringsW(PCWSTR(w.as_ptr()), Some(&mut buf)) } as usize;
    if n == 0 || n > buf.len() {
        return s.to_string();
    }
    String::from_utf16_lossy(&buf[..n.saturating_sub(1)])
}

fn extract_icon(file: &str, index: i32, size: u32) -> Option<Vec<u8>> {
    let w = wide(file);
    unsafe {
        let mut large = HICON::default();
        let hr = SHDefExtractIconW(PCWSTR(w.as_ptr()), index, 0, Some(&mut large), None, size & 0xFFFF);
        if hr.is_err() || hr.0 == 1 || large.is_invalid() {
            return None;
        }
        let png = icon_png(large);
        let _ = DestroyIcon(large);
        png
    }
}

/// Icon for an "Open with" app. Tries, in order: the icon location Windows
/// reports (with %variables% expanded), the app's program file, and the
/// packaged (Store) app's own icon.
pub fn app_icon(location: &str, index: i32, exe: &str, size: u32) -> Option<Vec<u8>> {
    super::com_init();
    let loc = expand_env(location.trim().trim_matches('"'));
    if !loc.is_empty() && !loc.starts_with('@') {
        if let Some(p) = extract_icon(&loc, index, size) {
            return Some(p);
        }
        if let Some(p) = shell_image(&loc, size as i32, true) {
            return Some(p);
        }
    }
    let exe = expand_env(exe.trim().trim_matches('"'));
    if !exe.is_empty() {
        if std::path::Path::new(&exe).is_file() {
            if let Some(p) = shell_image(&exe, size as i32, true) {
                return Some(p);
            }
        }
        // Packaged apps: "Publisher.App_hash!App" lives under shell:AppsFolder.
        if let Some(p) = shell_image(&format!("shell:AppsFolder\\{exe}"), size as i32, true) {
            return Some(p);
        }
    }
    None
}
