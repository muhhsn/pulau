//! Album art: `file://` URLs are used as they are; http(s) ones are downloaded once with `curl`.

use std::path::PathBuf;

fn percent_decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' && i + 2 < b.len() {
            if let Ok(v) = u8::from_str_radix(&s[i + 1..i + 3], 16) { out.push(v); i += 3; continue; }
        }
        out.push(b[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

pub fn local_path(url: &str) -> Option<PathBuf> {
    url.strip_prefix("file://").map(|p| PathBuf::from(percent_decode(p)))
}

fn cache_file(url: &str) -> Option<PathBuf> {
    let base = std::env::var_os("XDG_CACHE_HOME").map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".cache")))?;
    let mut h: u64 = 0xcbf29ce484222325;
    for b in url.bytes() { h ^= b as u64; h = h.wrapping_mul(0x100000001b3); }
    Some(base.join("pulau").join("art").join(format!("{h:016x}.img")))
}

/// Returns a local image path for `url`, downloading it if needed.
pub async fn resolve(url: &str) -> Option<PathBuf> {
    if url.is_empty() { return None; }
    if let Some(p) = local_path(url) { return p.exists().then_some(p); }
    if !(url.starts_with("http://") || url.starts_with("https://")) { return None; }
    let path = cache_file(url)?;
    if path.exists() { return Some(path); }
    tokio::fs::create_dir_all(path.parent()?).await.ok()?;
    let tmp = path.with_extension("part");
    let ok = tokio::process::Command::new("curl")
        .args(["-sS", "-f", "-L", "--max-time", "10", "--max-filesize", "5000000", "-o"])
        .arg(&tmp).arg(url)
        .stdin(std::process::Stdio::null()).stderr(std::process::Stdio::null())
        .status().await.map(|s| s.success()).unwrap_or(false);
    if !ok { let _ = tokio::fs::remove_file(&tmp).await; return None; }
    tokio::fs::rename(&tmp, &path).await.ok()?;
    Some(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn file_urls_are_decoded() {
        assert_eq!(local_path("file:///tmp/a%20b.png"), Some(PathBuf::from("/tmp/a b.png")));
        assert_eq!(local_path("https://x/y.jpg"), None);
    }
}
