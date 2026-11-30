//! `quill://` protocol: native icons, thumbnails and plugin files, served on a
//! small worker pool so the UI never waits on the shell.

use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, Sender};
use std::sync::{Arc, Mutex};
use tauri::http::{Request, Response};

type Job = Box<dyn FnOnce() + Send + 'static>;

pub struct Pool {
    tx: Mutex<Sender<Job>>,
}

impl Pool {
    pub fn new(workers: usize) -> Self {
        let (tx, rx) = channel::<Job>();
        let rx = Arc::new(Mutex::new(rx));
        for i in 0..workers {
            let rx = rx.clone();
            std::thread::Builder::new()
                .name(format!("quill-img-{i}"))
                .spawn(move || {
                    #[cfg(windows)]
                    crate::win::com_init();
                    loop {
                        let job = { rx.lock().unwrap().recv() };
                        match job {
                            Ok(job) => job(),
                            Err(_) => break,
                        }
                    }
                })
                .ok();
        }
        Self { tx: Mutex::new(tx) }
    }
    pub fn run(&self, job: Job) {
        let _ = self.tx.lock().unwrap().send(job);
    }
}

fn decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        match b[i] {
            b'+' => out.push(b' '),
            b'%' if i + 2 < b.len() => {
                let h = std::str::from_utf8(&b[i + 1..i + 3]).ok().and_then(|h| u8::from_str_radix(h, 16).ok());
                match h {
                    Some(v) => {
                        out.push(v);
                        i += 2;
                    }
                    None => out.push(b'%'),
                }
            }
            c => out.push(c),
        }
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn query(uri: &str) -> Vec<(String, String)> {
    let q = uri.split_once('?').map(|(_, q)| q).unwrap_or("");
    q.split('&')
        .filter_map(|kv| {
            let (k, v) = kv.split_once('=')?;
            Some((decode(k), decode(v)))
        })
        .collect()
}

fn param<'a>(q: &'a [(String, String)], k: &str) -> Option<&'a str> {
    q.iter().find(|(key, _)| key == k).map(|(_, v)| v.as_str())
}

fn respond(status: u16, mime: &str, body: Vec<u8>) -> Response<Vec<u8>> {
    Response::builder()
        .status(status)
        .header("Content-Type", mime)
        .header("Cache-Control", "max-age=86400")
        .header("Access-Control-Allow-Origin", "*")
        .body(body)
        .unwrap()
}

fn not_found() -> Response<Vec<u8>> {
    respond(404, "text/plain", Vec::new())
}

fn mime_for(path: &Path) -> &'static str {
    match path.extension().and_then(|e| e.to_str()).map(|e| e.to_ascii_lowercase()).as_deref() {
        Some("js" | "mjs") => "text/javascript",
        Some("css") => "text/css",
        Some("json") => "application/json",
        Some("png") => "image/png",
        Some("svg") => "image/svg+xml",
        Some("jpg" | "jpeg") => "image/jpeg",
        Some("gif") => "image/gif",
        Some("webp") => "image/webp",
        Some("html") => "text/html",
        _ => "application/octet-stream",
    }
}

pub fn handle(plugins_dir: &Path, req: &Request<Vec<u8>>) -> Response<Vec<u8>> {
    let uri = req.uri().to_string();
    let path_part = req.uri().path().to_string();
    let q = query(&uri);
    let size: i32 = param(&q, "size").and_then(|s| s.parse().ok()).unwrap_or(32).clamp(16, 512);

    if let Some(rest) = path_part.strip_prefix("/plugin/") {
        let rel = decode(rest);
        if rel.split(['/', '\\']).any(|seg| seg == "..") {
            return not_found();
        }
        let file: PathBuf = plugins_dir.join(rel.replace('/', std::path::MAIN_SEPARATOR_STR));
        if !file.starts_with(plugins_dir) {
            return not_found();
        }
        return match std::fs::read(&file) {
            Ok(b) => {
                let mut r = respond(200, mime_for(&file), b);
                r.headers_mut().insert("Cache-Control", "no-cache".parse().unwrap());
                r
            }
            Err(_) => not_found(),
        };
    }

    match path_part.as_str() {
        "/thumb" | "/icon" => {
            let Some(p) = param(&q, "path") else { return not_found() };
            #[cfg(windows)]
            {
                match crate::win::icons::shell_image(p, size, path_part == "/icon") {
                    Some(png) => respond(200, "image/png", png),
                    None => not_found(),
                }
            }
            #[cfg(not(windows))]
            {
                let _ = size;
                let pb = Path::new(p);
                let m = mime_for(pb);
                if path_part == "/thumb" && m.starts_with("image/") {
                    match std::fs::read(pb) {
                        Ok(b) => respond(200, m, b),
                        Err(_) => not_found(),
                    }
                } else {
                    not_found()
                }
            }
        }
        "/appicon" => {
            #[cfg(windows)]
            {
                let file = param(&q, "file").unwrap_or("");
                let exe = param(&q, "exe").unwrap_or("");
                let index: i32 = param(&q, "index").and_then(|s| s.parse().ok()).unwrap_or(0);
                match crate::win::icons::app_icon(file, index, exe, size as u32) {
                    Some(png) => respond(200, "image/png", png),
                    None => not_found(),
                }
            }
            #[cfg(not(windows))]
            {
                not_found()
            }
        }
        _ => not_found(),
    }
}
