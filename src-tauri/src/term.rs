//! Built-in terminal: real shells on a pseudo-console (ConPTY on Windows),
//! drawn by xterm.js in the UI.

use portable_pty::{native_pty_system, Child, CommandBuilder, MasterPty, PtySize};
use serde::Serialize;
use std::collections::HashMap;
use std::io::{Read, Write};
use std::path::Path;
use std::sync::Mutex;
use tauri::ipc::Channel;

#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct Shell {
    pub id: String,
    pub name: String,
    pub program: String,
}

#[derive(Serialize, Clone)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum Msg {
    Data { data: String },
    Exit { code: u32 },
}

struct Session {
    master: Box<dyn MasterPty + Send>,
    writer: Box<dyn Write + Send>,
    child: Box<dyn Child + Send + Sync>,
}

#[derive(Default)]
pub struct Terms {
    sessions: Mutex<HashMap<u32, Session>>,
}

fn which(exe: &str) -> Option<String> {
    let path = std::env::var_os("PATH")?;
    for dir in std::env::split_paths(&path) {
        let p = dir.join(exe);
        if p.is_file() {
            return Some(p.to_string_lossy().into_owned());
        }
    }
    None
}

/// Shells installed on this computer, best first.
pub fn shells() -> Vec<Shell> {
    let mut out = Vec::new();
    let mut add = |id: &str, name: &str, program: Option<String>| {
        if let Some(p) = program {
            out.push(Shell { id: id.into(), name: name.into(), program: p });
        }
    };
    if cfg!(windows) {
        let pf = std::env::var("ProgramFiles").unwrap_or_else(|_| r"C:\Program Files".into());
        let sys = std::env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".into());
        add(
            "pwsh",
            "PowerShell 7",
            which("pwsh.exe").or_else(|| Some(format!(r"{pf}\PowerShell\7\pwsh.exe")).filter(|p| Path::new(p).is_file())),
        );
        add(
            "powershell",
            "Windows PowerShell",
            Some(format!(r"{sys}\System32\WindowsPowerShell\v1.0\powershell.exe")).filter(|p| Path::new(p).is_file()).or_else(|| which("powershell.exe")),
        );
        add("cmd", "Command Prompt", Some(format!(r"{sys}\System32\cmd.exe")).filter(|p| Path::new(p).is_file()).or_else(|| which("cmd.exe")));
        add("gitbash", "Git Bash", Some(format!(r"{pf}\Git\bin\bash.exe")).filter(|p| Path::new(p).is_file()));
        add("wsl", "WSL", Some(format!(r"{sys}\System32\wsl.exe")).filter(|p| Path::new(p).is_file()));
    } else {
        let sh = std::env::var("SHELL").ok().filter(|p| Path::new(p).is_file());
        add("default", "Shell", sh);
        add("bash", "Bash", which("bash"));
        add("zsh", "Zsh", which("zsh"));
        add("sh", "sh", which("sh"));
    }
    // De-duplicate identical programs (e.g. $SHELL is bash)
    let mut seen = std::collections::HashSet::new();
    out.retain(|s| seen.insert(s.program.to_lowercase()));
    out
}

/// Program + arguments to start `shell`, optionally running `command` first
/// and then staying open.
pub fn launch_args(shell: &Shell, command: Option<&str>) -> Vec<String> {
    let cmd = command.map(str::trim).filter(|c| !c.is_empty());
    match shell.id.as_str() {
        "pwsh" | "powershell" => match cmd {
            Some(c) => vec!["-NoLogo".into(), "-NoExit".into(), "-Command".into(), c.into()],
            None => vec!["-NoLogo".into()],
        },
        "cmd" => match cmd {
            Some(c) => vec!["/K".into(), c.into()],
            None => vec![],
        },
        "wsl" => match cmd {
            Some(c) => vec!["-e".into(), "bash".into(), "-lic".into(), format!("{c}; exec bash -li")],
            None => vec![],
        },
        _ => match cmd {
            Some(c) => vec!["-lic".into(), format!("{c}; exec \"${{SHELL:-bash}}\" -li")],
            None => vec!["-li".into()],
        },
    }
}

impl Terms {
    pub fn spawn(
        &self,
        id: u32,
        shell: &Shell,
        cwd: &str,
        command: Option<&str>,
        cols: u16,
        rows: u16,
        out: Channel<Msg>,
    ) -> Result<(), String> {
        let pair = native_pty_system()
            .openpty(PtySize { rows: rows.max(2), cols: cols.max(10), pixel_width: 0, pixel_height: 0 })
            .map_err(|e| format!("Couldn't start a terminal: {e}"))?;
        let mut cmd = CommandBuilder::new(&shell.program);
        cmd.args(launch_args(shell, command));
        if Path::new(cwd).is_dir() {
            cmd.cwd(cwd);
        }
        cmd.env("TERM", "xterm-256color");
        cmd.env("COLORTERM", "truecolor");
        cmd.env("TERM_PROGRAM", "Quill");
        let child = pair.slave.spawn_command(cmd).map_err(|e| format!("Couldn't start {}: {e}", shell.name))?;
        drop(pair.slave);
        let mut reader = pair.master.try_clone_reader().map_err(|e| e.to_string())?;
        let writer = pair.master.take_writer().map_err(|e| e.to_string())?;
        self.sessions.lock().unwrap().insert(id, Session { master: pair.master, writer, child });

        // Stream output. Bytes are decoded as UTF-8, carrying any character
        // split across two reads over to the next one.
        std::thread::Builder::new()
            .name(format!("quill-term-{id}"))
            .spawn(move || {
                let mut buf = vec![0u8; 32 * 1024];
                let mut carry: Vec<u8> = Vec::new();
                loop {
                    match reader.read(&mut buf) {
                        Ok(0) | Err(_) => break,
                        Ok(n) => {
                            carry.extend_from_slice(&buf[..n]);
                            let valid = match std::str::from_utf8(&carry) {
                                Ok(_) => carry.len(),
                                Err(e) if e.error_len().is_none() => e.valid_up_to(),
                                Err(_) => carry.len(),
                            };
                            let text = String::from_utf8_lossy(&carry[..valid]).into_owned();
                            carry.drain(..valid);
                            if !text.is_empty() && out.send(Msg::Data { data: text }).is_err() {
                                break;
                            }
                        }
                    }
                }
                let _ = out.send(Msg::Exit { code: 0 });
            })
            .map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn write(&self, id: u32, data: &str) -> Result<(), String> {
        let mut s = self.sessions.lock().unwrap();
        let sess = s.get_mut(&id).ok_or("That terminal has closed.")?;
        sess.writer.write_all(data.as_bytes()).map_err(|e| e.to_string())?;
        sess.writer.flush().map_err(|e| e.to_string())
    }

    pub fn resize(&self, id: u32, cols: u16, rows: u16) {
        if let Some(sess) = self.sessions.lock().unwrap().get(&id) {
            let _ = sess.master.resize(PtySize { rows: rows.max(2), cols: cols.max(10), pixel_width: 0, pixel_height: 0 });
        }
    }

    pub fn kill(&self, id: u32) {
        if let Some(mut sess) = self.sessions.lock().unwrap().remove(&id) {
            let _ = sess.child.kill();
        }
    }

    pub fn kill_all(&self) {
        let ids: Vec<u32> = self.sessions.lock().unwrap().keys().copied().collect();
        for id in ids {
            self.kill(id);
        }
    }
}

/// Open an elevated terminal window (Windows asks for permission first).
#[cfg(windows)]
pub fn open_admin(shell: &Shell, cwd: &str, command: Option<&str>) -> Result<(), String> {
    fn quote(a: &str) -> String {
        if a.is_empty() || a.contains([' ', '"', '\t', ';', '&']) {
            format!("\"{}\"", a.replace('"', "\\\""))
        } else {
            a.to_string()
        }
    }
    // PowerShell starts elevated sessions in System32, so set the folder explicitly.
    let mut args = launch_args(shell, command);
    if matches!(shell.id.as_str(), "pwsh" | "powershell") {
        let go = format!("Set-Location -LiteralPath '{}'", cwd.replace('\'', "''"));
        args = match command.map(str::trim).filter(|c| !c.is_empty()) {
            Some(c) => vec!["-NoLogo".into(), "-NoExit".into(), "-Command".into(), format!("{go}; {c}")],
            None => vec!["-NoLogo".into(), "-NoExit".into(), "-Command".into(), go],
        };
    } else if shell.id == "cmd" {
        let go = format!("cd /d \"{cwd}\"");
        args = match command.map(str::trim).filter(|c| !c.is_empty()) {
            Some(c) => vec!["/K".into(), format!("{go} && {c}")],
            None => vec!["/K".into(), go],
        };
    }
    let joined = args.iter().map(|a| quote(a)).collect::<Vec<_>>().join(" ");
    // Prefer Windows Terminal; fall back to the shell's own window.
    let wt = format!("-d {} {} {}", quote(cwd), quote(&shell.program), joined);
    if which("wt.exe").is_some() && crate::win::shell::launch_verb(None, "wt.exe", &wt, cwd, "runas").is_ok() {
        return Ok(());
    }
    crate::win::shell::launch_verb(None, &shell.program, &joined, cwd, "runas")
}

#[cfg(not(windows))]
pub fn open_admin(_shell: &Shell, _cwd: &str, _command: Option<&str>) -> Result<(), String> {
    Err("Admin terminals are only available on Windows.".into())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{Arc, Mutex};
    use tauri::ipc::InvokeResponseBody;

    #[test]
    fn runs_a_real_shell() {
        let shells = shells();
        assert!(!shells.is_empty(), "no shell found");
        // Command Prompt on Windows is the most predictable to script.
        let shell = shells.iter().find(|s| s.id == "cmd").or_else(|| shells.iter().find(|s| s.id != "wsl")).unwrap().clone();
        let out = Arc::new(Mutex::new(String::new()));
        let sink = out.clone();
        let ch: Channel<Msg> = Channel::new(move |body| {
            if let InvokeResponseBody::Json(j) = body {
                sink.lock().unwrap().push_str(&j);
            }
            Ok(())
        });
        let terms = Terms::default();
        let cwd = std::env::temp_dir();
        terms.spawn(1, &shell, &cwd.to_string_lossy(), Some("echo quill-terminal-ok"), 100, 30, ch).unwrap();
        // Windows' pseudo-console asks "where is the cursor?" (ESC[6n) at start
        // and waits for the answer. xterm.js answers in the app; here we do.
        let mut answered = false;
        let start = std::time::Instant::now();
        while start.elapsed() < std::time::Duration::from_secs(20) {
            let text = out.lock().unwrap().clone();
            if !answered && text.contains("\\u001b[6n") {
                terms.write(1, "\x1b[1;1R").unwrap();
                answered = true;
            }
            if text.contains("quill-terminal-ok") {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(100));
        }
        // Typing works too.
        terms.write(1, "echo typed-ok\r").unwrap();
        let start = std::time::Instant::now();
        while start.elapsed() < std::time::Duration::from_secs(10) {
            if out.lock().unwrap().contains("typed-ok") {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(100));
        }
        terms.resize(1, 120, 40);
        let text = out.lock().unwrap().clone();
        terms.kill_all();
        assert!(text.contains("quill-terminal-ok"), "shell output: {text}");
        assert!(text.contains("typed-ok"), "shell output: {text}");
    }
}
