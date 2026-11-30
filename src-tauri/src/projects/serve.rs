//! A tiny local web server for pages that can't open straight from disk
//! (ES modules, fetch…). Loopback only; one per folder; stopped with Stop or on exit.

use std::collections::HashMap;
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};

struct Server {
    port: u16,
    stop: Arc<AtomicBool>,
}

fn servers() -> &'static Mutex<HashMap<PathBuf, Server>> {
    static S: OnceLock<Mutex<HashMap<PathBuf, Server>>> = OnceLock::new();
    S.get_or_init(Default::default)
}

pub fn start(root: &Path) -> Result<u16, String> {
    let mut all = servers().lock().unwrap();
    if let Some(s) = all.get(root) {
        return Ok(s.port);
    }
    let l = TcpListener::bind("127.0.0.1:0").map_err(|e| e.to_string())?;
    let port = l.local_addr().map_err(|e| e.to_string())?.port();
    let stop = Arc::new(AtomicBool::new(false));
    let (r, st) = (root.to_path_buf(), stop.clone());
    std::thread::spawn(move || {
        for conn in l.incoming() {
            if st.load(Ordering::Relaxed) {
                break;
            }
            if let Ok(c) = conn {
                let r = r.clone();
                std::thread::spawn(move || {
                    let _ = handle(c, &r);
                });
            }
        }
    });
    all.insert(root.to_path_buf(), Server { port, stop });
    Ok(port)
}

pub fn stop(root: &Path) -> bool {
    if let Some(s) = servers().lock().unwrap().remove(root) {
        s.stop.store(true, Ordering::Relaxed);
        let _ = TcpStream::connect(("127.0.0.1", s.port)); // wake the accept loop
        return true;
    }
    false
}

pub fn running() -> Vec<String> {
    servers().lock().unwrap().keys().map(|k| k.to_string_lossy().into_owned()).collect()
}

fn mime(p: &Path) -> &'static str {
    match p.extension().map(|e| e.to_string_lossy().to_ascii_lowercase()).as_deref() {
        Some("html" | "htm") => "text/html; charset=utf-8",
        Some("js" | "mjs") => "text/javascript; charset=utf-8",
        Some("css") => "text/css; charset=utf-8",
        Some("json" | "map") => "application/json",
        Some("svg") => "image/svg+xml",
        Some("png") => "image/png",
        Some("jpg" | "jpeg") => "image/jpeg",
        Some("gif") => "image/gif",
        Some("webp") => "image/webp",
        Some("ico") => "image/x-icon",
        Some("wasm") => "application/wasm",
        Some("woff2") => "font/woff2",
        Some("woff") => "font/woff",
        Some("mp3") => "audio/mpeg",
        Some("mp4") => "video/mp4",
        Some("txt" | "md") => "text/plain; charset=utf-8",
        _ => "application/octet-stream",
    }
}

fn handle(mut c: TcpStream, root: &Path) -> std::io::Result<()> {
    let mut buf = [0u8; 8192];
    let n = c.read(&mut buf)?;
    let req = String::from_utf8_lossy(&buf[..n]);
    let target = req.split_whitespace().nth(1).unwrap_or("/");
    let path = target.split(['?', '#']).next().unwrap_or("/");
    let decoded = percent_decode(path);
    let rel = Path::new(decoded.trim_start_matches('/'));
    if rel.components().any(|c| !matches!(c, Component::Normal(_))) {
        return c.write_all(b"HTTP/1.1 403 Forbidden\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
    }
    let mut file = root.join(rel);
    if file.is_dir() {
        file = file.join("index.html");
    }
    match std::fs::read(&file) {
        Ok(body) => {
            let head = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: {}\r\nContent-Length: {}\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n",
                mime(&file),
                body.len()
            );
            c.write_all(head.as_bytes())?;
            c.write_all(&body)
        }
        Err(_) => c.write_all(b"HTTP/1.1 404 Not Found\r\nContent-Length: 9\r\nConnection: close\r\n\r\nNot found"),
    }
}

fn percent_decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' && i + 2 < b.len() {
            if let Ok(v) = u8::from_str_radix(&s[i + 1..i + 3], 16) {
                out.push(v);
                i += 3;
                continue;
            }
        }
        out.push(b[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}
