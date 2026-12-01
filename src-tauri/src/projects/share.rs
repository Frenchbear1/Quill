//! Share (ported from Streamline): a ChatGPT prompt for one friendly web page that
//! walks a non-technical person through getting your project, plus an optional
//! zip of your copy (without dependencies, build output, .git or secrets).
//! Everything is saved in "_Share pages" in your projects folder.

use super::exclusions::Matcher;
use std::io::Write;
use std::path::{Path, PathBuf};

pub const SHARE_DIR: &str = "_Share pages";

pub fn safe_name(s: &str) -> String {
    let t: String = s.chars().map(|c| if "<>:\"/\\|?*".contains(c) || c.is_control() { '_' } else { c }).take(80).collect();
    let t = t.trim_end_matches(['.', ' ']).to_string();
    if t.is_empty() { "Project".into() } else { t }
}

pub fn share_dir(root: &Path) -> PathBuf {
    root.join(SHARE_DIR)
}

fn files(dir: &Path) -> (Vec<String>, u64) {
    let m = Matcher::new(&[]);
    let mut out = Vec::new();
    let mut bytes = 0;
    fn rec(base: &Path, rel: &str, m: &Matcher, out: &mut Vec<String>, bytes: &mut u64) {
        let Ok(rd) = std::fs::read_dir(base.join(rel)) else { return };
        for e in rd.flatten() {
            let name = e.file_name().to_string_lossy().into_owned();
            let r = if rel.is_empty() { name.clone() } else { format!("{rel}/{name}") };
            let Ok(ft) = e.file_type() else { continue };
            if name == ".git" || ft.is_symlink() || m.excluded(&r, ft.is_dir()) || (rel.is_empty() && (name == SHARE_DIR || name == "_Set aside")) {
                continue;
            }
            if ft.is_dir() {
                rec(base, &r, m, out, bytes);
            } else if ft.is_file() {
                *bytes += e.metadata().map(|m| m.len()).unwrap_or(0);
                out.push(r);
            }
        }
    }
    rec(dir, "", &m, &mut out, &mut bytes);
    (out, bytes)
}

/// Zip the project for sharing. Returns the zip's path.
pub fn zip(dir: &Path, root: &Path, name: &str) -> Result<String, String> {
    let (list, _) = files(dir);
    if list.is_empty() {
        return Err("There are no files to zip.".into());
    }
    if list.len() > 65_000 {
        return Err("The project has too many files to zip.".into());
    }
    let out_dir = share_dir(root);
    std::fs::create_dir_all(&out_dir).map_err(|e| e.to_string())?;
    let out = out_dir.join(format!("{}.zip", safe_name(name)));
    let tmp = out.with_extension("zip.part");
    {
        let f = std::fs::File::create(&tmp).map_err(|e| e.to_string())?;
        let mut z = zip::ZipWriter::new(std::io::BufWriter::new(f));
        let opts = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated).large_file(true);
        let top = safe_name(name);
        for rel in &list {
            let body = std::fs::read(dir.join(rel)).map_err(|e| format!("{rel}: {e}"))?;
            z.start_file(format!("{top}/{rel}"), opts).map_err(|e| e.to_string())?;
            z.write_all(&body).map_err(|e| e.to_string())?;
        }
        z.finish().map_err(|e| e.to_string())?;
    }
    std::fs::rename(&tmp, &out).map_err(|e| e.to_string())?;
    Ok(out.to_string_lossy().into_owned())
}

pub struct Choice {
    pub key: String,
    pub url: String,
}

pub fn prompt(dir: &Path, name: &str, chosen: &[Choice], device: &str, note: &str, how: &str, private: bool) -> String {
    let g = super::chat::gather(dir, 14_000, 120);
    let readme = g.blocks.iter().find(|b| b.to_lowercase().starts_with("----- file: readme")).cloned().unwrap_or_default();
    let zip_name = format!("{}.zip", safe_name(name));
    let mut lines = Vec::new();
    for c in chosen {
        match c.key.as_str() {
            "website" => lines.push(format!("- Website: {}", c.url)),
            "pages" => lines.push(format!("- GitHub Pages site: {}", c.url)),
            "release" => lines.push(format!("- Latest release (download page): {}", c.url)),
            "code" => {
                lines.push(format!("- The code on GitHub: {}", c.url));
                lines.push(format!("    one-click download of the code as a zip: {}/archive/HEAD.zip", c.url));
            }
            "zip" => lines.push(format!(
                "- A zip file I will send them together with this page, named exactly \"{zip_name}\". It contains a folder named \"{}\" with the project's files. (There is no link for it; refer to it as \"the zip file that came with this page\".)",
                safe_name(name)
            )),
            _ => {}
        }
        if private && (c.key == "release" || c.key == "code") {
            lines.push("    WARNING: the repository is private, so this link won't work for them. Do not rely on it.".into());
        }
    }
    let device = match device {
        "mac" => "a Mac",
        "phone" => "a phone or tablet",
        "any" => "not sure (could be Windows, Mac or a phone)",
        _ => "a Windows PC",
    };
    format!(
        "I want to share my project \"{name}\" with people who are NOT technical. They have never used GitHub, code, a terminal or a command prompt. I will send them ONE web page (an HTML file) that you write, and it must walk them through getting it and using it, step by step.\n\n\
=== WHAT I AM SHARING ===\n{}\n\n=== THEIR DEVICE ===\n{device}\n{}\n=== ABOUT THE PROJECT ===\n{how}\n\n{}\n\n=== FILES IN THE PROJECT (for context) ===\n{}\n\n\
=== WHAT I NEED ===\nWrite ONE complete, self-contained HTML page (inline CSS, no external files, no scripts that load anything) that:\n\
- starts with one sentence saying what \"{name}\" is and what it's for, in plain words\n\
- shows the SIMPLEST way to get it first, with big clear numbered steps, and only mentions other ways after that\n\
- uses the exact links above (never invent links or file names), and explains any warning a person would see (for example Windows SmartScreen \"Windows protected your PC\" → More info → Run anyway, or a browser asking to keep a download)\n\
- explains how to open and use it once they have it, and what to do if something goes wrong\n\
- is friendly, short, readable on a phone, and looks good (a calm color, large text, plenty of spacing)\n\
- never asks them to use a terminal, command prompt or code unless it's truly the only way, and then explains every keystroke\n\
Reply with ONLY the HTML in one ```html code block.\n",
        lines.join("\n"),
        if note.trim().is_empty() { String::new() } else { format!("\n=== A NOTE FROM ME ===\n{}\n", note.chars().take(1500).collect::<String>()) },
        if readme.is_empty() { String::new() } else { format!("=== README ===\n{readme}") },
        g.tree,
    )
}

/// Save the page ChatGPT wrote. Returns its path.
pub fn save_page(root: &Path, name: &str, reply: &str) -> Result<String, String> {
    let mut html = reply.trim().to_string();
    if let Some(i) = html.find("```") {
        let after = &html[i + 3..];
        let after = after.strip_prefix("html").or_else(|| after.strip_prefix("HTML")).unwrap_or(after);
        if let Some(j) = after.find("```") {
            html = after[..j].trim().to_string();
        }
    }
    let low = html.to_lowercase();
    if !(low.starts_with("<!doctype html") || low.starts_with("<html")) || !low.contains("</html>") {
        return Err("That doesn't look like a complete HTML page. Paste ChatGPT's whole reply (the ```html block).".into());
    }
    let dir = share_dir(root);
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let out = dir.join(format!("{} - How to get it.html", safe_name(name)));
    std::fs::write(&out, html).map_err(|e| e.to_string())?;
    Ok(out.to_string_lossy().into_owned())
}

#[cfg(test)]
mod tests {
    #[test]
    fn zips_and_saves_pages() {
        let base = std::env::temp_dir().join(format!("quill-share-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let dir = base.join("Proj");
        std::fs::create_dir_all(dir.join("node_modules")).unwrap();
        std::fs::write(dir.join("index.html"), "<h1>hi</h1>").unwrap();
        std::fs::write(dir.join(".env"), "SECRET=1").unwrap();
        std::fs::write(dir.join("node_modules/x.js"), "x").unwrap();
        let z = super::zip(&dir, &base, "Proj").unwrap();
        let a = zip::ZipArchive::new(std::fs::File::open(&z).unwrap()).unwrap();
        let names: Vec<String> = a.file_names().map(|n| n.unwrap().to_string()).collect();
        assert_eq!(names, vec!["Proj/index.html"]);
        assert!(super::save_page(&base, "Proj", "nope").is_err());
        let p = super::save_page(&base, "Proj", "Here:\n```html\n<!DOCTYPE html><html><body>Hi</body></html>\n```").unwrap();
        assert!(std::fs::read_to_string(p).unwrap().starts_with("<!DOCTYPE html>"));
        let _ = std::fs::remove_dir_all(&base);
    }
}
