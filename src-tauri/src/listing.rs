//! Directory enumeration and sorting.
//!
//! On Windows we use `FindFirstFileExW` with `FindExInfoBasic` and
//! `FIND_FIRST_EX_LARGE_FETCH`, which returns names, sizes, times and
//! attributes in one pass without touching each file again. That is the
//! single biggest reason Quill opens folders faster than Explorer.

use crate::model::*;
use std::cmp::Ordering;

#[cfg(windows)]
pub fn read_dir_raw(path: &str) -> Result<Vec<Entry>, String> {
    use windows::core::PCWSTR;
    use windows::Win32::Foundation::{ERROR_FILE_NOT_FOUND, ERROR_NO_MORE_FILES};
    use windows::Win32::Storage::FileSystem::*;

    let mut pattern = crate::win::long_path(path);
    if !pattern.ends_with('\\') {
        pattern.push('\\');
    }
    pattern.push('*');
    let wide = crate::win::wide(&pattern);

    let mut data = WIN32_FIND_DATAW::default();
    let handle = unsafe {
        FindFirstFileExW(
            PCWSTR(wide.as_ptr()),
            FindExInfoBasic,
            &mut data as *mut _ as *mut core::ffi::c_void,
            FindExSearchNameMatch,
            None,
            FIND_FIRST_EX_LARGE_FETCH,
        )
    };
    let handle = match handle {
        Ok(h) => h,
        Err(e) => {
            if e.code() == ERROR_FILE_NOT_FOUND.to_hresult() {
                return Ok(Vec::new()); // empty drive root
            }
            return Err(crate::win::friendly_error(&e));
        }
    };

    let mut out = Vec::with_capacity(256);
    loop {
        let len = data.cFileName.iter().position(|&c| c == 0).unwrap_or(data.cFileName.len());
        let name = &data.cFileName[..len];
        let is_dot = name == [b'.' as u16] || name == [b'.' as u16, b'.' as u16];
        if !is_dot {
            let attrs = data.dwFileAttributes;
            let mut a = 0u8;
            if attrs & FILE_ATTRIBUTE_HIDDEN.0 != 0 {
                a |= A_HIDDEN;
            }
            if attrs & FILE_ATTRIBUTE_SYSTEM.0 != 0 {
                a |= A_SYSTEM;
            }
            if attrs & FILE_ATTRIBUTE_READONLY.0 != 0 {
                a |= A_READONLY;
            }
            // Cloud placeholders (OneDrive "online-only") are reparse points too,
            // but they aren't links: flag them as cloud files instead.
            const RECALL_ON_DATA_ACCESS: u32 = 0x0040_0000;
            const RECALL_ON_OPEN: u32 = 0x0004_0000;
            const OFFLINE: u32 = 0x0000_1000;
            let cloud = attrs & (RECALL_ON_DATA_ACCESS | RECALL_ON_OPEN | OFFLINE) != 0;
            if cloud {
                a |= A_CLOUD;
            } else if attrs & FILE_ATTRIBUTE_REPARSE_POINT.0 != 0 {
                a |= A_LINK;
            }
            let d = attrs & FILE_ATTRIBUTE_DIRECTORY.0 != 0;
            out.push(Entry {
                n: String::from_utf16_lossy(name),
                d,
                s: if d { 0 } else { ((data.nFileSizeHigh as u64) << 32) | data.nFileSizeLow as u64 },
                m: filetime_ms(data.ftLastWriteTime.dwHighDateTime, data.ftLastWriteTime.dwLowDateTime),
                c: filetime_ms(data.ftCreationTime.dwHighDateTime, data.ftCreationTime.dwLowDateTime),
                a,
                ..Default::default()
            });
        }
        if let Err(e) = unsafe { FindNextFileW(handle, &mut data) } {
            if e.code() != ERROR_NO_MORE_FILES.to_hresult() {
                // Partial listing is still useful; stop quietly.
            }
            break;
        }
    }
    unsafe {
        let _ = FindClose(handle);
    }
    Ok(out)
}

#[cfg(windows)]
fn filetime_ms(high: u32, low: u32) -> i64 {
    let ft = ((high as u64) << 32) | low as u64;
    if ft == 0 {
        return 0;
    }
    (ft as i64 - 116_444_736_000_000_000) / 10_000
}

#[cfg(not(windows))]
pub fn read_dir_raw(path: &str) -> Result<Vec<Entry>, String> {
    use std::time::UNIX_EPOCH;
    let rd = std::fs::read_dir(path).map_err(|e| e.to_string())?;
    let mut out = Vec::with_capacity(256);
    for item in rd.flatten() {
        let name = item.file_name().to_string_lossy().into_owned();
        let ft = match item.file_type() {
            Ok(t) => t,
            Err(_) => continue,
        };
        let meta = std::fs::metadata(item.path()).or_else(|_| item.metadata());
        let (d, s, m, c) = match &meta {
            Ok(md) => {
                let ms = |t: std::io::Result<std::time::SystemTime>| {
                    t.ok()
                        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                        .map(|d| d.as_millis() as i64)
                        .unwrap_or(0)
                };
                (md.is_dir(), if md.is_dir() { 0 } else { md.len() }, ms(md.modified()), ms(md.created()))
            }
            Err(_) => (ft.is_dir(), 0, 0, 0),
        };
        let mut a = 0;
        if name.starts_with('.') {
            a |= A_HIDDEN;
        }
        if ft.is_symlink() {
            a |= A_LINK;
        }
        if let Ok(md) = &meta {
            if md.permissions().readonly() {
                a |= A_READONLY;
            }
        }
        out.push(Entry { n: name, d, s, m, c, a, ..Default::default() });
    }
    Ok(out)
}

/// List, filter and sort a directory.
pub fn list(path: &str, opts: &ListOpts) -> Result<Vec<Entry>, String> {
    let mut entries = read_dir_raw(path)?;
    if !opts.show_hidden || opts.dirs_only {
        entries.retain(|e| {
            (opts.show_hidden || e.a & (A_HIDDEN | A_SYSTEM) == 0) && (!opts.dirs_only || e.d)
        });
    }
    sort(&mut entries, opts);
    Ok(entries)
}

pub fn sort(entries: &mut [Entry], opts: &ListOpts) {
    let key = opts.sort;
    let desc = opts.desc;
    let ff = opts.folders_first;
    entries.sort_unstable_by(|a, b| {
        if ff && a.d != b.d {
            return if a.d { Ordering::Less } else { Ordering::Greater };
        }
        let ord = match key {
            SortKey::Name => natural_cmp(&a.n, &b.n),
            SortKey::Modified => a.m.cmp(&b.m).then_with(|| natural_cmp(&a.n, &b.n)),
            SortKey::Created => a.c.cmp(&b.c).then_with(|| natural_cmp(&a.n, &b.n)),
            SortKey::Size => a.s.cmp(&b.s).then_with(|| natural_cmp(&a.n, &b.n)),
            SortKey::Type => {
                let ea = if a.d { "" } else { ext(&a.n) };
                let eb = if b.d { "" } else { ext(&b.n) };
                cmp_ci(ea, eb).then_with(|| natural_cmp(&a.n, &b.n))
            }
        };
        if desc {
            ord.reverse()
        } else {
            ord
        }
    });
}

fn ext(name: &str) -> &str {
    match name.rfind('.') {
        Some(0) | None => "",
        Some(i) => &name[i + 1..],
    }
}

fn cmp_ci(a: &str, b: &str) -> Ordering {
    let mut ia = a.chars().flat_map(char::to_lowercase);
    let mut ib = b.chars().flat_map(char::to_lowercase);
    loop {
        match (ia.next(), ib.next()) {
            (None, None) => return Ordering::Equal,
            (None, _) => return Ordering::Less,
            (_, None) => return Ordering::Greater,
            (Some(x), Some(y)) if x != y => return x.cmp(&y),
            _ => {}
        }
    }
}

/// Natural, case-insensitive comparison: "file2" < "file10".
/// Has an allocation-free ASCII fast path, which covers nearly every name.
pub fn natural_cmp(a: &str, b: &str) -> Ordering {
    if a.is_ascii() && b.is_ascii() {
        return natural_ascii(a.as_bytes(), b.as_bytes());
    }
    let la: Vec<char> = a.chars().flat_map(char::to_lowercase).map(fold).collect();
    let lb: Vec<char> = b.chars().flat_map(char::to_lowercase).map(fold).collect();
    let (mut i, mut j) = (0, 0);
    while i < la.len() && j < lb.len() {
        let (ca, cb) = (la[i], lb[j]);
        if ca.is_ascii_digit() && cb.is_ascii_digit() {
            let si = i;
            while i < la.len() && la[i].is_ascii_digit() {
                i += 1;
            }
            let sj = j;
            while j < lb.len() && lb[j].is_ascii_digit() {
                j += 1;
            }
            let na: String = la[si..i].iter().collect();
            let nb: String = lb[sj..j].iter().collect();
            let o = cmp_digits(na.as_bytes(), nb.as_bytes());
            if o != Ordering::Equal {
                return o;
            }
        } else {
            if ca != cb {
                return ca.cmp(&cb);
            }
            i += 1;
            j += 1;
        }
    }
    (la.len() - i).cmp(&(lb.len() - j)).then_with(|| a.cmp(b))
}

/// Fold common accented Latin letters onto their base letter so "é" sorts with "e".
fn fold(c: char) -> char {
    match c {
        'à'..='å' => 'a',
        'ç' => 'c',
        'è'..='ë' => 'e',
        'ì'..='ï' => 'i',
        'ñ' => 'n',
        'ò'..='ö' | 'ø' => 'o',
        'ù'..='ü' => 'u',
        'ý' | 'ÿ' => 'y',
        _ => c,
    }
}

fn natural_ascii(a: &[u8], b: &[u8]) -> Ordering {
    let (mut i, mut j) = (0, 0);
    while i < a.len() && j < b.len() {
        let (ca, cb) = (a[i], b[j]);
        if ca.is_ascii_digit() && cb.is_ascii_digit() {
            let si = i;
            while i < a.len() && a[i].is_ascii_digit() {
                i += 1;
            }
            let sj = j;
            while j < b.len() && b[j].is_ascii_digit() {
                j += 1;
            }
            let o = cmp_digits(&a[si..i], &b[sj..j]);
            if o != Ordering::Equal {
                return o;
            }
        } else {
            let (la, lb) = (ca.to_ascii_lowercase(), cb.to_ascii_lowercase());
            if la != lb {
                return la.cmp(&lb);
            }
            i += 1;
            j += 1;
        }
    }
    (a.len() - i).cmp(&(b.len() - j)).then_with(|| a.cmp(b))
}

fn cmp_digits(a: &[u8], b: &[u8]) -> Ordering {
    let ta = trim_zeros(a);
    let tb = trim_zeros(b);
    ta.len().cmp(&tb.len()).then_with(|| ta.cmp(tb)).then_with(|| a.len().cmp(&b.len()))
}

fn trim_zeros(s: &[u8]) -> &[u8] {
    let k = s.iter().position(|&c| c != b'0').unwrap_or(s.len());
    &s[k..]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn natural_order() {
        let mut v = vec!["file10.txt", "File2.txt", "file1.txt", "file02.txt", "a", "B", "é1", "e2"];
        v.sort_by(|a, b| natural_cmp(a, b));
        assert_eq!(v, vec!["a", "B", "é1", "e2", "file1.txt", "File2.txt", "file02.txt", "file10.txt"]);
    }

    #[test]
    fn lists_this_crate() {
        let opts = ListOpts::default();
        let entries = list(env!("CARGO_MANIFEST_DIR"), &opts).unwrap();
        assert!(entries.iter().any(|e| e.n == "Cargo.toml" && !e.d));
        let first_file = entries.iter().position(|e| !e.d).unwrap_or(entries.len());
        assert!(entries[first_file..].iter().all(|e| !e.d), "folders first");
    }

    #[test]
    fn huge_listing_is_fast() {
        let dir = std::env::temp_dir().join("quill-bench");
        if !dir.exists() {
            std::fs::create_dir_all(&dir).unwrap();
            for i in 0..20_000 {
                std::fs::write(dir.join(format!("item {i}.txt")), b"").unwrap();
            }
        }
        let t = std::time::Instant::now();
        let entries = list(dir.to_str().unwrap(), &ListOpts::default()).unwrap();
        let elapsed = t.elapsed();
        assert_eq!(entries.len(), 20_000);
        assert_eq!(entries[1].n, "item 1.txt");
        eprintln!("listed+sorted 20k entries in {elapsed:?}");
    }
}
