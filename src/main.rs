mod art;
mod calendar;
mod dash;
mod greeting;
mod hub;
mod lyrics;
mod model;
mod mpris;
mod notify;
mod search;
mod shortcut;
mod ui;

use gtk4::prelude::*;

fn main() -> gtk4::glib::ExitCode {
    if std::env::args().any(|a| a == "--version") {
        println!("pulau {}", env!("CARGO_PKG_VERSION"));
        return gtk4::glib::ExitCode::SUCCESS;
    }
    eprintln!("[pulau] v{} started", env!("CARGO_PKG_VERSION"));
    let (ev_tx, ev_rx) = async_channel::unbounded();
    let (snap_tx, snap_rx) = async_channel::unbounded();
    let (cmd_tx, cmd_rx) = async_channel::unbounded();
    let (music_tx, music_rx) = async_channel::unbounded();
    let (trigger_tx, trigger_rx) = async_channel::unbounded();

    // Background index of the user's files for the search feature.
    let home = std::env::var_os("HOME").map(std::path::PathBuf::from).unwrap_or_else(|| "/".into());
    let files = search::FileIndex::spawn(home);

    // Startup greeting, played by the UI word by word (disable with --no-greeting).
    let greeting = if std::env::args().any(|a| a == "--no-greeting") { None } else { Some(greeting::now()) };

    // Tokio runs all background work on its own thread; GTK owns the main thread.
    std::thread::spawn(move || {
        let rt = tokio::runtime::Builder::new_multi_thread().enable_all().build().unwrap();
        rt.block_on(async {
            // Each task reports its own failure immediately (join! alone would only
            // surface errors once every task had finished).
            let ev_tx2 = ev_tx.clone();
            let ev_tx_hub = ev_tx.clone();
            tokio::join!(
                async { if let Err(e) = mpris::run(ev_tx2, music_rx).await {
                    eprintln!("[pulau] mpris task stopped: {e:#}"); } },
                async { if let Err(e) = notify::run(ev_tx).await {
                    eprintln!("[pulau] notification monitor stopped: {e:#}"); } },
                async { if let Err(e) = shortcut::run(trigger_tx).await {
                    eprintln!("[pulau] global shortcut unavailable ({e:#}); bind a key to: gapplication action {} toggle-search", shortcut::APP_ID); } },
                hub::run(ev_rx, snap_tx, cmd_rx, music_tx, ev_tx_hub),
            );
        });
    });

    let app = gtk4::Application::builder().application_id(shortcut::APP_ID).build();
    // GApplication rejects unknown flags, so declare ours (the value itself is read above).
    app.add_main_option(
        "no-greeting",
        gtk4::glib::Char::from(0),
        gtk4::glib::OptionFlags::NONE,
        gtk4::glib::OptionArg::None,
        "Skip the startup greeting",
        None,
    );
    let slot = std::cell::RefCell::new(Some((snap_rx, cmd_tx, trigger_rx, files, greeting)));
    app.connect_activate(move |app| {
        if let Some((rx, tx, trig, files, greeting)) = slot.borrow_mut().take() {
            ui::build(app, rx, tx, trig, files, greeting);
        }
    });
    app.run()
}
