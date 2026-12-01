//! Gallery (every photo and video you keep) and the Recycle Bin.

use crate::listing::read_dir_raw;
use crate::model::{Entry, A_HIDDEN, A_SYSTEM};
use std::path::{Path, PathBuf};

const PHOTO_EXTS: &[&str] = &[
    "jpg", "jpeg", "png", "gif", "webp", "heic", "heif", "bmp", "tif", "tiff", "avif", "jxl", "raw", "cr2", "cr3", "nef", "arw", "dng",
    "mp4", "mov", "m4v", "avi", "mkv", "webm", "wmv", "3gp",
];

/// Where photos live: Pictures, OneDrive's Pictures, iCloud Photos (deduplicated).
pub fn gallery_roots() -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = Vec::new();
    let mut add = |p: PathBuf| {
        if p.is_dir() && !v.iter().any(|x| p.starts_with(x)) {
            v.retain(|x| !x.starts_with(&p));
            v.push(p);
        }
    };
    if let Some(p) = dirs::picture_dir() {
        add(p);
    }
    for od in onedrive_dirs() {
        add(od.1.join("Pictures"));
    }
    if let Some(p) = icloud_photos() {
        add(p);
    }
    v
}

/// Every photo and video under the gallery folders, newest first. Online-only
/// cloud files are included (they show without a thumbnail until opened).
pub fn gallery(limit: usize) -> Vec<Entry> {
    let mut out: Vec<Entry> = Vec::new();
    let mut stack: Vec<(PathBuf, usize)> = gallery_roots().into_iter().map(|p| (p, 0)).collect();
    let mut dirs_seen = 0usize;
    while let Some((dir, depth)) = stack.pop() {
        dirs_seen += 1;
        if dirs_seen > 20_000 {
            break;
        }
        let Ok(list) = read_dir_raw(&dir.to_string_lossy()) else { continue };
        let parent = dir.to_string_lossy().into_owned();
        for mut e in list {
            if e.a & (A_HIDDEN | A_SYSTEM) != 0 || e.n.starts_with('.') {
                continue;
            }
            if e.d {
                if depth < 12 && !e.n.eq_ignore_ascii_case("node_modules") {
                    stack.push((dir.join(&e.n), depth + 1));
                }
                continue;
            }
            let ext = Path::new(&e.n).extension().map(|x| x.to_string_lossy().to_ascii_lowercase()).unwrap_or_default();
            if !PHOTO_EXTS.contains(&ext.as_str()) {
                continue;
            }
            e.p = Some(parent.clone());
            out.push(e);
        }
    }
    out.sort_by(|a, b| b.m.cmp(&a.m));
    out.truncate(limit);
    out
}

pub fn onedrive_dirs() -> Vec<(String, PathBuf)> {
    let mut v: Vec<(String, PathBuf)> = Vec::new();
    for key in ["OneDriveConsumer", "OneDrive", "OneDriveCommercial"] {
        if let Ok(p) = std::env::var(key) {
            let p = PathBuf::from(p);
            if p.is_dir() && !v.iter().any(|x| x.1 == p) {
                let name = p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| "OneDrive".into());
                v.push((name, p));
            }
        }
    }
    // Other OneDrive folders in the home folder ("OneDrive - Contoso").
    if let Some(home) = dirs::home_dir() {
        if let Ok(rd) = std::fs::read_dir(&home) {
            for e in rd.flatten() {
                let n = e.file_name().to_string_lossy().into_owned();
                let p = e.path();
                if (n == "OneDrive" || n.starts_with("OneDrive - ")) && p.is_dir() && !v.iter().any(|x| x.1 == p) {
                    v.push((n, p));
                }
            }
        }
    }
    v
}

pub fn icloud_drive() -> Option<PathBuf> {
    let p = dirs::home_dir()?.join("iCloudDrive");
    p.is_dir().then_some(p)
}

pub fn icloud_photos() -> Option<PathBuf> {
    // iCloud for Windows has used several spots over the years: "iCloudPhotos" in your
    // user folder (current app), and "iCloud Photos" in Pictures or the user folder.
    let home = dirs::home_dir()?;
    let mut tries = vec![home.join("iCloudPhotos").join("Photos"), home.join("iCloudPhotos")];
    if let Some(pics) = dirs::picture_dir() {
        tries.push(pics.join("iCloud Photos").join("Photos"));
        tries.push(pics.join("iCloud Photos"));
        tries.push(pics.join("iCloudPhotos"));
    }
    tries.push(home.join("iCloud Photos").join("Photos"));
    tries.push(home.join("iCloud Photos"));
    tries.into_iter().find(|p| p.is_dir())
}

// ------------------------------------------------------------------ Recycle Bin

fn bin_key(it: &trash::TrashItem) -> String {
    format!("{}|{}", it.original_path().to_string_lossy(), it.time_deleted)
}

pub fn bin_list() -> Result<Vec<Entry>, String> {
    let items = trash::os_limited::list().map_err(|e| e.to_string())?;
    let mut out = Vec::with_capacity(items.len());
    for it in &items {
        let (size, dir) = match trash::os_limited::metadata(it) {
            Ok(m) => match m.size {
                trash::TrashItemSize::Bytes(b) => (b, false),
                trash::TrashItemSize::Entries(_) => (0, true),
            },
            Err(_) => (0, false),
        };
        out.push(Entry {
            n: it.name.to_string_lossy().into_owned(),
            d: dir,
            s: size,
            m: it.time_deleted * 1000,
            p: Some(it.original_parent.to_string_lossy().into_owned()),
            r: Some(bin_key(it)),
            ..Default::default()
        });
    }
    out.sort_by(|a, b| b.m.cmp(&a.m));
    Ok(out)
}

fn pick(keys: &[String]) -> Result<Vec<trash::TrashItem>, String> {
    let all = trash::os_limited::list().map_err(|e| e.to_string())?;
    Ok(all.into_iter().filter(|it| keys.contains(&bin_key(it))).collect())
}

pub fn bin_restore(keys: &[String]) -> Result<usize, String> {
    let items = pick(keys)?;
    let n = items.len();
    trash::os_limited::restore_all(items).map_err(|e| match e {
        trash::Error::RestoreCollision { path, .. } => format!("{} already exists, so it wasn't restored.", path.to_string_lossy()),
        other => other.to_string(),
    })?;
    Ok(n)
}

pub fn bin_purge(keys: Option<&[String]>) -> Result<usize, String> {
    let items = match keys {
        Some(k) => pick(k)?,
        None => trash::os_limited::list().map_err(|e| e.to_string())?,
    };
    let n = items.len();
    trash::os_limited::purge_all(items).map_err(|e| e.to_string())?;
    Ok(n)
}
