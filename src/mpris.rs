//! MPRIS client: finds a media player on the session bus and streams its state.
//! Polling-based for now (simple and robust); swap to PropertiesChanged signals later.

use std::collections::HashMap;
use std::time::Duration;

use zbus::OwnedVariant as OwnedValue;
use zbus::{proxy, Connection};

#[proxy(
    interface = "org.mpris.MediaPlayer2.Player",
    default_path = "/org/mpris/MediaPlayer2"
)]
trait Player {
    fn play_pause(&self) -> zbus::Result<()>;
    fn next(&self) -> zbus::Result<()>;
    fn previous(&self) -> zbus::Result<()>;

    #[zbus(property)]
    fn playback_status(&self) -> zbus::Result<String>;
    #[zbus(property)]
    fn metadata(&self) -> zbus::Result<HashMap<String, OwnedValue>>;
    #[zbus(property)]
    fn position(&self) -> zbus::Result<i64>;
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct NowPlaying {
    pub player: String, // bus name, e.g. org.mpris.MediaPlayer2.spotify
    pub title: String,
    pub artist: String,
    pub album: String,
    pub art_url: String,
    pub playing: bool,
    pub position_us: i64,
    pub length_us: i64,
}

#[derive(Debug, Clone, Copy)]
pub enum MusicCmd {
    PlayPause,
    Next,
    Previous,
}

async fn list_players(conn: &Connection) -> zbus::Result<Vec<String>> {
    let dbus = zbus::fdo::DBusProxy::new(conn).await?;
    let mut names: Vec<String> = dbus
        .list_names()
        .await?
        .into_iter()
        .map(|n| n.to_string())
        .filter(|n| n.starts_with("org.mpris.MediaPlayer2."))
        .collect();
    names.sort();
    Ok(names)
}

async fn proxy_for<'a>(conn: &'a Connection, name: &str) -> zbus::Result<PlayerProxy<'a>> {
    PlayerProxy::builder(conn)
        .destination(name.to_owned())
        .build()
        .await
}

fn as_string(v: &OwnedValue) -> Option<String> {
    String::try_from(v.try_clone().ok()?).ok()
}

fn as_length(v: &OwnedValue) -> Option<i64> {
    let c = v.try_clone().ok()?;
    i64::try_from(c)
        .ok()
        .or_else(|| u64::try_from(v.try_clone().ok()?).ok().map(|x| x as i64))
}

async fn read_state(conn: &Connection, name: &str) -> Option<NowPlaying> {
    let p = proxy_for(conn, name).await.ok()?;
    let status = p.playback_status().await.ok()?;
    let meta = p.metadata().await.unwrap_or_default();
    let title = meta.get("xesam:title").and_then(as_string).unwrap_or_default();
    let artist = meta
        .get("xesam:artist")
        .and_then(|v| Vec::<String>::try_from(v.try_clone().ok()?).ok())
        .map(|a| a.join(", "))
        .unwrap_or_default();
    let album = meta.get("xesam:album").and_then(as_string).unwrap_or_default();
    let art_url = meta.get("mpris:artUrl").and_then(as_string).unwrap_or_default();
    Some(NowPlaying {
        player: name.to_owned(),
        album,
        art_url,
        title,
        artist,
        playing: status == "Playing",
        position_us: p.position().await.unwrap_or(0),
        length_us: meta.get("mpris:length").and_then(as_length).unwrap_or(0),
    })
}

/// Pick the best player: a playing one wins, otherwise the first available.
async fn current(conn: &Connection) -> Option<NowPlaying> {
    let mut fallback = None;
    for name in list_players(conn).await.ok()? {
        if let Some(s) = read_state(conn, &name).await {
            if s.playing {
                return Some(s);
            }
            fallback.get_or_insert(s);
        }
    }
    fallback
}

/// Runs forever: pushes state changes to the hub, executes music commands.
pub async fn run(
    tx: async_channel::Sender<crate::model::Event>,
    cmd_rx: async_channel::Receiver<MusicCmd>,
) -> anyhow::Result<()> {
    let conn = Connection::session().await?;
    let mut last: Option<Option<NowPlaying>> = None;
    let mut tick = tokio::time::interval(Duration::from_millis(500));

    loop {
        tokio::select! {
            _ = tick.tick() => {
                let now = current(&conn).await;
                if last.as_ref() != Some(&now) {
                    if tx.send(crate::model::Event::Music(now.clone())).await.is_err() { return Ok(()); }
                    last = Some(now);
                }
            }
            Ok(cmd) = cmd_rx.recv() => {
                if let Some(Some(s)) = &last {
                    if let Ok(p) = proxy_for(&conn, &s.player).await {
                        let _ = match cmd {
                            MusicCmd::PlayPause => p.play_pause().await,
                            MusicCmd::Next => p.next().await,
                            MusicCmd::Previous => p.previous().await,
                        };
                    }
                }
            }
        }
    }
}
