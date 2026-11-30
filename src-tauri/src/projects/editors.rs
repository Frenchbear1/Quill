//! Code editors on this computer that can open a whole project folder.

use serde::Serialize;
use std::path::PathBuf;

#[derive(Serialize, Clone)]
pub struct Editor {
    pub id: &'static str,
    pub label: &'static str,
    pub exe: String,
}

const KNOWN: &[(&str, &str, &[&str])] = &[
    ("vscode", "Visual Studio Code", &["Microsoft VS Code/Code.exe"]),
    ("vscode-insiders", "VS Code Insiders", &["Microsoft VS Code Insiders/Code - Insiders.exe"]),
    ("cursor", "Cursor", &["cursor/Cursor.exe", "Cursor/Cursor.exe"]),
    ("windsurf", "Windsurf", &["Windsurf/Windsurf.exe"]),
    ("vscodium", "VSCodium", &["VSCodium/VSCodium.exe"]),
    ("zed", "Zed", &["Zed/Zed.exe", "Zed Editor/zed.exe"]),
    ("sublime", "Sublime Text", &["Sublime Text/sublime_text.exe", "Sublime Text 3/sublime_text.exe"]),
    ("androidstudio", "Android Studio", &["Android/Android Studio/bin/studio64.exe"]),
];

fn roots() -> Vec<PathBuf> {
    let env = |k: &str| std::env::var(k).ok().filter(|v| !v.is_empty()).map(PathBuf::from);
    [env("LOCALAPPDATA").map(|p| p.join("Programs")), env("ProgramFiles"), env("ProgramFiles(x86)"), env("LOCALAPPDATA")].into_iter().flatten().collect()
}

pub fn list() -> Vec<Editor> {
    if !cfg!(windows) {
        return Vec::new();
    }
    let roots = roots();
    let mut out: Vec<Editor> = KNOWN
        .iter()
        .filter_map(|(id, label, rels)| {
            let exe = rels.iter().flat_map(|r| roots.iter().map(move |b| b.join(r))).find(|p| p.is_file())?;
            Some(Editor { id, label, exe: exe.to_string_lossy().into_owned() })
        })
        .collect();
    // JetBrains IDEs (newest install of each)
    for (id, label, exe) in [("rider", "JetBrains Rider", "rider64.exe"), ("idea", "IntelliJ IDEA", "idea64.exe"), ("pycharm", "PyCharm", "pycharm64.exe"), ("webstorm", "WebStorm", "webstorm64.exe")] {
        for base in &roots {
            let jb = base.join("JetBrains");
            let Ok(rd) = std::fs::read_dir(&jb) else { continue };
            let mut dirs: Vec<PathBuf> = rd.flatten().map(|e| e.path()).collect();
            dirs.sort();
            if let Some(f) = dirs.iter().rev().map(|d| d.join("bin").join(exe)).find(|f| f.is_file()) {
                out.push(Editor { id, label, exe: f.to_string_lossy().into_owned() });
                break;
            }
        }
    }
    out
}

pub fn open(id: &str, folder: &str) -> Result<(), String> {
    let e = list().into_iter().find(|e| e.id == id).ok_or("That editor isn't installed.")?;
    std::process::Command::new(&e.exe).arg(folder).spawn().map(|_| ()).map_err(|x| x.to_string())
}
