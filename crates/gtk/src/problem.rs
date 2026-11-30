//! The page shown when the buds can't be used: what happened, and the one
//! action most likely to fix it.

use crate::widgets::{icon, label, PillButton};
use adw::prelude::*;
use nada_client::session::Problem;
use std::cell::Cell;

/// What a button on the problem page does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    /// Ask BlueZ to connect the buds, then open the control channel.
    Reconnect,
    TryAgain,
    TurnOnBluetooth,
    OpenBluetoothSettings,
}

impl Action {
    fn label(self) -> &'static str {
        match self {
            Action::Reconnect => "Reconnect",
            Action::TryAgain => "Try Again",
            Action::TurnOnBluetooth => "Turn On Bluetooth",
            Action::OpenBluetoothSettings => "Bluetooth Settings",
        }
    }
}

struct Wording {
    icon: &'static str,
    warn: bool,
    title: String,
    body: String,
    /// Plain-language result of the last attempt, highlighted.
    note: Option<String>,
    /// Technical detail, monospace and selectable.
    detail: Option<String>,
    primary: Action,
    secondary: Option<Action>,
}

fn describe(p: &Problem) -> Wording {
    match p {
        Problem::NotConnected { device, detail } => Wording {
            icon: "nada-earbud-symbolic",
            warn: false,
            title: format!("{device} not connected"),
            body: "Take the buds out of the case and keep them close to this computer. \
                   Nada connects on its own when they're back.".into(),
            note: detail.clone(),
            detail: None,
            primary: Action::Reconnect,
            secondary: Some(Action::OpenBluetoothSettings),
        },
        Problem::Disconnected { device } => Wording {
            icon: "nada-disconnect-symbolic",
            warn: false,
            title: "Disconnected".into(),
            body: format!("{device} stay paired with this computer. Reconnect whenever you want to use them."),
            note: None,
            detail: None,
            primary: Action::Reconnect,
            secondary: None,
        },
        Problem::BluetoothOff => Wording {
            icon: "nada-bluetooth-off-symbolic",
            warn: false,
            title: "Bluetooth is off".into(),
            body: "Turn on Bluetooth to use your buds.".into(),
            note: None,
            detail: None,
            primary: Action::TurnOnBluetooth,
            secondary: Some(Action::OpenBluetoothSettings),
        },
        Problem::NotPaired => Wording {
            icon: "nada-bluetooth-symbolic",
            warn: false,
            title: "No buds paired".into(),
            body: "Pair your CMF Buds Pro 2 with this computer in Bluetooth Settings, then come back here.".into(),
            note: None,
            detail: None,
            primary: Action::OpenBluetoothSettings,
            secondary: Some(Action::TryAgain),
        },
        Problem::NoAdapter { detail } => Wording {
            icon: "nada-warning-symbolic",
            warn: true,
            title: "Bluetooth isn't available".into(),
            body: "Nada couldn't find a Bluetooth adapter, or the Bluetooth service isn't running.".into(),
            note: None,
            detail: Some(detail.clone()),
            primary: Action::TryAgain,
            secondary: None,
        },
        Problem::NoResponse { device, detail } => Wording {
            icon: "nada-warning-symbolic",
            warn: true,
            title: format!("{device} didn't respond"),
            body: "They're connected, but didn't answer on their control channel. \
                   If the Nothing X app is open on your phone, close it, then try again.".into(),
            note: None,
            detail: Some(detail.clone()),
            primary: Action::TryAgain,
            secondary: Some(Action::OpenBluetoothSettings),
        },
    }
}

pub struct ProblemView {
    pub root: gtk::Box,
    bubble: gtk::Box,
    image: gtk::Image,
    title: gtk::Label,
    body: gtk::Label,
    note: gtk::Label,
    detail: gtk::Label,
    pub primary: PillButton,
    pub secondary: PillButton,
    pub primary_action: Cell<Action>,
    pub secondary_action: Cell<Action>,
}

impl ProblemView {
    pub fn new() -> Self {
        let image = icon("nada-earbud-symbolic", 48);
        image.set_hexpand(true);
        let bubble = gtk::Box::builder().halign(gtk::Align::Center).build();
        bubble.add_css_class("problem-bubble");
        bubble.append(&image);

        let title = label("", &["problem-title"]);
        title.set_xalign(0.5);
        title.set_wrap(true);
        title.set_justify(gtk::Justification::Center);
        let body = label("", &["subtle"]);
        body.set_xalign(0.5);
        body.set_wrap(true);
        body.set_justify(gtk::Justification::Center);
        body.set_max_width_chars(40);
        let note = label("", &["problem-note"]);
        note.set_xalign(0.5);
        note.set_wrap(true);
        note.set_justify(gtk::Justification::Center);
        note.set_max_width_chars(40);
        let detail = label("", &["problem-detail"]);
        detail.set_focusable(false);
        detail.set_wrap(true);
        detail.set_wrap_mode(gtk::pango::WrapMode::WordChar);
        detail.set_selectable(true);
        detail.set_max_width_chars(44);
        detail.set_halign(gtk::Align::Center);

        let primary = PillButton::new("pill-primary");
        let secondary = PillButton::new("pill-secondary");
        let buttons = gtk::Box::builder().orientation(gtk::Orientation::Vertical).spacing(10).margin_top(10).build();
        buttons.append(&primary.button);
        buttons.append(&secondary.button);

        let root = gtk::Box::builder()
            .orientation(gtk::Orientation::Vertical)
            .spacing(14)
            .valign(gtk::Align::Center)
            .margin_start(28)
            .margin_end(28)
            .margin_bottom(36)
            .build();
        for w in [bubble.upcast_ref::<gtk::Widget>(), title.upcast_ref(), body.upcast_ref(), note.upcast_ref(), detail.upcast_ref(), buttons.upcast_ref()] {
            root.append(w);
        }
        Self {
            root,
            bubble,
            image,
            title,
            body,
            note,
            detail,
            primary,
            secondary,
            primary_action: Cell::new(Action::TryAgain),
            secondary_action: Cell::new(Action::TryAgain),
        }
    }

    pub fn show(&self, p: &Problem) {
        let c = describe(p);
        self.image.set_icon_name(Some(c.icon));
        if c.warn {
            self.bubble.add_css_class("warn");
        } else {
            self.bubble.remove_css_class("warn");
        }
        self.title.set_label(&c.title);
        self.body.set_label(&c.body);
        self.note.set_label(c.note.as_deref().unwrap_or(""));
        self.note.set_visible(c.note.is_some());
        self.detail.set_label(c.detail.as_deref().unwrap_or(""));
        self.detail.set_visible(c.detail.is_some());
        self.primary.set_busy(None);
        self.primary.set_label(c.primary.label());
        self.primary_action.set(c.primary);
        self.secondary.button.set_visible(c.secondary.is_some());
        if let Some(s) = c.secondary {
            self.secondary.set_label(s.label());
            self.secondary_action.set(s);
        }
    }
}
