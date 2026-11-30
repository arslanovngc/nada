//! "About these buds": name (renamable), model, address, firmware, and the
//! devices the buds are paired with (dual connection).

use crate::widgets::icon;
use adw::prelude::*;
use nada_client::session::DeviceInfo;
use nada_protocol::PairedDevice;

/// What the page shows; kept by the window and pushed in as it changes.
#[derive(Debug, Clone, Default)]
pub struct About {
    pub info: DeviceInfo,
    pub firmware: Option<String>,
    pub devices: Option<Vec<PairedDevice>>,
}

pub struct AboutView {
    pub dialog: adw::PreferencesDialog,
    pub name: adw::EntryRow,
    model: adw::ActionRow,
    address: adw::ActionRow,
    firmware: adw::ActionRow,
    devices: adw::PreferencesGroup,
    device_rows: std::cell::RefCell<Vec<adw::ActionRow>>,
}

fn prop_row(icon_name: &str, title: &str) -> adw::ActionRow {
    // Values come from the buds and BlueZ: show them as plain text, not markup.
    let r = adw::ActionRow::builder().title(title).subtitle("–").subtitle_selectable(true).use_markup(false).build();
    r.add_css_class("property");
    r.add_prefix(&icon(icon_name, 16));
    r
}

impl AboutView {
    pub fn new() -> Self {
        let name = adw::EntryRow::builder().title("Name").show_apply_button(true).build();
        name.add_prefix(&icon("nada-earbud-symbolic", 16));
        let model = prop_row("nada-case-symbolic", "Model");
        let address = prop_row("nada-bluetooth-symbolic", "Bluetooth address");
        let device = adw::PreferencesGroup::builder()
            .description("The name is only changed on this computer.")
            .build();
        device.add(&name);
        device.add(&model);
        device.add(&address);

        let devices = adw::PreferencesGroup::builder()
            .title("Connections")
            .description("Devices these buds are paired with. They can be connected to two at once.")
            .build();

        let firmware = prop_row("nada-settings-symbolic", "Firmware version");
        let updates = adw::ActionRow::builder()
            .title("Updates")
            .subtitle("Nada can't check for or install firmware updates. Use the Nothing X app on your phone for those.")
            .build();
        updates.add_prefix(&icon("nada-info-symbolic", 16));
        let fw = adw::PreferencesGroup::builder().title("Firmware").build();
        fw.add(&firmware);
        fw.add(&updates);

        let page = adw::PreferencesPage::new();
        page.add(&device);
        page.add(&devices);
        page.add(&fw);
        let dialog = adw::PreferencesDialog::builder().title("About These Buds").content_width(440).build();
        dialog.add(&page);
        Self { dialog, name, model, address, firmware, devices, device_rows: Default::default() }
    }

    pub fn show(&self, a: &About) {
        if !self.name.has_focus() && self.name.text() != a.info.name {
            self.name.set_text(&a.info.name);
        }
        let model = match a.info.model.as_str() {
            "" => "–".to_string(),
            m if m.to_lowercase().contains("cmf buds pro 2") => format!("{m} (B172)"),
            m => m.to_string(),
        };
        self.model.set_subtitle(&model);
        self.address.set_subtitle(&a.info.address);
        self.firmware.set_subtitle(a.firmware.as_deref().unwrap_or("–"));

        for r in self.device_rows.borrow_mut().drain(..) {
            self.devices.remove(&r);
        }
        let mut rows = self.device_rows.borrow_mut();
        match &a.devices {
            None => {
                let r = adw::ActionRow::builder().title("Reading…").build();
                self.devices.add(&r);
                rows.push(r);
            }
            Some(list) => {
                for d in list {
                    let addr = d.address_string();
                    let this = addr.eq_ignore_ascii_case(&a.info.adapter);
                    let state = if d.connected { "Connected" } else { "Not connected" };
                    let sub = if this { format!("This computer · {state}") } else { state.to_string() };
                    let r = adw::ActionRow::builder().title(&d.name).subtitle(&sub).use_markup(false).build();
                    r.set_tooltip_text(Some(&addr));
                    let (block, _) = crate::widgets::icon_block(if this { "nada-laptop-symbolic" } else { "nada-phone-symbolic" }, 18);
                    if d.connected {
                        block.add_css_class("accent");
                    }
                    r.add_prefix(&block);
                    self.devices.add(&r);
                    rows.push(r);
                }
            }
        }
    }
}
