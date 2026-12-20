//! Search backend: applications (via GIO) and files (background index of $HOME).
//! Pure logic lives here so it can be unit-tested without a display.

use std::path::{Path, PathBuf};
use std::sync::{Arc, RwLock};
use std::time::Duration;

use gtk4::gio;
use gtk4::gio::prelude::*;

/// Max app rows in a result list; the remaining rows go to files.
const MAX_APPS: usize = 4;
/// How deep the file indexer descends below $HOME.
const MAX_DEPTH: u8 = 10;
/// Safety cap on indexed entries (memory is roughly 100–200 bytes per entry).
const MAX_ENTRIES: usize = 300_000;
/// Re-scan interval for the file index.
const REINDEX_EVERY: Duration = Duration::from_secs(600);
/// Directory names never descended into.
const SKIP_DIRS: &[&str] = &["node_modules", "target", "__pycache__", "venv", "site-packages"];

// ---------------------------------------------------------------- scoring

/// Score one lowercase token against a lowercase haystack. `None` = no match.
fn score_token(tok: &str, hay: &str) -> Option<i32> {
    if tok.is_empty() {
        return Some(0);
    }
    if hay == tok {
        return Some(1000);
    }
    if hay.starts_with(tok) {
        return Some(800);
    }
    if let Some(pos) = hay.find(tok) {
        let boundary = hay.as_bytes()[..pos]
            .last()
            .is_some_and(|b| matches!(b, b' ' | b'-' | b'_' | b'.' | b'/'));
        return Some(if boundary { 600 } else { 400 });
    }
    // Fuzzy subsequence ("frfx" -> "firefox"); only for 3+ chars to avoid noise.
    if tok.chars().count() >= 3 {
        let mut it = tok.chars();
        let mut want = it.next();
        let mut gaps = 0i32;
        let mut started = false;
        for c in hay.chars() {
            match want {
                Some(w) if c == w => {
                    started = true;
                    want = it.next();
                }
                Some(_) if started => gaps += 1,
                _ => {}
            }
            if want.is_none() {
                break;
            }
        }
        if want.is_none() {
            return Some((200 - gaps * 10).max(20));
        }
    }
    None
}

/// All tokens must match; the sum is returned, with a small bonus for short haystacks.
pub fn score(tokens: &[String], hay: &str) -> Option<u32> {
    let mut total = 0i32;
    for t in tokens {
        total += score_token(t, hay)?;
    }
    let bonus = 50 - (hay.len().min(100) as i32) / 2;
    Some((total + bonus).max(1) as u32)
}

pub fn tokens(query: &str) -> Vec<String> {
    query.to_lowercase().split_whitespace().map(str::to_owned).collect()
}

// ---------------------------------------------------------------- apps

pub struct AppEntry {
    pub info: gio::AppInfo,
    name: String,
    lname: String,
    lextra: String, // description + executable name
}

/// Snapshot of the installed, visible applications. Cheap enough to call on every open.
pub fn load_apps() -> Vec<AppEntry> {
    gio::AppInfo::all()
        .into_iter()
        .filter(|a| a.should_show())
        .map(|info| {
            let name = info.display_name().to_string();
            // Extra search text: the description plus the executable name (so "code" finds
            // "Visual Studio Code", "ff" style names like "firefox" match too).
            let mut extra = String::new();
            if let Some(d) = info.description() {
                extra.push_str(&d);
            }
            if let Some(stem) = info
                .executable()
                .and_then(|p| p.file_stem().map(|s| s.to_string_lossy().into_owned()))
            {
                extra.push(' ');
                extra.push_str(&stem);
            }
            AppEntry { lname: name.to_lowercase(), lextra: extra.to_lowercase(), name, info }
        })
        .collect()
}

fn app_score(toks: &[String], a: &AppEntry) -> Option<u32> {
    let by_name = score(toks, &a.lname);
    let by_extra = if a.lextra.is_empty() { None } else { score(toks, &a.lextra).map(|s| s / 2) };
    by_name.max(by_extra)
}

// ---------------------------------------------------------------- files

pub struct FileEntry {
    pub path: PathBuf,
    pub name_lower: String,
    pub is_dir: bool,
    pub depth: u8,
}

/// Walk `root` (no symlink following, hidden entries skipped) and collect entries.
pub fn walk(root: &Path) -> Vec<FileEntry> {
    let mut out = Vec::new();
    let mut stack = vec![(root.to_path_buf(), 0u8)];
    while let Some((dir, depth)) = stack.pop() {
        let Ok(rd) = std::fs::read_dir(&dir) else { continue };
        for e in rd.flatten() {
            if out.len() >= MAX_ENTRIES {
                return out;
            }
            let name = e.file_name().to_string_lossy().into_owned();
            if name.starts_with('.') {
                continue;
            }
            let Ok(ft) = e.file_type() else { continue };
            if ft.is_symlink() {
                continue;
            }
            let path = e.path();
            if ft.is_dir() {
                if SKIP_DIRS.contains(&name.as_str()) {
                    continue;
                }
                if depth < MAX_DEPTH {
                    stack.push((path.clone(), depth + 1));
                }
                out.push(FileEntry { path, name_lower: name.to_lowercase(), is_dir: true, depth });
            } else if ft.is_file() {
                out.push(FileEntry { path, name_lower: name.to_lowercase(), is_dir: false, depth });
            }
        }
    }
    out
}

pub struct FileHit {
    pub path: PathBuf,
    pub is_dir: bool,
}

pub fn search_entries(entries: &[FileEntry], toks: &[String], limit: usize) -> Vec<FileHit> {
    if toks.is_empty() {
        return Vec::new();
    }
    let mut hits: Vec<(u32, usize)> = entries
        .iter()
        .enumerate()
        .filter_map(|(i, e)| {
            score(toks, &e.name_lower).map(|s| (s + 10 - (e.depth as u32).min(10), i))
        })
        .collect();
    if hits.len() > limit {
        hits.select_nth_unstable_by(limit, |a, b| b.0.cmp(&a.0));
        hits.truncate(limit);
    }
    hits.sort_by(|a, b| b.0.cmp(&a.0));
    hits.into_iter()
        .map(|(_, i)| FileHit { path: entries[i].path.clone(), is_dir: entries[i].is_dir })
        .collect()
}

/// Shared, periodically refreshed index of the user's files.
#[derive(Clone, Default)]
pub struct FileIndex(Arc<RwLock<Vec<FileEntry>>>);

impl FileIndex {
    pub fn spawn(root: PathBuf) -> Self {
        let idx = Self::default();
        let shared = idx.0.clone();
        std::thread::spawn(move || loop {
            let entries = walk(&root);
            if let Ok(mut w) = shared.write() {
                *w = entries;
            }
            std::thread::sleep(REINDEX_EVERY);
        });
        idx
    }

    pub fn len(&self) -> usize {
        self.0.read().map(|v| v.len()).unwrap_or(0)
    }

    pub fn search(&self, toks: &[String], limit: usize) -> Vec<FileHit> {
        match self.0.read() {
            Ok(v) => search_entries(&v, toks, limit),
            Err(_) => Vec::new(),
        }
    }
}

// ---------------------------------------------------------------- combined results

pub enum HitKind {
    App(gio::AppInfo),
    File { path: PathBuf, is_dir: bool },
}

pub struct Hit {
    pub kind: HitKind,
    pub title: String,
    pub subtitle: String,
}

/// "/home/u/Documents/a.txt" -> "~/Documents"
pub fn display_dir(path: &Path) -> String {
    let parent = path.parent().unwrap_or(path);
    let s = parent.to_string_lossy().into_owned();
    match std::env::var("HOME") {
        Ok(h) if !h.is_empty() && s.starts_with(&h) => format!("~{}", &s[h.len()..]),
        _ => s,
    }
}

/// Apps first (best `MAX_APPS`), then files for the remaining rows.
pub fn combine(apps: &[AppEntry], files: &FileIndex, query: &str, max_rows: usize) -> Vec<Hit> {
    let toks = tokens(query);
    if toks.is_empty() {
        return Vec::new();
    }
    let mut scored: Vec<(u32, &AppEntry)> =
        apps.iter().filter_map(|a| app_score(&toks, a).map(|s| (s, a))).collect();
    scored.sort_by(|a, b| b.0.cmp(&a.0));
    scored.truncate(MAX_APPS.min(max_rows));

    let mut out: Vec<Hit> = scored
        .into_iter()
        .map(|(_, a)| Hit {
            kind: HitKind::App(a.info.clone()),
            title: a.name.clone(),
            subtitle: "Aplikasi".into(),
        })
        .collect();

    let room = max_rows.saturating_sub(out.len());
    for f in files.search(&toks, room) {
        let title = f.path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        out.push(Hit {
            subtitle: display_dir(&f.path),
            title,
            kind: HitKind::File { path: f.path, is_dir: f.is_dir },
        });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn t(q: &str) -> Vec<String> { tokens(q) }

    #[test]
    fn ranking_exact_prefix_word_substring_fuzzy() {
        let s = |hay: &str| score(&t("fire"), hay);
        assert!(s("fire").unwrap() > s("firefox").unwrap());
        assert!(s("firefox").unwrap() > s("my fire app").unwrap());
        assert!(s("my fire app").unwrap() > s("campfire").unwrap());
        assert!(s("nothing here").is_none());
        assert!(score(&t("frfx"), "firefox").is_some(), "fuzzy subsequence");
        assert!(score(&t("fx"), "firefox").is_none(), "2-char tokens are not fuzzy");
    }

    #[test]
    fn all_tokens_must_match() {
        assert!(score(&t("web brow"), "web browser").is_some());
        assert!(score(&t("web zzz"), "web browser").is_none());
    }

    #[test]
    fn walk_skips_hidden_and_junk_and_search_finds_files() {
        let root = std::env::temp_dir().join(format!("pulau-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("Docs/Laporan")).unwrap();
        std::fs::create_dir_all(root.join(".hidden")).unwrap();
        std::fs::create_dir_all(root.join("node_modules/x")).unwrap();
        std::fs::write(root.join("Docs/Laporan/Skripsi Final.pdf"), b"x").unwrap();
        std::fs::write(root.join("Docs/catatan.txt"), b"x").unwrap();
        std::fs::write(root.join(".hidden/secret.txt"), b"x").unwrap();
        std::fs::write(root.join("node_modules/x/skripsi.js"), b"x").unwrap();

        let entries = walk(&root);
        let hits = search_entries(&entries, &t("skripsi"), 10);
        assert_eq!(hits.len(), 1, "only the real file: {:?}", hits.iter().map(|h| &h.path).collect::<Vec<_>>());
        assert!(hits[0].path.ends_with("Skripsi Final.pdf"));
        assert!(!hits[0].is_dir);
        assert!(search_entries(&entries, &t("secret"), 10).is_empty());
        let dirs = search_entries(&entries, &t("laporan"), 10);
        assert!(dirs[0].is_dir);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn limit_keeps_best_matches() {
        let mk = |n: &str| FileEntry { path: PathBuf::from(format!("/x/{n}")), name_lower: n.into(), is_dir: false, depth: 1 };
        let entries = vec![mk("zzz-notes"), mk("notes"), mk("a-notes-b"), mk("notes.txt")];
        let hits = search_entries(&entries, &t("notes"), 2);
        assert_eq!(hits.len(), 2);
        assert!(hits[0].path.ends_with("notes"), "exact match first");
    }
}
