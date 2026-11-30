//! Small building blocks shared by the pages.

use adw::prelude::*;

pub fn icon(name: &str, size: i32) -> gtk::Image {
    let i = gtk::Image::from_icon_name(name);
    i.set_pixel_size(size);
    i
}

pub fn label(text: &str, classes: &[&str]) -> gtk::Label {
    let l = gtk::Label::builder().label(text).xalign(0.0).build();
    for c in classes {
        l.add_css_class(c);
    }
    l
}

pub fn section_title(text: &str) -> gtk::Label {
    label(text, &["section-title"])
}

/// A square, rounded block with a centered icon (like album art).
pub fn icon_block(icon_name: &str, icon_size: i32) -> (gtk::Box, gtk::Image) {
    let img = icon(icon_name, icon_size);
    img.set_hexpand(true);
    img.set_vexpand(true);
    // Explicitly not expanding: otherwise the image's expand flag spreads to
    // the block and it stretches into a wide bar instead of a square.
    let b = gtk::Box::builder().valign(gtk::Align::Center).halign(gtk::Align::Start).hexpand(false).vexpand(false).build();
    b.add_css_class("icon-block");
    b.append(&img);
    (b, img)
}

/// A wide tile: icon block on the left, title and subtitle on the right.
pub fn mode_tile(icon_name: &str, title: &str, sub: &str) -> gtk::ToggleButton {
    let (block, _) = icon_block(icon_name, 22);
    let t = label(title, &["tile-title"]);
    let s = label(sub, &["tile-sub"]);
    s.set_wrap(true);
    s.set_wrap_mode(gtk::pango::WrapMode::WordChar);
    s.set_lines(2);
    s.set_ellipsize(gtk::pango::EllipsizeMode::End);
    let text = gtk::Box::builder().orientation(gtk::Orientation::Vertical).spacing(2).valign(gtk::Align::Center).build();
    text.append(&t);
    text.append(&s);
    let row = gtk::Box::builder().spacing(12).build();
    row.append(&block);
    row.append(&text);
    let b = gtk::ToggleButton::builder().child(&row).hexpand(true).build();
    b.add_css_class("tile");
    b
}

/// A compact tile: small icon block and a title, no subtitle.
pub fn compact_tile(icon_name: &str, title: &str) -> gtk::ToggleButton {
    let (block, _) = icon_block(icon_name, 18);
    let t = label(title, &["tile-title"]);
    t.set_ellipsize(gtk::pango::EllipsizeMode::End);
    let row = gtk::Box::builder().spacing(12).build();
    row.append(&block);
    row.append(&t);
    let b = gtk::ToggleButton::builder().child(&row).hexpand(true).build();
    b.add_css_class("tile");
    b.add_css_class("compact");
    b
}

/// A pill toggle with an optional icon.
pub fn chip(icon_name: Option<&str>, text: &str) -> gtk::ToggleButton {
    let row = gtk::Box::builder().spacing(6).halign(gtk::Align::Center).build();
    if let Some(n) = icon_name {
        row.append(&icon(n, 16));
    }
    row.append(&gtk::Label::new(Some(text)));
    let b = gtk::ToggleButton::builder().child(&row).halign(gtk::Align::Start).build();
    b.add_css_class("chip");
    b
}

pub fn group_toggles(buttons: &[gtk::ToggleButton]) {
    for b in &buttons[1..] {
        b.set_group(Some(&buttons[0]));
    }
}

/// A pill button whose label can switch to a spinner + "busy" text.
pub struct PillButton {
    pub button: gtk::Button,
    label: gtk::Label,
    spinner: gtk::Spinner,
}

impl PillButton {
    pub fn new(class: &str) -> Self {
        let spinner = gtk::Spinner::builder().visible(false).build();
        let label = gtk::Label::new(None);
        let row = gtk::Box::builder().spacing(8).halign(gtk::Align::Center).build();
        row.append(&spinner);
        row.append(&label);
        let button = gtk::Button::builder().child(&row).halign(gtk::Align::Center).build();
        button.add_css_class(class);
        Self { button, label, spinner }
    }

    pub fn set_label(&self, text: &str) {
        self.label.set_label(text);
    }

    pub fn set_busy(&self, busy: Option<&str>) {
        self.spinner.set_visible(busy.is_some());
        self.spinner.set_spinning(busy.is_some());
        self.button.set_sensitive(busy.is_none());
        if let Some(t) = busy {
            self.label.set_label(t);
        }
    }
}

/// "just now", "5 min ago", "3 h ago", "2 days ago".
pub fn ago(secs: u64) -> String {
    match secs {
        0..=59 => "just now".into(),
        60..=3599 => format!("{} min ago", secs / 60),
        3600..=86_399 => format!("{} h ago", secs / 3600),
        _ => match secs / 86_400 {
            1 => "yesterday".into(),
            d => format!("{d} days ago"),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::ago;

    #[test]
    fn ago_text() {
        assert_eq!(ago(5), "just now");
        assert_eq!(ago(300), "5 min ago");
        assert_eq!(ago(7200), "2 h ago");
        assert_eq!(ago(90_000), "yesterday");
        assert_eq!(ago(3 * 86_400), "3 days ago");
    }
}
