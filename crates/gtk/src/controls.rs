//! Controls (gestures): one page per device, each control as a radio list
//! in the Nothing X order.

use crate::widgets::icon;
use adw::prelude::*;
use nada_protocol::gesture::{self, action, device, Control, Spec, SPECS};
use std::cell::Cell;
use std::rc::Rc;

pub const DEVICES: [(u8, &str, &str); 3] = [
    (device::LEFT, "Left", "nada-earbud-symbolic"),
    (device::DIAL, "Smart dial", "nada-dial-symbolic"),
    (device::RIGHT, "Right", "nada-earbud-symbolic"),
];

/// Actions that can't be changed, shown under the control.
fn fixed_note(s: &Spec) -> Option<&'static str> {
    use gesture::kind::*;
    match (s.device, s.gesture, s.context) {
        (_, DOUBLE, gesture::context::NORMAL) => Some("Always answers calls."),
        (device::DIAL, TRIPLE, _) => None,
        (_, TRIPLE, _) => Some("Always hangs up or declines calls."),
        (_, HOLD, _) if s.both_buds => Some("Same on both buds."),
        _ => None,
    }
}

struct Group {
    spec: &'static Spec,
    radios: Vec<(u8, gtk::CheckButton)>,
    /// Transparency / noise cancellation / off, under "Noise control".
    modes: Option<Modes>,
    /// Shown when the buds hold a value Nada can't set itself.
    note: adw::ActionRow,
}

#[derive(Clone)]
struct Modes {
    rows: Rc<[adw::ActionRow; 3]>,
    checks: Rc<[gtk::CheckButton; 3]>,
}

impl Modes {
    fn new() -> Self {
        let mk = |name: &str| {
            let check = gtk::CheckButton::builder().valign(gtk::Align::Center).active(true).build();
            let row = adw::ActionRow::builder().title(name).activatable_widget(&check).visible(false).build();
            row.add_suffix(&check);
            row.add_css_class("sub-option");
            (row, check)
        };
        let [(r0, c0), (r1, c1), (r2, c2)] = ["Transparency", "Noise cancellation", "Off"].map(mk);
        Self { rows: Rc::new([r0, r1, r2]), checks: Rc::new([c0, c1, c2]) }
    }

    fn selected(&self) -> [bool; 3] {
        [0, 1, 2].map(|i| self.checks[i].is_active())
    }

    fn reveal(&self, on: bool) {
        self.rows.iter().for_each(|r| r.set_visible(on));
    }
}

pub struct ControlsView {
    pub dialog: adw::PreferencesDialog,
    groups: Vec<Group>,
    updating: Rc<Cell<bool>>,
}

impl ControlsView {
    /// Only controls the buds report in `table` are shown (models differ).
    pub fn new(table: &[Control], on_change: impl Fn(Vec<Control>) + 'static) -> Self {
        let on_change = Rc::new(on_change);
        let updating = Rc::new(Cell::new(false));
        let dialog = adw::PreferencesDialog::builder().title("Controls").content_width(440).search_enabled(false).build();
        let mut groups = Vec::new();
        for (dev, title, icon_name) in DEVICES {
            if !has_device(dev, table) {
                continue;
            }
            let page = adw::PreferencesPage::builder().title(title).icon_name(icon_name).name(dev.to_string()).build();
            if dev == device::DIAL {
                let g = adw::PreferencesGroup::builder()
                    .description("Double press and hold always locks or unlocks the dial.")
                    .build();
                page.add(&g);
            }
            for spec in SPECS.iter().filter(|s| s.device == dev && table.iter().any(|c| c.slot == s.slot())) {
                // Titles are markup ("Tap & hold" needs escaping).
                let g = adw::PreferencesGroup::builder().title(gtk::glib::markup_escape_text(spec.name)).build();
                if let Some(d) = fixed_note(spec) {
                    g.set_description(Some(d));
                }
                let mut radios: Vec<(u8, gtk::CheckButton)> = Vec::new();
                let mut modes = None;
                for &(a, label) in spec.options {
                    let radio = gtk::CheckButton::builder().valign(gtk::Align::Center).build();
                    if let Some((_, first)) = radios.first() {
                        radio.set_group(Some(first));
                    }
                    let row = adw::ActionRow::builder().title(gtk::glib::markup_escape_text(label)).activatable_widget(&radio).build();
                    row.add_suffix(&radio);
                    g.add(&row);
                    let m = (a == action::NOISE_CONTROL).then(Modes::new);
                    if let Some(m) = &m {
                        for r in m.rows.iter() {
                            g.add(r);
                        }
                        // Like the app: at least two modes stay ticked.
                        for (i, c) in m.checks.iter().enumerate() {
                            let (m2, on_change, updating) = (m.clone(), on_change.clone(), updating.clone());
                            c.connect_toggled(move |c| {
                                if updating.get() {
                                    return;
                                }
                                match gesture::noise_action(m2.selected()) {
                                    Some(a) => on_change(spec.changes(a)),
                                    None => {
                                        updating.set(true);
                                        c.set_active(true);
                                        updating.set(false);
                                        m2.rows[i].error_bell();
                                    }
                                }
                            });
                        }
                    }
                    let (on_change, updating, m2) = (on_change.clone(), updating.clone(), m.clone());
                    radio.connect_toggled(move |r| {
                        if let Some(m) = &m2 {
                            m.reveal(r.is_active());
                        }
                        if r.is_active() && !updating.get() {
                            let a = match &m2 {
                                Some(m) => gesture::noise_action(m.selected()).unwrap_or(action::NOISE_CONTROL),
                                None => a,
                            };
                            on_change(spec.changes(a));
                        }
                    });
                    if m.is_some() {
                        modes = m;
                    }
                    radios.push((a, radio));
                }
                let note = adw::ActionRow::builder().visible(false).build();
                note.add_prefix(&icon("nada-info-symbolic", 16));
                note.add_css_class("dim-label");
                g.add(&note);
                page.add(&g);
                groups.push(Group { spec, radios, modes, note });
            }
            dialog.add(&page);
        }
        Self { dialog, groups, updating }
    }

    /// Turn off choices the buds didn't take.
    pub fn reject(&self, changes: &[Control]) {
        for c in changes {
            for g in self.groups.iter().filter(|g| g.spec.slot() == c.slot) {
                for (a, r) in &g.radios {
                    if *a == c.action || (gesture::noise_modes(c.action).is_some() && *a == action::NOISE_CONTROL) {
                        r.set_sensitive(false);
                        r.set_tooltip_text(Some("Not available on these buds"));
                    }
                }
            }
        }
    }

    pub fn show_device(&self, dev: u8) {
        self.dialog.set_visible_page_name(&dev.to_string());
    }

    pub fn show(&self, table: &[Control]) {
        self.updating.set(true);
        for g in &self.groups {
            let current = table.iter().find(|c| c.slot == g.spec.slot()).map(|c| c.action);
            let mut matched = false;
            for (a, r) in &g.radios {
                // Two-mode noise control counts as "Noise control".
                let on = current == Some(*a)
                    || (*a == action::NOISE_CONTROL && current.is_some_and(|c| action::NOISE_PAIRS.contains(&c)));
                if on {
                    r.set_active(true);
                    matched = true;
                }
            }
            if !matched {
                for (_, r) in &g.radios {
                    r.set_active(false);
                }
            }
            if let Some(m) = &g.modes {
                let sel = current.and_then(gesture::noise_modes);
                if let Some(sel) = sel {
                    for (c, on) in m.checks.iter().zip(sel) {
                        c.set_active(on);
                    }
                }
                m.reveal(sel.is_some());
            }
            let text = match current {
                Some(c) if !matched => Some(format!("Set to something Nada doesn't know yet (code {c:#04x}).")),
                None => Some("Not reported by the buds.".to_string()),
                _ => None,
            };
            g.note.set_visible(text.is_some());
            g.note.set_title(&gtk::glib::markup_escape_text(text.as_deref().unwrap_or("")));
        }
        self.updating.set(false);
    }
}

/// Does the buds' table have controls for this device (e.g. a Smart dial)?
pub fn has_device(dev: u8, table: &[Control]) -> bool {
    table.iter().any(|c| c.slot.device == dev)
}

/// One-line summary for a device tile, e.g. "Double tap: Play / Pause".
pub fn summary(dev: u8, table: &[Control]) -> String {
    let first = SPECS.iter().find(|s| s.device == dev).expect("every device has controls");
    match table.iter().find(|c| c.slot == first.slot()) {
        Some(c) => format!("{}: {}", first.name, gesture::action_name(c.action).unwrap_or("Other")),
        None => "–".into(),
    }
}
