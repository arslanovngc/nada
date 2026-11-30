//! Nada: GTK4 / libadwaita front end.
//!
//! Bluetooth runs on a tokio runtime in the background (`nada_client::session`);
//! the GTK main loop talks to it over two channels: `Command`s out, `Event`s in.
//!
//! Developer switches:
//! - `NADA_DEBUG=1` logs every event.
//! - `NADA_SCREENSHOT=out.png` saves a picture of the window after a few seconds.
//! - `NADA_PREVIEW=<state>` shows sample data instead of connecting (nothing is
//!   sent to the buds): main, connecting, not-connected, not-connected-failed,
//!   other-model, about, confirm-disconnect, controls, controls-dial, bluetooth-off, not-paired, no-adapter, no-response.

mod about;
mod case_memory;
mod controls;
mod curve;
mod problem;
mod widgets;
mod window;

use adw::prelude::*;
use gtk::{gio, glib};
use nada_client::session::{self, DeviceInfo, Event, Problem};
use nada_client::Target;
use nada_protocol::{AncMode, BatteryLevel, BatterySlot, EqBand, EqPreset, PairedDevice};
use std::sync::OnceLock;

const APP_ID: &str = "io.github.arslanovngc.Nada";

fn runtime() -> &'static tokio::runtime::Runtime {
    static RT: OnceLock<tokio::runtime::Runtime> = OnceLock::new();
    RT.get_or_init(|| {
        tokio::runtime::Builder::new_multi_thread()
            .worker_threads(1)
            .enable_all()
            .build()
            .expect("failed to start the tokio runtime")
    })
}

fn main() -> glib::ExitCode {
    gio::resources_register_include!("nada.gresource").expect("failed to register resources");

    // The resource base path makes libadwaita load style.css and GTK find
    // the bundled icons under .../icons.
    let app = adw::Application::builder()
        .application_id(APP_ID)
        .resource_base_path("/io/github/arslanovngc/Nada")
        .build();
    // Previews and screenshots run beside a real Nada instead of handing
    // over to it.
    if std::env::var_os("NADA_PREVIEW").is_some() || std::env::var_os("NADA_SCREENSHOT").is_some() {
        app.set_flags(gio::ApplicationFlags::NON_UNIQUE);
    }
    app.connect_startup(|_| {
        gtk::Window::set_default_icon_name(APP_ID);
        adw::StyleManager::default().set_color_scheme(adw::ColorScheme::ForceDark);
    });
    app.connect_activate(activate);
    app.run()
}

fn activate(app: &adw::Application) {
    if let Some(w) = app.active_window() {
        w.present();
        return;
    }

    let (cmd_tx, cmd_rx) = async_channel::unbounded();
    let (window, ui) = window::build(app, cmd_tx);

    let preview = std::env::var("NADA_PREVIEW").ok();
    match preview {
        Some(state) => {
            drop(cmd_rx); // nothing is sent anywhere
            for ev in preview_events(&state) {
                ui.handle(ev);
            }
            match state.as_str() {
                "about" => window::open_about(&ui, &window),
                "confirm-disconnect" => window::confirm_disconnect(&ui, &window),
                "controls" => window::open_controls(&ui, &window, nada_protocol::gesture::device::LEFT),
                "controls-dial" => window::open_controls(&ui, &window, nada_protocol::gesture::device::DIAL),
                _ => {}
            }
        }
        None => {
            let (ev_tx, ev_rx) = async_channel::unbounded();
            runtime().spawn(session::run(Target::default(), cmd_rx, ev_tx));
            glib::spawn_future_local(async move {
                while let Ok(ev) = ev_rx.recv().await {
                    ui.handle(ev);
                }
            });
        }
    }

    window.present();
    window::maybe_screenshot(&window);
}

fn preview_events(state: &str) -> Vec<Event> {
    let device = "CMF Buds Pro 2".to_string();
    let not_connected = |detail: Option<&str>| {
        Event::Unavailable(Problem::NotConnected { device: device.clone(), detail: detail.map(str::to_string) })
    };
    match state {
        "connecting" => vec![Event::Connecting { device: Some(device) }],
        "not-connected" => vec![not_connected(None)],
        "not-connected-failed" => vec![not_connected(Some(
            "Reconnect didn't work: the buds didn't answer.",
        ))],
        "bluetooth-off" => vec![Event::Unavailable(Problem::BluetoothOff)],
        // Another model: no custom EQ and no controls.
        "other-model" => vec![
            Event::Connected(DeviceInfo {
                name: "Nothing Ear (a)".into(),
                model: "Nothing Ear (a)".into(),
                address: "2C:BE:EE:00:00:09".into(),
                adapter: "8C:68:8B:00:00:02".into(),
            }),
            Event::Battery(vec![
                BatteryLevel { slot: BatterySlot::Left, percent: 70, charging: false },
                BatteryLevel { slot: BatterySlot::Right, percent: 72, charging: false },
            ]),
            Event::Anc(AncMode::Transparency),
            Event::Eq(EqPreset::POP),
            Event::Unsupported(session::Feature::CustomEq),
            Event::Unsupported(session::Feature::Gestures),
            Event::Unsupported(session::Feature::Firmware),
        ],
        "disconnected" => vec![Event::Unavailable(Problem::Disconnected { device })],
        "not-paired" => vec![Event::Unavailable(Problem::NotPaired)],
        "no-adapter" => vec![Event::Unavailable(Problem::NoAdapter {
            detail: "org.freedesktop.DBus.Error.ServiceUnknown: The name org.bluez was not provided".into(),
        })],
        "no-response" => vec![Event::Unavailable(Problem::NoResponse {
            device,
            detail: "RFCOMM connect to 2C:BE:EE:00:00:01 channel 15 failed: Connection refused (os error 111)".into(),
        })],
        // "main", "main-custom" and anything else: a connected sample.
        _ => {
            let custom = state == "main-custom";
            let lvl = |slot, percent, charging| BatteryLevel { slot, percent, charging };
            vec![
                Event::Connected(DeviceInfo {
                    name: device.clone(),
                    model: device,
                    address: "2C:BE:EE:00:00:01".into(),
                    adapter: "8C:68:8B:00:00:02".into(),
                }),
                Event::Firmware("1.0.1.74".into()),
                Event::Gestures(
                    nada_protocol::gesture::parse_gestures(
                        &nada_protocol::parse_hex(
                            "0f 02 01 02 02 02 01 03 08 02 01 07 16 02 01 09 13 03 01 02 02 03 01 03 09 03 01 07 16 03 01 09 12 \
                             04 01 01 01 04 01 02 02 04 09 02 19 04 01 03 01 04 09 03 1a 04 01 07 15 04 01 0a 17",
                        )
                        .unwrap(),
                    )
                    .unwrap(),
                ),
                Event::Devices(vec![
                    PairedDevice { address: [0x8c, 0x68, 0x8b, 0, 0, 2], name: "My laptop".into(), connected: true, flags: 0x11 },
                    PairedDevice { address: [0x30, 0xe0, 0x44, 0, 0, 3], name: "Phone".into(), connected: false, flags: 0x01 },
                ]),
                Event::Battery(vec![
                    lvl(BatterySlot::Left, 90, false),
                    lvl(BatterySlot::Case, 64, true),
                    lvl(BatterySlot::Right, 85, false),
                ]),
                Event::Anc(AncMode::High),
                Event::CustomEq(vec![
                    EqBand { index: 0, gain_db: 3.0, freq_hz: 140.0, q: 0.8 },
                    EqBand { index: 1, gain_db: -1.0, freq_hz: 980.0, q: 0.66 },
                    EqBand { index: 2, gain_db: 2.0, freq_hz: 3500.0, q: 1.0 },
                ]),
                Event::Eq(if custom { EqPreset::CUSTOM } else { EqPreset::DIRAC_OPTEO }),
            ]
        }
    }
}
