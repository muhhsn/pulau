//! Dashboard shown when the idle island is clicked:
//! analog clock | month calendar | action icons (voice memo, screen recording, screenshot).

use std::cell::Cell;
use std::f64::consts::TAU;
use std::rc::Rc;

use gtk4::cairo;
use gtk4::prelude::*;
use gtk4::{glib, Align, Box as GBox, Button, DrawingArea, GestureClick, Grid, Label, Orientation};

use crate::calendar::{self, Which};

pub struct Dashboard {
    pub root: GBox,
    title: Label,
    cells: Vec<Label>,
    shown: Cell<(i32, u32)>,
    pub btn_voice: Button,
    pub btn_screen: Button,
    pub btn_shot: Button,
}

/// (year, month, day) of today in local time.
#[derive(Clone, Copy)]
pub enum Icon { Mic, Video, Grid, Stop, Pause, Play, Prev, Next, Cpu, Ram }

/// White line-art symbols, drawn with cairo so no icon theme or emoji font is needed.
pub fn draw_icon(cr: &cairo::Context, icon: Icon, w: f64, h: f64) {
    cr.set_source_rgb(1.0, 1.0, 1.0);
    cr.set_line_width(1.8);
    cr.set_line_cap(cairo::LineCap::Round);
    cr.set_line_join(cairo::LineJoin::Round);
    let (cx, cy) = (w / 2.0, h / 2.0);
    match icon {
        Icon::Mic => {
            // capsule
            let (bw, top, bot) = (3.5, cy - 8.0, cy + 1.0);
            cr.arc(cx, top + bw, bw, std::f64::consts::PI, 0.0);
            cr.arc(cx, bot - bw, bw, 0.0, std::f64::consts::PI);
            cr.close_path();
            let _ = cr.stroke();
            // holder arc + stem
            cr.arc(cx, cy - 1.0, 7.0, 0.0, std::f64::consts::PI);
            let _ = cr.stroke();
            cr.move_to(cx, cy + 6.0);
            cr.line_to(cx, cy + 9.0);
            cr.move_to(cx - 3.5, cy + 9.0);
            cr.line_to(cx + 3.5, cy + 9.0);
            let _ = cr.stroke();
        }
        Icon::Video => {
            // camera body + lens triangle
            cr.rectangle(cx - 9.5, cy - 5.5, 12.0, 11.0);
            let _ = cr.stroke();
            cr.move_to(cx + 2.5, cy - 1.5);
            cr.line_to(cx + 9.5, cy - 5.0);
            cr.line_to(cx + 9.5, cy + 5.0);
            cr.line_to(cx + 2.5, cy + 1.5);
            cr.close_path();
            let _ = cr.stroke();
        }
        Icon::Stop => {
            cr.rectangle(cx - 6.0, cy - 6.0, 12.0, 12.0);
            let _ = cr.fill();
        }
        Icon::Pause => {
            cr.rectangle(cx - 6.0, cy - 7.0, 4.0, 14.0);
            cr.rectangle(cx + 2.0, cy - 7.0, 4.0, 14.0);
            let _ = cr.fill();
        }
        Icon::Play => {
            cr.move_to(cx - 5.0, cy - 8.0);
            cr.line_to(cx + 8.0, cy);
            cr.line_to(cx - 5.0, cy + 8.0);
            cr.close_path();
            let _ = cr.fill();
        }
        Icon::Prev => {
            cr.rectangle(cx - 8.0, cy - 7.0, 2.5, 14.0);
            cr.move_to(cx + 7.0, cy - 7.0);
            cr.line_to(cx - 4.5, cy);
            cr.line_to(cx + 7.0, cy + 7.0);
            cr.close_path();
            let _ = cr.fill();
        }
        Icon::Next => {
            cr.rectangle(cx + 5.5, cy - 7.0, 2.5, 14.0);
            cr.move_to(cx - 7.0, cy - 7.0);
            cr.line_to(cx + 4.5, cy);
            cr.line_to(cx - 7.0, cy + 7.0);
            cr.close_path();
            let _ = cr.fill();
        }
        Icon::Cpu => {
            cr.set_line_width(1.6);
            cr.rectangle(cx - 5.0, cy - 5.0, 10.0, 10.0);
            cr.rectangle(cx - 2.0, cy - 2.0, 4.0, 4.0);
            for d in [-3.0, 0.0, 3.0] {
                cr.move_to(cx + d, cy - 5.0); cr.line_to(cx + d, cy - 8.0);
                cr.move_to(cx + d, cy + 5.0); cr.line_to(cx + d, cy + 8.0);
                cr.move_to(cx - 5.0, cy + d); cr.line_to(cx - 8.0, cy + d);
                cr.move_to(cx + 5.0, cy + d); cr.line_to(cx + 8.0, cy + d);
            }
            let _ = cr.stroke();
        }
        Icon::Ram => {
            cr.set_line_width(1.6);
            cr.rectangle(cx - 9.0, cy - 5.5, 18.0, 9.0);
            for d in [-5.0, 0.0, 5.0] { cr.rectangle(cx + d - 1.5, cy - 3.0, 3.0, 4.0); }
            for d in [-6.0, -2.0, 2.0, 6.0] { cr.move_to(cx + d, cy + 3.5); cr.line_to(cx + d, cy + 7.0); }
            let _ = cr.stroke();
        }
        Icon::Grid => {
            // square with 2x2 grid
            cr.rectangle(cx - 8.0, cy - 8.0, 16.0, 16.0);
            cr.move_to(cx, cy - 8.0);
            cr.line_to(cx, cy + 8.0);
            cr.move_to(cx - 8.0, cy);
            cr.line_to(cx + 8.0, cy);
            let _ = cr.stroke();
        }
    }
}

fn today() -> (i32, u32, u32) {
    glib::DateTime::now_local()
        .map(|d| (d.year(), d.month() as u32, d.day_of_month() as u32))
        .unwrap_or((1970, 1, 1))
}

fn hand(cr: &cairo::Context, cx: f64, cy: f64, angle: f64, from: f64, to: f64) {
    let (s, c) = angle.sin_cos();
    cr.move_to(cx + from * s, cy - from * c);
    cr.line_to(cx + to * s, cy - to * c);
}

fn draw_clock(_: &DrawingArea, cr: &cairo::Context, w: i32, h: i32) {
    let (w, h) = (w as f64, h as f64);
    let (cx, cy) = (w / 2.0, h / 2.0);
    let r = w.min(h) / 2.0 - 3.0;
    let (hh, mm, ss) = glib::DateTime::now_local()
        .map(|d| (d.hour() as f64, d.minute() as f64, d.second() as f64))
        .unwrap_or((0.0, 0.0, 0.0));

    cr.set_line_cap(cairo::LineCap::Round);

    // Face
    cr.set_source_rgba(1.0, 1.0, 1.0, 0.22);
    cr.set_line_width(1.5);
    cr.arc(cx, cy, r, 0.0, TAU);
    let _ = cr.stroke();

    // Ticks: 60 minute marks, every fifth one longer and brighter
    for i in 0..60 {
        let major = i % 5 == 0;
        let a = i as f64 * TAU / 60.0;
        cr.set_source_rgba(1.0, 1.0, 1.0, if major { 0.9 } else { 0.35 });
        cr.set_line_width(if major { 2.0 } else { 1.0 });
        hand(cr, cx, cy, a, r - if major { 8.0 } else { 4.0 }, r - 1.5);
        let _ = cr.stroke();
    }

    // Hour and minute hands
    let hour_a = ((hh % 12.0) + mm / 60.0) / 12.0 * TAU;
    let min_a = (mm + ss / 60.0) / 60.0 * TAU;
    cr.set_source_rgba(1.0, 1.0, 1.0, 1.0);
    cr.set_line_width(3.2);
    hand(cr, cx, cy, hour_a, 0.0, r * 0.5);
    let _ = cr.stroke();
    cr.set_line_width(2.2);
    hand(cr, cx, cy, min_a, 0.0, r * 0.76);
    let _ = cr.stroke();

    // Second hand (with a short tail) and centre cap
    let sec_a = ss / 60.0 * TAU;
    cr.set_source_rgba(1.0, 0.35, 0.35, 1.0);
    cr.set_line_width(1.2);
    hand(cr, cx, cy, sec_a, -r * 0.16, r * 0.86);
    let _ = cr.stroke();
    cr.arc(cx, cy, 3.0, 0.0, TAU);
    let _ = cr.fill();
}

impl Dashboard {
    pub fn new() -> Rc<Self> {
        // ---- analog clock
        let clock = DrawingArea::new();
        clock.set_content_width(112);
        clock.set_content_height(112);
        clock.set_valign(Align::Center);
        clock.set_draw_func(draw_clock);
        {
            let c = clock.clone();
            glib::timeout_add_seconds_local(1, move || { c.queue_draw(); glib::ControlFlow::Continue });
        }

        // ---- month calendar
        let title = Label::new(None);
        title.add_css_class("cal-title");
        title.set_hexpand(true);
        let prev = Button::with_label("‹");
        let next = Button::with_label("›");
        prev.add_css_class("cal-nav");
        next.add_css_class("cal-nav");
        let nav = GBox::new(Orientation::Horizontal, 4);
        nav.append(&prev);
        nav.append(&title);
        nav.append(&next);

        let grid = Grid::new();
        grid.set_column_spacing(2);
        grid.set_row_spacing(2);
        grid.set_halign(Align::Center);
        for (i, wd) in calendar::WEEKDAYS.iter().enumerate() {
            let l = Label::new(Some(wd));
            l.add_css_class("cal-wd");
            if i >= 5 { l.add_css_class("weekend"); }
            l.set_width_chars(3);
            grid.attach(&l, i as i32, 0, 1, 1);
        }
        let mut cells = Vec::with_capacity(42);
        for row in 0..6 {
            for col in 0..7 {
                let l = Label::new(None);
                l.set_width_chars(3);
                grid.attach(&l, col, row + 1, 1, 1);
                cells.push(l);
            }
        }
        let hint = Label::new(Some(" "));
        hint.add_css_class("dash-hint");
        let cal = GBox::new(Orientation::Vertical, 6);
        cal.append(&nav);
        cal.append(&grid);
        cal.append(&hint);

        // ---- action icons
        let mk = |icon: Icon, tip: &'static str| {
            let b = Button::new();
            b.add_css_class("dash-act");
            let da = DrawingArea::new();
            da.set_content_width(20);
            da.set_content_height(20);
            da.set_draw_func(move |_, cr, w, h| draw_icon(cr, icon, w as f64, h as f64));
            b.set_child(Some(&da));
            let mo = gtk4::EventControllerMotion::new();
            let h1 = hint.clone();
            mo.connect_enter(move |_, _, _| h1.set_text(tip));
            let h2 = hint.clone();
            mo.connect_leave(move |_| h2.set_text(" "));
            b.add_controller(mo);
            b
        };
        let btn_voice = mk(Icon::Mic, "Rekam suara");
        let btn_screen = mk(Icon::Video, "Rekam layar");
        let btn_shot = mk(Icon::Grid, "Screenshot");
        let acts = GBox::new(Orientation::Vertical, 8);
        acts.set_valign(Align::Center);
        acts.append(&btn_voice);
        acts.append(&btn_screen);
        acts.append(&btn_shot);

        let root = GBox::new(Orientation::Horizontal, 18);
        root.add_css_class("dash");
        root.append(&clock);
        root.append(&cal);
        root.append(&acts);

        let (y, m, _) = today();
        let d = Rc::new(Dashboard {
            root, title, cells, shown: Cell::new((y, m)), btn_voice, btn_screen, btn_shot,
        });
        d.render_month();

        { let d = d.clone(); prev.connect_clicked(move |_| d.nav(-1)); }
        { let d = d.clone(); next.connect_clicked(move |_| d.nav(1)); }
        {
            // Clicking the month title jumps back to the current month.
            let d2 = d.clone();
            let click = GestureClick::new();
            click.connect_released(move |_, _, _, _| d2.refresh_today());
            d.title.add_controller(click);
        }
        d
    }

    fn nav(&self, delta: i32) {
        let (y, m) = self.shown.get();
        self.shown.set(calendar::shift(y, m, delta));
        self.render_month();
    }

    /// Back to the current month (also re-marks "today" after midnight).
    pub fn refresh_today(&self) {
        let (y, m, _) = today();
        self.shown.set((y, m));
        self.render_month();
    }

    fn render_month(&self) {
        let (y, m) = self.shown.get();
        let (ty, tm, td) = today();
        self.title.set_label(&format!("{} {}", calendar::MONTHS[(m - 1) as usize], y));
        for (cell, label) in calendar::grid(y, m).iter().zip(&self.cells) {
            label.set_label(&cell.day.to_string());
            let mut classes = vec!["cal-day"];
            if cell.which != Which::Cur { classes.push("dim"); }
            if cell.col >= 5 { classes.push("weekend"); }
            if cell.which == Which::Cur && (y, m, cell.day) == (ty, tm, td) { classes.push("today"); }
            label.set_css_classes(&classes);
        }
    }

    /// Mark which recording button is active: `Some(false)` voice memo, `Some(true)` screen.
    pub fn set_recording(&self, kind: Option<bool>) {
        let set = |b: &Button, on: bool| if on { b.add_css_class("rec") } else { b.remove_css_class("rec") };
        set(&self.btn_voice, kind == Some(false));
        set(&self.btn_screen, kind == Some(true));
    }
}

/// Round button with a white symbol; the symbol can change later via the returned cell.
pub fn icon_button(icon: std::rc::Rc<std::cell::Cell<Icon>>) -> (Button, DrawingArea) {
    let b = Button::new();
    b.add_css_class("dash-act");
    let da = DrawingArea::new();
    da.set_content_width(20);
    da.set_content_height(20);
    da.set_draw_func(move |_, cr, w, h| draw_icon(cr, icon.get(), w as f64, h as f64));
    b.set_child(Some(&da));
    (b, da)
}

/// Animated equalizer-style bars. Decorative: driven by time `t`, not by the audio itself.
pub fn draw_viz(cr: &cairo::Context, w: f64, h: f64, t: f64, on: bool, halo: bool) {
    let n = 5usize;
    let (bw, gap) = if halo { (3.6, 4.2) } else { (2.6, 3.2) };
    let total = n as f64 * bw + (n as f64 - 1.0) * gap;
    let x0 = (w - total) / 2.0 + bw / 2.0;
    cr.set_line_cap(cairo::LineCap::Round);
    for i in 0..n {
        let f = i as f64;
        let amp = if on {
            let a = 0.5 + 0.5 * (t * (2.0 + 0.9 * f) + f * 1.3).sin();
            let b = 0.5 + 0.5 * (t * (3.1 + 0.5 * f) + f * 2.1).sin();
            0.22 + 0.78 * (0.6 * a + 0.4 * b)
        } else { 0.22 };
        let half = (amp * h - bw).max(0.0) / 2.0;
        let x = x0 + f * (bw + gap);
        // Without a capsule behind them the bars get a thin dark outline so they stay visible
        // on dark wallpapers (bars are black, outline is light).
        if halo {
            cr.set_source_rgba(1.0, 1.0, 1.0, 0.95);
            cr.set_line_width(bw + 3.0);
            cr.move_to(x, h / 2.0 - half);
            cr.line_to(x, h / 2.0 + half);
            let _ = cr.stroke();
        }
        if halo { cr.set_source_rgb(0.0, 0.0, 0.0) } else { cr.set_source_rgb(1.0, 1.0, 1.0) }
        cr.set_line_width(bw);
        cr.move_to(x, h / 2.0 - half);
        cr.line_to(x, h / 2.0 + half);
        let _ = cr.stroke();
    }
}

/// Small progress ring (battery level); green while charging.
pub fn draw_ring(cr: &cairo::Context, w: f64, h: f64, frac: f64, charging: bool) {
    let r = w.min(h) / 2.0 - 2.0;
    let (cx, cy) = (w / 2.0, h / 2.0);
    cr.set_line_width(2.4);
    cr.set_line_cap(cairo::LineCap::Round);
    cr.set_source_rgba(1.0, 1.0, 1.0, 0.25);
    cr.arc(cx, cy, r, 0.0, std::f64::consts::TAU);
    let _ = cr.stroke();
    if charging { cr.set_source_rgb(0.3, 0.85, 0.4) } else { cr.set_source_rgb(1.0, 1.0, 1.0) }
    let a0 = -std::f64::consts::FRAC_PI_2;
    cr.arc(cx, cy, r, a0, a0 + std::f64::consts::TAU * frac.clamp(0.0, 1.0));
    let _ = cr.stroke();
}
