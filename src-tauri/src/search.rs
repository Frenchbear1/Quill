//! Recursive search under a folder, streamed back to the UI as it goes.
//! Supports plain text ("report"), wildcards ("*.pdf", "IMG_20??*") and
//! multiple words ("tax 2024").

use crate::listing::read_dir_raw;
use crate::model::{Entry, A_HIDDEN, A_LINK, A_SYSTEM};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

pub const MAX_RESULTS: usize = 20_000;

enum Matcher {
    Words(Vec<String>),
    Glob(Vec<char>),
}

impl Matcher {
    fn new(q: &str) -> Self {
        let q = q.trim().to_lowercase();
        if q.contains('*') || q.contains('?') {
            Matcher::Glob(q.chars().collect())
        } else {
            Matcher::Words(q.split_whitespace().map(String::from).collect())
        }
    }
    fn is_match(&self, name: &str) -> bool {
        let n = name.to_lowercase();
        match self {
            Matcher::Words(w) => w.iter().all(|w| n.contains(w.as_str())),
            Matcher::Glob(g) => glob(g, &n.chars().collect::<Vec<_>>()),
        }
    }
}

fn glob(p: &[char], s: &[char]) -> bool {
    let (mut pi, mut si) = (0, 0);
    let (mut star, mut mark) = (None, 0);
    while si < s.len() {
        if pi < p.len() && (p[pi] == '?' || p[pi] == s[si]) {
            pi += 1;
            si += 1;
        } else if pi < p.len() && p[pi] == '*' {
            star = Some(pi);
            mark = si;
            pi += 1;
        } else if let Some(st) = star {
            pi = st + 1;
            mark += 1;
            si = mark;
        } else {
            return false;
        }
    }
    while pi < p.len() && p[pi] == '*' {
        pi += 1;
    }
    pi == p.len()
}

pub fn run(
    root: &str,
    query: &str,
    show_hidden: bool,
    cancel: &AtomicBool,
    emit: &mut dyn FnMut(Vec<Entry>, bool, usize),
) {
    let m = Matcher::new(query);
    let sep = std::path::MAIN_SEPARATOR;
    let mut queue = std::collections::VecDeque::from([root.to_string()]);
    let mut batch = Vec::new();
    let mut found = 0usize;
    let mut scanned = 0usize;
    let mut last = Instant::now();
    while let Some(dir) = queue.pop_front() {
        if cancel.load(Ordering::Relaxed) {
            return;
        }
        let Ok(entries) = read_dir_raw(&dir) else { continue };
        for mut e in entries {
            scanned += 1;
            if !show_hidden && e.a & (A_HIDDEN | A_SYSTEM) != 0 {
                continue;
            }
            if e.d && e.a & A_LINK == 0 {
                let mut p = dir.clone();
                if !p.ends_with(sep) {
                    p.push(sep);
                }
                p.push_str(&e.n);
                queue.push_back(p);
            }
            if m.is_match(&e.n) {
                e.p = Some(dir.clone());
                batch.push(e);
                found += 1;
                if found >= MAX_RESULTS {
                    emit(std::mem::take(&mut batch), true, scanned);
                    return;
                }
            }
        }
        if !batch.is_empty() && (last.elapsed() > Duration::from_millis(80) || batch.len() > 400) {
            last = Instant::now();
            emit(std::mem::take(&mut batch), false, scanned);
        }
    }
    emit(batch, true, scanned);
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn globbing() {
        assert!(Matcher::new("*.PDF").is_match("Tax Return.pdf"));
        assert!(!Matcher::new("*.pdf").is_match("a.pdfx"));
        assert!(Matcher::new("img_20??*").is_match("IMG_2024_01.jpg"));
        assert!(Matcher::new("tax 2024").is_match("2024 taxes.xlsx"));
    }
}
