//! Synced lyrics from LRCLIB (https://lrclib.net), fetched with `curl` and cached on disk.
//! LRC format: lines like `[01:23.45] some text`.

use std::path::PathBuf;
use std::sync::Arc;

#[derive(Debug, Clone, PartialEq)]
pub struct Line {
    pub at_us: i64,
    pub text: String,
}

/// Lyrics of one track. `key` identifies the track they belong to.
#[derive(Debug, Clone, PartialEq)]
pub struct Lyrics {
    pub key: String,
    pub lines: Arc<Vec<Line>>,
}

pub fn track_key(artist: &str, title: &str) -> String {
    format!("{}\u{1f}{}", artist.trim().to_lowercase(), title.trim().to_lowercase())
}

/// Parses LRC text. Several timestamps per line are allowed; metadata tags ([ar:..]) are skipped.
pub fn parse_lrc(src: &str) -> Vec<Line> {
    let mut out = Vec::new();
    for raw in src.lines() {
        let mut rest = raw.trim();
        let mut stamps = Vec::new();
        while let Some(r) = rest.strip_prefix('[') {
            let Some(end) = r.find(']') else { break };
            match parse_stamp(&r[..end]) {
                Some(t) => stamps.push(t),
                None => break,
            }
            rest = r[end + 1..].trim_start();
        }
        for t in stamps {
            out.push(Line { at_us: t, text: rest.to_string() });
        }
    }
    out.sort_by_key(|l| l.at_us);
    out
}

fn parse_stamp(s: &str) -> Option<i64> {
    let (m, sec) = s.split_once(':')?;
    let m: i64 = m.parse().ok()?;
    let sec: f64 = sec.parse().ok()?;
    if !(0.0..61.0).contains(&sec) { return None; }
    Some(m * 60_000_000 + (sec * 1_000_000.0).round() as i64)
}

/// Index of the line being sung at `pos_us` (last line whose time has passed).
pub fn current_index(lines: &[Line], pos_us: i64) -> Option<usize> {
    let n = lines.partition_point(|l| l.at_us <= pos_us);
    n.checked_sub(1)
}

fn cache_path(key: &str) -> Option<PathBuf> {
    let base = std::env::var_os("XDG_CACHE_HOME").map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".cache")))?;
    let mut h: u64 = 0xcbf29ce484222325; // FNV-1a
    for b in key.bytes() { h ^= b as u64; h = h.wrapping_mul(0x100000001b3); }
    Some(base.join("pulau").join("lyrics").join(format!("{h:016x}.lrc")))
}

async fn curl(url: &str, params: &[(&str, String)]) -> Option<String> {
    let mut c = tokio::process::Command::new("curl");
    c.args(["-sS", "-f", "--max-time", "8", "-G", url, "-H", "User-Agent: Pulau (https://github.com/muhhsn/pulau)"]);
    for (k, v) in params { c.arg("--data-urlencode").arg(format!("{k}={v}")); }
    let out = c.stdin(std::process::Stdio::null()).stderr(std::process::Stdio::null()).output().await.ok()?;
    if !out.status.success() { return None; }
    String::from_utf8(out.stdout).ok()
}

fn synced_of(v: &serde_json::Value) -> Option<&str> {
    v.get("syncedLyrics")?.as_str().filter(|s| !s.trim().is_empty())
}

/// Finds synced lyrics: exact lookup first, then a search that prefers the closest duration.
pub async fn fetch(artist: &str, title: &str, album: &str, length_s: i64) -> Option<String> {
    let mut p = vec![("artist_name", artist.to_string()), ("track_name", title.to_string())];
    if !album.is_empty() { p.push(("album_name", album.to_string())); }
    if length_s > 0 { p.push(("duration", length_s.to_string())); }
    if let Some(body) = curl("https://lrclib.net/api/get", &p).await {
        if let Ok(v) = serde_json::from_str::<serde_json::Value>(&body) {
            if let Some(s) = synced_of(&v) { return Some(s.to_string()); }
        }
    }
    let body = curl("https://lrclib.net/api/search",
        &[("artist_name", artist.to_string()), ("track_name", title.to_string())]).await?;
    let v: serde_json::Value = serde_json::from_str(&body).ok()?;
    v.as_array()?.iter()
        .filter(|e| synced_of(e).is_some())
        .min_by_key(|e| {
            let d = e.get("duration").and_then(|d| d.as_f64()).unwrap_or(0.0);
            if length_s > 0 { ((d - length_s as f64).abs() * 10.0) as i64 } else { 0 }
        })
        .and_then(synced_of).map(str::to_string)
}

/// Cache first, then network. Returns parsed lines (None when nothing synced was found).
pub async fn load(artist: &str, title: &str, album: &str, length_s: i64) -> Option<Vec<Line>> {
    let key = track_key(artist, title);
    let path = cache_path(&key);
    if let Some(p) = &path {
        if let Ok(s) = tokio::fs::read_to_string(p).await {
            let l = parse_lrc(&s);
            if !l.is_empty() { return Some(l); }
        }
    }
    let text = fetch(artist, title, album, length_s).await?;
    let lines = parse_lrc(&text);
    if lines.is_empty() { return None; }
    if let Some(p) = &path {
        if let Some(d) = p.parent() { let _ = tokio::fs::create_dir_all(d).await; }
        let _ = tokio::fs::write(p, &text).await;
    }
    Some(lines)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_basic_and_skips_tags() {
        let l = parse_lrc("[ar:Foo]\n[00:12.50] halo\n[01:02.00]dunia\n");
        assert_eq!(l.len(), 2);
        assert_eq!(l[0], Line { at_us: 12_500_000, text: "halo".into() });
        assert_eq!(l[1].at_us, 62_000_000);
    }

    #[test]
    fn multiple_stamps_and_sorting() {
        let l = parse_lrc("[00:30.00][00:10.00]ulang\n[00:20.00]tengah");
        let t: Vec<_> = l.iter().map(|x| x.at_us / 1_000_000).collect();
        assert_eq!(t, vec![10, 20, 30]);
        assert_eq!(l[0].text, "ulang");
    }

    #[test]
    fn current_line_lookup() {
        let l = parse_lrc("[00:10.00]a\n[00:20.00]b\n[00:30.00]c");
        assert_eq!(current_index(&l, 5_000_000), None);
        assert_eq!(current_index(&l, 10_000_000), Some(0));
        assert_eq!(current_index(&l, 25_000_000), Some(1));
        assert_eq!(current_index(&l, 99_000_000), Some(2));
    }

    #[test]
    fn key_ignores_case_and_space() {
        assert_eq!(track_key(" Foo ", "Bar"), track_key("foo", " bar"));
    }
}
