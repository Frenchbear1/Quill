//! Running git and gh quietly: no console window, no password prompts, with a
//! timeout, and killable (whole process tree) when you press Cancel.

use std::collections::HashSet;
use std::io::Read;
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

pub struct Out {
    pub code: i32,
    pub out: String,
    pub err: String,
}

impl Out {
    pub fn ok(&self) -> bool {
        self.code == 0
    }
    pub fn line(&self) -> String {
        let t = if self.err.trim().is_empty() { &self.out } else { &self.err };
        t.split_whitespace().collect::<Vec<_>>().join(" ")
    }
}

/// Process ids started for a job, so Cancel can stop them.
#[derive(Clone, Default)]
pub struct Active(pub Arc<Mutex<HashSet<u32>>>);

impl Active {
    pub fn kill_all(&self) {
        let pids: Vec<u32> = self.0.lock().unwrap().iter().copied().collect();
        for p in pids {
            kill_tree(p);
        }
    }
}

pub fn kill_tree(pid: u32) {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        let _ = Command::new("taskkill")
            .args(["/PID", &pid.to_string(), "/T", "/F"])
            .creation_flags(0x0800_0000)
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
    }
    #[cfg(not(windows))]
    {
        let _ = Command::new("kill").args(["-TERM", &pid.to_string()]).status();
    }
}

fn find(env: &str, win: &str, fallback: &str) -> String {
    if let Ok(v) = std::env::var(env) {
        if !v.is_empty() {
            return v;
        }
    }
    if cfg!(windows) && Path::new(win).exists() {
        return win.into();
    }
    fallback.into()
}

pub fn git_exe() -> String {
    find("QUILL_GIT", r"C:\Program Files\Git\cmd\git.exe", "git")
}

pub fn gh_exe() -> String {
    find("QUILL_GH", r"C:\Program Files\GitHub CLI\gh.exe", "gh")
}

pub fn run(exe: &str, args: &[&str], cwd: Option<&Path>, timeout: Duration, active: Option<&Active>) -> Out {
    let mut cmd = Command::new(exe);
    cmd.args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .env("GIT_TERMINAL_PROMPT", "0")
        .env("GCM_INTERACTIVE", "Never")
        .env("GH_PROMPT_DISABLED", "1")
        .env("GH_NO_UPDATE_NOTIFIER", "1")
        .env_remove("PORT");
    if let Some(d) = cwd {
        cmd.current_dir(d);
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    let mut child = match cmd.spawn() {
        Ok(c) => c,
        Err(e) => {
            let msg = if e.kind() == std::io::ErrorKind::NotFound {
                format!("Could not find \"{exe}\". Is it installed?")
            } else {
                e.to_string()
            };
            return Out { code: -1, out: String::new(), err: msg };
        }
    };
    let pid = child.id();
    if let Some(a) = active {
        a.0.lock().unwrap().insert(pid);
    }
    let mut so = child.stdout.take().unwrap();
    let mut se = child.stderr.take().unwrap();
    let t1 = std::thread::spawn(move || {
        let mut b = Vec::new();
        let _ = so.read_to_end(&mut b);
        b
    });
    let t2 = std::thread::spawn(move || {
        let mut b = Vec::new();
        let _ = se.read_to_end(&mut b);
        b
    });
    let start = Instant::now();
    let mut timed_out = false;
    let code = loop {
        match child.try_wait() {
            Ok(Some(s)) => break s.code().unwrap_or(-1),
            Ok(None) => {
                if start.elapsed() > timeout {
                    timed_out = true;
                    kill_tree(pid);
                    let _ = child.kill();
                    let _ = child.wait();
                    break -1;
                }
                std::thread::sleep(Duration::from_millis(15));
            }
            Err(_) => break -1,
        }
    };
    if let Some(a) = active {
        a.0.lock().unwrap().remove(&pid);
    }
    let out = String::from_utf8_lossy(&t1.join().unwrap_or_default()).trim_end().to_string();
    let mut err = String::from_utf8_lossy(&t2.join().unwrap_or_default()).trim_end().to_string();
    if timed_out {
        err.push_str("\nTimed out.");
    }
    Out { code, out, err }
}

pub fn git(cwd: &Path, args: &[&str], timeout_s: u64, active: Option<&Active>) -> Out {
    let mut all = vec!["-c", "core.longpaths=true", "-c", "core.quotepath=false"];
    all.extend_from_slice(args);
    run(&git_exe(), &all, Some(cwd), Duration::from_secs(timeout_s), active)
}

pub fn gh(args: &[&str], timeout_s: u64, active: Option<&Active>) -> Out {
    run(&gh_exe(), args, None, Duration::from_secs(timeout_s), active)
}
