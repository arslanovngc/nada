//! Long-lived connection for a GUI: finds the buds, explains why it can't
//! reach them, reconnects, reads the initial state, follows notifications
//! and applies commands.

use crate::{Link, Target};
use async_channel::{Receiver, Sender};
use bluer::Device;
use nada_protocol::gesture::{self, Control};
use nada_protocol::{self as proto, cmd, AncMode, BatteryLevel, EqBand, EqPreset, Frame, PairedDevice};
use std::time::{Duration, Instant};

#[derive(Debug, Clone)]
pub enum Command {
    /// Re-read battery, ANC and EQ.
    Refresh,
    SetAnc(AncMode),
    SetEq(EqPreset),
    /// Custom EQ gains in dB: bass, mid, treble (-6..=6). Also selects the
    /// Custom preset, like the phone app.
    SetCustomEq([f32; 3]),
    /// Change controls (only the entries given).
    SetGestures(Vec<Control>),
    /// User asked to (re)connect now: also asks BlueZ to connect the buds
    /// if they aren't connected to this computer.
    Connect,
    /// Power on the Bluetooth adapter, then connect.
    TurnOnBluetooth,
    /// Disconnect the buds from this computer (they stay paired) and wait
    /// for `Connect`.
    Disconnect,
    /// Set this computer's name for the buds (the BlueZ alias; local only).
    Rename(String),
}

/// Why the buds can't be used right now.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Problem {
    /// No adapter, or the Bluetooth service isn't running.
    NoAdapter { detail: String },
    BluetoothOff,
    /// No paired device matches.
    NotPaired,
    /// Paired, but not connected to this computer (in the case, out of
    /// range, or connected to another device). `detail` is set when an
    /// explicit connect attempt failed.
    NotConnected { device: String, detail: Option<String> },
    /// Connected over Bluetooth, but the control channel didn't work.
    NoResponse { device: String, detail: String },
    /// The user disconnected them; Nada waits for `Connect`.
    Disconnected { device: String },
}

/// Facts about the connected buds, for the About page.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DeviceInfo {
    /// The name shown in the app (BlueZ alias, can be renamed).
    pub name: String,
    /// The name the buds advertise, e.g. "CMF Buds Pro 2".
    pub model: String,
    pub address: String,
    /// This computer's Bluetooth address, to spot it in the device list.
    pub adapter: String,
}

/// Something the buds may or may not support (models differ).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Feature {
    Anc,
    Eq,
    CustomEq,
    Gestures,
    Devices,
    Firmware,
}

impl Feature {
    pub const ALL: [Feature; 6] = [Feature::Anc, Feature::Eq, Feature::CustomEq, Feature::Gestures, Feature::Devices, Feature::Firmware];

    /// The feature an event shows the buds support.
    pub fn of(ev: &Event) -> Option<Feature> {
        Some(match ev {
            Event::Anc(_) => Feature::Anc,
            Event::Eq(_) => Feature::Eq,
            Event::CustomEq(_) => Feature::CustomEq,
            Event::Gestures(_) => Feature::Gestures,
            Event::Devices(_) => Feature::Devices,
            Event::Firmware(_) => Feature::Firmware,
            _ => return None,
        })
    }
}

/// How long to wait for the first answer before calling a feature
/// unsupported.
const PROBE_TIME: Duration = Duration::from_secs(5);

#[derive(Debug, Clone)]
pub enum Event {
    /// An attempt the user should see (first start, or after Connect).
    Connecting { device: Option<String> },
    Connected(DeviceInfo),
    Unavailable(Problem),
    Battery(Vec<BatteryLevel>),
    Anc(AncMode),
    Eq(EqPreset),
    /// The 3 custom EQ bands, sorted by frequency (bass, mid, treble).
    CustomEq(Vec<EqBand>),
    Firmware(String),
    /// The whole controls table.
    Gestures(Vec<Control>),
    /// Devices the buds are paired with (dual connection).
    Devices(Vec<PairedDevice>),
    /// The buds didn't answer the read for this feature: hide or disable it.
    Unsupported(Feature),
    /// The display name changed (after `Rename`).
    Renamed(String),
    /// A command failed; the connection may still be fine.
    Error(String),
}

const BATTERY_POLL: Duration = Duration::from_secs(60);
const BT_CONNECT_TIMEOUT: Duration = Duration::from_secs(20);
const RFCOMM_TIMEOUT: Duration = Duration::from_secs(20);

/// Run until the command channel closes (the GUI went away).
pub async fn run(target: Target, commands: Receiver<Command>, events: Sender<Event>) {
    let emit = |e: Event| {
        let _ = events.try_send(e);
    };
    let mut device: Option<String> = None;
    let mut user = true; // the first attempt is shown and may connect the buds
    let mut last_problem: Option<Problem> = None;
    let mut lost_at: Option<Instant> = None;
    // After a user Disconnect: don't call it "not connected", and don't
    // connect until asked (unless the buds come back by themselves).
    let mut parked = false;

    loop {
        if user {
            emit(Event::Connecting { device: device.clone() });
        }
        let problem = match attempt(&target, user).await {
            Ok((link, dev, info)) => {
                device = Some(info.name.clone());
                last_problem = None;
                parked = false;
                emit(Event::Connected(info));
                match serve(link, &dev, &commands, &emit).await {
                    Ended::Closed => return, // GUI closed
                    Ended::Disconnect => {
                        let name = device.clone().unwrap_or_default();
                        if let Err(e) = dev.disconnect().await {
                            emit(Event::Error(format!("Couldn't disconnect: {e}")));
                        }
                        parked = true;
                        user = false;
                        // Shown right away; the loop below keeps it.
                        let p = Problem::Disconnected { device: name };
                        emit(Event::Unavailable(p.clone()));
                        last_problem = Some(p);
                        tokio::time::sleep(Duration::from_secs(2)).await;
                        continue;
                    }
                    Ended::Lost => {}
                }
                // Link dropped (often: buds went into the case). Give BlueZ a
                // moment to notice before deciding what happened.
                lost_at = Some(Instant::now());
                user = false;
                tokio::time::sleep(Duration::from_millis(1500)).await;
                continue;
            }
            Err(Problem::NotConnected { device, detail: None }) if parked => Problem::Disconnected { device },
            Err(p) => p,
        };

        // Right after a drop the Bluetooth link may still look connected
        // while the buds shut down; don't show an error for that.
        let settling = lost_at.is_some_and(|t| t.elapsed() < Duration::from_secs(8));
        if matches!(problem, Problem::NoResponse { .. }) && settling && !user {
            tokio::time::sleep(Duration::from_secs(2)).await;
            continue;
        }

        if user || last_problem.as_ref() != Some(&problem) {
            emit(Event::Unavailable(problem.clone()));
        }
        user = false;

        // Wait for the situation to change, or for the user to act.
        let poll = match problem {
            Problem::NotConnected { .. } => Duration::from_secs(2), // cheap: no paging
            Problem::NoResponse { .. } => Duration::from_secs(20),
            _ => Duration::from_secs(3),
        };
        last_problem = Some(problem);
        loop {
            tokio::select! {
                _ = tokio::time::sleep(poll) => break,
                c = commands.recv() => match c {
                    Err(_) => return,
                    Ok(Command::Connect) => { user = true; parked = false; break }
                    Ok(Command::TurnOnBluetooth) => {
                        if let Err(e) = power_on().await {
                            emit(Event::Error(format!("Couldn't turn on Bluetooth: {e}")));
                        }
                        user = true;
                        parked = false;
                        break;
                    }
                    Ok(_) => {} // nothing to apply while disconnected
                },
            }
        }
    }
}

async fn power_on() -> bluer::Result<()> {
    let session = bluer::Session::new().await?;
    session.default_adapter().await?.set_powered(true).await
}

/// Find and connect. With `user`, also ask BlueZ to connect the buds.
async fn attempt(target: &Target, user: bool) -> Result<(Link, Device, DeviceInfo), Problem> {
    let no_adapter = |e: bluer::Error| Problem::NoAdapter { detail: e.to_string() };
    let session = bluer::Session::new().await.map_err(no_adapter)?;
    let adapter = session.default_adapter().await.map_err(no_adapter)?;
    if !adapter.is_powered().await.unwrap_or(false) {
        return Err(Problem::BluetoothOff);
    }
    let found = crate::find(&adapter, target).await.ok_or(Problem::NotPaired)?;
    let adapter_addr = adapter.address().await.map(|a| a.to_string()).unwrap_or_default();
    let info = DeviceInfo { name: found.alias.clone(), model: found.name.clone(), address: found.addr.to_string(), adapter: adapter_addr };
    let name = info.name.clone();

    if !found.connected {
        if !user {
            return Err(Problem::NotConnected { device: name, detail: None });
        }
        let detail = match tokio::time::timeout(BT_CONNECT_TIMEOUT, found.device.connect()).await {
            Ok(Ok(())) => None,
            Ok(Err(e)) => Some(explain_connect_error(&e)),
            Err(_) => Some("The buds didn't answer within 20 seconds.".into()),
        };
        if let Some(detail) = detail {
            return Err(Problem::NotConnected { device: name, detail: Some(detail) });
        }
    }

    match tokio::time::timeout(RFCOMM_TIMEOUT, crate::open(&session, &found, target.channel)).await {
        Ok(Ok(link)) => Ok((link, found.device, info)),
        Ok(Err(e)) => Err(Problem::NoResponse { device: name, detail: format!("{e:#}") }),
        Err(_) => Err(Problem::NoResponse { device: name, detail: "Opening the control channel timed out.".into() }),
    }
}

fn explain_connect_error(e: &bluer::Error) -> String {
    let msg = e.to_string();
    let m = msg.to_lowercase();
    if m.contains("page-timeout") || m.contains("page timeout") || m.contains("host is down") {
        "Reconnect didn't work: the buds didn't answer.".into()
    } else if m.contains("in progress") || m.contains("busy") {
        "Bluetooth is busy with another connection. Try again in a moment.".into()
    } else if m.contains("profile-unavailable") || m.contains("refused") {
        "The buds refused the connection. They may be connected to another device.".into()
    } else {
        msg
    }
}

enum Ended {
    /// The GUI closed the command channel.
    Closed,
    /// The user asked to disconnect.
    Disconnect,
    /// The link broke.
    Lost,
}

async fn serve(link: Link, dev: &Device, commands: &Receiver<Command>, emit: &impl Fn(Event)) -> Ended {
    match serve_inner(link, dev, commands, emit).await {
        Ok(e) => e,
        Err(_) => Ended::Lost,
    }
}

async fn serve_inner(mut link: Link, dev: &Device, commands: &Receiver<Command>, emit: &impl Fn(Event)) -> anyhow::Result<Ended> {
    for f in [
        proto::get_firmware(0),
        proto::get_battery(0),
        proto::get_anc(0),
        proto::get_eq(0),
        proto::get_custom_eq(0),
        proto::get_devices(0),
        gesture::get_gestures(0),
    ] {
        send(&mut link, f).await?;
    }
    let mut poll = tokio::time::interval(BATTERY_POLL);
    poll.tick().await; // the first tick fires at once
    // Features not seen yet; whatever is left after PROBE_TIME is unsupported.
    let mut missing: Vec<Feature> = Feature::ALL.to_vec();
    let probe = tokio::time::sleep(PROBE_TIME);
    tokio::pin!(probe);
    let mut probed = false;

    loop {
        tokio::select! {
            frame = link.recv() => {
                let f = frame?;
                for ev in interpret(&f) {
                    if let Some(feat) = Feature::of(&ev) {
                        missing.retain(|m| *m != feat);
                    }
                    emit(ev);
                }
                // Read noise control back, so the app shows what the buds
                // actually did (a model may not have every mode).
                if f.command == proto::reply_id(cmd::SET_ANC) {
                    send(&mut link, proto::get_anc(0)).await?;
                }
                // EQ changes have no notification: read the preset back.
                if f.command == proto::reply_id(cmd::SET_EQ) {
                    send(&mut link, proto::get_eq(0)).await?;
                }
                // Like the app: read the table back after every change.
                if f.command == proto::reply_id(cmd::SET_GESTURE) {
                    send(&mut link, gesture::get_gestures(0)).await?;
                }
                if f.command == proto::reply_id(cmd::SET_CUSTOM_EQ) {
                    send(&mut link, proto::get_custom_eq(0)).await?;
                }
            }
            c = commands.recv() => {
                let Ok(c) = c else { return Ok(Ended::Closed) };
                let frames = match c {
                    Command::Refresh => vec![
                        proto::get_battery(0),
                        proto::get_anc(0),
                        proto::get_eq(0),
                        proto::get_custom_eq(0),
                        proto::get_devices(0),
                        gesture::get_gestures(0),
                    ],
                    Command::SetAnc(m) => vec![proto::set_anc(0, m)],
                    Command::SetEq(p) => vec![proto::set_eq(0, p)],
                    Command::SetGestures(c) => vec![gesture::set_gestures(0, &c)],
                    Command::SetCustomEq(g) => vec![proto::set_eq(0, EqPreset::CUSTOM), proto::set_custom_eq(0, g)],
                    Command::Disconnect => return Ok(Ended::Disconnect),
                    Command::Rename(name) => {
                        match dev.set_alias(name.clone()).await {
                            Ok(()) => emit(Event::Renamed(dev.alias().await.unwrap_or(name))),
                            Err(e) => emit(Event::Error(format!("Couldn't rename: {e}"))),
                        }
                        vec![]
                    }
                    Command::Connect | Command::TurnOnBluetooth => vec![],
                };
                for f in frames {
                    send(&mut link, f).await?;
                }
            }
            _ = &mut probe, if !probed => {
                probed = true;
                for feat in missing.drain(..) {
                    emit(Event::Unsupported(feat));
                }
            }
            _ = poll.tick() => send(&mut link, proto::get_battery(0)).await?,
        }
    }
}

async fn send(link: &mut Link, mut f: Frame) -> anyhow::Result<()> {
    f.op_id = link.next_op();
    link.send(&f).await
}

/// Turn a frame from the buds into events. Unknown frames are ignored.
pub fn interpret(f: &Frame) -> Vec<Event> {
    let get = |c: u16| proto::reply_id(c);
    match f.command {
        c if c == get(cmd::GET_BATTERY) || c == cmd::NOTIFY_BATTERY => {
            proto::parse_battery(&f.payload).map(Event::Battery).into_iter().collect()
        }
        c if c == get(cmd::GET_ANC) || c == cmd::NOTIFY_ANC => proto::parse_anc(&f.payload).map(Event::Anc).into_iter().collect(),
        c if c == get(cmd::GET_EQ) => proto::parse_eq(&f.payload).map(Event::Eq).into_iter().collect(),
        c if c == get(cmd::GET_CUSTOM_EQ) => proto::parse_custom_eq(&f.payload)
            .map(|(_, mut bands)| {
                bands.sort_by(|a, b| a.freq_hz.total_cmp(&b.freq_hz));
                Event::CustomEq(bands)
            })
            .into_iter()
            .collect(),
        c if c == get(cmd::GET_GESTURES) => gesture::parse_gestures(&f.payload).map(Event::Gestures).into_iter().collect(),
        c if c == get(cmd::GET_DEVICES) => proto::parse_devices(&f.payload).map(Event::Devices).into_iter().collect(),
        c if c == get(cmd::GET_FIRMWARE) => vec![Event::Firmware(String::from_utf8_lossy(&f.payload).into_owned())],
        _ => vec![],
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use nada_protocol::parse_hex;

    fn frame(s: &str) -> Frame {
        Frame::decode(&parse_hex(s).unwrap()).unwrap().0
    }

    #[test]
    fn interprets_captured_frames() {
        assert!(matches!(interpret(&frame("55 60 01 07 40 05 00 0f 02 02 64 03 64 1c bc"))[..], [Event::Battery(_)]));
        assert!(matches!(interpret(&frame("55 60 01 42 40 08 00 0e 31 2e 30 2e 31 2e 37 34 d8 35"))[..], [Event::Firmware(ref v)] if v == "1.0.1.74"));
        assert!(interpret(&frame("55 60 01 0f 70 00 00 1c ff ff")).is_empty());
    }

    #[test]
    fn interprets_anc_notification() {
        let f = Frame { flags: [0x60, 0x01], command: cmd::NOTIFY_ANC, op_id: 0, payload: vec![0x01, 0x07, 0x00] };
        assert!(matches!(interpret(&f)[..], [Event::Anc(AncMode::Transparency)]));
    }

    #[test]
    fn interprets_custom_eq_reply_sorted_by_frequency() {
        // Payload of the captured 0x4044 reply (bass -3 dB).
        let payload = parse_hex(
            "03 00 00 80 bf 01 00 00 00 00 00 00 75 44 c3 f5 28 3f 02 00 00 80 3f 00 c0 5a 45 00 00 80 3f \
             00 00 00 40 c0 00 00 0c 43 cd cc 4c 3f 00 00 00 00 00 00 00 00 00",
        )
        .unwrap();
        let f = Frame { flags: [0x60, 0x01], command: 0x4044, op_id: 9, payload };
        let [Event::CustomEq(bands)] = &interpret(&f)[..] else { panic!("no CustomEq") };
        let got: Vec<_> = bands.iter().map(|b| (b.freq_hz, b.gain_db)).collect();
        assert_eq!(got, vec![(140.0, -3.0), (980.0, 0.0), (3500.0, 1.0)]);
    }
}
