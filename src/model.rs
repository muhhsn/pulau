//! Shared types between background tasks (hub) and the GTK UI.

use crate::mpris::{MusicCmd, NowPlaying};

#[derive(Debug, Clone, PartialEq)]
pub struct RecState {
    pub elapsed_s: u32,
    /// true = screen recording, false = voice memo.
    pub screen: bool,
    pub paused: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Notice {
    pub app: String,
    pub summary: String,
    pub body: String,
}

/// Everything the UI needs to draw. `None` = that activity is not running.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Snapshot {
    pub music: Option<NowPlaying>,
    /// Synced lyrics of the current track, when found.
    pub lyrics: Option<crate::lyrics::Lyrics>,
    /// Local image file of the current album art.
    pub art: Option<std::path::PathBuf>,
    pub recording: Option<RecState>,
    pub toast: Option<Notice>,
}

/// Events from producer tasks into the hub.
pub enum Event {
    Music(Option<NowPlaying>),
    Lyrics(Option<crate::lyrics::Lyrics>),
    /// (art url it belongs to, local file)
    Art(String, Option<std::path::PathBuf>),
    Notice(Notice),
}

/// Commands from the UI into the hub.
#[derive(Debug, Clone)]
pub enum Cmd {
    Music(MusicCmd),
    StartRecording,
    /// Experimental: record the screen with KDE's Spectacle.
    StartScreenRecording,
    /// Stops whichever recording (voice memo or screen) is running.
    StopRecording,
    PauseRecording,
    /// Region screenshot with KDE's Spectacle.
    Screenshot,
    DismissToast,
    /// Show a file (selected) or folder in the user's file manager.
    Reveal { path: std::path::PathBuf, is_dir: bool },
}
