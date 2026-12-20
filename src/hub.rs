//! The hub owns activities that have no external source (voice memo, screen recording),
//! merges everything into a Snapshot and publishes it to the UI.

use std::path::PathBuf;
use std::process::Stdio;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use async_channel::{Receiver, Sender};
use tokio::process::{Child, Command as Proc};

use crate::model::*;
use crate::mpris::MusicCmd;

const TOAST_TTL: Duration = Duration::from_secs(5);

struct Rec {
    /// Voice memo: always Some (pw-record). Screen recording: the `spectacle -R` process.
    child: Option<Child>,
    started: Instant,
    screen: bool,
    paused: bool,
    path: PathBuf,
}

/// `$HOME/<dir>/<prefix>-<unix time>.<ext>`, creating the folder.
fn stamped_path(dir: &[&str], prefix: &str, ext: &str) -> PathBuf {
    let mut p = PathBuf::from(std::env::var("HOME").unwrap_or_else(|_| ".".into()));
    for d in dir { p.push(d); }
    let _ = std::fs::create_dir_all(&p);
    let ts = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
    p.join(format!("{prefix}-{ts}.{ext}"))
}

fn memo_path() -> PathBuf { stamped_path(&["Music", "Pulau"], "memo", "wav") }

/// Region screenshot through Spectacle's background mode; reports through toasts.
async fn screenshot(tx: Sender<Event>) {
    let path = stamped_path(&["Pictures", "Screenshots"], "Pulau", "png");
    let status = Proc::new("spectacle")
        .args(["-b", "-n", "-r", "-o"]).arg(&path)
        .stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null())
        .status().await;
    let n = match status {
        Err(e) => notice("Pulau", "Screenshot gagal", format!("spectacle tidak bisa dijalankan: {e}")),
        Ok(s) if s.success() && path.exists() => notice("Screenshot tersimpan", path.display().to_string(), ""),
        Ok(_) => notice("Pulau", "Screenshot dibatalkan", "Tidak ada gambar yang disimpan"),
    };
    let _ = tx.send(Event::Notice(n)).await;
}

/// Ask Spectacle (single instance) to finish the running recording, then report the result.
/// Running `spectacle` again while it records is the stop gesture reported by KDE users; it is
/// not an officially documented CLI, hence the explicit fallback hint in the toast.
async fn finish_screen_recording(path: PathBuf, child: Option<Child>, tx: Sender<Event>) {
    let _ = Proc::new("spectacle")
        .stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null())
        .spawn();
    if let Some(mut c) = child {
        let _ = tokio::time::timeout(Duration::from_secs(8), c.wait()).await;
    } else {
        tokio::time::sleep(Duration::from_secs(3)).await;
    }
    let saved = std::fs::metadata(&path).map(|m| m.len() > 0).unwrap_or(false);
    let n = if saved {
        notice("Rekaman layar tersimpan", path.display().to_string(), "")
    } else {
        notice("Pulau", "Rekaman layar belum terdeteksi",
               "Kalau masih merekam, hentikan lewat ikon Spectacle di system tray")
    };
    let _ = tx.send(Event::Notice(n)).await;
}

fn notice(app: &str, summary: impl Into<String>, body: impl Into<String>) -> Notice {
    Notice { app: app.into(), summary: summary.into(), body: body.into() }
}

/// RFC 3986 percent-encoding of a filesystem path into a file:// URI.
pub fn file_uri(path: &std::path::Path) -> String {
    use std::os::unix::ffi::OsStrExt;
    let mut out = String::from("file://");
    for &b in path.as_os_str().as_bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' | b'/' => out.push(b as char),
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

/// Ask the running file manager (Dolphin, Nautilus, Thunar, ...) to show the item via
/// org.freedesktop.FileManager1, so the file ends up selected. Falls back to opening the folder.
async fn reveal(path: &std::path::Path, is_dir: bool) -> anyhow::Result<()> {
    let uri = file_uri(path);
    let method = if is_dir { "ShowFolders" } else { "ShowItems" };
    let conn = zbus::Connection::session().await?;
    let call = conn
        .call_method(
            Some("org.freedesktop.FileManager1"),
            "/org/freedesktop/FileManager1",
            Some("org.freedesktop.FileManager1"),
            method,
            &(vec![uri], ""),
        )
        .await;
    if call.is_ok() {
        return Ok(());
    }
    // Fallback: open the containing folder (no selection) with the default handler.
    let dir = if is_dir { path } else { path.parent().unwrap_or(path) };
    let status = Proc::new("xdg-open").arg(dir)
        .stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null())
        .status().await;
    match status {
        Ok(s) if s.success() => Ok(()),
        _ => anyhow::bail!("file manager tidak merespons (FileManager1 dan xdg-open gagal)"),
    }
}

pub async fn run(
    ev_rx: Receiver<Event>,
    ui_tx: Sender<Snapshot>,
    cmd_rx: Receiver<Cmd>,
    music_tx: Sender<MusicCmd>,
    ev_tx: Sender<Event>,
) {
    let mut snap = Snapshot::default();
    let mut sent: Option<Snapshot> = None;
    let mut rec: Option<Rec> = None;
    let mut lyric_key: Option<String> = None;
    let mut art_key = String::new();
    let mut toast_until: Option<Instant> = None;
    let mut tick = tokio::time::interval(Duration::from_millis(250));

    loop {
        let mut new_toast: Option<(Notice, Duration)> = None;

        tokio::select! {
            _ = tick.tick() => {}
            Ok(ev) = ev_rx.recv() => match ev {
                Event::Music(m) => {
                    let key = m.as_ref().filter(|n| !n.title.is_empty())
                        .map(|n| crate::lyrics::track_key(&n.artist, &n.title));
                    if key != lyric_key {
                        snap.lyrics = None;
                        lyric_key = key.clone();
                        if let (Some(_), Some(n)) = (key, m.as_ref()) {
                            let (a, t, al, len) = (n.artist.clone(), n.title.clone(), n.album.clone(), n.length_us / 1_000_000);
                            let tx = ev_tx.clone();
                            tokio::spawn(async move {
                                let key = crate::lyrics::track_key(&a, &t);
                                let l = crate::lyrics::load(&a, &t, &al, len).await
                                    .map(|lines| crate::lyrics::Lyrics { key, lines: std::sync::Arc::new(lines) });
                                let _ = tx.send(Event::Lyrics(l)).await;
                            });
                        }
                    }
                    let art_url = m.as_ref().map(|n| n.art_url.clone()).unwrap_or_default();
                    if art_url != art_key {
                        art_key = art_url.clone();
                        snap.art = None;
                        if !art_url.is_empty() {
                            let tx = ev_tx.clone();
                            tokio::spawn(async move {
                                let p = crate::art::resolve(&art_url).await;
                                let _ = tx.send(Event::Art(art_url, p)).await;
                            });
                        }
                    }
                    snap.music = m;
                }
                Event::Art(url, p) => if url == art_key { snap.art = p; },
                Event::Lyrics(l) => if let Some(l) = l {
                    if lyric_key.as_deref() == Some(l.key.as_str()) { snap.lyrics = Some(l); }
                },
                Event::Notice(n) => new_toast = Some((n, TOAST_TTL)),
            },
            Ok(cmd) = cmd_rx.recv() => match cmd {
                Cmd::Music(c) => { let _ = music_tx.try_send(c); }
                Cmd::StartRecording => if rec.is_none() {
                    let path = memo_path();
                    match Proc::new("pw-record")
                        .args(["--rate", "48000", "--channels", "1"])
                        .arg(&path)
                        .stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null())
                        .kill_on_drop(true)
                        .spawn()
                    {
                        Ok(child) => { rec = Some(Rec { child: Some(child), started: Instant::now(), screen: false, paused: false, path }); }
                        Err(e) => new_toast = Some((notice("Pulau", "Gagal merekam", format!("pw-record: {e}")), TOAST_TTL)),
                    }
                },
                Cmd::StartScreenRecording => if rec.is_none() {
                    let path = stamped_path(&["Videos", "Pulau"], "screen", "webm");
                    match Proc::new("spectacle")
                        .args(["-b", "-n", "-R", "s", "-o"]).arg(&path)
                        .stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null())
                        // The recorder must outlive this handle when we ask it to finish.
                        .kill_on_drop(false)
                        .spawn()
                    {
                        Ok(child) => { rec = Some(Rec { child: Some(child), started: Instant::now(), screen: true, paused: false, path }); }
                        Err(e) => new_toast = Some((notice("Pulau", "Rekam layar gagal", format!("spectacle: {e}")), TOAST_TTL)),
                    }
                },
                Cmd::StopRecording => if let Some(mut r) = rec.take() {
                    if r.screen {
                        tokio::spawn(finish_screen_recording(r.path, r.child.take(), ev_tx.clone()));
                    } else if let Some(mut child) = r.child.take() {
                        // SIGINT lets pw-record finalize the WAV header.
                        if let Some(pid) = child.id() {
                            let _ = Proc::new("kill").args(["-INT", &pid.to_string()]).status().await;
                        }
                        let _ = tokio::time::timeout(Duration::from_secs(3), child.wait()).await;
                        new_toast = Some((notice("Pulau", "Memo suara tersimpan", r.path.display().to_string()), Duration::from_secs(6)));
                    }
                },
                Cmd::PauseRecording => if let Some(r) = rec.as_mut() {
                    // Experimental: freeze/resume the recorder process (SIGSTOP/SIGCONT).
                    if r.screen {
                        if let Some(pid) = r.child.as_ref().and_then(|c| c.id()) {
                            let sig = if r.paused { "-CONT" } else { "-STOP" };
                            if Proc::new("kill").args([sig, &pid.to_string()]).status().await.map(|s| s.success()).unwrap_or(false) {
                                r.paused = !r.paused;
                            }
                        }
                    }
                },
                Cmd::Screenshot => { tokio::spawn(screenshot(ev_tx.clone())); }
                Cmd::DismissToast => { snap.toast = None; toast_until = None; }
                Cmd::Reveal { path, is_dir } => {
                    if let Err(e) = reveal(&path, is_dir).await {
                        new_toast = Some((notice("Pulau", "Gagal membuka file manager", e.to_string()), TOAST_TTL));
                    }
                }
            },
        }

        let now = Instant::now();

        if let Some((n, ttl)) = new_toast {
            snap.toast = Some(n);
            toast_until = Some(now + ttl);
        }
        if toast_until.is_some_and(|t| now >= t) {
            snap.toast = None;
            toast_until = None;
        }

        // Recording: notice a recorder dying on its own. A screen recorder exiting cleanly is
        // ignored (Spectacle may hand the job to an existing instance); only failures count.
        if let Some(r) = &mut rec {
            if let Some(Ok(Some(status))) = r.child.as_mut().map(|c| c.try_wait()) {
                if !r.screen || !status.success() {
                    let what = if r.screen { "spectacle" } else { "pw-record" };
                    rec = None;
                    snap.toast = Some(notice("Pulau", "Rekaman berhenti", format!("{what} keluar: {status}")));
                    toast_until = Some(now + TOAST_TTL);
                }
            }
        }
        snap.recording = rec.as_ref().map(|r| RecState { elapsed_s: r.started.elapsed().as_secs() as u32, screen: r.screen, paused: r.paused });

        if sent.as_ref() != Some(&snap) {
            if ui_tx.send(snap.clone()).await.is_err() {
                return;
            }
            sent = Some(snap.clone());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn file_uri_percent_encodes() {
        assert_eq!(file_uri(std::path::Path::new("/home/u/My Docs/a&b#1.txt")),
                   "file:///home/u/My%20Docs/a%26b%231.txt");
        assert_eq!(file_uri(std::path::Path::new("/tmp/é")), "file:///tmp/%C3%A9");
    }

    #[tokio::test]
    async fn notice_becomes_toast_and_dismisses() {
        let (ev_tx, ev_rx) = async_channel::unbounded();
        let (snap_tx, snap_rx) = async_channel::unbounded();
        let (cmd_tx, cmd_rx) = async_channel::unbounded();
        let (music_tx, _m) = async_channel::unbounded();
        tokio::spawn(run(ev_rx, snap_tx, cmd_rx, music_tx, ev_tx.clone()));

        ev_tx.send(Event::Notice(notice("App", "Halo", "isi"))).await.unwrap();
        loop { if snap_rx.recv().await.unwrap().toast.is_some() { break; } }
        cmd_tx.send(Cmd::DismissToast).await.unwrap();
        loop { if snap_rx.recv().await.unwrap().toast.is_none() { break; } }
    }
}
