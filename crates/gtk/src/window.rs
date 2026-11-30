//! The main window: device header, battery, noise control, equalizer.

use crate::about::{About, AboutView};
use crate::case_memory;
use crate::controls::{self, ControlsView};
use crate::curve::EqCurve;
use crate::problem::{Action, ProblemView};
use crate::widgets::{ago, chip, compact_tile, group_toggles, icon, icon_block, label, mode_tile, section_title};
use adw::prelude::*;
use gtk::glib;
use nada_client::session::{Command, Event, Feature};
use nada_protocol::gesture::Control;
use nada_protocol::{AncMode, BatteryLevel, BatterySlot, EqBand, EqPreset, CUSTOM_EQ_BANDS, CUSTOM_EQ_RANGE};
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::{Duration, Instant, SystemTime};

/// Icon and one-line description for each EQ preset.
fn eq_meta(p: EqPreset) -> (&'static str, &'static str) {
    match p {
        EqPreset::DIRAC_OPTEO => ("nada-eq-dirac-symbolic", "Balanced tuning by Dirac"),
        EqPreset::POP => ("nada-eq-pop-symbolic", "Bright vocals, punchy beat"),
        EqPreset::ROCK => ("nada-eq-rock-symbolic", "Driven guitars and drums"),
        EqPreset::CLASSICAL => ("nada-eq-classical-symbolic", "Wide, natural dynamics"),
        EqPreset::ELECTRONIC => ("nada-eq-electronic-symbolic", "Deep bass, crisp highs"),
        EqPreset::ENHANCE_VOCALS => ("nada-eq-vocals-symbolic", "Clearer voices and dialogue"),
        EqPreset::CUSTOM => ("nada-eq-custom-symbolic", "Your own bass, mid and treble"),
        _ => ("nada-eq-custom-symbolic", "Unknown preset"),
    }
}

/// Shown behind the ⓘ next to the Dirac Opteo preset (our own wording).
const DIRAC_INFO: &str = "Dirac Opteo is digital sound correction made for these buds. \
It corrects the earbuds' own colouring so music sounds clearer and more balanced, \
using Dirac's patented correction technology.";

/// ANC tiles in grid order.
const ANC_TILES: [(&str, &str, &str); 4] = [
    ("nada-anc-symbolic", "Noise cancelling", "Blocks outside sound"),
    ("nada-adaptive-symbolic", "Adaptive", "Adjusts to your surroundings"),
    ("nada-transparency-symbolic", "Transparency", "Hear what's around you"),
    ("nada-off-symbolic", "Off", "No noise control"),
];
const STRENGTHS: [(AncMode, &str, &str); 3] = [
    (AncMode::Low, "nada-strength-low-symbolic", "Low"),
    (AncMode::Mid, "nada-strength-mid-symbolic", "Mid"),
    (AncMode::High, "nada-strength-high-symbolic", "High"),
];

const CASE_INFO: &str = "The case reports its battery only while a bud is inside it, \
the lid is open and the buds are connected to this computer. \
Otherwise Nada shows the last reading it saw.";

struct BatteryTile {
    root: gtk::Box,
    percent: gtk::Label,
    bar: gtk::LevelBar,
    note: gtk::Box,
    note_icon: gtk::Image,
    note_label: gtk::Label,
}

impl BatteryTile {
    fn new(name: &str, icon_name: &str, mirror: bool, info: Option<&str>) -> Self {
        let img = icon(icon_name, 20);
        img.set_hexpand(true);
        if mirror {
            img.add_css_class("mirror");
        }
        let bubble = gtk::Box::builder().halign(gtk::Align::Center).build();
        bubble.add_css_class("icon-bubble");
        bubble.append(&img);
        let title = label(name, &["tile-sub"]);
        let title_row = gtk::Box::builder().spacing(4).halign(gtk::Align::Center).build();
        title_row.append(&title);
        if let Some(text) = info {
            title_row.append(&info_button(text, "About the case battery"));
        }
        let percent = label("–", &["battery-percent", "numeric"]);
        percent.set_xalign(0.5);
        let bar = gtk::LevelBar::for_interval(0.0, 100.0);
        bar.add_css_class("thin");
        bar.add_offset_value("low", 20.0);
        bar.add_offset_value("high", 21.0);
        bar.add_offset_value("full", 100.0);
        bar.set_margin_start(6);
        bar.set_margin_end(6);
        let note_icon = icon("nada-bolt-symbolic", 12);
        let note_label = gtk::Label::new(None);
        let note = gtk::Box::builder().spacing(4).halign(gtk::Align::Center).build();
        note.add_css_class("charging");
        note.append(&note_icon);
        note.append(&note_label);
        let root = gtk::Box::builder().orientation(gtk::Orientation::Vertical).spacing(6).hexpand(true).build();
        root.add_css_class("tile");
        root.add_css_class("battery");
        for w in [bubble.upcast_ref::<gtk::Widget>(), title_row.upcast_ref(), percent.upcast_ref(), bar.upcast_ref(), note.upcast_ref()] {
            root.append(w);
        }
        let t = Self { root, percent, bar, note, note_icon, note_label };
        t.set_unknown("No reading yet");
        t
    }

    fn set_live(&self, l: &BatteryLevel) {
        self.percent.set_label(&format!("{}%", l.percent));
        self.percent.remove_css_class("stale");
        self.bar.set_value(l.percent as f64);
        self.bar.set_opacity(1.0);
        self.note_icon.set_visible(true);
        self.note_label.set_label("Charging");
        self.note.add_css_class("charging");
        self.note.remove_css_class("subtle");
        self.note.set_visible(l.charging);
    }

    fn set_stale(&self, pct: u8, when: &str) {
        self.percent.set_label(&format!("{pct}%"));
        self.percent.add_css_class("stale");
        self.bar.set_value(pct as f64);
        self.bar.set_opacity(0.45);
        self.show_note(when);
    }

    fn set_unknown(&self, why: &str) {
        self.percent.set_label("–");
        self.percent.add_css_class("stale");
        self.bar.set_value(0.0);
        self.show_note(why);
    }

    fn show_note(&self, text: &str) {
        self.note_icon.set_visible(false);
        self.note_label.set_label(text);
        self.note.remove_css_class("charging");
        self.note.add_css_class("subtle");
        self.note.add_css_class("tile-sub");
        self.note.set_visible(true);
    }
}

/// A small ⓘ that opens a popover with a short explanation.
fn info_button(text: &str, tooltip: &str) -> gtk::MenuButton {
    let text = gtk::Label::builder().label(text).wrap(true).max_width_chars(32).xalign(0.0).build();
    text.set_margin_top(6);
    text.set_margin_bottom(6);
    text.set_margin_start(6);
    text.set_margin_end(6);
    let pop = gtk::Popover::builder().child(&text).build();
    let b = gtk::MenuButton::builder().icon_name("nada-info-symbolic").popover(&pop).tooltip_text(tooltip).build();
    b.add_css_class("info-dot");
    b
}

pub struct Ui {
    commands: async_channel::Sender<Command>,
    /// Set while the UI follows the buds, so toggles don't send commands back.
    updating: Cell<bool>,
    stack: gtk::Stack,
    toasts: adw::ToastOverlay,
    refresh: gtk::Button,
    about_button: gtk::Button,
    about: RefCell<About>,
    about_view: RefCell<Option<Rc<AboutView>>>,
    connecting_label: gtk::Label,
    device_name: gtk::Label,
    device_status: gtk::Label,
    left: BatteryTile,
    case: BatteryTile,
    right: BatteryTile,
    case_memory: Cell<Option<(u8, SystemTime)>>,
    anc_tiles: [gtk::ToggleButton; 4],
    strengths: [gtk::ToggleButton; 3],
    strength_revealer: gtk::Revealer,
    eq_chips: Vec<(EqPreset, gtk::ToggleButton)>,
    eq_block: gtk::Image,
    eq_name: gtk::Label,
    eq_info: gtk::MenuButton,
    eq_desc: gtk::Label,
    curve: EqCurve,
    curve_revealer: gtk::Revealer,
    band_values: [gtk::Label; 3],
    band_scales: [gtk::Scale; 3],
    /// Pending debounced custom EQ write, and when the user last moved a slider.
    eq_send: RefCell<Option<glib::SourceId>>,
    last_edit: Cell<Option<Instant>>,
    problem: ProblemView,
    gestures: RefCell<Vec<Control>>,
    controls_view: RefCell<Option<Rc<ControlsView>>>,
    control_subs: [gtk::Label; 3],
    control_rows: [gtk::Button; 3],
    /// Controls the buds didn't take; kept off until reconnect.
    rejected: RefCell<Vec<Control>>,
    /// Sections that depend on what the buds support.
    gates: Vec<(Feature, gtk::Widget, gtk::Label)>,
    custom_tile: gtk::ToggleButton,
    untested: gtk::Box,
    untested_label: gtk::Label,
    anc_now: Cell<Option<AncMode>>,
    eq_now: Cell<Option<EqPreset>>,
    verify_gen: Cell<u32>,
}

/// How long the buds get to apply a change before it counts as unsupported.
const VERIFY_TIME: Duration = Duration::from_secs(4);
const NOT_AVAILABLE: &str = "Not available on these buds";

impl Ui {
    fn send(&self, c: Command) {
        let _ = self.commands.try_send(c);
    }

    fn quietly(&self, f: impl FnOnce()) {
        self.updating.set(true);
        f();
        self.updating.set(false);
    }

    fn selected_strength(&self) -> AncMode {
        self.strengths.iter().zip(STRENGTHS).find(|(b, _)| b.is_active()).map(|(_, (m, _, _))| m).unwrap_or(AncMode::High)
    }

    pub fn handle(&self, ev: Event) {
        if std::env::var_os("NADA_DEBUG").is_some() {
            eprintln!("event: {ev:?}");
        }
        match ev {
            Event::Connecting { device } => {
                // Keep the problem page (with its busy button) if it's up.
                if self.stack.visible_child_name().as_deref() != Some("problem") {
                    let who = device.unwrap_or_else(|| "your buds".into());
                    self.connecting_label.set_label(&format!("Connecting to {who}…"));
                    self.stack.set_visible_child_name("connecting");
                }
            }
            Event::Connected(info) => {
                self.reset_support(&info.model);
                self.device_name.set_label(&info.name);
                if self.about.borrow().firmware.is_none() {
                    self.device_status.set_label("Connected");
                }
                {
                    let mut a = self.about.borrow_mut();
                    a.info = info;
                    a.devices = None;
                }
                self.update_about();
                self.refresh.set_sensitive(true);
                self.about_button.set_sensitive(true);
                self.stack.set_visible_child_name("main");
            }
            Event::Unavailable(p) => {
                self.problem.show(&p);
                self.refresh.set_sensitive(false);
                self.about_button.set_sensitive(false);
                if let Some(v) = self.about_view.take() {
                    v.dialog.close();
                }
                if let Some(v) = self.controls_view.take() {
                    v.dialog.close();
                }
                self.stack.set_visible_child_name("problem");
            }
            Event::Battery(levels) => self.show_battery(&levels),
            Event::Anc(mode) => {
                self.set_gate(Feature::Anc, true);
                self.anc_now.set(Some(mode));
                self.quietly(|| self.show_anc(mode));
            }
            Event::Eq(preset) => {
                self.set_gate(Feature::Eq, true);
                self.eq_now.set(Some(preset));
                self.quietly(|| self.show_eq(preset));
            }
            Event::CustomEq(bands) => {
                self.custom_tile.set_sensitive(true);
                self.custom_tile.set_tooltip_text(None);
                self.show_bands(&bands);
            }
            Event::Unsupported(f) => self.unsupported(f),
            Event::Firmware(v) => {
                self.device_status.set_label(&format!("Connected · Firmware {v}"));
                self.about.borrow_mut().firmware = Some(v);
                self.update_about();
            }
            Event::Gestures(table) => {
                self.set_gate(Feature::Gestures, true);
                for ((l, row), (dev, _, _)) in self.control_subs.iter().zip(&self.control_rows).zip(controls::DEVICES) {
                    row.set_visible(controls::has_device(dev, &table));
                    l.set_label(&controls::summary(dev, &table));
                }
                if let Some(v) = self.controls_view.borrow().as_ref() {
                    v.show(&table);
                }
                self.gestures.replace(table);
            }
            Event::Devices(list) => {
                self.about.borrow_mut().devices = Some(list);
                self.update_about();
            }
            Event::Renamed(name) => {
                self.device_name.set_label(&name);
                self.about.borrow_mut().info.name = name.clone();
                self.update_about();
                self.toasts.add_toast(plain_toast(&format!("Renamed to {name}")));
            }
            Event::Error(e) => self.toasts.add_toast(plain_toast(&e)),
        }
    }

    /// New connection: every feature waits for the buds again.
    fn reset_support(&self, model: &str) {
        for (f, _, _) in &self.gates {
            self.set_gate_pending(*f);
        }
        for w in self.anc_tiles.iter().chain(&self.strengths).chain(self.eq_chips.iter().map(|(_, t)| t)) {
            w.set_sensitive(true);
            w.set_tooltip_text(None);
        }
        self.custom_tile.set_sensitive(false);
        self.rejected.borrow_mut().clear();
        self.anc_now.set(None);
        self.eq_now.set(None);
        let tested = model.to_lowercase().contains("cmf buds pro 2");
        self.untested_label.set_label(&format!(
            "Nada is tested with CMF Buds Pro 2. On {model}, anything these buds don't support is turned off, \
             and some names may differ from the Nothing X app."
        ));
        self.untested.set_visible(!tested && !model.is_empty());
    }

    fn set_gate_pending(&self, f: Feature) {
        for (g, body, note) in &self.gates {
            if *g == f {
                body.set_sensitive(false);
                note.set_visible(false);
            }
        }
    }

    fn set_gate(&self, f: Feature, ok: bool) {
        for (g, body, note) in &self.gates {
            if *g == f {
                body.set_sensitive(ok);
                note.set_visible(!ok);
            }
        }
    }

    fn unsupported(&self, f: Feature) {
        match f {
            Feature::CustomEq => {
                self.custom_tile.set_sensitive(false);
                self.custom_tile.set_tooltip_text(Some(NOT_AVAILABLE));
            }
            Feature::Devices => {
                self.about.borrow_mut().devices = Some(Vec::new());
                self.update_about();
            }
            Feature::Firmware => {}
            other => self.set_gate(other, false),
        }
    }

    /// After a change: if `applied` still isn't true after VERIFY_TIME,
    /// the buds didn't take it. Only the latest change is checked.
    fn verify(self: &Rc<Self>, applied: impl Fn(&Ui) -> bool + 'static, rejected: impl Fn(&Ui) + 'static) {
        let gen = self.verify_gen.get().wrapping_add(1);
        self.verify_gen.set(gen);
        let weak = Rc::downgrade(self);
        glib::timeout_add_local_once(VERIFY_TIME, move || {
            let Some(ui) = weak.upgrade() else { return };
            if ui.verify_gen.get() == gen && ui.stack.visible_child_name().as_deref() == Some("main") && !applied(&ui) {
                rejected(&ui);
            }
        });
    }

    fn set_anc_checked(self: &Rc<Self>, mode: AncMode) {
        self.send(Command::SetAnc(mode));
        self.verify(
            move |ui| ui.anc_now.get() == Some(mode),
            move |ui| {
                let w: &gtk::ToggleButton = match mode {
                    AncMode::Adaptive => &ui.anc_tiles[1],
                    AncMode::Transparency => &ui.anc_tiles[2],
                    AncMode::Off => &ui.anc_tiles[3],
                    m => match STRENGTHS.iter().position(|(s, _, _)| *s == m) {
                        Some(i) => &ui.strengths[i],
                        None => return,
                    },
                };
                w.set_sensitive(false);
                w.set_tooltip_text(Some(NOT_AVAILABLE));
                ui.toasts.add_toast(adw::Toast::new("These buds don't have that noise control mode"));
                if let Some(now) = ui.anc_now.get() {
                    ui.quietly(|| ui.show_anc(now));
                }
            },
        );
    }

    fn set_eq_checked(self: &Rc<Self>, preset: EqPreset) {
        self.send(Command::SetEq(preset));
        self.verify(
            move |ui| ui.eq_now.get() == Some(preset),
            move |ui| {
                if let Some((_, t)) = ui.eq_chips.iter().find(|(p, _)| *p == preset) {
                    t.set_sensitive(false);
                    t.set_tooltip_text(Some(NOT_AVAILABLE));
                }
                ui.toasts.add_toast(adw::Toast::new("These buds don't have that preset"));
                if let Some(now) = ui.eq_now.get() {
                    ui.quietly(|| ui.show_eq(now));
                }
            },
        );
    }

    fn update_about(&self) {
        if let Some(v) = self.about_view.borrow().as_ref() {
            v.show(&self.about.borrow());
        }
    }

    fn show_battery(&self, levels: &[BatteryLevel]) {
        let mut seen = [false; 3];
        for l in levels {
            match l.slot {
                BatterySlot::Left => {
                    self.left.set_live(l);
                    seen[0] = true;
                }
                BatterySlot::Case => {
                    self.case.set_live(l);
                    case_memory::save(l.percent);
                    self.case_memory.set(Some((l.percent, SystemTime::now())));
                    seen[1] = true;
                }
                BatterySlot::Right => {
                    self.right.set_live(l);
                    seen[2] = true;
                }
                BatterySlot::Unknown(_) => {}
            }
        }
        if !seen[0] {
            self.left.set_unknown("In the case");
        }
        if !seen[2] {
            self.right.set_unknown("In the case");
        }
        if !seen[1] {
            match self.case_memory.get() {
                Some((pct, t)) => {
                    let secs = SystemTime::now().duration_since(t).map(|d| d.as_secs()).unwrap_or(0);
                    self.case.set_stale(pct, &format!("Seen {}", ago(secs)));
                }
                None => self.case.set_unknown("Dock a bud to read"),
            }
        }
    }

    fn show_anc(&self, mode: AncMode) {
        let tile = match mode {
            AncMode::High | AncMode::Mid | AncMode::Low => 0,
            AncMode::Adaptive => 1,
            AncMode::Transparency => 2,
            AncMode::Off => 3,
        };
        self.anc_tiles[tile].set_active(true);
        if let Some(i) = STRENGTHS.iter().position(|(m, _, _)| *m == mode) {
            self.strengths[i].set_active(true);
        }
        self.strength_revealer.set_reveal_child(tile == 0);
    }

    fn show_eq(&self, preset: EqPreset) {
        for (p, chip) in &self.eq_chips {
            if *p == preset {
                chip.set_active(true);
            }
        }
        self.show_eq_hero(preset);
    }

    fn show_eq_hero(&self, preset: EqPreset) {
        let (icon_name, desc) = eq_meta(preset);
        self.eq_block.set_icon_name(Some(icon_name));
        self.eq_name.set_label(preset.display_name().unwrap_or("Unknown preset"));
        self.eq_desc.set_label(desc);
        self.eq_info.set_visible(preset == EqPreset::DIRAC_OPTEO);
        self.curve_revealer.set_reveal_child(preset == EqPreset::CUSTOM);
    }

    /// Bands read from the buds. Ignored right after the user moved a
    /// slider, so an older echo doesn't yank it back mid-drag.
    fn show_bands(&self, bands: &[EqBand]) {
        if self.last_edit.get().is_some_and(|t| t.elapsed() < Duration::from_millis(1200)) {
            return;
        }
        let mut gains = [0.0f32; 3];
        for b in bands {
            if let Some(i) = CUSTOM_EQ_BANDS.iter().position(|(idx, _, _)| *idx == b.index) {
                if b.gain_db.is_finite() {
                    gains[i] = b.gain_db.clamp(CUSTOM_EQ_RANGE.0, CUSTOM_EQ_RANGE.1);
                }
            }
        }
        self.quietly(|| {
            for (s, g) in self.band_scales.iter().zip(gains) {
                s.set_value(g as f64);
            }
        });
        self.show_gains(gains);
    }

    fn gains(&self) -> [f32; 3] {
        [0, 1, 2].map(|i| self.band_scales[i].value().round() as f32)
    }

    /// Curve and dB labels for these gains (bass, mid, treble).
    fn show_gains(&self, gains: [f32; 3]) {
        let bands: Vec<EqBand> = CUSTOM_EQ_BANDS
            .iter()
            .zip(gains)
            .map(|(&(index, freq_hz, q), gain_db)| EqBand { index, gain_db, freq_hz, q })
            .collect();
        self.curve.set(&bands);
        for (l, g) in self.band_values.iter().zip(gains) {
            l.set_label(&if g.abs() < 0.05 { "0 dB".to_string() } else { format!("{g:+.0} dB").replace('-', "−") });
        }
    }

    /// A slider moved: redraw now, write to the buds once it settles.
    fn edit_bands(self: &Rc<Self>) {
        self.last_edit.set(Some(Instant::now()));
        self.show_gains(self.gains());
        if let Some(id) = self.eq_send.take() {
            id.remove();
        }
        let weak = Rc::downgrade(self);
        let id = glib::timeout_add_local_once(Duration::from_millis(200), move || {
            let Some(ui) = weak.upgrade() else { return };
            ui.eq_send.replace(None);
            ui.last_edit.set(Some(Instant::now()));
            ui.send(Command::SetCustomEq(ui.gains()));
        });
        self.eq_send.replace(Some(id));
    }

    fn run_action(&self, a: Action, button: &crate::widgets::PillButton) {
        match a {
            Action::Reconnect | Action::TryAgain => {
                button.set_busy(Some("Connecting…"));
                self.send(Command::Connect);
            }
            Action::TurnOnBluetooth => {
                button.set_busy(Some("Turning on…"));
                self.send(Command::TurnOnBluetooth);
            }
            Action::OpenBluetoothSettings => {
                let argv: [&std::ffi::OsStr; 2] = ["gnome-control-center".as_ref(), "bluetooth".as_ref()];
                if gtk::gio::Subprocess::newv(&argv, gtk::gio::SubprocessFlags::NONE).is_err() {
                    self.toasts.add_toast(adw::Toast::new("Couldn't open Bluetooth Settings"));
                }
            }
        }
    }
}

/// A toast for text that may contain device names or error messages: shown
/// as plain text, since toast titles are markup by default.
fn plain_toast(text: &str) -> adw::Toast {
    adw::Toast::builder().title(text).use_markup(false).build()
}

pub fn build(app: &adw::Application, commands: async_channel::Sender<Command>) -> (adw::ApplicationWindow, Rc<Ui>) {
    // ---- Header ----
    let refresh = gtk::Button::builder().icon_name("nada-refresh-symbolic").tooltip_text("Refresh").sensitive(false).build();
    refresh.add_css_class("circular-flat");
    let header = adw::HeaderBar::new();
    header.set_title_widget(Some(&gtk::Box::new(gtk::Orientation::Horizontal, 0)));
    header.pack_end(&refresh);
    let about_button = gtk::Button::builder().icon_name("nada-info-symbolic").tooltip_text("About These Buds").sensitive(false).build();
    about_button.add_css_class("circular-flat");
    header.pack_end(&about_button);

    // ---- Device hero ----
    let device_name = label("CMF Buds Pro 2", &["hero-name"]);
    device_name.set_ellipsize(gtk::pango::EllipsizeMode::End);
    let dot = gtk::Box::builder().valign(gtk::Align::Center).build();
    dot.add_css_class("status-dot");
    let device_status = label("Connected", &["hero-status"]);
    let status_row = gtk::Box::builder().spacing(8).build();
    status_row.append(&dot);
    status_row.append(&device_status);
    let hero_text = gtk::Box::builder().orientation(gtk::Orientation::Vertical).spacing(4).hexpand(true).build();
    hero_text.append(&device_name);
    hero_text.append(&status_row);
    let disconnect = gtk::Button::builder().icon_name("nada-disconnect-symbolic").tooltip_text("Disconnect").valign(gtk::Align::Center).build();
    disconnect.add_css_class("circular-outline");
    let hero_row = gtk::Box::builder().spacing(12).build();
    hero_row.append(&hero_text);
    hero_row.append(&disconnect);
    // Shown for models other than the one Nada was tested with.
    let untested_label = label("", &["tile-sub"]);
    untested_label.set_wrap(true);
    untested_label.set_hexpand(true);
    let untested = gtk::Box::builder().spacing(10).visible(false).build();
    untested.add_css_class("tile");
    untested.add_css_class("compact");
    let info = icon("nada-info-symbolic", 16);
    info.set_valign(gtk::Align::Start);
    untested.append(&info);
    untested.append(&untested_label);
    let hero = gtk::Box::builder().orientation(gtk::Orientation::Vertical).spacing(14).build();
    hero.append(&hero_row);
    hero.append(&untested);

    // ---- Battery: Left | Case | Right ----
    let left = BatteryTile::new("Left", "nada-earbud-symbolic", false, None);
    let case = BatteryTile::new("Case", "nada-case-symbolic", false, Some(CASE_INFO));
    let right = BatteryTile::new("Right", "nada-earbud-symbolic", true, None);
    let battery_row = gtk::Box::builder().spacing(10).homogeneous(true).build();
    for t in [&left, &case, &right] {
        battery_row.append(&t.root);
    }
    let battery = section(&section_title("Battery"), &battery_row);

    // ---- Noise control: 2x2 tiles + strength chips ----
    let anc_tiles = ANC_TILES.map(|(i, t, s)| mode_tile(i, t, s));
    group_toggles(&anc_tiles);
    let grid = gtk::Grid::builder().column_spacing(10).row_spacing(10).column_homogeneous(true).row_homogeneous(true).build();
    for (i, t) in anc_tiles.iter().enumerate() {
        grid.attach(t, (i % 2) as i32, (i / 2) as i32, 1, 1);
    }
    let strengths = STRENGTHS.map(|(_, icon_name, name)| chip(Some(icon_name), name));
    group_toggles(&strengths);
    let strength_row = gtk::Box::builder().spacing(8).margin_top(12).build();
    let strength_label = label("Strength", &["tile-title"]);
    strength_label.set_hexpand(true);
    strength_row.append(&strength_label);
    for s in &strengths {
        strength_row.append(s);
    }
    let strength_revealer = gtk::Revealer::builder().child(&strength_row).transition_type(gtk::RevealerTransitionType::SlideDown).build();
    let anc_body = gtk::Box::builder().orientation(gtk::Orientation::Vertical).build();
    anc_body.append(&grid);
    anc_body.append(&strength_revealer);
    let (noise, noise_note) = gated_section("Noise control", &anc_body);

    // ---- Equalizer: hero card + preset chips ----
    let (block, eq_block) = icon_block("nada-eq-dirac-symbolic", 30);
    block.add_css_class("accent");
    let overline = label("PRESET", &["overline"]);
    let eq_name = label("Dirac Opteo", &["eq-name"]);
    let eq_desc = label("", &["tile-sub"]);
    eq_desc.set_wrap(true);
    let eq_text = gtk::Box::builder().orientation(gtk::Orientation::Vertical).spacing(2).valign(gtk::Align::Center).build();
    let eq_info = info_button(DIRAC_INFO, "About Dirac Opteo");
    eq_info.set_valign(gtk::Align::Center);
    let name_row = gtk::Box::builder().spacing(6).build();
    name_row.append(&eq_name);
    name_row.append(&eq_info);
    eq_text.append(&overline);
    eq_text.append(&name_row);
    eq_text.append(&eq_desc);
    let eq_top = gtk::Box::builder().spacing(14).build();
    eq_top.append(&block);
    eq_top.append(&eq_text);

    let curve = EqCurve::new();
    let band_values = ["", "", ""].map(|_| label("–", &["band-value", "numeric"]));
    let band_scales = ["", "", ""].map(|_| {
        let (lo, hi) = CUSTOM_EQ_RANGE;
        let s = gtk::Scale::with_range(gtk::Orientation::Horizontal, lo as f64, hi as f64, 1.0);
        s.set_round_digits(0);
        s.set_digits(0);
        s.set_draw_value(false);
        s.set_has_origin(false); // ±6 dB around 0: no fill from the left edge
        s.set_hexpand(true);
        s.add_mark(0.0, gtk::PositionType::Bottom, None);
        s.add_css_class("band");
        s
    });
    let bands_grid = gtk::Grid::builder().column_spacing(12).row_spacing(2).build();
    let band_names = [("Bass", "140 Hz"), ("Mid", "980 Hz"), ("Treble", "3.5 kHz")];
    for (row, ((name, hz), (scale, value))) in band_names.iter().zip(band_scales.iter().zip(&band_values)).enumerate() {
        let n = label(name, &["tile-title"]);
        let f = label(hz, &["tile-sub"]);
        let names = gtk::Box::builder().orientation(gtk::Orientation::Vertical).valign(gtk::Align::Center).width_request(64).build();
        names.append(&n);
        names.append(&f);
        value.set_xalign(1.0);
        value.set_width_chars(6);
        bands_grid.attach(&names, 0, row as i32, 1, 1);
        bands_grid.attach(scale, 1, row as i32, 1, 1);
        bands_grid.attach(value, 2, row as i32, 1, 1);
    }
    let reset_row = gtk::Box::builder().spacing(6).build();
    reset_row.append(&icon("nada-refresh-symbolic", 16));
    reset_row.append(&gtk::Label::new(Some("Reset")));
    let reset = gtk::Button::builder().child(&reset_row).halign(gtk::Align::End).tooltip_text("Set all bands to 0 dB").build();
    reset.add_css_class("chip");
    let curve_box = gtk::Box::builder().orientation(gtk::Orientation::Vertical).spacing(10).margin_top(14).build();
    curve_box.append(&curve.area);
    curve_box.append(&bands_grid);
    curve_box.append(&reset);
    let curve_revealer = gtk::Revealer::builder().child(&curve_box).transition_type(gtk::RevealerTransitionType::SlideDown).build();

    let eq_hero = gtk::Box::builder().orientation(gtk::Orientation::Vertical).build();
    eq_hero.add_css_class("tile");
    eq_hero.add_css_class("eq-hero");
    eq_hero.append(&eq_top);
    eq_hero.append(&curve_revealer);

    // Presets as a 2-column tile grid; Custom spans the full last row.
    let eq_grid = gtk::Grid::builder()
        .column_spacing(10)
        .row_spacing(10)
        .column_homogeneous(true)
        .margin_top(12)
        .build();
    let mut eq_chips = Vec::new();
    let mut toggles = Vec::new();
    for (i, (_, name, preset)) in EqPreset::ALL.into_iter().enumerate() {
        let t = compact_tile(eq_meta(preset).0, name);
        if preset == EqPreset::CUSTOM {
            eq_grid.attach(&t, 0, (i / 2) as i32, 2, 1);
        } else {
            eq_grid.attach(&t, (i % 2) as i32, (i / 2) as i32, 1, 1);
        }
        toggles.push(t.clone());
        eq_chips.push((preset, t));
    }
    group_toggles(&toggles);
    let custom_tile = eq_chips.iter().find(|(p, _)| *p == EqPreset::CUSTOM).map(|(_, t)| t.clone()).expect("Custom tile");
    let eq_body = gtk::Box::builder().orientation(gtk::Orientation::Vertical).build();
    eq_body.append(&eq_hero);
    eq_body.append(&eq_grid);
    let (equalizer, eq_note) = gated_section("Equalizer", &eq_body);

    // ---- Controls: one tile per device, opening its page ----
    let controls_list = gtk::Box::builder().orientation(gtk::Orientation::Vertical).spacing(10).build();
    let mut control_buttons = Vec::new();
    let control_subs = controls::DEVICES.map(|(dev, name, icon_name)| {
        let (block, img) = icon_block(icon_name, 20);
        if dev == nada_protocol::gesture::device::RIGHT {
            img.add_css_class("mirror");
        }
        let t = label(name, &["tile-title"]);
        let sub = label("–", &["tile-sub"]);
        sub.set_ellipsize(gtk::pango::EllipsizeMode::End);
        let text = gtk::Box::builder().orientation(gtk::Orientation::Vertical).spacing(2).valign(gtk::Align::Center).hexpand(true).build();
        text.append(&t);
        text.append(&sub);
        let row = gtk::Box::builder().spacing(12).build();
        row.append(&block);
        row.append(&text);
        row.append(&icon("go-next-symbolic", 16));
        let b = gtk::Button::builder().child(&row).build();
        b.add_css_class("tile");
        b.add_css_class("compact");
        controls_list.append(&b);
        control_buttons.push((dev, b));
        sub
    });
    let control_rows: [gtk::Button; 3] = [0, 1, 2].map(|i| control_buttons[i].1.clone());
    let (controls_section, controls_note) = gated_section("Controls", &controls_list);

    // ---- Main page ----
    let content = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .spacing(28)
        .margin_top(6)
        .margin_bottom(28)
        .margin_start(18)
        .margin_end(18)
        .build();
    for w in [hero.upcast_ref::<gtk::Widget>(), battery.upcast_ref(), noise.upcast_ref(), equalizer.upcast_ref(), controls_section.upcast_ref()] {
        content.append(w);
    }
    let clamp = adw::Clamp::builder().maximum_size(560).child(&content).build();
    let main_page = gtk::ScrolledWindow::builder().hscrollbar_policy(gtk::PolicyType::Never).child(&clamp).build();
    // Developer aid for screenshots: NADA_SCROLL=bottom shows the end of the page.
    if std::env::var("NADA_SCROLL").as_deref() == Ok("bottom") {
        let adj = main_page.vadjustment();
        glib::timeout_add_seconds_local_once(1, move || adj.set_value(adj.upper()));
    }

    // ---- Connecting page ----
    let spinner = gtk::Spinner::builder().spinning(true).width_request(40).height_request(40).build();
    let connecting_label = label("Connecting to your buds…", &["section-title"]);
    connecting_label.set_xalign(0.5);
    let connecting = gtk::Box::builder().orientation(gtk::Orientation::Vertical).spacing(18).valign(gtk::Align::Center).margin_bottom(36).build();
    connecting.append(&spinner);
    connecting.append(&connecting_label);

    let problem = ProblemView::new();

    let no_anim = std::env::var_os("NADA_SCREENSHOT").is_some();
    let stack = gtk::Stack::builder()
        .transition_type(if no_anim { gtk::StackTransitionType::None } else { gtk::StackTransitionType::Crossfade })
        .build();
    stack.add_named(&connecting, Some("connecting"));
    stack.add_named(&problem.root, Some("problem"));
    stack.add_named(&main_page, Some("main"));

    let view = adw::ToolbarView::new();
    view.add_top_bar(&header);
    view.set_content(Some(&stack));
    let toasts = adw::ToastOverlay::new();
    toasts.set_child(Some(&view));

    let window = adw::ApplicationWindow::builder()
        .application(app)
        .title("Nada")
        .default_width(460)
        .default_height(std::env::var("NADA_WINDOW_HEIGHT").ok().and_then(|h| h.parse().ok()).unwrap_or(860))
        .content(&toasts)
        .build();

    let ui = Rc::new(Ui {
        commands,
        updating: Cell::new(false),
        stack,
        toasts,
        refresh: refresh.clone(),
        about_button: about_button.clone(),
        about: RefCell::new(About::default()),
        about_view: RefCell::new(None),
        connecting_label,
        device_name,
        device_status,
        left,
        case,
        right,
        case_memory: Cell::new(case_memory::load()),
        anc_tiles,
        strengths,
        strength_revealer,
        eq_chips,
        eq_block,
        eq_name,
        eq_info,
        eq_desc,
        curve,
        curve_revealer,
        band_values,
        band_scales,
        eq_send: RefCell::new(None),
        last_edit: Cell::new(None),
        problem,
        gestures: RefCell::new(Vec::new()),
        controls_view: RefCell::new(None),
        control_subs,
        control_rows,
        rejected: RefCell::new(Vec::new()),
        gates: vec![
            (Feature::Anc, anc_body.clone().upcast(), noise_note),
            (Feature::Eq, eq_body.clone().upcast(), eq_note),
            (Feature::Gestures, controls_list.clone().upcast(), controls_note),
        ],
        custom_tile: custom_tile.clone(),
        untested,
        untested_label,
        anc_now: Cell::new(None),
        eq_now: Cell::new(None),
        verify_gen: Cell::new(0),
    });
    ui.show_battery(&[]);
    ui.show_eq_hero(EqPreset::DIRAC_OPTEO);

    connect_signals(&ui, &refresh, &disconnect, &window);
    connect_bands(&ui, &reset);
    for (dev, b) in control_buttons {
        let weak = Rc::downgrade(&ui);
        let win = window.downgrade();
        b.connect_clicked(move |_| {
            let (Some(ui), Some(win)) = (weak.upgrade(), win.upgrade()) else { return };
            open_controls(&ui, &win, dev);
        });
    }
    (window, ui)
}

/// A section whose body is turned off when the buds don't support it.
fn gated_section(title: &str, body: &impl IsA<gtk::Widget>) -> (gtk::Box, gtk::Label) {
    let note = label(NOT_AVAILABLE, &["tile-sub"]);
    note.set_visible(false);
    let b = section(&section_title(title), body);
    b.insert_child_after(&note, Some(&b.first_child().expect("title")));
    (b, note)
}

fn section(title: &gtk::Label, body: &impl IsA<gtk::Widget>) -> gtk::Box {
    let b = gtk::Box::builder().orientation(gtk::Orientation::Vertical).spacing(12).build();
    b.append(title);
    b.append(body);
    b
}

/// Wire UI -> buds. Closures hold weak references so the Ui can be dropped.
fn connect_signals(ui: &Rc<Ui>, refresh: &gtk::Button, disconnect: &gtk::Button, window: &adw::ApplicationWindow) {
    let weak = Rc::downgrade(ui);
    refresh.connect_clicked(move |_| {
        if let Some(ui) = weak.upgrade() {
            ui.send(Command::Refresh);
        }
    });
    let weak = Rc::downgrade(ui);
    let win = window.downgrade();
    disconnect.connect_clicked(move |_| {
        let (Some(ui), Some(win)) = (weak.upgrade(), win.upgrade()) else { return };
        confirm_disconnect(&ui, &win);
    });
    let weak = Rc::downgrade(ui);
    let win = window.downgrade();
    ui.about_button.connect_clicked(move |_| {
        let (Some(ui), Some(win)) = (weak.upgrade(), win.upgrade()) else { return };
        open_about(&ui, &win);
    });

    for (i, tile) in ui.anc_tiles.iter().enumerate() {
        let weak = Rc::downgrade(ui);
        tile.connect_toggled(move |b| {
            let Some(ui) = weak.upgrade() else { return };
            if !b.is_active() || ui.updating.get() {
                return;
            }
            ui.strength_revealer.set_reveal_child(i == 0);
            let mode = match i {
                0 => ui.selected_strength(),
                1 => AncMode::Adaptive,
                2 => AncMode::Transparency,
                _ => AncMode::Off,
            };
            ui.set_anc_checked(mode);
        });
    }
    for (b, (mode, _, _)) in ui.strengths.iter().zip(STRENGTHS) {
        let weak = Rc::downgrade(ui);
        b.connect_toggled(move |b| {
            let Some(ui) = weak.upgrade() else { return };
            if b.is_active() && !ui.updating.get() {
                ui.set_anc_checked(mode);
            }
        });
    }
    for (preset, c) in &ui.eq_chips {
        let weak = Rc::downgrade(ui);
        let preset = *preset;
        c.connect_toggled(move |c| {
            let Some(ui) = weak.upgrade() else { return };
            if c.is_active() && !ui.updating.get() {
                ui.show_eq_hero(preset);
                ui.set_eq_checked(preset);
            }
        });
    }

    let weak = Rc::downgrade(ui);
    ui.problem.primary.button.connect_clicked(move |_| {
        if let Some(ui) = weak.upgrade() {
            ui.run_action(ui.problem.primary_action.get(), &ui.problem.primary);
        }
    });
    let weak = Rc::downgrade(ui);
    ui.problem.secondary.button.connect_clicked(move |_| {
        if let Some(ui) = weak.upgrade() {
            ui.run_action(ui.problem.secondary_action.get(), &ui.problem.secondary);
        }
    });
}

/// Disconnecting stops the audio too, so ask first.
pub fn confirm_disconnect(ui: &Rc<Ui>, window: &adw::ApplicationWindow) {
    let name = ui.device_name.label();
    let dialog = adw::AlertDialog::new(
        Some(&format!("Disconnect {name}?")),
        Some("Sound will stop playing through them. They stay paired, and you can reconnect from Nada at any time."),
    );
    dialog.add_responses(&[("cancel", "Cancel"), ("disconnect", "Disconnect")]);
    dialog.set_response_appearance("disconnect", adw::ResponseAppearance::Destructive);
    dialog.set_default_response(Some("cancel"));
    dialog.set_close_response("cancel");
    let weak = Rc::downgrade(ui);
    dialog.connect_response(None, move |_, response| {
        if response == "disconnect" {
            if let Some(ui) = weak.upgrade() {
                ui.send(Command::Disconnect);
            }
        }
    });
    dialog.present(Some(window));
}

fn connect_bands(ui: &Rc<Ui>, reset: &gtk::Button) {
    for s in &ui.band_scales {
        let weak = Rc::downgrade(ui);
        s.connect_value_changed(move |_| {
            let Some(ui) = weak.upgrade() else { return };
            if !ui.updating.get() {
                ui.edit_bands();
            }
        });
    }
    let weak = Rc::downgrade(ui);
    reset.connect_clicked(move |_| {
        let Some(ui) = weak.upgrade() else { return };
        if ui.gains() == [0.0; 3] {
            return;
        }
        ui.quietly(|| ui.band_scales.iter().for_each(|s| s.set_value(0.0)));
        ui.edit_bands();
    });
}

pub fn open_controls(ui: &Rc<Ui>, window: &adw::ApplicationWindow, dev: u8) {
    let weak = Rc::downgrade(ui);
    let view = Rc::new(ControlsView::new(&ui.gestures.borrow(), move |changes: Vec<Control>| {
        let Some(ui) = weak.upgrade() else { return };
        ui.send(Command::SetGestures(changes.clone()));
        let want = changes.clone();
        ui.verify(
            move |ui| want.iter().all(|c| ui.gestures.borrow().contains(c)),
            move |ui| {
                ui.rejected.borrow_mut().extend(changes.iter().copied());
                ui.toasts.add_toast(adw::Toast::new("These buds didn't accept that control"));
                if let Some(v) = ui.controls_view.borrow().as_ref() {
                    v.reject(&changes);
                    v.show(&ui.gestures.borrow());
                }
            },
        );
    }));
    view.reject(&ui.rejected.borrow());
    view.show(&ui.gestures.borrow());
    view.show_device(dev);
    let weak = Rc::downgrade(ui);
    view.dialog.connect_closed(move |_| {
        if let Some(ui) = weak.upgrade() {
            ui.controls_view.replace(None);
        }
    });
    view.dialog.present(Some(window));
    ui.controls_view.replace(Some(view));
}

pub fn open_about(ui: &Rc<Ui>, window: &adw::ApplicationWindow) {
    let view = Rc::new(AboutView::new());
    view.show(&ui.about.borrow());
    let weak = Rc::downgrade(ui);
    view.name.connect_apply(move |row| {
        let Some(ui) = weak.upgrade() else { return };
        let name = row.text().trim().to_string();
        if !name.is_empty() && name != ui.about.borrow().info.name {
            ui.send(Command::Rename(name));
        }
    });
    let weak = Rc::downgrade(ui);
    view.dialog.connect_closed(move |_| {
        if let Some(ui) = weak.upgrade() {
            ui.about_view.replace(None);
        }
    });
    view.dialog.present(Some(window));
    ui.about_view.replace(Some(view));
    ui.send(Command::Refresh); // fresh device list
}

/// Developer aid: NADA_SCREENSHOT=out.png renders the window to a PNG after
/// NADA_SCREENSHOT_DELAY seconds (Wayland doesn't let other tools capture it).
pub fn maybe_screenshot(window: &adw::ApplicationWindow) {
    let Ok(path) = std::env::var("NADA_SCREENSHOT") else { return };
    let delay = std::env::var("NADA_SCREENSHOT_DELAY").ok().and_then(|s| s.parse().ok()).unwrap_or(4);
    let window = window.clone();
    glib::timeout_add_seconds_local_once(delay, move || {
        let (w, h) = (window.width() as f64, window.height() as f64);
        let paintable = gtk::WidgetPaintable::new(Some(&window));
        let snapshot = gtk::Snapshot::new();
        paintable.snapshot(&snapshot, w, h);
        let (Some(node), Some(renderer)) = (snapshot.to_node(), window.renderer()) else {
            eprintln!("screenshot: nothing to render");
            return;
        };
        match renderer.render_texture(&node, None).save_to_png(&path) {
            Ok(()) => eprintln!("screenshot saved to {path}"),
            Err(e) => eprintln!("screenshot failed: {e}"),
        }
    });
}
