//! Search inside documents.
//!
//! A SQLite FTS5 index (the same kind of index Findly uses on iPhone) holds
//! the text of your personal documents, split into name / headings /
//! captions / body. Searching it takes milliseconds.
//!
//! Speed and safety tricks:
//! - The indexer runs on one background thread at Windows' "background"
//!   priority, so it yields CPU and disk to everything else.
//! - Files are only (re)read when their size or modified time changes, and the
//!   most recently modified files are indexed first, so what you're working on
//!   is searchable within seconds.
//! - Each file is read on a throwaway thread with a time limit and a panic
//!   guard: a broken or enormous PDF is skipped, never a crash.
//! - Writes are batched into transactions; reads use their own connection
//!   (WAL mode), so searching never waits for indexing.
//! - A folder watcher keeps it current after the first pass.

use crate::extract;
use crate::listing::read_dir_raw;
use crate::model::{A_CLOUD, A_HIDDEN, A_LINK, A_SYSTEM};
use notify::{RecommendedWatcher, RecursiveMode, Watcher};
use rusqlite::{params, Connection, OpenFlags};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter};

const SCHEMA: i64 = 1;
const FILE_TIMEOUT: Duration = Duration::from_secs(30);

#[derive(Serialize, Clone, Default)]
#[serde(rename_all = "camelCase")]
pub struct Status {
    /// "off", "scanning", "indexing" or "ready"
    pub state: String,
    pub done: usize,
    pub total: usize,
    pub docs: usize,
    pub bytes: u64,
    pub roots: Vec<String>,
}

#[derive(Default, Clone)]
struct Config {
    enabled: bool,
    roots: Vec<PathBuf>,
}

#[derive(Default)]
struct Shared {
    status: Mutex<Status>,
    queue: Mutex<HashSet<PathBuf>>,
    wake: (Mutex<bool>, Condvar),
    config: Mutex<Config>,
    rescan: AtomicBool,
    rebuild: AtomicBool,
    app: Mutex<Option<AppHandle>>,
    last_emit: Mutex<Option<Instant>>,
}

impl Shared {
    fn signal(&self) {
        *self.wake.0.lock().unwrap() = true;
        self.wake.1.notify_one();
    }
    fn set_status(&self, f: impl FnOnce(&mut Status), force: bool) {
        let snapshot = {
            let mut s = self.status.lock().unwrap();
            f(&mut s);
            s.clone()
        };
        let mut last = self.last_emit.lock().unwrap();
        if force || last.map(|t| t.elapsed() > Duration::from_millis(300)).unwrap_or(true) {
            *last = Some(Instant::now());
            if let Some(app) = self.app.lock().unwrap().as_ref() {
                let _ = app.emit("index-status", snapshot);
            }
        }
    }
}

#[derive(Default)]
pub struct Index {
    shared: Arc<Shared>,
    db_path: Mutex<Option<PathBuf>>,
    reader: Mutex<Option<Connection>>,
    watcher: Mutex<Option<RecommendedWatcher>>,
}

fn open_writer(path: &Path) -> rusqlite::Result<Connection> {
    let c = Connection::open(path)?;
    c.execute_batch(
        "PRAGMA journal_mode=WAL; PRAGMA synchronous=NORMAL; PRAGMA temp_store=MEMORY; PRAGMA cache_size=-8000;",
    )?;
    let v: i64 = c.query_row("PRAGMA user_version", [], |r| r.get(0))?;
    if v != SCHEMA {
        c.execute_batch(
            "DROP TABLE IF EXISTS fts; DROP TABLE IF EXISTS parts; DROP TABLE IF EXISTS docs;",
        )?;
    }
    c.execute_batch(&format!(
        "CREATE TABLE IF NOT EXISTS docs(
            id INTEGER PRIMARY KEY, path TEXT NOT NULL UNIQUE, lpath TEXT NOT NULL,
            mtime INTEGER NOT NULL, size INTEGER NOT NULL, ext TEXT NOT NULL, ok INTEGER NOT NULL);
         CREATE INDEX IF NOT EXISTS docs_lpath ON docs(lpath);
         CREATE TABLE IF NOT EXISTS parts(id INTEGER PRIMARY KEY, doc INTEGER NOT NULL, page INTEGER NOT NULL);
         CREATE INDEX IF NOT EXISTS parts_doc ON parts(doc);
         CREATE VIRTUAL TABLE IF NOT EXISTS fts USING fts5(
            name, heading, caption, body, tokenize='unicode61 remove_diacritics 2', prefix='2 3');
         PRAGMA user_version={SCHEMA};"
    ))?;
    // Name matches count most, then headings, captions, body.
    c.execute("INSERT INTO fts(fts, rank) VALUES('rank', 'bm25(8.0, 4.0, 2.0, 1.0)')", [])?;
    Ok(c)
}

fn lower(p: &str) -> String {
    if cfg!(windows) {
        p.to_lowercase()
    } else {
        p.to_string()
    }
}

fn ext_of(p: &Path) -> String {
    p.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default()
}

fn skip_dir(name: &str, attrs: u8) -> bool {
    if attrs & (A_HIDDEN | A_SYSTEM | A_LINK | A_CLOUD) != 0 || name.starts_with('.') || name.starts_with('$') {
        return true;
    }
    const SKIP: [&str; 18] = [
        "node_modules", "appdata", "windows", "programdata", "program files", "program files (x86)", "__pycache__",
        "target", "temp", "tmp", "cache", "bin", "obj", "dist", "build", "venv", "site-packages", "my games",
    ];
    SKIP.contains(&name.to_lowercase().as_str())
}

fn skip_file(name: &str) -> bool {
    name.starts_with("~$") || name.starts_with('.') || name.ends_with(".min.js") || name.ends_with(".lock")
}

/// Read a file's text on a separate thread with a time limit and panic guard.
fn extract_guarded(path: &Path, ext: &str) -> Result<Vec<extract::Part>, String> {
    let (tx, rx) = std::sync::mpsc::channel();
    let (p, e) = (path.to_path_buf(), ext.to_string());
    std::thread::Builder::new()
        .name("quill-extract".into())
        .spawn(move || {
            background_priority();
            let r = std::panic::catch_unwind(|| extract::extract(&p, &e))
                .unwrap_or_else(|_| Err("this file couldn't be read".into()));
            let _ = tx.send(r);
        })
        .map_err(|e| e.to_string())?;
    rx.recv_timeout(FILE_TIMEOUT).unwrap_or_else(|_| Err("took too long to read".into()))
}

#[cfg(windows)]
fn background_priority() {
    use windows::Win32::System::Threading::{GetCurrentThread, SetThreadPriority, THREAD_MODE_BACKGROUND_BEGIN};
    unsafe {
        let _ = SetThreadPriority(GetCurrentThread(), THREAD_MODE_BACKGROUND_BEGIN);
    }
}
#[cfg(not(windows))]
fn background_priority() {}

fn delete_doc(c: &Connection, id: i64) -> rusqlite::Result<()> {
    c.execute("DELETE FROM fts WHERE rowid IN (SELECT id FROM parts WHERE doc = ?1)", [id])?;
    c.execute("DELETE FROM parts WHERE doc = ?1", [id])?;
    c.execute("DELETE FROM docs WHERE id = ?1", [id])?;
    Ok(())
}

fn write_doc(c: &Connection, path: &str, mtime: i64, size: u64, ext: &str, parts: &[extract::Part], ok: bool) -> rusqlite::Result<()> {
    if let Ok(id) = c.query_row("SELECT id FROM docs WHERE path = ?1", [path], |r| r.get::<_, i64>(0)) {
        delete_doc(c, id)?;
    }
    c.execute(
        "INSERT INTO docs(path, lpath, mtime, size, ext, ok) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
        params![path, lower(path), mtime, size as i64, ext, ok as i64],
    )?;
    let doc = c.last_insert_rowid();
    let name = Path::new(path).file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    // The name goes in once, so a name match counts once per file.
    let mut wrote_name = false;
    let mut insert = |page: u32, h: &str, cap: &str, body: &str| -> rusqlite::Result<()> {
        c.execute("INSERT INTO parts(doc, page) VALUES (?1, ?2)", params![doc, page])?;
        let pid = c.last_insert_rowid();
        let n = if wrote_name { "" } else { name.as_str() };
        wrote_name = true;
        c.execute(
            "INSERT INTO fts(rowid, name, heading, caption, body) VALUES (?1, ?2, ?3, ?4, ?5)",
            params![pid, n, h, cap, body],
        )?;
        Ok(())
    };
    if parts.is_empty() {
        insert(0, "", "", "")?; // still findable by name
    }
    for p in parts {
        insert(p.page, &p.heading, &p.caption, &p.body)?;
    }
    Ok(())
}

impl Index {
    pub fn start(&self, app: AppHandle, db: PathBuf) {
        if let Some(dir) = db.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        *self.db_path.lock().unwrap() = Some(db.clone());
        *self.shared.app.lock().unwrap() = Some(app);
        let shared = self.shared.clone();
        std::thread::Builder::new()
            .name("quill-index".into())
            .spawn(move || {
                background_priority();
                let conn = match open_writer(&db) {
                    Ok(c) => c,
                    Err(_) => {
                        // A damaged index is just rebuilt.
                        let _ = std::fs::remove_file(&db);
                        match open_writer(&db) {
                            Ok(c) => c,
                            Err(_) => return,
                        }
                    }
                };
                run(shared, conn);
            })
            .ok();
    }

    pub fn configure(&self, enabled: bool, roots: Vec<String>) {
        let roots: Vec<PathBuf> = roots.into_iter().map(PathBuf::from).filter(|p| p.is_dir()).collect();
        {
            let mut c = self.shared.config.lock().unwrap();
            c.enabled = enabled;
            c.roots = roots.clone();
        }
        self.shared.set_status(|s| s.roots = roots.iter().map(|r| r.to_string_lossy().into_owned()).collect(), true);
        // Watch the folders so the index stays current.
        *self.watcher.lock().unwrap() = None;
        if enabled {
            let shared = self.shared.clone();
            if let Ok(mut w) = notify::recommended_watcher(move |res: notify::Result<notify::Event>| {
                let Ok(ev) = res else { return };
                if matches!(ev.kind, notify::EventKind::Access(_)) {
                    return;
                }
                let mut q = shared.queue.lock().unwrap();
                for p in ev.paths {
                    q.insert(p);
                }
            }) {
                for r in &roots {
                    let _ = w.watch(r, RecursiveMode::Recursive);
                }
                *self.watcher.lock().unwrap() = Some(w);
            }
        }
        self.shared.rescan.store(true, Ordering::Relaxed);
        self.shared.signal();
    }

    pub fn rebuild(&self) {
        self.shared.rebuild.store(true, Ordering::Relaxed);
        self.shared.rescan.store(true, Ordering::Relaxed);
        self.shared.signal();
    }

    pub fn status(&self) -> Status {
        self.shared.status.lock().unwrap().clone()
    }

    fn with_reader<T>(&self, f: impl FnOnce(&Connection) -> Result<T, String>) -> Result<T, String> {
        let mut guard = self.reader.lock().unwrap();
        if guard.is_none() {
            let path = self.db_path.lock().unwrap().clone().ok_or("The search index isn't ready yet.")?;
            if !path.exists() {
                return Err("The search index isn't ready yet.".into());
            }
            let c = Connection::open_with_flags(&path, OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX)
                .map_err(|e| e.to_string())?;
            let _ = c.execute_batch("PRAGMA cache_size=-16000; PRAGMA mmap_size=268435456;");
            *guard = Some(c);
        }
        let r = f(guard.as_ref().unwrap());
        if r.is_err() {
            // Reopen next time in case the schema changed under us.
            *guard = None;
        }
        r
    }

    /// Open the read connection and touch the index so the first search is quick.
    pub fn warm(self: &Arc<Self>) {
        let me = self.clone();
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(800));
            let _ = me.with_reader(|c| {
                let _: i64 = c.query_row("SELECT count(*) FROM parts", [], |r| r.get(0)).map_err(|e| e.to_string())?;
                Ok(())
            });
        });
    }

    /// Snippets for results that came back without one.
    pub fn snippets(&self, q: &Query, rids: &[i64]) -> Result<Vec<(i64, String)>, String> {
        let plan = build_match(q)?;
        self.with_reader(|c| {
            let mut st = c
                .prepare_cached("SELECT snippet(fts, 3, char(1), char(2), '…', 18), snippet(fts, -1, char(1), char(2), '…', 18) FROM fts WHERE fts MATCH ?1 AND rowid = ?2")
                .map_err(|e| e.to_string())?;
            Ok(rids
                .iter()
                .filter_map(|&rid| {
                    st.query_row(params![plan.fts, rid], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))
                        .ok()
                        .map(|(body, best)| (rid, if body.contains('\u{1}') { body } else { best }))
                })
                .collect())
        })
    }

    /// The first words of each indexed document (for the Content view).
    pub fn peek(&self, paths: &[String]) -> Result<Vec<(String, String)>, String> {
        self.with_reader(|c| {
            let mut st = c
                .prepare_cached(
                    "SELECT substr(f.body, 1, 400) FROM docs d JOIN parts p ON p.doc = d.id JOIN fts f ON f.rowid = p.id
                     WHERE d.lpath = ?1 ORDER BY p.page LIMIT 1",
                )
                .map_err(|e| e.to_string())?;
            Ok(paths
                .iter()
                .take(200)
                .filter_map(|p| {
                    let body: String = st.query_row(params![lower(p)], |r| r.get(0)).ok()?;
                    let t = body.split_whitespace().collect::<Vec<_>>().join(" ");
                    (!t.is_empty()).then(|| (p.clone(), t.chars().take(220).collect()))
                })
                .collect())
        })
    }

    pub fn search(&self, q: &Query) -> Result<SearchResult, String> {
        let t0 = Instant::now();
        let plan = build_match(q)?;
        let scope = q.scope.trim().trim_end_matches(['\\', '/']);
        let scope_l = if scope.is_empty() { String::new() } else { format!("{}{}", lower(scope), std::path::MAIN_SEPARATOR) };
        let limit = q.limit.clamp(1, 1000);
        self.with_reader(|c| {
            // 1. Rank only. FTS5 sorts by its built-in rank very quickly, and
            //    nothing expensive (snippets, joins) runs for rows we won't show.
            let fetch = if scope.is_empty() { 1500 } else { 4000 };
            let mut st = c
                .prepare_cached(&format!("SELECT rowid FROM fts WHERE fts MATCH ?1 ORDER BY rank LIMIT {fetch}"))
                .map_err(|e| e.to_string())?;
            let rowids: Vec<i64> = st
                .query_map(params![plan.fts], |r| r.get(0))
                .map_err(|e| friendly_fts_error(&e.to_string()))?
                .collect::<Result<_, _>>()
                .map_err(|e| friendly_fts_error(&e.to_string()))?;

            // 2. Which file and page each match belongs to (primary-key lookups).
            let mut part = c
                .prepare_cached(
                    "SELECT p.doc, p.page, d.path, d.lpath, d.ext, d.mtime, d.size FROM parts p JOIN docs d ON d.id = p.doc WHERE p.id = ?1",
                )
                .map_err(|e| e.to_string())?;
            let mut order: Vec<i64> = Vec::new();
            let mut by_doc: HashMap<i64, (Hit, i64)> = HashMap::new();
            for rid in rowids {
                let Ok((doc, page, path, lpath, ext, mtime, size)) = part.query_row([rid], |r| {
                    Ok((r.get::<_, i64>(0)?, r.get::<_, u32>(1)?, r.get::<_, String>(2)?, r.get::<_, String>(3)?, r.get::<_, String>(4)?, r.get::<_, i64>(5)?, r.get::<_, i64>(6)?))
                }) else {
                    continue;
                };
                if !scope_l.is_empty() && !lpath.starts_with(&scope_l) {
                    continue;
                }
                if !plan.types.is_empty() && !plan.types.contains(&ext) {
                    continue;
                }
                let e = by_doc.entry(doc).or_insert_with(|| {
                    order.push(doc);
                    (Hit { path, page, snippet: String::new(), hits: 0, pages: Vec::new(), mtime, size: size as u64, rid }, rid)
                });
                e.0.hits += 1;
                if page > 0 && e.0.pages.len() < 200 {
                    e.0.pages.push(page);
                }
            }

            // 3. Snippets (and the match-case check) only for the files we return.
            let mut snip = c
                .prepare_cached("SELECT snippet(fts, 3, char(1), char(2), '…', 18), snippet(fts, -1, char(1), char(2), '…', 18), name || ' ' || heading || ' ' || caption || ' ' || body FROM fts WHERE fts MATCH ?1 AND rowid = ?2")
                .map_err(|e| e.to_string())?;
            let mut hits = Vec::with_capacity(limit);
            for doc in order {
                if hits.len() >= limit {
                    break;
                }
                let Some((mut h, rid)) = by_doc.remove(&doc) else { continue };
                // Snippets are the slow part: do the first screenful now.
                if !q.match_case && hits.len() >= q.snippets {
                    h.pages.sort_unstable();
                    hits.push(h);
                    continue;
                }
                let row: Option<(String, String, Option<String>)> = snip
                    .query_row(params![plan.fts, rid], |r| {
                        Ok((r.get(0)?, r.get(1)?, if q.match_case { Some(r.get(2)?) } else { None }))
                    })
                    .ok();
                if let Some((body, best, text)) = row {
                    if let Some(text) = text {
                        let ok = match q.mode.as_str() {
                            "any" => plan.literals.iter().any(|l| text.contains(l.as_str())),
                            _ => plan.literals.iter().all(|l| text.contains(l.as_str())),
                        };
                        if !ok {
                            continue;
                        }
                    }
                    h.snippet = if body.contains('\u{1}') { body } else { best };
                }
                h.pages.sort_unstable();
                hits.push(h);
            }
            Ok(SearchResult { hits, ms: t0.elapsed().as_millis() as u64, terms: plan.highlight.clone() })
        })
    }
}

fn friendly_fts_error(e: &str) -> String {
    if e.contains("fts5: syntax error") || e.contains("malformed MATCH") || e.contains("unterminated") {
        "Quill couldn't make sense of that search. Check the brackets and quotes.".into()
    } else if e.contains("no such table") {
        "The search index is still being set up. Try again in a moment.".into()
    } else {
        e.to_string()
    }
}

fn run(shared: Arc<Shared>, conn: Connection) {
    let mut first = true;
    loop {
        {
            let (lock, cv) = &shared.wake;
            let mut woke = lock.lock().unwrap();
            if !*woke && !first {
                woke = cv.wait_timeout(woke, Duration::from_secs(2)).unwrap().0;
            }
            *woke = false;
        }
        first = false;
        let cfg = shared.config.lock().unwrap().clone();
        if !cfg.enabled {
            shared.queue.lock().unwrap().clear();
            shared.set_status(|s| s.state = "off".into(), true);
            continue;
        }
        if shared.rebuild.swap(false, Ordering::Relaxed) {
            let _ = conn.execute_batch("DELETE FROM fts; DELETE FROM parts; DELETE FROM docs;");
        }
        let mut changed = false;
        if shared.rescan.swap(false, Ordering::Relaxed) {
            full_scan(&shared, &conn, &cfg.roots);
            shared.queue.lock().unwrap().clear();
            changed = true;
        }
        let pending: Vec<PathBuf> = shared.queue.lock().unwrap().drain().collect();
        if !pending.is_empty() {
            apply_changes(&shared, &conn, &cfg.roots, pending);
            changed = true;
        }
        if changed && !shared.rescan.load(Ordering::Relaxed) {
            finish(&shared, &conn);
        }
    }
}

fn under_roots(p: &Path, roots: &[PathBuf]) -> bool {
    let lp = lower(&p.to_string_lossy());
    roots.iter().any(|r| {
        let lr = lower(&r.to_string_lossy());
        lp.starts_with(lr.trim_end_matches(['\\', '/']))
    })
}

/// Junk folders/files, judged only on the part of the path below its root
/// (a root that happens to live under "tmp" or "build" still counts).
fn noisy(p: &Path, roots: &[PathBuf]) -> bool {
    let rel = roots.iter().find_map(|r| p.strip_prefix(r).ok()).unwrap_or(p);
    let mut comps: Vec<String> = rel.components().map(|c| c.as_os_str().to_string_lossy().into_owned()).collect();
    comps.pop(); // the file itself
    comps.iter().any(|n| skip_dir(n, 0)) || p.file_name().map(|n| skip_file(&n.to_string_lossy())).unwrap_or(true)
}

/// Files changed while Quill was watching.
fn apply_changes(shared: &Shared, conn: &Connection, roots: &[PathBuf], paths: Vec<PathBuf>) {
    let _ = conn.execute_batch("BEGIN");
    for p in paths {
        if !under_roots(&p, roots) || noisy(&p, roots) {
            continue;
        }
        let ps = p.to_string_lossy().into_owned();
        match std::fs::metadata(&p) {
            Ok(md) if md.is_file() => {
                #[cfg(windows)]
                {
                    use std::os::windows::fs::MetadataExt;
                    if md.file_attributes() & (0x0040_0000 | 0x0004_0000 | 0x1000) != 0 {
                        continue; // online-only
                    }
                }
                let ext = ext_of(&p);
                if !extract::supported(&ext) || md.len() > extract::size_limit(&ext) {
                    continue;
                }
                let mtime = md
                    .modified()
                    .ok()
                    .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                    .map(|d| d.as_millis() as i64)
                    .unwrap_or(0);
                let same: Option<(i64, i64)> = conn
                    .query_row("SELECT mtime, size FROM docs WHERE path = ?1", [&ps], |r| Ok((r.get(0)?, r.get(1)?)))
                    .ok();
                if same == Some((mtime, md.len() as i64)) {
                    continue;
                }
                let (parts, ok) = match extract_guarded(&p, &ext) {
                    Ok(v) => (v, true),
                    Err(_) => (Vec::new(), false),
                };
                let _ = write_doc(conn, &ps, mtime, md.len(), &ext, &parts, ok);
            }
            Ok(_) => {}
            Err(_) => {
                // Gone: drop it, and anything under it if it was a folder.
                let lp = lower(&ps);
                let ids: Vec<i64> = conn
                    .prepare("SELECT id FROM docs WHERE lpath = ?1 OR (lpath >= ?2 AND lpath < ?3)")
                    .and_then(|mut st| {
                        let sep = std::path::MAIN_SEPARATOR;
                        let lo = format!("{lp}{sep}");
                        let mut hi = lo.clone();
                        hi.pop();
                        hi.push((sep as u8 + 1) as char);
                        st.query_map(params![lp, lo, hi], |r| r.get(0))?.collect()
                    })
                    .unwrap_or_default();
                for id in ids {
                    let _ = delete_doc(conn, id);
                }
            }
        }
    }
    let _ = conn.execute_batch("COMMIT");
    let docs = conn.query_row("SELECT count(*) FROM docs", [], |r| r.get::<_, i64>(0)).unwrap_or(0) as usize;
    shared.set_status(|s| s.docs = docs, false);
}

fn full_scan(shared: &Shared, conn: &Connection, roots: &[PathBuf]) {
    shared.set_status(|s| {
        s.state = "scanning".into();
        s.done = 0;
        s.total = 0;
    }, true);

    // 1. Walk the folders (fast: one directory read gives sizes and dates too).
    let mut found: Vec<(String, i64, u64, String)> = Vec::new();
    let mut seen: HashSet<String> = HashSet::new();
    let sep = std::path::MAIN_SEPARATOR;
    for root in roots {
        let mut stack = vec![root.to_string_lossy().into_owned()];
        while let Some(dir) = stack.pop() {
            let Ok(entries) = read_dir_raw(&dir) else { continue };
            for e in entries {
                let mut full = dir.clone();
                if !full.ends_with(sep) {
                    full.push(sep);
                }
                full.push_str(&e.n);
                if e.d {
                    if !skip_dir(&e.n, e.a) {
                        stack.push(full);
                    }
                    continue;
                }
                // Never touch online-only files: reading them would download them.
                if e.a & (A_HIDDEN | A_SYSTEM | A_CLOUD) != 0 || skip_file(&e.n) {
                    continue;
                }
                let ext = ext_of(Path::new(&e.n));
                if !extract::supported(&ext) || e.s > extract::size_limit(&ext) {
                    continue;
                }
                if seen.insert(lower(&full)) {
                    found.push((full, e.m, e.s, ext));
                }
            }
        }
    }

    // 2. Compare with what's already indexed.
    let mut known: HashMap<String, (i64, i64, i64)> = HashMap::new();
    if let Ok(mut st) = conn.prepare("SELECT id, lpath, mtime, size FROM docs") {
        if let Ok(rows) = st.query_map([], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?, r.get::<_, i64>(2)?, r.get::<_, i64>(3)?))) {
            for (id, lp, m, s) in rows.flatten() {
                known.insert(lp, (id, m, s));
            }
        }
    }
    let _ = conn.execute_batch("BEGIN");
    for (lp, (id, _, _)) in &known {
        if !seen.contains(lp) {
            let _ = delete_doc(conn, *id);
        }
    }
    let _ = conn.execute_batch("COMMIT");
    let mut todo: Vec<(String, i64, u64, String)> = found
        .into_iter()
        .filter(|(p, m, s, _)| known.get(&lower(p)).map(|&(_, km, ks)| km != *m || ks != *s as i64).unwrap_or(true))
        .collect();
    // Newest first: what you're working on becomes searchable first.
    todo.sort_by(|a, b| b.1.cmp(&a.1));

    // 3. Read and index, in batches.
    let total = todo.len();
    shared.set_status(|s| {
        s.state = if total > 0 { "indexing".into() } else { "ready".into() };
        s.total = total;
        s.done = 0;
    }, true);
    let mut batch_start = Instant::now();
    let _ = conn.execute_batch("BEGIN");
    for (i, (path, mtime, size, ext)) in todo.iter().enumerate() {
        if shared.rescan.load(Ordering::Relaxed) || shared.rebuild.load(Ordering::Relaxed) || !shared.config.lock().unwrap().enabled {
            break; // settings changed: start over
        }
        let (parts, ok) = match extract_guarded(Path::new(path), ext) {
            Ok(v) => (v, true),
            Err(_) => (Vec::new(), false),
        };
        let _ = write_doc(conn, path, *mtime, *size, ext, &parts, ok);
        if batch_start.elapsed() > Duration::from_millis(1500) {
            let _ = conn.execute_batch("COMMIT; BEGIN");
            batch_start = Instant::now();
        }
        shared.set_status(|s| s.done = i + 1, false);
    }
    let _ = conn.execute_batch("COMMIT");
    if total > 300 {
        let _ = conn.execute_batch("INSERT INTO fts(fts) VALUES('optimize')");
    }
}

fn finish(shared: &Shared, conn: &Connection) {
    let docs = conn.query_row("SELECT count(*) FROM docs", [], |r| r.get::<_, i64>(0)).unwrap_or(0) as usize;
    let bytes: u64 = conn
        .query_row("SELECT page_count * page_size FROM pragma_page_count(), pragma_page_size()", [], |r| r.get::<_, i64>(0))
        .map(|b| b as u64)
        .unwrap_or(0);
    shared.set_status(|s| {
        s.state = "ready".into();
        s.docs = docs;
        s.bytes = bytes;
        s.done = s.total;
    }, true);
}

// ---------------------------------------------------------------- queries

#[derive(Deserialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct Query {
    pub text: String,
    /// any | all | phrase | near | boolean (same as Findly)
    #[serde(default = "all")]
    pub mode: String,
    #[serde(default = "eight")]
    pub near: u32,
    /// any | heads | captions | body
    #[serde(default = "anywhere", rename = "where")]
    pub where_: String,
    #[serde(default)]
    pub match_case: bool,
    #[serde(default)]
    pub scope: String,
    #[serde(default = "hundreds")]
    pub limit: usize,
    /// typing live: treat the last word as the start of a word
    #[serde(default)]
    pub live: bool,
    /// how many results get a snippet right away (the rest are fetched after)
    #[serde(default = "forty")]
    pub snippets: usize,
}
fn forty() -> usize {
    40
}
fn all() -> String {
    "all".into()
}
fn eight() -> u32 {
    8
}
fn anywhere() -> String {
    "any".into()
}
fn hundreds() -> usize {
    300
}

#[derive(Serialize, Clone)]
pub struct Hit {
    pub path: String,
    pub page: u32,
    pub snippet: String,
    pub hits: u32,
    pub pages: Vec<u32>,
    pub mtime: i64,
    pub size: u64,
    /// the best-matching part, to fetch its snippet later
    pub rid: i64,
}

#[derive(Serialize)]
pub struct SearchResult {
    pub hits: Vec<Hit>,
    pub ms: u64,
    /// words to highlight in previews
    pub terms: Vec<String>,
}

#[derive(Debug)]
pub struct Plan {
    pub fts: String,
    pub literals: Vec<String>,
    pub highlight: Vec<String>,
    pub types: Vec<String>,
}

#[derive(Debug, Clone)]
struct Term {
    text: String,
    neg: bool,
    quoted: bool,
}

fn normalize(q: &str) -> String {
    q.replace(['“', '”', '„'], "\"").replace('\u{a0}', " ")
}

/// "quoted phrases", plain words and -exclusions (same rules as Findly).
fn split_terms(q: &str) -> Vec<Term> {
    let mut out: Vec<Term> = Vec::new();
    let chars: Vec<char> = q.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        if chars[i].is_whitespace() {
            i += 1;
            continue;
        }
        let mut neg = false;
        if chars[i] == '-' && i + 1 < chars.len() && !chars[i + 1].is_whitespace() {
            neg = true;
            i += 1;
        }
        if chars[i] == '"' {
            let start = i + 1;
            let mut j = start;
            while j < chars.len() && chars[j] != '"' {
                j += 1;
            }
            let t: String = chars[start..j].iter().collect();
            if !t.trim().is_empty() {
                out.push(Term { text: t.trim().to_string(), neg, quoted: true });
            }
            i = j + 1;
        } else {
            let start = i;
            while i < chars.len() && !chars[i].is_whitespace() {
                i += 1;
            }
            let t: String = chars[start..i].iter().collect();
            if !t.replace('*', "").is_empty() {
                out.push(Term { text: t, neg, quoted: false });
            }
        }
    }
    let mut seen = HashSet::new();
    out.retain(|t| seen.insert(format!("{}{}", if t.neg { "-" } else { "" }, t.text.to_lowercase())));
    out
}

/// One term as FTS5 syntax: "word", "word"* or "a phrase".
fn fts_term(t: &str) -> Option<String> {
    let trimmed = t.trim();
    let prefix = trimmed.ends_with('*');
    let core: String = trimmed.trim_end_matches('*').replace('*', " ");
    // Keep only characters that make tokens; everything else separates words.
    let words: Vec<String> = core
        .split(|c: char| !(c.is_alphanumeric() || c == '_'))
        .filter(|w| !w.is_empty())
        .map(|w| w.to_string())
        .collect();
    if words.is_empty() {
        return None;
    }
    let phrase = words.join(" ").replace('"', "\"\"");
    Some(if prefix && words.len() == 1 { format!("\"{phrase}\"*") } else { format!("\"{phrase}\"") })
}

fn literal(t: &str) -> String {
    t.trim_end_matches('*').to_string()
}

pub fn build_match(q: &Query) -> Result<Plan, String> {
    let mut text = normalize(&q.text);
    // type:pdf filters (handy extra)
    let mut types = Vec::new();
    text = text
        .split_whitespace()
        .filter(|w| {
            if let Some(t) = w.strip_prefix("type:").or_else(|| w.strip_prefix("ext:")) {
                for x in t.split(',') {
                    let x = x.trim_start_matches('.').to_lowercase();
                    if !x.is_empty() {
                        types.push(x);
                    }
                }
                false
            } else {
                true
            }
        })
        .collect::<Vec<_>>()
        .join(" ");
    let text = text.trim();
    if text.is_empty() {
        return Err("Type something to look for.".into());
    }

    let mut literals = Vec::new();
    let mut highlight = Vec::new();
    let expr = match q.mode.as_str() {
        "phrase" => {
            let p = text.replace('"', "");
            literals.push(p.clone());
            highlight.push(p.clone());
            fts_term(&p).ok_or("Add at least one word to look for.")?
        }
        "boolean" => boolean(text, &mut literals, &mut highlight)?,
        mode => {
            let mut terms = split_terms(text);
            // While typing, the last word is probably unfinished: match its start.
            if q.live && !text.ends_with(' ') {
                if let Some(last) = terms.last_mut() {
                    if !last.quoted && !last.neg && !last.text.ends_with('*') && last.text.chars().count() >= 2 {
                        last.text.push('*');
                    }
                }
            }
            let pos: Vec<String> = terms.iter().filter(|t| !t.neg).filter_map(|t| fts_term(&t.text)).collect();
            let neg: Vec<String> = terms.iter().filter(|t| t.neg).filter_map(|t| fts_term(&t.text)).collect();
            for t in terms.iter().filter(|t| !t.neg) {
                literals.push(literal(&t.text));
                highlight.push(literal(&t.text));
            }
            if pos.is_empty() {
                return Err("Add at least one word to look for.".into());
            }
            let core = match mode {
                "any" => format!("({})", pos.join(" OR ")),
                "near" if pos.len() > 1 => format!("NEAR({}, {})", pos.join(" "), q.near.clamp(1, 200)),
                _ => pos.join(" AND "),
            };
            let mut e = core;
            for n in neg {
                e = format!("({e}) NOT {n}");
            }
            e
        }
    };
    let col = match q.where_.as_str() {
        "heads" => Some("heading"),
        "captions" => Some("caption"),
        "body" => Some("body"),
        _ => None,
    };
    let fts = match col {
        Some(c) => format!("{{{c}}} : ({expr})"),
        None => expr,
    };
    Ok(Plan { fts, literals, highlight, types })
}

/// AND / OR / NOT / ( ) with implicit AND between neighbours.
fn boolean(text: &str, literals: &mut Vec<String>, highlight: &mut Vec<String>) -> Result<String, String> {
    #[derive(Debug, Clone, PartialEq)]
    enum T {
        Term(String),
        And,
        Or,
        Not,
        L,
        R,
    }
    let mut toks = Vec::new();
    let chars: Vec<char> = text.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        if c.is_whitespace() {
            i += 1;
        } else if c == '(' {
            toks.push(T::L);
            i += 1;
        } else if c == ')' {
            toks.push(T::R);
            i += 1;
        } else if c == '"' {
            let s = i + 1;
            let mut j = s;
            while j < chars.len() && chars[j] != '"' {
                j += 1;
            }
            toks.push(T::Term(chars[s..j].iter().collect()));
            i = j + 1;
        } else {
            let s = i;
            while i < chars.len() && !chars[i].is_whitespace() && chars[i] != '(' && chars[i] != ')' && chars[i] != '"' {
                i += 1;
            }
            let w: String = chars[s..i].iter().collect();
            match w.as_str() {
                "AND" | "&&" | "&" => toks.push(T::And),
                "OR" | "||" | "|" => toks.push(T::Or),
                "NOT" | "!" => toks.push(T::Not),
                _ if w.starts_with('-') && w.len() > 1 => {
                    toks.push(T::Not);
                    toks.push(T::Term(w[1..].to_string()));
                }
                _ => toks.push(T::Term(w)),
            }
        }
    }
    // Insert implicit ANDs: term/")" followed by term/"("/NOT.
    let mut out: Vec<T> = Vec::new();
    for t in toks {
        let needs_and = matches!(out.last(), Some(T::Term(_)) | Some(T::R)) && matches!(t, T::Term(_) | T::L | T::Not);
        if needs_and {
            out.push(T::And);
        }
        out.push(t);
    }
    // FTS5's NOT is "a NOT b", so "a AND NOT b" becomes "a NOT b".
    let mut s = String::new();
    let mut depth = 0i32;
    let mut prev: Option<T> = None;
    let mut k = 0;
    while k < out.len() {
        let t = out[k].clone();
        match &t {
            T::Term(w) => {
                let f = fts_term(w).ok_or_else(|| format!("\"{w}\" has no letters or numbers to look for."))?;
                literals.push(literal(w));
                highlight.push(literal(w));
                s.push_str(&f);
            }
            T::And => {
                if out.get(k + 1) == Some(&T::Not) {
                    k += 1;
                    s.push_str(" NOT ");
                    prev = Some(T::Not);
                    k += 1;
                    continue;
                }
                s.push_str(" AND ");
            }
            T::Or => s.push_str(" OR "),
            T::Not => {
                if prev.is_none() || matches!(prev, Some(T::L) | Some(T::Or) | Some(T::Not)) {
                    return Err("NOT needs something before it, like: taxes NOT 2023".into());
                }
                s.push_str(" NOT ");
            }
            T::L => {
                depth += 1;
                s.push('(');
            }
            T::R => {
                depth -= 1;
                if depth < 0 {
                    return Err("There's a ) without a matching (.".into());
                }
                s.push(')');
            }
        }
        prev = Some(t);
        k += 1;
    }
    if depth != 0 {
        return Err("There's a ( without a matching ).".into());
    }
    if matches!(prev, Some(T::And) | Some(T::Or) | Some(T::Not) | None) {
        return Err("The search ends with AND, OR or NOT. Add a word after it.".into());
    }
    Ok(s)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn q(text: &str, mode: &str) -> Query {
        Query { text: text.into(), mode: mode.into(), near: 8, where_: "any".into(), match_case: false, scope: String::new(), limit: 50, live: false, snippets: 40 }
    }

    #[test]
    fn builds_queries() {
        assert_eq!(build_match(&q("crosswind landing", "all")).unwrap().fts, "\"crosswind\" AND \"landing\"");
        assert_eq!(build_match(&q("crosswind landing", "any")).unwrap().fts, "(\"crosswind\" OR \"landing\")");
        assert_eq!(build_match(&q("cross wind", "phrase")).unwrap().fts, "\"cross wind\"");
        assert_eq!(build_match(&q("fuel burn", "near")).unwrap().fts, "NEAR(\"fuel\" \"burn\", 8)");
        assert_eq!(build_match(&q("fuel* -jet \"take off\"", "all")).unwrap().fts, "(\"fuel\"* AND \"take off\") NOT \"jet\"");
        assert_eq!(
            build_match(&q("(vfr OR ifr) weather NOT night", "boolean")).unwrap().fts,
            "(\"vfr\" OR \"ifr\") AND \"weather\" NOT \"night\""
        );
        assert!(build_match(&q("NOT night", "boolean")).is_err());
        assert!(build_match(&q("(a OR b", "boolean")).is_err());
        let mut h = q("stall", "all");
        h.where_ = "heads".into();
        assert_eq!(build_match(&h).unwrap().fts, "{heading} : (\"stall\")");
        let p = build_match(&q("checklist type:pdf,docx", "all")).unwrap();
        assert_eq!(p.types, vec!["pdf", "docx"]);
    }

    #[test]
    fn end_to_end_search() {
        let dir = std::env::temp_dir().join(format!("quill-index-{}", std::process::id()));
        let docs = dir.join("docs");
        std::fs::create_dir_all(docs.join("sub")).unwrap();
        std::fs::create_dir_all(docs.join("node_modules")).unwrap();
        std::fs::write(docs.join("notes.md"), "# Crosswind landings\nHold the upwind aileron into the wind.\n").unwrap();
        std::fs::write(docs.join("sub").join("fuel.txt"), "Fuel burn is about nine gallons per hour at cruise.").unwrap();
        std::fs::write(docs.join("node_modules").join("junk.txt"), "crosswind").unwrap();
        let db = dir.join("index.db");
        let _ = std::fs::remove_file(&db);
        let conn = open_writer(&db).unwrap();
        let shared = Arc::new(Shared::default());
        shared.config.lock().unwrap().enabled = true;
        full_scan(&shared, &conn, &[docs.clone()]);
        finish(&shared, &conn);
        assert_eq!(shared.status.lock().unwrap().docs, 2);

        let idx = Index::default();
        *idx.db_path.lock().unwrap() = Some(db.clone());
        let r = idx.search(&q("crosswind", "all")).unwrap();
        assert_eq!(r.hits.len(), 1, "node_modules is skipped");
        assert!(r.hits[0].snippet.contains('\u{1}'));
        let mut heads = q("aileron", "all");
        heads.where_ = "heads".into();
        assert_eq!(idx.search(&heads).unwrap().hits.len(), 0, "aileron is body text");
        assert_eq!(idx.search(&q("fuel gallons", "near")).unwrap().hits.len(), 1);
        assert_eq!(idx.search(&q("gall*", "all")).unwrap().hits.len(), 1);
        let mut live = q("upwind ailer", "all");
        live.live = true;
        assert_eq!(idx.search(&live).unwrap().hits.len(), 1, "unfinished last word matches as you type");
        let mut scoped = q("fuel", "all");
        scoped.scope = docs.join("sub").to_string_lossy().into_owned();
        assert_eq!(idx.search(&scoped).unwrap().hits.len(), 1);
        scoped.scope = docs.join("other").to_string_lossy().into_owned();
        assert_eq!(idx.search(&scoped).unwrap().hits.len(), 0);
        let mut mc = q("Crosswind", "all");
        mc.match_case = true;
        assert_eq!(idx.search(&mc).unwrap().hits.len(), 1);
        mc.text = "CROSSWIND".into();
        assert_eq!(idx.search(&mc).unwrap().hits.len(), 0);

        // A changed file is picked up, a deleted one dropped.
        std::fs::write(docs.join("sub").join("fuel.txt"), "Now about weight and balance.").unwrap();
        std::fs::remove_file(docs.join("notes.md")).unwrap();
        apply_changes(&shared, &conn, &[docs.clone()], vec![docs.join("sub").join("fuel.txt"), docs.join("notes.md")]);
        assert_eq!(idx.search(&q("balance", "all")).unwrap().hits.len(), 1);
        assert_eq!(idx.search(&q("crosswind", "all")).unwrap().hits.len(), 0);
    }
}

#[cfg(test)]
mod bench {
    use super::*;

    /// cargo test --release --lib bench -- --ignored --nocapture
    #[test]
    #[ignore]
    fn search_speed() {
        let dir = std::env::temp_dir().join("quill-bench-index");
        let docs = dir.join("docs");
        let db = dir.join("index.db");
        if !db.exists() {
            std::fs::create_dir_all(&docs).unwrap();
            let words = ["aircraft", "fuel", "landing", "crosswind", "weather", "airspace", "checklist", "engine", "pilot", "runway", "altitude", "heading", "approach", "stall", "flaps", "radio", "tower", "taxi", "magneto", "carburetor"];
            let mut seed = 7u64;
            for i in 0..3000 {
                let mut text = String::new();
                for _ in 0..600 {
                    seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
                    text.push_str(words[(seed >> 33) as usize % words.len()]);
                    text.push(' ');
                }
                std::fs::write(docs.join(format!("doc {i}.txt")), text).unwrap();
            }
            let conn = open_writer(&db).unwrap();
            let shared = Arc::new(Shared::default());
            shared.config.lock().unwrap().enabled = true;
            let t = Instant::now();
            full_scan(&shared, &conn, &[docs.clone()]);
            eprintln!("indexed 3000 docs in {:?}", t.elapsed());
        }
        let idx = Index::default();
        *idx.db_path.lock().unwrap() = Some(db);
        for (text, mode) in [("fuel", "all"), ("fuel landing", "all"), ("crosswind runway", "near"), ("(stall OR flaps) NOT radio", "boolean"), ("magn", "all")] {
            let mut q = Query { text: text.into(), mode: mode.into(), near: 8, where_: "any".into(), match_case: false, scope: String::new(), limit: 150, live: true, snippets: 40 };
            let _ = idx.search(&q); // warm
            let t = Instant::now();
            let r = idx.search(&q).unwrap();
            eprintln!("{text:28} {mode:8} -> {:4} files in {:?}", r.hits.len(), t.elapsed());
            q.limit = 1;
        }
    }
}
