//! Command ids, payload builders and response parsers.
//!
//! Source of truth: HCI capture of Nothing X 3.10.3 talking to CMF Buds Pro 2
//! (B172, firmware 1.0.1.74), 2026-11-30. Status of each item: VERIFIED.md.

use crate::frame::Frame;

/// RFCOMM service UUID of the vendor control channel. VERIFIED (SDP record,
/// RFCOMM channel 15 on B172).
pub const SERVICE_UUID: &str = "aeac4a03-dff5-498f-843a-34487cf133eb";
/// RFCOMM channel seen in the B172 SDP record. Prefer looking it up.
pub const DEFAULT_CHANNEL: u8 = 15;

pub mod cmd {
    // Requests (host -> buds). The reply uses the same id with 0x8000 cleared.
    pub const GET_BATTERY: u16 = 0xC007;
    pub const GET_ANC: u16 = 0xC01E;
    pub const SET_ANC: u16 = 0xF00F;
    pub const GET_GESTURES: u16 = 0xC018;
    pub const SET_GESTURE: u16 = 0xF003;
    pub const GET_FIRMWARE: u16 = 0xC042;
    /// Dual connection: devices the buds know. Request payload `00`.
    pub const GET_DEVICES: u16 = 0xC028;
    /// Reply payload is one byte, the active EQ preset (tentative).
    pub const GET_EQ: u16 = 0xC050;
    pub const SET_EQ: u16 = 0xF01D;
    pub const GET_CUSTOM_EQ: u16 = 0xC044;
    pub const SET_CUSTOM_EQ: u16 = 0xF041;
    /// Payload: unix time u32 LE. Sent by the app on connect.
    pub const SET_TIME: u16 = 0xF00A;

    // Notifications (buds -> host, unsolicited, op id 0).
    pub const NOTIFY_BATTERY: u16 = 0xE001;
    pub const NOTIFY_ANC: u16 = 0xE003;
}

/// Reply id for a request id.
pub fn reply_id(request: u16) -> u16 {
    request & 0x7FFF
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AncMode {
    High,
    Mid,
    Low,
    Adaptive,
    Transparency,
    Off,
}

impl AncMode {
    pub fn to_byte(self) -> u8 {
        match self {
            AncMode::High => 0x01,
            AncMode::Mid => 0x02,
            AncMode::Low => 0x03,
            AncMode::Adaptive => 0x04,
            AncMode::Off => 0x05,
            AncMode::Transparency => 0x07,
        }
    }

    pub fn from_byte(b: u8) -> Option<Self> {
        Some(match b {
            0x01 => AncMode::High,
            0x02 => AncMode::Mid,
            0x03 => AncMode::Low,
            0x04 => AncMode::Adaptive,
            0x05 => AncMode::Off,
            0x07 => AncMode::Transparency,
            _ => return None,
        })
    }
}

/// EQ preset id as sent on the wire.
///
/// Names from the capture: the buds started on Dirac Opteo (GET_EQ replied
/// 00), then the app sent 3, 1, 5, 2, 4, 6 for Pop, Rock, Classical,
/// Electronic, Enhance Vocals, Custom.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EqPreset(pub u8);

impl EqPreset {
    pub const DIRAC_OPTEO: Self = Self(0);
    pub const ROCK: Self = Self(1);
    pub const ELECTRONIC: Self = Self(2);
    pub const POP: Self = Self(3);
    pub const ENHANCE_VOCALS: Self = Self(4);
    pub const CLASSICAL: Self = Self(5);
    pub const CUSTOM: Self = Self(6);

    /// (CLI name, display name, preset), in the app's list order.
    pub const ALL: [(&'static str, &'static str, Self); 7] = [
        ("dirac", "Dirac Opteo", Self::DIRAC_OPTEO),
        ("pop", "Pop", Self::POP),
        ("rock", "Rock", Self::ROCK),
        ("classical", "Classical", Self::CLASSICAL),
        ("electronic", "Electronic", Self::ELECTRONIC),
        ("vocals", "Enhance Vocals", Self::ENHANCE_VOCALS),
        ("custom", "Custom", Self::CUSTOM),
    ];

    /// Accepts a CLI name ("rock"), a display name ("Enhance Vocals") or a
    /// raw number ("5").
    pub fn from_name(s: &str) -> Option<Self> {
        let norm: String = s.chars().filter(|c| c.is_alphanumeric()).collect::<String>().to_lowercase();
        if let Ok(n) = norm.parse::<u8>() {
            return Some(Self(n));
        }
        Self::ALL.iter().find_map(|(cli, display, p)| {
            let d: String = display.chars().filter(|c| c.is_alphanumeric()).collect::<String>().to_lowercase();
            (norm == *cli || norm == d).then_some(*p)
        })
    }

    pub fn display_name(self) -> Option<&'static str> {
        Self::ALL.iter().find(|(_, _, p)| *p == self).map(|(_, d, _)| *d)
    }
}

/// GET_EQ reply: one byte, the active preset (tentative).
pub fn parse_eq(payload: &[u8]) -> Option<EqPreset> {
    payload.first().map(|&b| EqPreset(b))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BatterySlot {
    Left,
    Right,
    Case,
    Unknown(u8),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BatteryLevel {
    pub slot: BatterySlot,
    pub percent: u8,
    pub charging: bool,
}

/// One band of the 3-band custom EQ.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct EqBand {
    pub index: u8,
    pub gain_db: f32,
    pub freq_hz: f32,
    pub q: f32,
}

pub fn get_battery(op_id: u8) -> Frame {
    Frame::request(cmd::GET_BATTERY, op_id, vec![])
}

pub fn get_anc(op_id: u8) -> Frame {
    // The app sends payload 03 here.
    Frame::request(cmd::GET_ANC, op_id, vec![0x03])
}

pub fn set_anc(op_id: u8, mode: AncMode) -> Frame {
    Frame::request(cmd::SET_ANC, op_id, vec![0x01, mode.to_byte(), 0x00])
}

pub fn get_eq(op_id: u8) -> Frame {
    Frame::request(cmd::GET_EQ, op_id, vec![])
}

pub fn set_eq(op_id: u8, preset: EqPreset) -> Frame {
    Frame::request(cmd::SET_EQ, op_id, vec![preset.0, 0x00])
}

pub fn get_devices(op_id: u8) -> Frame {
    Frame::request(cmd::GET_DEVICES, op_id, vec![0x00])
}

/// A device the buds are paired with (dual connection list).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PairedDevice {
    /// Bluetooth address, most significant byte first ("8C:68:...").
    pub address: [u8; 6],
    pub name: String,
    pub connected: bool,
    /// Raw flags byte: 0x01 paired, 0x10 connected (seen: 0x11, 0x01).
    pub flags: u8,
}

impl PairedDevice {
    pub fn address_string(&self) -> String {
        self.address.iter().map(|b| format!("{b:02X}")).collect::<Vec<_>>().join(":")
    }
}

/// Reply 0x4028: `01 00, count, (flags, address LE[6], name_len, name)*`.
pub fn parse_devices(payload: &[u8]) -> Option<Vec<PairedDevice>> {
    let count = *payload.get(2)? as usize;
    let mut rest = payload.get(3..)?;
    let mut out = Vec::with_capacity(count);
    for _ in 0..count {
        let flags = *rest.first()?;
        let mut address: [u8; 6] = rest.get(1..7)?.try_into().ok()?;
        address.reverse();
        let len = *rest.get(7)? as usize;
        let name = String::from_utf8_lossy(rest.get(8..8 + len)?).into_owned();
        out.push(PairedDevice { address, name, connected: flags & 0x10 != 0, flags });
        rest = &rest[8 + len..];
    }
    Some(out)
}

pub fn get_custom_eq(op_id: u8) -> Frame {
    Frame::request(cmd::GET_CUSTOM_EQ, op_id, vec![])
}

pub fn get_firmware(op_id: u8) -> Frame {
    Frame::request(cmd::GET_FIRMWARE, op_id, vec![])
}

/// Payload: `count, (slot, level)*`; L=2, R=3, case=4. Bit 7 of level is
/// assumed to mean charging (not yet seen in a capture).
pub fn parse_battery(payload: &[u8]) -> Option<Vec<BatteryLevel>> {
    let (&count, rest) = payload.split_first()?;
    let count = count as usize;
    if rest.len() < count * 2 {
        return None;
    }
    Some(
        rest.as_chunks::<2>().0.iter()
            .take(count)
            .map(|p| BatteryLevel {
                slot: match p[0] {
                    0x02 => BatterySlot::Left,
                    0x03 => BatterySlot::Right,
                    0x04 => BatterySlot::Case,
                    other => BatterySlot::Unknown(other),
                },
                percent: p[1] & 0x7F,
                charging: p[1] & 0x80 != 0,
            })
            .collect(),
    )
}

/// ANC state. Seen forms:
/// - notification 0xE003: `01 <mode> 00`
/// - reply 0x401E:        `02 04 00 01 <mode> 00`
///
/// Both carry the mode right after an `01` marker; we take the last `01 xx`
/// pair whose `xx` is a valid mode. Tentative until more replies are seen.
pub fn parse_anc(payload: &[u8]) -> Option<AncMode> {
    payload
        .windows(2)
        .rev()
        .find(|w| w[0] == 0x01 && AncMode::from_byte(w[1]).is_some())
        .and_then(|w| AncMode::from_byte(w[1]))
}

/// Custom EQ (0xF041 / reply 0x4044), 53 bytes:
/// `03, pregain f32, 3 × (index u8, gain f32, freq f32, q f32), 9 × 00`.
/// The app sets pregain = -max(0, gains) to avoid clipping.
/// The 3 custom EQ bands as (index, centre Hz, Q), in bass, mid, treble order.
pub const CUSTOM_EQ_BANDS: [(u8, f32, f32); 3] = [(0, 140.0, 0.8), (1, 980.0, 0.66), (2, 3500.0, 1.0)];
/// Gain range the Nothing X app offers per band, in whole dB.
pub const CUSTOM_EQ_RANGE: (f32, f32) = (-6.0, 6.0);

/// Set the custom EQ. `gains` are bass, mid, treble in dB (clamped to
/// ±6). Byte-for-byte what the app sends: bands in the order mid, treble,
/// bass; pregain = -max(0, gains) (so -0.0 when nothing is boosted).
pub fn set_custom_eq(op_id: u8, gains: [f32; 3]) -> Frame {
    let gains = gains.map(|g| g.clamp(CUSTOM_EQ_RANGE.0, CUSTOM_EQ_RANGE.1));
    let boost = gains.iter().fold(0.0f32, |m, &g| m.max(g));
    let mut p = vec![0x03];
    p.extend_from_slice(&(-boost).to_le_bytes());
    for i in [1, 2, 0] {
        let (index, freq, q) = CUSTOM_EQ_BANDS[i];
        p.push(index);
        p.extend_from_slice(&gains[i].to_le_bytes());
        p.extend_from_slice(&freq.to_le_bytes());
        p.extend_from_slice(&q.to_le_bytes());
    }
    p.extend_from_slice(&[0; 9]);
    Frame::request(cmd::SET_CUSTOM_EQ, op_id, p)
}

pub fn parse_custom_eq(payload: &[u8]) -> Option<(f32, Vec<EqBand>)> {
    let f = |o: usize| -> Option<f32> { Some(f32::from_le_bytes(payload.get(o..o + 4)?.try_into().ok()?)) };
    let count = *payload.first()? as usize;
    let pregain = f(1)?;
    let mut bands = Vec::with_capacity(count);
    for i in 0..count {
        let o = 5 + i * 13;
        bands.push(EqBand { index: *payload.get(o)?, gain_db: f(o + 1)?, freq_hz: f(o + 5)?, q: f(o + 9)? });
    }
    Some((pregain, bands))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::frame::{parse_hex, CrcKind};

    fn raw(s: &str) -> Vec<u8> {
        parse_hex(s).unwrap()
    }

    #[test]
    fn anc_roundtrip() {
        for m in [AncMode::High, AncMode::Mid, AncMode::Low, AncMode::Adaptive, AncMode::Transparency, AncMode::Off] {
            assert_eq!(AncMode::from_byte(m.to_byte()), Some(m));
        }
    }

    #[test]
    fn battery_charging_bit() {
        let b = parse_battery(&[0x01, 0x04, 0xE4]).unwrap();
        assert_eq!(b[0], BatteryLevel { slot: BatterySlot::Case, percent: 100, charging: true });
    }

    #[test]
    fn battery_truncated() {
        assert!(parse_battery(&[0x03, 0x02, 0x50]).is_none());
    }

    // ---- Captured from CMF Buds Pro 2 (B172), fw 1.0.1.74, 2026-11-30 ----

    #[test]
    fn capture_get_battery_request() {
        assert_eq!(get_battery(0x0f).encode().unwrap(), raw("55 60 01 07 c0 00 00 0f 2d 1b"));
    }

    #[test]
    fn capture_battery_reply() {
        let b = parse_battery(&raw("02 02 64 03 5f")).unwrap();
        assert_eq!(b, vec![
            BatteryLevel { slot: BatterySlot::Left, percent: 100, charging: false },
            BatteryLevel { slot: BatterySlot::Right, percent: 95, charging: false },
        ]);
    }

    #[test]
    fn capture_get_anc_request() {
        assert_eq!(get_anc(0x10).encode().unwrap(), raw("55 60 01 1e c0 01 00 10 03 90 d9"));
    }

    #[test]
    fn capture_set_anc_requests() {
        // In capture order: Adaptive, High, Mid (op ids 0x1c..0x1e).
        assert_eq!(set_anc(0x1c, AncMode::Adaptive).encode().unwrap(), raw("55 60 01 0f f0 03 00 1c 01 04 00 fc eb"));
        assert_eq!(set_anc(0x1d, AncMode::High).encode().unwrap(), raw("55 60 01 0f f0 03 00 1d 01 01 00 fe 47"));
        assert_eq!(set_anc(0x1e, AncMode::Mid).encode().unwrap(), raw("55 60 01 0f f0 03 00 1e 01 02 00 fe f3"));
    }

    #[test]
    fn capture_anc_state() {
        assert_eq!(parse_anc(&raw("02 04 00 01 05 00")), Some(AncMode::Off));
        assert_eq!(parse_anc(&raw("01 07 00")), Some(AncMode::Transparency));
        assert_eq!(parse_anc(&raw("01 04 00")), Some(AncMode::Adaptive));
    }

    #[test]
    fn capture_set_eq_request() {
        // First preset tapped in the capture: Pop.
        assert_eq!(set_eq(0x0a, EqPreset::POP).encode().unwrap(), raw("55 60 01 1d f0 02 00 0a 03 00 8a 5b"));
    }

    #[test]
    fn eq_names() {
        assert_eq!(EqPreset::from_name("rock"), Some(EqPreset::ROCK));
        assert_eq!(EqPreset::from_name("Enhance Vocals"), Some(EqPreset::ENHANCE_VOCALS));
        assert_eq!(EqPreset::from_name("dirac-opteo"), Some(EqPreset::DIRAC_OPTEO));
        assert_eq!(EqPreset::from_name("5"), Some(EqPreset::CLASSICAL));
        assert_eq!(EqPreset::from_name("jazz"), None);
        assert_eq!(EqPreset(6).display_name(), Some("Custom"));
        assert_eq!(parse_eq(&[0x00]).and_then(|p| p.display_name()), Some("Dirac Opteo"));
    }

    #[test]
    fn capture_get_eq_request() {
        assert_eq!(get_eq(0x13).encode().unwrap(), raw("55 60 01 50 c0 00 00 13 59 1e"));
    }

    #[test]
    fn capture_custom_eq() {
        let req = raw(
            "55 60 01 41 f0 35 00 10 03 00 00 80 bf 01 00 00 00 00 00 00 75 44 c3 f5 28 3f 02 00 00 80 3f \
             00 c0 5a 45 00 00 80 3f 00 00 00 00 00 00 00 0c 43 cd cc 4c 3f 00 00 00 00 00 00 00 00 00 fc 0d",
        );
        let (f, kind, _) = Frame::decode(&req).unwrap();
        assert_eq!((f.command, kind), (cmd::SET_CUSTOM_EQ, CrcKind::Full));
        let (pregain, bands) = parse_custom_eq(&f.payload).unwrap();
        assert_eq!(pregain, -1.0);
        let summary: Vec<_> = bands.iter().map(|b| (b.index, b.gain_db, b.freq_hz)).collect();
        assert_eq!(summary, vec![(1, 0.0, 980.0), (2, 1.0, 3500.0), (0, 0.0, 140.0)]);
        // And we build exactly the same bytes.
        assert_eq!(set_custom_eq(0x10, [0.0, 0.0, 1.0]).encode().unwrap(), req);
    }

    #[test]
    fn set_custom_eq_matches_every_captured_write() {
        // (bass, mid, treble) of the 8 captured writes; pregain checked by
        // round-tripping through the parser, including -0.0.
        for gains in [[0., 0., 1.], [0., 0., 0.], [3., 0., 0.], [-3., 0., 0.], [-3., 0., 3.], [-3., 0., -3.], [-3., 3., -3.], [-3., -3., -3.]] {
            let f = set_custom_eq(1, gains);
            assert_eq!(f.payload.len(), 53);
            let (pre, bands) = parse_custom_eq(&f.payload).unwrap();
            let boost = gains.iter().fold(0.0f32, |m, &g| m.max(g));
            assert_eq!(pre.to_bits(), (-boost).to_bits());
            let by_index = |i| bands.iter().find(|b| b.index == i).unwrap().gain_db;
            assert_eq!([by_index(0), by_index(1), by_index(2)], gains);
        }
        // Bass -3, mid -3, treble -3 (last capture write): payload bytes.
        let p = set_custom_eq(1, [-3.0, -3.0, -3.0]).payload;
        assert_eq!(&p[..5], &raw("03 00 00 00 80")[..]);
        assert_eq!(parse_custom_eq(&set_custom_eq(1, [9.0, -9.0, 0.0]).payload).unwrap().0, -6.0);
    }

    #[test]
    fn capture_device_list() {
        // Live reply (addresses and names replaced) with this PC connected and the phone paired but off.
        let p = raw("01 00 02 11 02 00 00 8b 68 8c 09 4d 79 20 6c 61 70 74 6f 70 \
                     01 03 00 00 44 e0 30 05 50 68 6f 6e 65");
        let d = parse_devices(&p).unwrap();
        assert_eq!(d.len(), 2);
        assert_eq!((d[0].address_string().as_str(), d[0].name.as_str(), d[0].connected), ("8C:68:8B:00:00:02", "My laptop", true));
        assert_eq!((d[1].address_string().as_str(), d[1].name.as_str(), d[1].connected), ("30:E0:44:00:00:03", "Phone", false));
        // Same list from the phone capture: the phone connected, this PC not.
        let p = raw("01 00 02 11 03 00 00 44 e0 30 05 50 68 6f 6e 65 01 02 00 00 8b 68 8c 0a 52 54 4b 5f 42 54 5f 35 2e 30");
        let d = parse_devices(&p).unwrap();
        assert_eq!((d[0].name.as_str(), d[0].connected, d[1].name.as_str(), d[1].connected), ("Phone", true, "RTK_BT_5.0", false));
        assert!(parse_devices(&raw("01 00 02 11 69")).is_none());
    }

    #[test]
    fn reply_ids() {
        assert_eq!(reply_id(cmd::GET_BATTERY), 0x4007);
        assert_eq!(reply_id(cmd::SET_ANC), 0x700F);
    }
}
