//! Global shortcut (Ctrl+Space) through the xdg-desktop-portal GlobalShortcuts interface.
//! KDE Plasma 6 implements it. Wayland apps cannot grab keys themselves, so this is the only
//! "automatic" route. Best-effort: when the portal is missing/denied the same action is still
//! reachable with `gapplication action <app-id> toggle-search` bound to any key in KDE's
//! System Settings > Keyboard > Shortcuts.

use ashpd::desktop::global_shortcuts::{GlobalShortcuts, NewShortcut};
use futures_util::StreamExt;

pub const APP_ID: &str = "io.github.muhhsn.Pulau";
const SHORTCUT_ID: &str = "toggle-search";

pub async fn run(tx: async_channel::Sender<()>) -> anyhow::Result<()> {
    let debug = std::env::var_os("PULAU_DEBUG").is_some();

    // Newer portals identify non-sandboxed apps through an explicit registration.
    if let Ok(id) = APP_ID.parse::<ashpd::AppID>() {
        if let Err(e) = ashpd::register_host_app(id).await {
            if debug { eprintln!("[pulau] portal registry: {e}"); }
        }
    }

    let gs = GlobalShortcuts::new().await?;
    let session = gs.create_session(Default::default()).await?;
    let wanted = [NewShortcut::new(SHORTCUT_ID, "Buka pencarian Pulau").preferred_trigger("CTRL+space")];
    let bound = gs.bind_shortcuts(&session, &wanted, None, Default::default()).await?.response()?;
    for s in bound.shortcuts() {
        eprintln!("[pulau] global shortcut '{}' bound: {}", s.id(), s.trigger_description());
    }

    let mut activated = gs.receive_activated().await?;
    while let Some(a) = activated.next().await {
        if a.shortcut_id() == SHORTCUT_ID && tx.send(()).await.is_err() {
            break;
        }
    }
    Ok(())
}
