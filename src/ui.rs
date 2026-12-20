use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::Duration;

use async_channel::{Receiver, Sender};
use gtk4::prelude::*;
use gtk4::DrawingArea;
use gtk4::{
    gdk, gio, glib, Align, Application, ApplicationWindow, Box as GBox, Button, CssProvider, Entry,
    EventControllerKey, EventControllerMotion, GestureClick, Image, Label, ListBox, Orientation,
    ProgressBar, PropagationPhase, Revealer, RevealerTransitionType, SelectionMode, Stack,
    StackTransitionType, Widget,
};

use crate::model::{Cmd, Snapshot};
use crate::dash::{draw_icon, draw_ring, draw_viz, icon_button, Dashboard, Icon};
use crate::mpris::MusicCmd;
use crate::search::{self, Hit, HitKind};

/// Rows shown in the search result list.
const SEARCH_ROWS: usize = 7;

/// How long the clock stays visible after the pointer leaves the island (0 = collapse at once).
const CLOCK_HOLD_MS: u64 = 0;
/// Length of the standby <-> clock morph. Revealers and CSS transitions share it so they stay in sync.
const ANIM_MS: u32 = 280;

const CSS: &str = r#"
window.pulau { background: transparent; }
.pill { background: #000; color: #fff; border-radius: 20px; padding: 8px 18px; min-width: 200px;
         transition: padding 280ms ease-in-out, min-height 280ms ease-in-out,
                     min-width 280ms ease-in-out, border-radius 280ms ease-in-out,
                     background-color 280ms ease-in-out; }
.pill.expanded { border-radius: 26px; min-width: 340px; padding: 12px 20px; }
.pill label.title { font-weight: 700; }
.pill label.sub { opacity: .65; font-size: 0.85em; }
.pill label.big { font-weight: 800; font-size: 1.3em; font-feature-settings: "tnum"; }
.pill label.clock { font-weight: 800; font-size: 1.15em; font-feature-settings: "tnum";
                    opacity: 1; transition: opacity 200ms ease-in-out 70ms; }
.pill.idle-thin label.clock { opacity: 0; transition: opacity 120ms ease-in-out; }
.pill.idle-thin { min-width: 0; min-height: 4px; padding: 0 24px; border-radius: 999px; }
.pill.idle-viz { min-width: 0; min-height: 20px; padding: 2px 12px; border-radius: 999px; background: transparent; }
.pill label.music-dt { font-size: 1.15em; font-feature-settings: "tnum"; }
.pill label.greet-word { font-weight: 700; font-size: 1.05em; opacity: 0; transition: opacity 350ms ease-in-out; }
.pill label.greet-word.on { opacity: 1; }
.pill label.stat { font-size: .8em; font-weight: 600; opacity: .75; font-feature-settings: "tnum"; }
.pill label.stat.warn { color: #ff6b6b; opacity: 1; }
.pill.idle-clock { min-width: 0; padding: 6px 14px; border-radius: 18px; }
.pill button { background: rgba(255,255,255,.12); color: #fff; border: none; box-shadow: none;
               border-radius: 999px; padding: 4px 12px; min-height: 0; }
.pill button:hover { background: rgba(255,255,255,.22); }
.pill progressbar trough, .pill progressbar progress { min-height: 3px; border-radius: 2px; }
.pill progressbar trough { background: rgba(255,255,255,.2); }
.pill progressbar progress { background: #fff; }
.dash label.cal-title { font-weight: 700; }
.dash label.cal-wd { opacity: .55; font-size: 0.78em; font-weight: 600; }
.dash label.cal-day { min-height: 24px; font-size: 0.88em; border-radius: 999px; font-feature-settings: "tnum"; }
.dash label.weekend { color: #ff8a8a; }
.dash label.cal-day.dim { opacity: .3; }
.dash label.cal-day.today { background: #fff; color: #000; font-weight: 800; opacity: 1; }
.dash button.cal-nav { padding: 0 9px; min-height: 22px; }
.dash button.dash-act { min-width: 38px; min-height: 38px; padding: 0; font-size: 1.1em; }
.dash button.dash-act.rec { background: #e5484d; }
.pill label.ly { font-size: .9em; }
.pill label.ly-far { opacity: .22; }
.pill label.ly-near { opacity: .45; }
.pill .cover { border-radius: 12px; background: rgba(255,255,255,.1); }
.pill .cover picture { border-radius: 12px; }
.pill label.cover-ph { font-size: 2em; opacity: .5; }
.pill separator { background: rgba(255,255,255,.18); min-width: 1px; }
.pill label.ly-cur { font-weight: 700; font-size: 1em; }
.sr-time { color: #fff; font-weight: 700; font-size: 1.05em; min-width: 110px; }
.dash .dash-hint { font-size: .8em; color: rgba(255,255,255,.75); }
.pill.searching { min-width: 460px; padding: 12px 14px; border-radius: 26px; }
.pill entry { background: rgba(255,255,255,.12); color: #fff; caret-color: #fff; border: none;
              border-radius: 14px; min-height: 34px; padding: 0 12px; box-shadow: none; outline: none; }
.pill entry image { color: rgba(255,255,255,.6); }
.pill list.results { background: transparent; color: #fff; margin-top: 8px; }
.pill list.results row { border-radius: 12px; padding: 6px 10px; }
.pill list.results row:hover { background: rgba(255,255,255,.08); }
.pill list.results row:selected { background: rgba(255,255,255,.2); }
button.bubble { background: #000; color: #fff; border: none; box-shadow: none; border-radius: 999px;
                min-width: 34px; min-height: 34px; padding: 0; margin-left: 8px; }
button.bubble:hover { background: #222; }
"#;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Kind { Search, Toast, Record, Music }

impl Kind {
    fn page(self) -> &'static str {
        match self { Kind::Search => "search", Kind::Toast => "toast", Kind::Record => "record", Kind::Music => "music" }
    }
}

/// Set PULAU_DEBUG=1 to log pointer zone changes.
fn dbg_log(what: &str, on: bool) {
    if std::env::var_os("PULAU_DEBUG").is_some() { eprintln!("[pulau] {what}={on}"); }
}

fn now_hhmm() -> String {
    glib::DateTime::now_local().ok()
        .and_then(|d| d.format("%H:%M").ok())
        .map(|s| s.to_string()).unwrap_or_default()
}

/// Aggregate CPU jiffies from /proc/stat: (busy, total).
fn read_cpu() -> Option<(u64, u64)> {
    let t = std::fs::read_to_string("/proc/stat").ok()?;
    let v: Vec<u64> = t.lines().next()?.split_whitespace().skip(1).filter_map(|x| x.parse().ok()).collect();
    if v.len() < 5 { return None; }
    let total: u64 = v.iter().take(8).sum();
    let idle = v[3] + v[4]; // idle + iowait
    Some((total.saturating_sub(idle), total))
}

/// Percent of RAM in use (MemTotal - MemAvailable).
fn read_ram() -> Option<u8> {
    let t = std::fs::read_to_string("/proc/meminfo").ok()?;
    let get = |k: &str| t.lines().find(|l| l.starts_with(k))
        .and_then(|l| l.split_whitespace().nth(1)).and_then(|v| v.parse::<u64>().ok());
    let (tot, av) = (get("MemTotal:")?, get("MemAvailable:")?);
    if tot == 0 { return None; }
    Some((((tot - av.min(tot)) * 100) / tot) as u8)
}

/// (percent, charging) of the first battery, if this machine has one.
fn read_battery() -> Option<(u8, bool)> {
    // Test hook: PULAU_FAKE_BATTERY=73 or 73c (c = charging).
    if let Ok(v) = std::env::var("PULAU_FAKE_BATTERY") {
        let ch = v.ends_with('c');
        return v.trim_end_matches('c').parse::<u8>().ok().map(|p| (p.min(100), ch));
    }
    for e in std::fs::read_dir("/sys/class/power_supply").ok()?.flatten() {
        if !e.file_name().to_string_lossy().starts_with("BAT") { continue; }
        let cap = std::fs::read_to_string(e.path().join("capacity")).ok()?.trim().parse::<u8>().ok()?;
        let st = std::fs::read_to_string(e.path().join("status")).unwrap_or_default();
        return Some((cap.min(100), matches!(st.trim(), "Charging" | "Full")));
    }
    None
}

fn now_date_time() -> String {
    let Ok(d) = glib::DateTime::now_local() else { return String::new() };
    format!("<b>{:02}:{:02}</b>", d.hour(), d.minute())
}

fn fmt_time(s: u32) -> String { format!("{:02}:{:02}", s / 60, s % 60) }

fn label(class: &str, text: &str) -> Label {
    let l = Label::new(Some(text));
    l.add_css_class(class);
    l.set_xalign(0.0);
    // Long titles must not stretch the island; cap the width and ellipsize.
    l.set_ellipsize(gtk4::pango::EllipsizeMode::End);
    l.set_max_width_chars(34);
    l
}

fn btn(text: &str, cmd: Cmd, tx: &Sender<Cmd>) -> Button {
    let b = Button::with_label(text);
    let tx = tx.clone();
    b.connect_clicked(move |_| { let _ = tx.try_send(cmd.clone()); });
    b
}

/// Expandable section that grows in width AND height: an outer SlideDown revealer wrapping an
/// inner SlideRight one. A single revealer reports its child's full width even while collapsed,
/// which makes the pill jump sideways instead of morphing. The pair is stored in `list`.
fn revealer(child: &impl IsA<Widget>, list: &mut Vec<(Revealer, Revealer)>) -> Revealer {
    let inner = Revealer::builder()
        .transition_type(RevealerTransitionType::SlideRight)
        .transition_duration(ANIM_MS)
        .child(child)
        .build();
    let outer = Revealer::builder()
        .transition_type(RevealerTransitionType::SlideDown)
        .transition_duration(ANIM_MS)
        .child(&inner)
        .build();
    list.push((outer.clone(), inner));
    outer
}

fn row() -> GBox {
    let b = GBox::new(Orientation::Horizontal, 12);
    b.set_halign(Align::Fill);
    b
}

struct Ui {
    dash: Rc<Dashboard>,
    r_title: Label,
    sr_pause_icon: Rc<Cell<Icon>>,
    sr_time: Label,
    sr_pause_area: DrawingArea,
    win: ApplicationWindow,
    cmd_tx: Sender<Cmd>,
    last: RefCell<Snapshot>,
    // search
    searching: Cell<bool>,
    s_entry: Entry,
    s_list: ListBox,
    s_rev: Revealer,
    hits: RefCell<Vec<Hit>>,
    apps: RefCell<Vec<search::AppEntry>>,
    files: search::FileIndex,
    pill: GBox,
    stack: Stack,
    revealers: Vec<(Revealer, Revealer)>,
    expanded: Cell<bool>,
    selected: Cell<Option<Kind>>,
    prev_active: RefCell<Vec<Kind>>,
    idle_rev: Revealer,
    hover: Cell<bool>,
    clock_rev: Revealer,
    rev_gen: Cell<u32>,
    hide_gen: Cell<u32>,
    hold: RefCell<Option<glib::SourceId>>,
    is_idle: Cell<bool>,
    bubbles: Vec<(Kind, Button)>,
    // music
    m_title: Label, m_artist: Label, m_prog: ProgressBar,
    m_play_icon: Rc<Cell<Icon>>, m_play_area: DrawingArea,
    m_ly: [Label; 3], m_ly_box: GBox, m_cover: gtk4::Picture, m_art: RefCell<Option<std::path::PathBuf>>, m_elapsed: Label, m_remain: Label,
    music_at: Cell<std::time::Instant>,
    // music standby (playing, island collapsed)
    standby: Cell<bool>,
    greeting: Cell<bool>,
    greet_lbl: Label,
    viz_on: Rc<Cell<bool>>,
    mini_viz: DrawingArea,
    hover_stack: Stack,
    // record
    r_time: Label,
    // toast
    n_head: Label, n_app: Label, n_body: Label,
}

impl Ui {
    fn set_expanded(self: &Rc<Self>, on: bool) {
        self.expanded.set(on);
        let g = self.rev_gen.get().wrapping_add(1);
        self.rev_gen.set(g);
        if on {
            self.dash.refresh_today();
            for (outer, _) in &self.revealers { outer.set_reveal_child(true); }
            self.pill.add_css_class("expanded");
            // Inner (width) revealers are unmapped until the outer ones open; revealing them in
            // the same tick would skip their animation, so start them a moment later.
            let ui = self.clone();
            glib::timeout_add_local_once(Duration::from_millis(40), move || {
                if ui.rev_gen.get() == g && ui.expanded.get() {
                    for (_, inner) in &ui.revealers { inner.set_reveal_child(true); }
                }
            });
        } else {
            for (outer, inner) in &self.revealers {
                outer.set_reveal_child(false);
                inner.set_reveal_child(false);
            }
            self.pill.remove_css_class("expanded");
        }
        self.refresh_idle();
        self.rerender();
    }

    /// Standby: no activity -> thin fingertip line. Pointer on it (or expanded) -> the island
    /// widens (and grows) into clock mode.
    fn refresh_idle(self: &Rc<Self>) {
        let idle = self.is_idle.get();
        let show = self.hover.get() || self.expanded.get();
        // Digital clock only in hover mode; the expanded dashboard has its own analog clock.
        let digital = self.hover.get() && !self.expanded.get();
        if digital {
            let g = self.hide_gen.get().wrapping_add(1);
            self.hide_gen.set(g);
            self.idle_rev.set_visible(true);
            self.idle_rev.set_reveal_child(true);
            // The inner (width) revealer only gets mapped once the outer one opens; revealing
            // it in the same tick would skip its animation, so do it on the next main-loop turn.
            let ui = self.clone();
            glib::timeout_add_local_once(Duration::from_millis(40), move || {
                if ui.hide_gen.get() == g { ui.clock_rev.set_reveal_child(true); }
            });
        } else if self.idle_rev.reveals_child() {
            self.idle_rev.set_reveal_child(false);
            self.clock_rev.set_reveal_child(false);
            let g = self.hide_gen.get().wrapping_add(1);
            self.hide_gen.set(g);
            let ui = self.clone();
            glib::timeout_add_local_once(Duration::from_millis(ANIM_MS as u64 + 30), move || {
                if ui.hide_gen.get() == g { ui.idle_rev.set_visible(false); }
            });
        }
        let standby = self.standby.get();
        self.hover_stack.set_visible_child_name(if standby { "music" } else { "clock" });
        self.mini_viz.set_visible(standby && !show);
        let greet = self.greeting.get();
        let thin = idle && !show && !standby && !greet;
        let viz = idle && !show && standby;
        let clock_mode = idle && (show || greet) && !self.expanded.get();
        if viz { self.pill.add_css_class("idle-viz") } else { self.pill.remove_css_class("idle-viz") }
        if thin { self.pill.add_css_class("idle-thin") } else { self.pill.remove_css_class("idle-thin") }
        if clock_mode { self.pill.add_css_class("idle-clock") } else { self.pill.remove_css_class("idle-clock") }
    }

    /// Mac-style greeting: words appear one at a time, centred in the capsule, each fading
    /// in, holding, and fading out before the next ("Hello", "Selamat", "pagi").
    fn play_greeting(self: &Rc<Self>, words: &[String]) {
        self.greet_lbl.remove_css_class("on");
        self.greet_lbl.set_label(words.first().map(String::as_str).unwrap_or(""));
        self.greeting.set(true);
        self.refresh_idle();
        self.rerender();
        const START: u64 = 400; // capsule opens first
        const STEP: u64 = 1400; // per word: 350 fade in + ~700 hold + 350 fade out
        for (i, w) in words.iter().enumerate() {
            let t0 = START + STEP * i as u64;
            let (lbl, w) = (self.greet_lbl.clone(), w.clone());
            glib::timeout_add_local_once(Duration::from_millis(t0), move || {
                lbl.set_label(&w);
                lbl.add_css_class("on");
            });
            let lbl = self.greet_lbl.clone();
            glib::timeout_add_local_once(Duration::from_millis(t0 + 1050), move || lbl.remove_css_class("on"));
        }
        let ui = self.clone();
        glib::timeout_add_local_once(Duration::from_millis(START + STEP * words.len() as u64 + 200), move || {
            ui.greeting.set(false);
            ui.refresh_idle();
            ui.rerender();
        });
    }

    fn rerender(self: &Rc<Self>) {
        let snap = self.last.borrow().clone();
        render(self, &snap);
    }

    fn set_keyboard_exclusive(&self, _exclusive: bool) {
        #[cfg(feature = "layer-shell")]
        {
            use gtk4_layer_shell::{KeyboardMode, LayerShell};
            self.win.set_keyboard_mode(if _exclusive { KeyboardMode::Exclusive } else { KeyboardMode::OnDemand });
        }
    }

    fn toggle_search(self: &Rc<Self>) {
        if self.searching.get() { self.close_search() } else { self.open_search() }
    }

    fn open_search(self: &Rc<Self>) {
        if self.searching.get() { return; }
        *self.apps.borrow_mut() = search::load_apps();
        self.searching.set(true);
        self.set_expanded(false);
        self.pill.add_css_class("searching");
        self.s_entry.set_text("");
        self.populate(&[]);
        self.rerender();
        // Exclusive keyboard focus so typing goes to the entry even if no window had focus.
        self.set_keyboard_exclusive(true);
        self.win.present();
        self.s_entry.grab_focus();
    }

    fn close_search(self: &Rc<Self>) {
        if !self.searching.get() { return; }
        self.searching.set(false);
        self.pill.remove_css_class("searching");
        self.s_rev.set_reveal_child(false);
        self.set_keyboard_exclusive(false);
        self.rerender();
    }

    fn on_query(self: &Rc<Self>, q: &str) {
        let hits = search::combine(&self.apps.borrow(), &self.files, q, SEARCH_ROWS);
        if std::env::var_os("PULAU_DEBUG").is_some() {
            eprintln!("[pulau] search '{q}' -> {} hits (files indexed: {})", hits.len(), self.files.len());
        }
        let has_query = !q.trim().is_empty();
        self.populate_with(hits, has_query);
    }

    fn populate(self: &Rc<Self>, hits: &[Hit]) {
        // Used only to clear (empty slice).
        debug_assert!(hits.is_empty());
        self.populate_with(Vec::new(), false);
    }

    fn populate_with(self: &Rc<Self>, hits: Vec<Hit>, has_query: bool) {
        while let Some(c) = self.s_list.first_child() { self.s_list.remove(&c); }
        for h in &hits {
            let icon = match &h.kind {
                HitKind::App(info) => info.icon(),
                HitKind::File { path, is_dir } => {
                    let ctype = if *is_dir { "inode/directory".into() }
                                else { gio::content_type_guess(Some(path), None::<&[u8]>).0 };
                    Some(gio::content_type_get_icon(&ctype))
                }
            };
            let img = match icon {
                Some(i) => Image::from_gicon(&i),
                None => Image::from_icon_name("application-x-executable"),
            };
            img.set_pixel_size(24);
            let text = GBox::new(Orientation::Vertical, 0);
            text.append(&label("title", &h.title));
            text.append(&label("sub", &h.subtitle));
            let row = GBox::new(Orientation::Horizontal, 10);
            row.append(&img);
            row.append(&text);
            self.s_list.append(&row);
        }
        if hits.is_empty() && has_query {
            self.s_list.append(&label("sub", "Tidak ada hasil"));
        }
        let show = !hits.is_empty() || has_query;
        *self.hits.borrow_mut() = hits;
        if let Some(first) = self.s_list.row_at_index(0) {
            if !self.hits.borrow().is_empty() { self.s_list.select_row(Some(&first)); }
        }
        self.s_rev.set_reveal_child(show);
    }

    fn move_selection(&self, delta: i32) {
        let n = self.hits.borrow().len() as i32;
        if n == 0 { return; }
        let cur = self.s_list.selected_row().map(|r| r.index()).unwrap_or(-1);
        let next = (cur + delta).rem_euclid(n);
        if let Some(r) = self.s_list.row_at_index(next) { self.s_list.select_row(Some(&r)); }
    }

    /// Open the chosen result: apps launch, files are shown (selected) in the file manager.
    fn activate_hit(self: &Rc<Self>, idx: usize) {
        enum Act { App(gio::AppInfo), File(std::path::PathBuf, bool) }
        let act = match self.hits.borrow().get(idx).map(|h| &h.kind) {
            Some(HitKind::App(a)) => Act::App(a.clone()),
            Some(HitKind::File { path, is_dir }) => Act::File(path.clone(), *is_dir),
            None => return,
        };
        if std::env::var_os("PULAU_DEBUG").is_some() {
            eprintln!("[pulau] open #{idx}: {}", self.hits.borrow().get(idx).map(|h| h.title.as_str()).unwrap_or("?"));
        }
        match act {
            Act::App(info) => {
                let ctx = gdk::Display::default().map(|d| d.app_launch_context());
                let res = match &ctx {
                    Some(c) => info.launch(&[], Some(c)),
                    None => info.launch(&[], None::<&gdk::AppLaunchContext>),
                };
                if let Err(e) = res { eprintln!("[pulau] gagal membuka {}: {e}", info.display_name()); }
            }
            Act::File(path, is_dir) => { let _ = self.cmd_tx.try_send(Cmd::Reveal { path, is_dir }); }
        }
        self.close_search();
    }

    fn activate_selected(self: &Rc<Self>) {
        let idx = self.s_list.selected_row().map(|r| r.index()).unwrap_or(0).max(0) as usize;
        self.activate_hit(idx);
    }

    /// Pointer is on the line: show the clock; it collapses CLOCK_HOLD_MS after the pointer leaves.
    fn set_hover(self: &Rc<Self>, on: bool) {
        if on {
            if let Some(id) = self.hold.borrow_mut().take() { id.remove(); }
            if !self.hover.get() {
                dbg_log("hover", true);
                self.hover.set(true);
                self.refresh_idle();
            }
        } else {
            if self.hold.borrow().is_some() || !self.hover.get() { return; }
            dbg_log("hover", false);
            if CLOCK_HOLD_MS == 0 {
                self.hover.set(false);
                self.refresh_idle();
                return;
            }
            let ui2 = self.clone();
            let id = glib::timeout_add_local_once(Duration::from_millis(CLOCK_HOLD_MS), move || {
                ui2.hold.borrow_mut().take(); // source already fired; just forget the id
                ui2.hover.set(false);
                ui2.refresh_idle();
            });
            *self.hold.borrow_mut() = Some(id);
        }
    }

    fn select(&self, k: Kind) { self.selected.set(Some(k)); }
}

pub fn build(
    app: &Application,
    rx: Receiver<Snapshot>,
    cmd_tx: Sender<Cmd>,
    trigger_rx: Receiver<()>,
    files: search::FileIndex,
    greeting: Option<Vec<String>>,
) {
    let win = ApplicationWindow::builder()
        .application(app).css_classes(["pulau"]).decorated(false).resizable(false)
        .build();

    #[cfg(feature = "layer-shell")]
    {
        use gtk4_layer_shell::{Edge, KeyboardMode, Layer, LayerShell};
        win.init_layer_shell();
        win.set_layer(Layer::Top);
        win.set_namespace(Some("pulau"));
        win.set_anchor(Edge::Top, true);
        win.set_margin(Edge::Top, 0);
        // OnDemand: the island takes keyboard focus when clicked and loses it when you click
        // elsewhere. That focus loss is how we detect "click outside" to collapse.
        win.set_keyboard_mode(KeyboardMode::OnDemand);
    }

    let provider = CssProvider::new();
    provider.load_from_data(CSS);
    if std::env::var_os("PULAU_KEY_BG").is_some() {
        // Used to render documentation images: paint the transparent window magenta so the
        // shapes can be cut out of a screenshot.
        let key = CssProvider::new();
        key.load_from_data("window.pulau { background: #ff00ff; }");
        gtk4::style_context_add_provider_for_display(
            &gdk::Display::default().expect("no display"), &key,
            gtk4::STYLE_PROVIDER_PRIORITY_APPLICATION + 10);
    }
    if std::env::var_os("PULAU_DEBUG_BG").is_some() {
        // Visual test aid (e.g. Xvfb without compositor): make the shapes visible.
        let dbg = CssProvider::new();
        dbg.load_from_data("window.pulau { background: #335; } .pill { background: #c22; }");
        gtk4::style_context_add_provider_for_display(
            &gdk::Display::default().expect("no display"), &dbg,
            gtk4::STYLE_PROVIDER_PRIORITY_APPLICATION + 10);
    }
    gtk4::style_context_add_provider_for_display(
        &gdk::Display::default().expect("no display"),
        &provider, gtk4::STYLE_PROVIDER_PRIORITY_APPLICATION);

    let mut revealers: Vec<(Revealer, Revealer)> = Vec::new();

    // ---------- Music page ----------
    let m_title = label("title", "-");
    let m_artist = label("sub", "");
    let m_head = GBox::new(Orientation::Vertical, 0);
    m_head.append(&m_title); m_head.append(&m_artist);
    let m_prog = ProgressBar::new();
    m_prog.set_hexpand(true);
    m_prog.set_valign(Align::Center);
    let m_elapsed = label("sub", "0:00");
    let m_remain = label("sub", "-0:00");
    for l in [&m_elapsed, &m_remain] { l.set_ellipsize(gtk4::pango::EllipsizeMode::None); l.set_max_width_chars(-1); }
    let m_time = GBox::new(Orientation::Horizontal, 10);
    m_time.append(&m_elapsed); m_time.append(&m_prog); m_time.append(&m_remain);
    // Lyrics: previous (dim), current (bright), next (dim).
    let mk_ly = |cls: &str| {
        let l = label("ly", "");
        l.add_css_class(cls);
        l.set_ellipsize(gtk4::pango::EllipsizeMode::None);
        l.set_xalign(0.0);
        l.set_wrap(true);
        l.set_wrap_mode(gtk4::pango::WrapMode::WordChar);
        l.set_max_width_chars(30);
        l
    };
    let m_ly = [mk_ly("ly-near"), mk_ly("ly-cur"), mk_ly("ly-near")];
    let m_ly_lines = GBox::new(Orientation::Vertical, 6);
    m_ly_lines.set_valign(Align::Center);
    m_ly_lines.set_width_request(240);
    m_ly_lines.set_height_request(96);
    for l in &m_ly { m_ly_lines.append(l); }
    let m_ly_box = GBox::new(Orientation::Horizontal, 12);
    m_ly_box.append(&gtk4::Separator::new(Orientation::Vertical));
    m_ly_box.append(&m_ly_lines);
    m_ly_box.set_visible(false);
    let m_play_icon = Rc::new(Cell::new(Icon::Play));
    let (m_play, m_play_area) = icon_button(m_play_icon.clone());
    m_play.connect_clicked({ let tx = cmd_tx.clone(); move |_| { let _ = tx.try_send(Cmd::Music(MusicCmd::PlayPause)); } });
    let (m_prev, _) = icon_button(Rc::new(Cell::new(Icon::Prev)));
    m_prev.connect_clicked({ let tx = cmd_tx.clone(); move |_| { let _ = tx.try_send(Cmd::Music(MusicCmd::Previous)); } });
    let (m_next, _) = icon_button(Rc::new(Cell::new(Icon::Next)));
    m_next.connect_clicked({ let tx = cmd_tx.clone(); move |_| { let _ = tx.try_send(Cmd::Music(MusicCmd::Next)); } });
    let m_ctrl = GBox::new(Orientation::Horizontal, 12);
    m_ctrl.set_halign(Align::Center);
    m_ctrl.append(&m_prev); m_ctrl.append(&m_play); m_ctrl.append(&m_next);
    let m_more = GBox::new(Orientation::Vertical, 10);
    m_more.set_margin_top(2);
    m_more.append(&m_time); m_more.append(&m_ctrl);
    let r = revealer(&m_more, &mut revealers);
    let m_left = GBox::new(Orientation::Vertical, 6);
    m_left.set_valign(Align::Center);
    m_left.set_width_request(200);
    m_left.append(&m_head); m_left.append(&r);
    // Cover: picture over a placeholder note, clipped to rounded corners.
    let m_cover = gtk4::Picture::new();
    m_cover.set_size_request(72, 72);
    m_cover.set_visible(false);
    let m_cover_ph = label("cover-ph", "♪");
    m_cover_ph.set_size_request(72, 72);
    let cover_box = gtk4::Overlay::new();
    cover_box.add_css_class("cover");
    cover_box.set_child(Some(&m_cover_ph));
    cover_box.add_overlay(&m_cover);
    cover_box.set_valign(Align::Center);
    let cover_rev = revealer(&cover_box, &mut revealers);
    let ly_rev = revealer(&m_ly_box, &mut revealers);
    let music_page = GBox::new(Orientation::Horizontal, 12);
    music_page.append(&cover_rev); music_page.append(&m_left); music_page.append(&ly_rev);

    // ---------- Record page ----------
    let r_title = label("title", "● Merekam memo suara");
    let r_title_ui = r_title.clone();
    let r_time = label("big", "00:00");
    r_time.set_hexpand(true); r_time.set_xalign(1.0);
    let r_head = row(); r_head.append(&r_title); r_head.append(&r_time);
    let r_ctrl = GBox::new(Orientation::Horizontal, 10);
    r_ctrl.set_halign(Align::Center);
    r_ctrl.append(&btn("■ Stop & simpan", Cmd::StopRecording, &cmd_tx));
    let r = revealer(&r_ctrl, &mut revealers);
    let record_page = GBox::new(Orientation::Vertical, 6);
    record_page.append(&r_head); record_page.append(&r);

    // ---------- Toast (notification) page ----------
    let n_head = label("title", "");
    let n_app = label("sub", "");
    n_app.set_hexpand(true); n_app.set_xalign(1.0);
    let n_top = row(); n_top.append(&n_head); n_top.append(&n_app);
    n_head.set_hexpand(true);
    let n_body = label("sub", "");
    n_body.set_wrap(true); n_body.set_lines(6);
    n_body.set_ellipsize(gtk4::pango::EllipsizeMode::End);
    n_body.set_max_width_chars(44);
    let n_more = GBox::new(Orientation::Vertical, 8);
    n_more.append(&n_body);
    let dismiss = btn("Tutup", Cmd::DismissToast, &cmd_tx);
    dismiss.set_halign(Align::End);
    n_more.append(&dismiss);
    let r = revealer(&n_more, &mut revealers);
    let toast_page = GBox::new(Orientation::Vertical, 6);
    toast_page.append(&n_top); toast_page.append(&r);

    // ---------- Idle page ----------
    let clock = label("clock", &now_hhmm());
    clock.set_xalign(0.5);
    clock.set_halign(Align::Center);
    // Nested revealers: width (SlideRight) and height (SlideDown) grow together.
    // Hover content: plain clock normally; battery | date+time | bars while music plays.
    let viz_t = Rc::new(Cell::new(0.0f64));
    let viz_on = Rc::new(Cell::new(false));
    let mk_viz = |w: i32, h: i32, halo: bool| {
        let da = DrawingArea::new();
        da.set_content_width(w);
        da.set_content_height(h);
        let (t, on) = (viz_t.clone(), viz_on.clone());
        da.set_draw_func(move |_, cr, w, h| draw_viz(cr, w as f64, h as f64, t.get(), on.get(), halo));
        da
    };
    let big_viz = mk_viz(30, 18, false);
    let mini_viz = mk_viz(38, 24, true);
    mini_viz.set_visible(false);
    let bat_state: Rc<Cell<Option<(u8, bool)>>> = Rc::new(Cell::new(read_battery()));
    let bat_ring = DrawingArea::new();
    bat_ring.set_content_width(20);
    bat_ring.set_content_height(20);
    { let b = bat_state.clone();
      bat_ring.set_draw_func(move |_, cr, w, h| {
          if let Some((p, ch)) = b.get() { draw_ring(cr, w as f64, h as f64, p as f64 / 100.0, ch); }
      }); }
    let bat_pct = label("sub", "");
    bat_pct.set_ellipsize(gtk4::pango::EllipsizeMode::None);
    let bat_box = GBox::new(Orientation::Horizontal, 6);
    bat_box.append(&bat_ring); bat_box.append(&bat_pct);
    bat_box.set_visible(bat_state.get().is_some());
    if let Some((p, _)) = bat_state.get() { bat_pct.set_label(&format!("{p}%")); }
    let dt = Label::new(None);
    dt.set_use_markup(true);
    dt.set_markup(&now_date_time());
    dt.add_css_class("music-dt");
    let music_hover = GBox::new(Orientation::Horizontal, 16);
    music_hover.set_valign(Align::Center);
    music_hover.append(&bat_box); music_hover.append(&dt); music_hover.append(&big_viz);
    let hover_stack = Stack::new();
    // Clock capsule: CPU on the left, clock in the middle, RAM on the right.
    let cpu_lbl = label("stat", "--%");
    let ram_lbl = label("stat", "--%");
    let stat_icon = |icon: Icon| {
        let da = DrawingArea::new();
        da.set_content_width(18);
        da.set_content_height(16);
        da.set_draw_func(move |_, cr, w, h| draw_icon(cr, icon, w as f64, h as f64));
        da
    };
    let cpu_box = GBox::new(Orientation::Horizontal, 3);
    cpu_box.append(&cpu_lbl); cpu_box.append(&stat_icon(Icon::Cpu));
    let ram_box = GBox::new(Orientation::Horizontal, 3);
    ram_box.append(&stat_icon(Icon::Ram)); ram_box.append(&ram_lbl);
    for l in [&cpu_lbl, &ram_lbl] { l.set_ellipsize(gtk4::pango::EllipsizeMode::None); l.set_max_width_chars(-1); l.set_width_chars(3); }
    cpu_lbl.set_xalign(1.0);
    ram_lbl.set_xalign(0.0);
    let clock_box = GBox::new(Orientation::Horizontal, 6);
    clock_box.set_halign(Align::Center);
    clock_box.append(&cpu_box); clock_box.append(&clock); clock_box.append(&ram_box);
    hover_stack.add_named(&clock_box, Some("clock"));
    hover_stack.add_named(&music_hover, Some("music"));
    { let (bs, bp, br, bb, dt) = (bat_state.clone(), bat_pct.clone(), bat_ring.clone(), bat_box.clone(), dt.clone());
      glib::timeout_add_seconds_local(5, move || {
          dt.set_markup(&now_date_time());
          let b = read_battery();
          if b != bs.get() {
              bs.set(b);
              bb.set_visible(b.is_some());
              if let Some((p, _)) = b { bp.set_label(&format!("{p}%")); }
              br.queue_draw();
          }
          glib::ControlFlow::Continue
      }); }
    { let (t, on, a, b) = (viz_t.clone(), viz_on.clone(), mini_viz.clone(), big_viz.clone());
      glib::timeout_add_local(Duration::from_millis(60), move || {
          if on.get() { t.set(t.get() + 0.06); a.queue_draw(); b.queue_draw(); }
          glib::ControlFlow::Continue
      }); }
    let clock_rev = Revealer::builder()
        .transition_type(RevealerTransitionType::SlideRight)
        .transition_duration(ANIM_MS).child(&hover_stack).build();
    // CPU/RAM sampling: only while the clock capsule is showing (cheap /proc reads).
    { let prev: Rc<Cell<Option<(u64, u64)>>> = Rc::new(Cell::new(None));
      let prev_reset = prev.clone();
      let (rev, cl, rl) = (clock_rev.clone(), cpu_lbl.clone(), ram_lbl.clone());
      let tick = move || {
          let now = read_cpu();
          if let (Some((b0, t0)), Some((b1, t1))) = (prev.get(), now) {
              if t1 > t0 {
                  let p = (((b1 - b0) * 100) / (t1 - t0)).min(100);
                  cl.set_label(&format!("{p}%"));
                  if p >= 85 { cl.add_css_class("warn") } else { cl.remove_css_class("warn") }
              }
          }
          prev.set(now);
          if let Some(r) = read_ram() {
              rl.set_label(&format!("{r}%"));
              if r >= 90 { rl.add_css_class("warn") } else { rl.remove_css_class("warn") }
          }
      };
      tick();
      glib::timeout_add_seconds_local(1, move || {
          if rev.reveals_child() { tick(); } else { prev_reset.set(None); }
          glib::ControlFlow::Continue
      });
    }
    let idle_rev = Revealer::builder()
        .transition_type(RevealerTransitionType::SlideDown)
        .transition_duration(ANIM_MS).child(&clock_rev).build();
    idle_rev.set_visible(false);
    let idle_page = GBox::new(Orientation::Vertical, 0);
    idle_page.append(&idle_rev);
    mini_viz.set_halign(Align::Center);
    idle_page.append(&mini_viz);
    let dash = Dashboard::new();
    let dash_rev = revealer(&dash.root, &mut revealers);
    idle_page.append(&dash_rev);
    {
        let clock = clock.clone();
        glib::timeout_add_seconds_local(1, move || { clock.set_label(&now_hhmm()); glib::ControlFlow::Continue });
    }

    // ---------- Search page ----------
    let s_entry = Entry::builder().placeholder_text("Cari aplikasi atau file…").hexpand(true).build();
    s_entry.set_primary_icon_name(Some("system-search-symbolic"));
    let s_list = ListBox::new();
    s_list.set_selection_mode(SelectionMode::Single);
    s_list.add_css_class("results");
    let s_rev = Revealer::builder()
        .transition_type(RevealerTransitionType::SlideDown)
        .transition_duration(ANIM_MS).child(&s_list).build();
    let search_page = GBox::new(Orientation::Vertical, 0);
    search_page.append(&s_entry);
    search_page.append(&s_rev);

    // Screen-recording page: just two round white-symbol buttons, stop and pause.
    let icon_btn = |icon: Rc<Cell<Icon>>| {
        let b = Button::new();
        b.add_css_class("dash-act");
        let da = DrawingArea::new();
        da.set_content_width(20);
        da.set_content_height(20);
        da.set_draw_func(move |_, cr, w, h| draw_icon(cr, icon.get(), w as f64, h as f64));
        b.set_child(Some(&da));
        (b, da)
    };
    let (sr_stop, _) = icon_btn(Rc::new(Cell::new(Icon::Stop)));
    let sr_pause_icon = Rc::new(Cell::new(Icon::Pause));
    let (sr_pause, sr_pause_area) = icon_btn(sr_pause_icon.clone());
    sr_stop.add_css_class("rec");
    sr_stop.connect_clicked({ let tx = cmd_tx.clone(); move |_| { let _ = tx.try_send(Cmd::StopRecording); } });
    sr_pause.connect_clicked({ let tx = cmd_tx.clone(); move |_| { let _ = tx.try_send(Cmd::PauseRecording); } });
    let sr_btns = GBox::new(Orientation::Horizontal, 10);
    sr_btns.set_halign(Align::Center);
    sr_btns.append(&sr_pause);
    sr_btns.append(&sr_stop);
    let sr_time = Label::new(Some("00:00"));
    sr_time.add_css_class("sr-time");
    // Timer by default; the two buttons replace it while the pointer is over the island.
    let screenrec_page = Stack::new();
    screenrec_page.set_transition_type(StackTransitionType::Crossfade);
    screenrec_page.set_transition_duration(150);
    screenrec_page.set_hhomogeneous(true);
    screenrec_page.set_vhomogeneous(true);
    screenrec_page.add_named(&sr_time, Some("time"));
    screenrec_page.add_named(&sr_btns, Some("btns"));

    let stack = Stack::new();
    stack.set_transition_type(StackTransitionType::Crossfade);
    stack.set_transition_duration(180);
    stack.set_hhomogeneous(false); stack.set_vhomogeneous(false); stack.set_interpolate_size(true);
    stack.add_named(&idle_page, Some("idle"));
    stack.add_named(&music_page, Some("music"));
    stack.add_named(&record_page, Some("record"));
    stack.add_named(&toast_page, Some("toast"));
    // One centred word at a time; fixed width so the capsule does not jump between words.
    let greet_lbl = Label::new(None);
    greet_lbl.add_css_class("greet-word");
    greet_lbl.set_width_chars(9);
    greet_lbl.set_xalign(0.5);
    greet_lbl.set_halign(Align::Center);
    stack.add_named(&greet_lbl, Some("greet"));
    stack.add_named(&screenrec_page, Some("screenrec"));
    stack.add_named(&search_page, Some("search"));

    let pill = GBox::new(Orientation::Vertical, 0);
    pill.add_css_class("pill");
    pill.set_margin_top(8);
    pill.set_halign(Align::Center);
    pill.set_valign(Align::Start);
    pill.append(&stack);
    { let mo = gtk4::EventControllerMotion::new();
      let a = screenrec_page.clone();
      mo.connect_enter(move |_, _, _| a.set_visible_child_name("btns"));
      let b = screenrec_page.clone();
      mo.connect_leave(move |_| b.set_visible_child_name("time"));
      pill.add_controller(mo); }

    // ---------- Bubbles for secondary activities ----------
    let bubbles_box = GBox::new(Orientation::Horizontal, 0);
    bubbles_box.set_halign(Align::Start);
    bubbles_box.set_valign(Align::Start);
    bubbles_box.set_margin_top(6);
    let mut bubbles = Vec::new();
    for (k, glyph) in [(Kind::Music, "♪"), (Kind::Record, "●")] {
        let b = Button::with_label(glyph);
        b.add_css_class("bubble");
        b.set_visible(false);
        bubbles_box.append(&b);
        bubbles.push((k, b));
    }

    // Hit zone: a bit bigger than the standby line so it is easy to land on. The window is
    // only as big as this zone (plus the pill when it grows), so nothing else is blocked.
    let hit = GBox::new(Orientation::Vertical, 0);
    hit.set_size_request(72, 26);
    hit.set_valign(Align::Start);
    hit.append(&pill);
    let layout = GBox::new(Orientation::Horizontal, 0);
    layout.append(&hit);
    layout.append(&bubbles_box);
    win.set_child(Some(&layout));

    let ui = Rc::new(Ui {
        dash: dash.clone(), r_title: r_title_ui,
        win: win.clone(), cmd_tx: cmd_tx.clone(), last: RefCell::new(Snapshot::default()),
        searching: Cell::new(false), s_entry: s_entry.clone(), s_list: s_list.clone(), s_rev: s_rev.clone(),
        hits: RefCell::new(Vec::new()), apps: RefCell::new(Vec::new()), files,
        pill: pill.clone(), stack, revealers, expanded: Cell::new(false),
        selected: Cell::new(None), prev_active: RefCell::new(vec![]),
        idle_rev: idle_rev.clone(), hover: Cell::new(false), clock_rev: clock_rev.clone(), rev_gen: Cell::new(0), hide_gen: Cell::new(0), hold: RefCell::new(None), is_idle: Cell::new(true), standby: Cell::new(false), greeting: Cell::new(false), greet_lbl: greet_lbl.clone(), viz_on: viz_on.clone(), mini_viz: mini_viz.clone(), hover_stack: hover_stack.clone(), bubbles: bubbles.clone(),
        m_title, m_artist, m_prog, m_play_icon, m_play_area, m_ly, m_ly_box, m_cover, m_art: RefCell::new(None), m_elapsed, m_remain,
        music_at: Cell::new(std::time::Instant::now()),
        r_time, sr_pause_icon, sr_pause_area, sr_time,
        n_head, n_app, n_body,
    });

    // Bubble click -> make that activity primary
    for (k, b) in &bubbles {
        let (ui, k) = (ui.clone(), *k);
        b.connect_clicked(move |_| { ui.select(k); ui.rerender(); });
    }

    // Click on the pill toggles expand/collapse
    let click = GestureClick::new();
    { let ui = ui.clone();
      click.connect_released(move |_, _, _, _| {
          if !ui.searching.get() { ui.set_expanded(!ui.expanded.get()); }
      }); }
    pill.add_controller(click);

    let hover_c = EventControllerMotion::new();
    { let ui = ui.clone();
      hover_c.connect_contains_pointer_notify(move |c| ui.set_hover(c.contains_pointer())); }
    { let ui = ui.clone();
      // `motion` fires continuously, so a missed `enter` can't leave the clock hidden.
      hover_c.connect_motion(move |_, _, _| ui.set_hover(true)); }
    hit.add_controller(hover_c);
    ui.refresh_idle();


    // Click outside (focus lost) collapses / closes search; Esc does the same; Ctrl+Space toggles search.
    { let ui = ui.clone();
      win.connect_is_active_notify(move |w| if !w.is_active() { ui.set_expanded(false); ui.close_search(); }); }
    let keys = EventControllerKey::new();
    keys.set_propagation_phase(PropagationPhase::Capture);
    { let ui = ui.clone();
      keys.connect_key_pressed(move |_, key, _, state| {
          if key == gdk::Key::Escape {
              if ui.searching.get() { ui.close_search() } else { ui.set_expanded(false) }
              return glib::Propagation::Stop;
          }
          if key == gdk::Key::space && state.contains(gdk::ModifierType::CONTROL_MASK) {
              ui.toggle_search();
              return glib::Propagation::Stop;
          }
          glib::Propagation::Proceed
      }); }
    win.add_controller(keys);

    // ---------- search wiring ----------
    { let ui = ui.clone();
      s_entry.connect_changed(move |e| ui.on_query(&e.text())); }
    { let ui = ui.clone();
      s_entry.connect_activate(move |_| ui.activate_selected()); }
    { let ui = ui.clone();
      s_list.connect_row_activated(move |_, row| ui.activate_hit(row.index().max(0) as usize)); }
    let nav = EventControllerKey::new();
    nav.set_propagation_phase(PropagationPhase::Capture);
    { let ui = ui.clone();
      nav.connect_key_pressed(move |_, key, _, _| {
          if key == gdk::Key::Down { ui.move_selection(1); glib::Propagation::Stop }
          else if key == gdk::Key::Up { ui.move_selection(-1); glib::Propagation::Stop }
          else { glib::Propagation::Proceed }
      }); }
    s_entry.add_controller(nav);

    // ---------- dashboard buttons ----------
    { let ui = ui.clone();
      dash.btn_voice.connect_clicked(move |_| {
          let cmd = if ui.last.borrow().recording.is_some() { Cmd::StopRecording } else { Cmd::StartRecording };
          let _ = ui.cmd_tx.try_send(cmd);
      }); }
    { let ui = ui.clone();
      dash.btn_screen.connect_clicked(move |_| {
          let cmd = if ui.last.borrow().recording.is_some() { Cmd::StopRecording } else { Cmd::StartScreenRecording };
          ui.set_expanded(false);
          let _ = ui.cmd_tx.try_send(cmd);
      }); }
    { let ui = ui.clone();
      dash.btn_shot.connect_clicked(move |_| {
          // Get the island out of the picture first, then capture.
          ui.set_expanded(false);
          let tx = ui.cmd_tx.clone();
          glib::timeout_add_local_once(Duration::from_millis(400), move || { let _ = tx.try_send(Cmd::Screenshot); });
      }); }

    // `gapplication action io.github.muhhsn.Pulau toggle-search` (bind it to any key in KDE settings)
    let act = gio::SimpleAction::new("toggle-search", None);
    { let ui = ui.clone(); act.connect_activate(move |_, _| ui.toggle_search()); }
    app.add_action(&act);
    // Portal global shortcut (Ctrl+Space) arrives through this channel.
    { let ui = ui.clone();
      glib::spawn_future_local(async move {
          while trigger_rx.recv().await.is_ok() { ui.toggle_search(); }
      }); }

    win.present();
    if let Some(g) = greeting {
        let ui = ui.clone();
        glib::timeout_add_local_once(Duration::from_millis(1200), move || ui.play_greeting(&g));
    }
    { let ui = ui.clone();
      glib::timeout_add_local(std::time::Duration::from_millis(150), move || {
          if ui.last.borrow().music.is_some() { refresh_music(&ui); }
          glib::ControlFlow::Continue
      }); }

    glib::spawn_future_local(async move {
        while let Ok(s) = rx.recv().await {
            *ui.last.borrow_mut() = s.clone();
            render(&ui, &s);
        }
    });
}

fn fmt_ms(us: i64) -> String {
    let t = (us.max(0) / 1_000_000) as u32;
    format!("{}:{:02}", t / 60, t % 60)
}

/// Redraws the music page from the last snapshot; position is extrapolated between polls
/// so lyric lines change on time.
fn refresh_music(ui: &Rc<Ui>) {
    let s = ui.last.borrow();
    let Some(m) = &s.music else { return };
    ui.m_title.set_label(if m.title.is_empty() { "Tanpa judul" } else { &m.title });
    ui.m_artist.set_label(&m.artist);
    ui.m_artist.set_visible(!m.artist.is_empty());
    ui.m_play_icon.set(if m.playing { Icon::Pause } else { Icon::Play });
    ui.m_play_area.queue_draw();
    let extra = if m.playing { ui.music_at.get().elapsed().as_micros() as i64 } else { 0 };
    let pos = (m.position_us + extra).min(if m.length_us > 0 { m.length_us } else { i64::MAX });
    ui.m_prog.set_fraction(if m.length_us > 0 { (pos as f64 / m.length_us as f64).clamp(0.0, 1.0) } else { 0.0 });
    ui.m_elapsed.set_label(&fmt_ms(pos));
    ui.m_remain.set_label(&if m.length_us > 0 { format!("-{}", fmt_ms(m.length_us - pos)) } else { String::new() });
    match &s.lyrics {
        Some(l) if !l.lines.is_empty() => {
            let lines = &l.lines;
            let cur = crate::lyrics::current_index(lines, pos + 150_000);
            // Offset of each slot from the current line; before the first line, "current" is empty.
            let base = cur.map_or(-1, |c| c as i64);
            for (slot, lab) in ui.m_ly.iter().enumerate() {
                let idx = base + slot as i64 - 1;
                let t = if idx >= 0 { lines.get(idx as usize).map(|x| x.text.as_str()).unwrap_or("") } else { "" };
                lab.set_label(if t.is_empty() { if slot == 1 { "..." } else { " " } } else { t });
            }
            ui.m_ly_box.set_visible(true);
        }
        _ => ui.m_ly_box.set_visible(false),
    }
    if *ui.m_art.borrow() != s.art {
        *ui.m_art.borrow_mut() = s.art.clone();
        match &s.art {
            Some(p) => { ui.m_cover.set_filename(Some(p)); ui.m_cover.set_visible(true); }
            None => { ui.m_cover.set_filename(None::<&std::path::Path>); ui.m_cover.set_visible(false); }
        }
    }
}

fn render(ui: &Rc<Ui>, s: &Snapshot) {
    // ----- update contents -----
    ui.music_at.set(std::time::Instant::now());
    refresh_music(ui);
    if let Some(r) = &s.recording {
        ui.r_time.set_label(&fmt_time(r.elapsed_s));
        ui.sr_time.set_label(&format!("{}● {}", if r.paused { "Jeda  " } else { "" }, fmt_time(r.elapsed_s)));
        ui.r_title.set_label(if r.screen { "● Merekam layar" } else { "● Merekam memo suara" });
    }
    ui.dash.set_recording(s.recording.as_ref().map(|r| r.screen));
    if let Some(n) = &s.toast {
        ui.n_head.set_label(&n.summary);
        ui.n_app.set_label(&n.app);
        ui.n_body.set_label(&n.body);
        ui.n_body.set_visible(!n.body.is_empty());
    }

    // ----- decide which activity is primary -----
    let mut active = Vec::new();
    if s.toast.is_some() { active.push(Kind::Toast); }
    if s.recording.is_some() { active.push(Kind::Record); }
    if s.music.is_some() { active.push(Kind::Music); }

    let prev = ui.prev_active.replace(active.clone());
    // A newly started recording takes over the island.
    for k in &active {
        if !prev.contains(k) && matches!(k, Kind::Record) { ui.select(*k); }
    }
    let toast_now = active.contains(&Kind::Toast);
    let toast_before = prev.contains(&Kind::Toast);
    let search = ui.searching.get();
    if toast_now && !toast_before && !search { ui.set_expanded(true); }
    if !toast_now && toast_before && !search { ui.set_expanded(false); }

    let primary = if search { Some(Kind::Search) }
        else if toast_now { Some(Kind::Toast) }
        else if ui.selected.get().is_some_and(|k| active.contains(&k)) { ui.selected.get() }
        else { active.first().copied() };

    let screen_rec = s.recording.as_ref().is_some_and(|r| r.screen);
    // Only music is going on: while it plays, the collapsed island is just a tiny visualizer
    // (bars; hover adds battery, date/time) and a click opens the music page.
    let playing = s.music.as_ref().is_some_and(|m| m.playing);
    let only_music = active == [Kind::Music] && !search;
    let expanded = ui.expanded.get();
    // The startup greeting takes the capsule while nothing else (except background music) is going on.
    let greet = ui.greeting.get() && !search && (active.is_empty() || only_music);
    ui.standby.set(only_music && playing && !expanded && !greet);
    ui.viz_on.set(playing);
    let page_primary = if only_music { if playing && expanded { Some(Kind::Music) } else { None } } else { primary };
    let page = if greet { "greet" } else if page_primary == Some(Kind::Record) && screen_rec { "screenrec" } else { page_primary.map(Kind::page).unwrap_or("idle") };
    ui.stack.set_visible_child_name(page);
    ui.sr_pause_icon.set(if s.recording.as_ref().is_some_and(|r| r.paused) { Icon::Play } else { Icon::Pause });
    ui.sr_pause_area.queue_draw();
    ui.refresh_idle();
    for (k, b) in &ui.bubbles {
        b.set_visible(!search && !only_music && active.contains(k) && Some(*k) != primary);
    }
}
