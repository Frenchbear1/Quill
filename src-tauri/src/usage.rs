//! "Recommended": learns which files and folders you use.
//!
//! For each item Quill keeps how often you open it, when (the last 24 times),
//! and what you tend to open right after it. Ranking is "frecency" (frequent
//! + recent, the way browser address bars rank sites) with boosts for the
//! current time of day, the day of the week, and what you just opened.
//! Everything stays in one small JSON file on this computer.

use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

const MAX_VISITS: usize = 24;
const MAX_ITEMS: usize = 4000;
const AFTER_WINDOW_MS: i64 = 30 * 60 * 1000;

#[derive(Serialize, Deserialize, Clone, Default)]
pub struct Item {
    pub path: String,
    pub dir: bool,
    pub count: u32,
    pub visits: Vec<i64>,
    /// what you opened next, and how often
    #[serde(default)]
    pub after: Vec<(String, u32)>,
}

#[derive(Serialize, Deserialize, Default)]
struct Data {
    items: HashMap<String, Item>,
    last: Option<(String, i64)>,
}

pub struct Usage {
    file: Mutex<Option<PathBuf>>,
    data: Mutex<Data>,
    dirty: AtomicBool,
    pub paused: AtomicBool,
}

#[derive(Serialize, Clone)]
pub struct Rec {
    pub path: String,
    pub dir: bool,
    pub score: f64,
    pub reason: String,
}

pub fn now_ms() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis() as i64).unwrap_or(0)
}

fn key(path: &str) -> String {
    let p = path.trim_end_matches(['\\', '/']);
    if cfg!(windows) {
        p.to_lowercase()
    } else {
        p.to_string()
    }
}

impl Default for Usage {
    fn default() -> Self {
        Self { file: Mutex::new(None), data: Mutex::new(Data::default()), dirty: AtomicBool::new(false), paused: AtomicBool::new(false) }
    }
}

impl Usage {
    /// Load from disk and start a background saver.
    pub fn open(self: &std::sync::Arc<Self>, file: PathBuf) {
        if let Ok(text) = std::fs::read_to_string(&file) {
            if let Ok(d) = serde_json::from_str::<Data>(&text) {
                *self.data.lock().unwrap() = d;
            }
        }
        *self.file.lock().unwrap() = Some(file);
        let me = self.clone();
        std::thread::Builder::new()
            .name("quill-usage".into())
            .spawn(move || loop {
                std::thread::sleep(Duration::from_secs(3));
                me.flush();
            })
            .ok();
    }

    pub fn flush(&self) {
        if !self.dirty.swap(false, Ordering::Relaxed) {
            return;
        }
        let Some(file) = self.file.lock().unwrap().clone() else { return };
        let json = {
            let d = self.data.lock().unwrap();
            serde_json::to_string(&*d).unwrap_or_default()
        };
        if let Some(parent) = file.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        let tmp = file.with_extension("tmp");
        if std::fs::write(&tmp, json).is_ok() {
            let _ = std::fs::rename(&tmp, &file);
        }
    }

    pub fn track(&self, path: &str, dir: bool) {
        if self.paused.load(Ordering::Relaxed) || path.is_empty() {
            return;
        }
        self.track_at(path, dir, now_ms());
    }

    fn track_at(&self, path: &str, dir: bool, t: i64) {
        let k = key(path);
        let mut d = self.data.lock().unwrap();
        // Remember "opened B after A" (ignore going into a folder you were just in).
        if let Some((last, lt)) = d.last.clone() {
            if last != k && t >= lt && t - lt < AFTER_WINDOW_MS {
                if let Some(prev) = d.items.get_mut(&last) {
                    match prev.after.iter_mut().find(|(p, _)| *p == k) {
                        Some(e) => e.1 += 1,
                        None => prev.after.push((k.clone(), 1)),
                    }
                    prev.after.sort_by(|a, b| b.1.cmp(&a.1));
                    prev.after.truncate(6);
                }
            }
        }
        let item = d.items.entry(k.clone()).or_insert_with(|| Item { path: path.to_string(), dir, ..Default::default() });
        // Re-opening within a few seconds is one visit, not two.
        if item.visits.last().map(|&v| (t - v).abs() < 5_000).unwrap_or(false) {
            return;
        }
        item.path = path.to_string();
        item.dir = dir;
        item.count += 1;
        item.visits.push(t);
        if item.visits.len() > MAX_VISITS {
            item.visits.remove(0);
        }
        d.last = Some((k, t));
        if d.items.len() > MAX_ITEMS {
            prune(&mut d.items);
        }
        self.dirty.store(true, Ordering::Relaxed);
    }

    pub fn forget(&self, path: &str) {
        let k = key(path);
        let mut d = self.data.lock().unwrap();
        d.items.remove(&k);
        for it in d.items.values_mut() {
            it.after.retain(|(p, _)| *p != k);
        }
        self.dirty.store(true, Ordering::Relaxed);
    }

    pub fn clear(&self) {
        *self.data.lock().unwrap() = Data::default();
        self.dirty.store(true, Ordering::Relaxed);
        self.flush();
    }

    /// Items you opened, newest first: (path, dir, last opened).
    pub fn recent(&self, limit: usize) -> Vec<(String, bool, i64)> {
        let d = self.data.lock().unwrap();
        let mut v: Vec<_> = d
            .items
            .values()
            .filter_map(|i| i.visits.last().map(|&t| (i.path.clone(), i.dir, t)))
            .collect();
        v.sort_by(|a, b| b.2.cmp(&a.2));
        v.truncate(limit);
        v
    }

    /// `tz_offset_min` is minutes to add to UTC to get local time.
    pub fn recommend(&self, limit: usize, tz_offset_min: i64, exclude: &[String]) -> Vec<Rec> {
        self.recommend_at(now_ms(), limit, tz_offset_min, exclude)
    }

    fn recommend_at(&self, now: i64, limit: usize, tz: i64, exclude: &[String]) -> Vec<Rec> {
        let d = self.data.lock().unwrap();
        let excluded: Vec<String> = exclude.iter().map(|e| key(e)).collect();
        let local_hour = |t: i64| (((t / 60_000 + tz).rem_euclid(1440)) / 60) as i32;
        // 1970-01-01 was a Thursday (4).
        let local_wday = |t: i64| (((t / 60_000 + tz).div_euclid(1440) + 4).rem_euclid(7)) as i32;
        let now_h = local_hour(now);
        let now_w = local_wday(now);
        let last = d.last.as_ref().filter(|(_, t)| now - t < AFTER_WINDOW_MS).map(|(k, _)| k.clone());
        let after_last: HashMap<&str, u32> = last
            .as_ref()
            .and_then(|k| d.items.get(k))
            .map(|i| i.after.iter().map(|(p, c)| (p.as_str(), *c)).collect())
            .unwrap_or_default();
        let last_name = last
            .as_ref()
            .and_then(|k| d.items.get(k))
            .map(|i| name_of(&i.path))
            .unwrap_or_default();

        let mut recs: Vec<Rec> = Vec::new();
        for (k, it) in &d.items {
            if it.visits.is_empty() || excluded.contains(k) || is_root(&it.path) {
                continue;
            }
            // Frecency: total count × average weight of the sampled visits.
            let weight: f64 = it
                .visits
                .iter()
                .map(|&v| {
                    let days = (now - v) as f64 / 86_400_000.0;
                    match days {
                        d if d < 1.0 => 120.0,
                        d if d < 4.0 => 100.0,
                        d if d < 14.0 => 70.0,
                        d if d < 31.0 => 50.0,
                        d if d < 90.0 => 30.0,
                        _ => 10.0,
                    }
                })
                .sum::<f64>()
                / it.visits.len() as f64;
            let mut score = (it.count as f64).sqrt() * weight;
            let mut reason = String::new();
            let n = it.visits.len() as f64;

            // Only call it a habit once it has held on at least 3 different days.
            let mut days: Vec<i64> = it.visits.iter().map(|&v| (v / 60_000 + tz).div_euclid(1440)).collect();
            days.dedup();
            if days.len() >= 3 {
                let near_hour = it.visits.iter().filter(|&&v| (local_hour(v) - now_h).rem_euclid(24).min((now_h - local_hour(v)).rem_euclid(24)) <= 1).count() as f64 / n;
                let same_day = it.visits.iter().filter(|&&v| local_wday(v) == now_w).count() as f64 / n;
                score *= 1.0 + near_hour * 1.2 + same_day * 0.6;
                if near_hour >= 0.5 {
                    reason = format!("You usually open this around {}", hour_label(now_h));
                } else if same_day >= 0.5 {
                    reason = format!("You often open this on {}s", DAYS[now_w as usize]);
                }
            }
            if let Some(&c) = after_last.get(k.as_str()) {
                score *= 1.0 + (c.min(5) as f64) * 0.5;
                if c >= 2 {
                    reason = format!("You often open this after {last_name}");
                }
            }
            if reason.is_empty() {
                let age_days = (now - *it.visits.last().unwrap()) / 86_400_000;
                reason = if it.count >= 5 {
                    format!("Opened {} times", it.count)
                } else if age_days < 1 {
                    "Opened today".into()
                } else if age_days < 2 {
                    "Opened yesterday".into()
                } else {
                    format!("Opened {age_days} days ago")
                };
            }
            recs.push(Rec { path: it.path.clone(), dir: it.dir, score, reason });
        }
        recs.sort_by(|a, b| b.score.partial_cmp(&a.score).unwrap_or(std::cmp::Ordering::Equal));
        // Drop items that no longer exist (checking only the top of the list).
        recs.into_iter().filter(|r| Path::new(&r.path).exists()).take(limit).collect()
    }
}

const DAYS: [&str; 7] = ["Sunday", "Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday"];

fn hour_label(h: i32) -> String {
    match h {
        0 => "midnight".into(),
        12 => "noon".into(),
        h if h < 12 => format!("{h} AM"),
        h => format!("{} PM", h - 12),
    }
}

fn name_of(path: &str) -> String {
    path.trim_end_matches(['\\', '/']).rsplit(['\\', '/']).next().unwrap_or(path).to_string()
}

fn is_root(path: &str) -> bool {
    let p = path.trim_end_matches(['\\', '/']);
    p.is_empty() || (p.len() == 2 && p.ends_with(':')) || dirs::home_dir().map(|h| key(&h.to_string_lossy()) == key(p)).unwrap_or(false)
}

fn prune(items: &mut HashMap<String, Item>) {
    let mut v: Vec<(String, i64)> = items.iter().map(|(k, i)| (k.clone(), *i.visits.last().unwrap_or(&0))).collect();
    v.sort_by(|a, b| a.1.cmp(&b.1));
    for (k, _) in v.into_iter().take(items.len() - MAX_ITEMS * 9 / 10) {
        items.remove(&k);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn learns_frequency_time_and_sequence() {
        let dir = std::env::temp_dir().join(format!("quill-usage-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let p = |n: &str| {
            let f = dir.join(n);
            std::fs::write(&f, b"x").unwrap();
            f.to_string_lossy().into_owned()
        };
        let (budget, notes, log, sheet) = (p("budget.xlsx"), p("notes.md"), p("log.txt"), p("sheet.csv"));
        let u = Usage::default();
        let day = 86_400_000i64;
        let base = 1_795_000_000_000i64; // a recent instant
        // budget: opened every morning at the same hour for 6 days
        for i in (0..6).rev() {
            u.track_at(&budget, false, base - i * day);
            // and the sheet right after it
            u.track_at(&sheet, false, base - i * day + 60_000);
        }
        // notes: opened often, but long ago
        for i in (0..10).rev() {
            u.track_at(&notes, false, base - 200 * day - i * 3_600_000);
        }
        // log: once, just now
        u.track_at(&log, false, base + 10_000);
        let recs = u.recommend_at(base + 20_000, 10, 0, &[]);
        let names: Vec<String> = recs.iter().map(|r| name_of(&r.path)).collect();
        // the daily pair comes first, the old favourite last
        assert!(names[..2].contains(&"budget.xlsx".to_string()), "{names:?}");
        assert!(names[..2].contains(&"sheet.csv".to_string()), "{names:?}");
        assert_eq!(names.last().unwrap(), "notes.md", "{names:?}");
        let budget_rec = recs.iter().find(|r| r.path == budget).unwrap();
        assert!(budget_rec.reason.contains("around"), "{}", budget_rec.reason);
        // right after opening budget, sheet is suggested because of the sequence
        u.track_at(&budget, false, base + 7 * day);
        let recs = u.recommend_at(base + 7 * day + 1_000, 10, 0, &[budget.clone()]);
        assert_eq!(name_of(&recs[0].path), "sheet.csv");
        assert!(recs[0].reason.contains("after budget.xlsx"), "{}", recs[0].reason);
    }
}
