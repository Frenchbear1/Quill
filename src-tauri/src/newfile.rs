//! What goes inside a brand-new file. Like Explorer's New menu, Quill uses the
//! "ShellNew" template the app registered (Word, Excel, PowerPoint…), and
//! falls back to a small valid document of its own when there isn't one.

use std::io::Write;

pub fn contents(ext: &str) -> Vec<u8> {
    let ext = ext.to_ascii_lowercase();
    #[cfg(windows)]
    if let Some(b) = shellnew::template(&ext) {
        return b;
    }
    match ext.as_str() {
        "docx" => docx(),
        "xlsx" => xlsx(),
        _ => Vec::new(),
    }
}

fn zip_of(files: &[(&str, &str)]) -> Vec<u8> {
    let mut buf = std::io::Cursor::new(Vec::new());
    {
        let mut z = zip::ZipWriter::new(&mut buf);
        let opts = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
        for (name, body) in files {
            if z.start_file(*name, opts).is_err() || z.write_all(body.as_bytes()).is_err() {
                return Vec::new();
            }
        }
        if z.finish().is_err() {
            return Vec::new();
        }
    }
    buf.into_inner()
}

const RELS: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="TARGET"/></Relationships>"#;

fn docx() -> Vec<u8> {
    zip_of(&[
        ("[Content_Types].xml", r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Override PartName="/word/document.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/></Types>"#),
        ("_rels/.rels", &RELS.replace("TARGET", "word/document.xml")),
        ("word/document.xml", r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:body><w:p/></w:body></w:document>"#),
    ])
}

fn xlsx() -> Vec<u8> {
    zip_of(&[
        ("[Content_Types].xml", r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Override PartName="/xl/workbook.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.sheet.main+xml"/><Override PartName="/xl/worksheets/sheet1.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.worksheet+xml"/></Types>"#),
        ("_rels/.rels", &RELS.replace("TARGET", "xl/workbook.xml")),
        ("xl/workbook.xml", r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><workbook xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><sheets><sheet name="Sheet1" sheetId="1" r:id="rId1"/></sheets></workbook>"#),
        ("xl/_rels/workbook.xml.rels", r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet" Target="worksheets/sheet1.xml"/></Relationships>"#),
        ("xl/worksheets/sheet1.xml", r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><sheetData/></worksheet>"#),
    ])
}

#[cfg(windows)]
mod shellnew {
    use crate::win::wide;
    use std::path::PathBuf;
    use windows::core::PCWSTR;
    use windows::Win32::System::Registry::{RegGetValueW, HKEY_CLASSES_ROOT, RRF_RT_ANY, RRF_RT_REG_BINARY, RRF_RT_REG_SZ, RRF_RT_REG_EXPAND_SZ, REG_ROUTINE_FLAGS};

    fn get(key: &str, name: &str, flags: REG_ROUTINE_FLAGS) -> Option<Vec<u8>> {
        let (k, n) = (wide(key), wide(name));
        let name_ptr = if name.is_empty() { PCWSTR::null() } else { PCWSTR(n.as_ptr()) };
        let mut size = 0u32;
        unsafe {
            RegGetValueW(HKEY_CLASSES_ROOT, PCWSTR(k.as_ptr()), name_ptr, flags, None, None, Some(&mut size)).ok().ok()?;
        }
        let mut buf = vec![0u8; size as usize + 2];
        let mut size = buf.len() as u32;
        unsafe {
            RegGetValueW(HKEY_CLASSES_ROOT, PCWSTR(k.as_ptr()), name_ptr, flags, None, Some(buf.as_mut_ptr() as *mut _), Some(&mut size)).ok().ok()?;
        }
        buf.truncate(size as usize);
        Some(buf)
    }

    fn get_str(key: &str, name: &str) -> Option<String> {
        let b = get(key, name, RRF_RT_REG_SZ | RRF_RT_REG_EXPAND_SZ)?;
        let w: Vec<u16> = b.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).take_while(|&c| c != 0).collect();
        Some(String::from_utf16_lossy(&w))
    }

    pub fn template(ext: &str) -> Option<Vec<u8>> {
        let dot = format!(".{ext}");
        let mut keys = Vec::new();
        if let Some(progid) = get_str(&dot, "").filter(|p| !p.is_empty()) {
            keys.push(format!("{dot}\\{progid}\\ShellNew"));
        }
        keys.push(format!("{dot}\\ShellNew"));
        for key in keys {
            if let Some(name) = get_str(&key, "FileName").filter(|s| !s.is_empty()) {
                let p = PathBuf::from(&name);
                let mut tries = vec![p.clone()];
                if p.is_relative() {
                    let windir = std::env::var("WINDIR").unwrap_or_else(|_| "C:\\Windows".into());
                    tries.push(PathBuf::from(&windir).join("ShellNew").join(&name));
                    for pf in ["ProgramFiles", "ProgramFiles(x86)"] {
                        if let Ok(base) = std::env::var(pf) {
                            tries.push(PathBuf::from(base).join("Microsoft Office\\root\\VFS\\Windows\\ShellNew").join(&name));
                        }
                    }
                }
                if let Some(bytes) = tries.iter().find_map(|t| std::fs::read(t).ok()) {
                    return Some(bytes);
                }
            }
            if let Some(b) = get(&key, "Data", RRF_RT_REG_BINARY) {
                return Some(b);
            }
            if get(&key, "NullFile", RRF_RT_ANY).is_some() {
                return Some(Vec::new());
            }
        }
        None
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn fallback_office_files_are_valid_zips() {
        for f in [super::docx(), super::xlsx()] {
            let z = zip::ZipArchive::new(std::io::Cursor::new(f)).expect("zip");
            assert!(z.len() >= 3);
        }
    }
}
