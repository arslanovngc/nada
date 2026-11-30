//! Touch / Smart dial controls (0xC018 read, 0xF003 write).
//!
//! Table entry: `(device, context, gesture, action)`, 4 bytes each, after a
//! count byte. Decoded from the capture (37 changes made top to bottom in
//! each menu) and checked against the live table; see VERIFIED.md.

use crate::cmd;
use crate::frame::Frame;

pub mod device {
    pub const LEFT: u8 = 0x02;
    pub const RIGHT: u8 = 0x03;
    /// The Smart dial on the case.
    pub const DIAL: u8 = 0x04;
}

pub mod context {
    /// Normal use (music).
    pub const NORMAL: u8 = 0x01;
    /// During a call.
    pub const CALL: u8 = 0x09;
}

pub mod kind {
    pub const SINGLE: u8 = 0x01; // Smart dial only
    pub const DOUBLE: u8 = 0x02;
    pub const TRIPLE: u8 = 0x03;
    pub const HOLD: u8 = 0x07; // buds: shared by left and right
    pub const DOUBLE_HOLD: u8 = 0x09; // buds only
    pub const ROTATE: u8 = 0x0A; // Smart dial only
}

pub mod action {
    pub const NONE: u8 = 0x01;
    pub const PLAY_PAUSE: u8 = 0x02;
    pub const SKIP_BACK: u8 = 0x08;
    pub const SKIP_FORWARD: u8 = 0x09;
    /// Noise control cycling through all three modes.
    pub const NOISE_CONTROL: u8 = 0x0A;
    pub const VOICE_ASSISTANT: u8 = 0x0B;
    pub const LOW_LAG: u8 = 0x11;
    pub const VOLUME_UP: u8 = 0x12;
    pub const VOLUME_DOWN: u8 = 0x13;
    /// Noise control cycling through two modes.
    pub const NOISE_ANC_OFF: u8 = 0x14;
    pub const NOISE_TRANSPARENCY_OFF: u8 = 0x15;
    pub const NOISE_TRANSPARENCY_ANC: u8 = 0x16;
    pub const NOISE_PAIRS: [u8; 3] = [NOISE_ANC_OFF, NOISE_TRANSPARENCY_OFF, NOISE_TRANSPARENCY_ANC];
    pub const VOLUME_CONTROL: u8 = 0x17;
    pub const MUTE_MIC: u8 = 0x19;
    /// During calls: hang up, or decline an incoming call.
    pub const HANG_UP: u8 = 0x1A;
}

/// Modes a noise control action switches between: (transparency, noise
/// cancellation, off). None if `a` isn't a noise control action.
pub fn noise_modes(a: u8) -> Option<[bool; 3]> {
    Some(match a {
        action::NOISE_CONTROL => [true, true, true],
        action::NOISE_ANC_OFF => [false, true, true],
        action::NOISE_TRANSPARENCY_OFF => [true, false, true],
        action::NOISE_TRANSPARENCY_ANC => [true, true, false],
        _ => return None,
    })
}

/// The action for a set of modes; at least two are needed.
pub fn noise_action(modes: [bool; 3]) -> Option<u8> {
    [action::NOISE_CONTROL, action::NOISE_ANC_OFF, action::NOISE_TRANSPARENCY_OFF, action::NOISE_TRANSPARENCY_ANC]
        .into_iter()
        .find(|&a| noise_modes(a) == Some(modes))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Slot {
    pub device: u8,
    pub context: u8,
    pub gesture: u8,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Control {
    pub slot: Slot,
    pub action: u8,
}

pub fn get_gestures(op_id: u8) -> Frame {
    Frame::request(cmd::GET_GESTURES, op_id, vec![])
}

/// Change some entries; the others stay as they are.
pub fn set_gestures(op_id: u8, changes: &[Control]) -> Frame {
    let mut p = vec![changes.len() as u8];
    for c in changes {
        p.extend_from_slice(&[c.slot.device, c.slot.context, c.slot.gesture, c.action]);
    }
    Frame::request(cmd::SET_GESTURE, op_id, p)
}

/// Reply 0x4018 (and the payload of 0xF003).
pub fn parse_gestures(payload: &[u8]) -> Option<Vec<Control>> {
    let count = *payload.first()? as usize;
    let body = payload.get(1..1 + count * 4)?;
    Some(
        body.as_chunks::<4>()
            .0
            .iter()
            .map(|e| Control { slot: Slot { device: e[0], context: e[1], gesture: e[2] }, action: e[3] })
            .collect(),
    )
}

/// What the Nothing X app offers, per control. `options` are (action, label)
/// in the app's order.
#[derive(Debug)]
pub struct Spec {
    pub device: u8,
    pub gesture: u8,
    pub context: u8,
    pub name: &'static str,
    pub options: &'static [(u8, &'static str)],
    /// Set for both buds at once (tap & hold).
    pub both_buds: bool,
}

use action::*;

const BUD_DOUBLE: &[(u8, &str)] =
    &[(PLAY_PAUSE, "Play / Pause"), (SKIP_BACK, "Skip back"), (SKIP_FORWARD, "Skip forward"), (VOICE_ASSISTANT, "Voice assistant"), (NONE, "No extra action")];
const BUD_TRIPLE: &[(u8, &str)] =
    &[(SKIP_BACK, "Skip back"), (SKIP_FORWARD, "Skip forward"), (VOICE_ASSISTANT, "Voice assistant"), (NONE, "No extra action")];
const BUD_HOLD: &[(u8, &str)] = &[(NOISE_CONTROL, "Noise control"), (VOICE_ASSISTANT, "Voice assistant"), (NONE, "No action")];
const BUD_DOUBLE_HOLD: &[(u8, &str)] =
    &[(VOLUME_UP, "Volume up"), (VOLUME_DOWN, "Volume down"), (VOICE_ASSISTANT, "Voice assistant"), (NONE, "No action")];
const DIAL_PRESS: &[(u8, &str)] = &[
    (PLAY_PAUSE, "Play / Pause"),
    (SKIP_FORWARD, "Skip forward"),
    (SKIP_BACK, "Skip back"),
    (VOICE_ASSISTANT, "Voice assistant"),
    (LOW_LAG, "Low lag mode on/off"),
    (NONE, "No action"),
];
const DIAL_HOLD: &[(u8, &str)] =
    &[(NOISE_CONTROL, "Noise control"), (VOICE_ASSISTANT, "Voice assistant"), (LOW_LAG, "Low lag mode on/off"), (NONE, "No action")];
const DIAL_ROTATE: &[(u8, &str)] = &[(VOLUME_CONTROL, "Volume control"), (NONE, "No action")];
const DIAL_DOUBLE_CALL: &[(u8, &str)] = &[(MUTE_MIC, "Mute / unmute mic"), (NONE, "No action")];
const DIAL_TRIPLE_CALL: &[(u8, &str)] = &[(HANG_UP, "Hang up calls / Decline incoming calls"), (NONE, "No action")];

const fn bud(device: u8, gesture: u8, name: &'static str, options: &'static [(u8, &'static str)], both_buds: bool) -> Spec {
    Spec { device, gesture, context: context::NORMAL, name, options, both_buds }
}
const fn dial(gesture: u8, context: u8, name: &'static str, options: &'static [(u8, &'static str)]) -> Spec {
    Spec { device: device::DIAL, gesture, context, name, options, both_buds: false }
}

/// Controls in the app's order. Fixed actions (answer / hang up calls,
/// lock the dial) aren't listed: they can't be changed.
pub const SPECS: &[Spec] = &[
    bud(device::LEFT, kind::DOUBLE, "Double tap", BUD_DOUBLE, false),
    bud(device::LEFT, kind::TRIPLE, "Triple tap", BUD_TRIPLE, false),
    bud(device::LEFT, kind::HOLD, "Tap & hold", BUD_HOLD, true),
    bud(device::LEFT, kind::DOUBLE_HOLD, "Double tap & hold", BUD_DOUBLE_HOLD, false),
    bud(device::RIGHT, kind::DOUBLE, "Double tap", BUD_DOUBLE, false),
    bud(device::RIGHT, kind::TRIPLE, "Triple tap", BUD_TRIPLE, false),
    bud(device::RIGHT, kind::HOLD, "Tap & hold", BUD_HOLD, true),
    bud(device::RIGHT, kind::DOUBLE_HOLD, "Double tap & hold", BUD_DOUBLE_HOLD, false),
    dial(kind::SINGLE, context::NORMAL, "Single press", DIAL_PRESS),
    dial(kind::DOUBLE, context::NORMAL, "Double press", DIAL_PRESS),
    dial(kind::DOUBLE, context::CALL, "Double press during calls", DIAL_DOUBLE_CALL),
    dial(kind::TRIPLE, context::NORMAL, "Triple press", DIAL_PRESS),
    dial(kind::TRIPLE, context::CALL, "Triple press during calls", DIAL_TRIPLE_CALL),
    dial(kind::HOLD, context::NORMAL, "Press and hold", DIAL_HOLD),
    dial(kind::ROTATE, context::NORMAL, "Rotate", DIAL_ROTATE),
];

impl Spec {
    pub fn slot(&self) -> Slot {
        Slot { device: self.device, context: self.context, gesture: self.gesture }
    }

    /// The entries to write for choosing `action` here.
    pub fn changes(&self, action: u8) -> Vec<Control> {
        if self.both_buds {
            [device::LEFT, device::RIGHT]
                .map(|d| Control { slot: Slot { device: d, ..self.slot() }, action })
                .to_vec()
        } else {
            vec![Control { slot: self.slot(), action }]
        }
    }
}

/// Label for an action code, wherever it appears.
pub fn action_name(a: u8) -> Option<&'static str> {
    Some(match a {
        NONE => "No action",
        PLAY_PAUSE => "Play / Pause",
        SKIP_BACK => "Skip back",
        SKIP_FORWARD => "Skip forward",
        NOISE_CONTROL => "Noise control",
        NOISE_ANC_OFF => "Noise control: noise cancellation, off",
        NOISE_TRANSPARENCY_OFF => "Noise control: transparency, off",
        NOISE_TRANSPARENCY_ANC => "Noise control: transparency, noise cancellation",
        VOICE_ASSISTANT => "Voice assistant",
        LOW_LAG => "Low lag mode on/off",
        VOLUME_UP => "Volume up",
        VOLUME_DOWN => "Volume down",
        VOLUME_CONTROL => "Volume control",
        MUTE_MIC => "Mute / unmute mic",
        HANG_UP => "Hang up / decline calls",
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::frame::parse_hex;

    const LIVE: &str = "0f 02 01 02 02 02 01 03 08 02 01 07 0a 02 01 09 13 03 01 02 02 03 01 03 09 03 01 07 0a 03 01 09 12 \
                        04 01 01 01 04 01 02 02 04 09 02 19 04 01 03 01 04 09 03 01 04 01 07 0a 04 01 0a 17";

    #[test]
    fn parses_live_table_after_reset_to_defaults() {
        let t = parse_gestures(&parse_hex(LIVE).unwrap()).unwrap();
        assert_eq!(t.len(), 15);
        let get = |device, context, gesture| t.iter().find(|c| c.slot == Slot { device, context, gesture }).unwrap().action;
        assert_eq!(get(device::LEFT, context::NORMAL, kind::TRIPLE), action::SKIP_BACK);
        assert_eq!(get(device::RIGHT, context::NORMAL, kind::TRIPLE), action::SKIP_FORWARD);
        assert_eq!(get(device::LEFT, context::NORMAL, kind::DOUBLE_HOLD), action::VOLUME_DOWN);
        assert_eq!(get(device::RIGHT, context::NORMAL, kind::DOUBLE_HOLD), action::VOLUME_UP);
        assert_eq!(get(device::DIAL, context::CALL, kind::DOUBLE), action::MUTE_MIC);
        assert_eq!(get(device::DIAL, context::NORMAL, kind::ROTATE), action::VOLUME_CONTROL);
        // Every spec has an entry, and every current value is a known option.
        for s in SPECS {
            let a = get(s.device, s.context, s.gesture);
            assert!(s.options.iter().any(|(o, _)| *o == a), "{} has {a:#x}", s.name);
        }
    }

    #[test]
    fn labelled_round_noise_pairs_and_hang_up() {
        // Set in Nothing X: buds tap & hold = transparency + ANC, dial press
        // and hold = transparency + off, dial triple press in calls = hang up.
        let live = "0f 02 01 02 02 02 01 03 08 02 01 07 16 02 01 09 13 03 01 02 02 03 01 03 09 03 01 07 16 03 01 09 12 \
                    04 01 01 01 04 01 02 02 04 09 02 19 04 01 03 01 04 09 03 1a 04 01 07 15 04 01 0a 17";
        let t = parse_gestures(&parse_hex(live).unwrap()).unwrap();
        let get = |device, context, gesture| t.iter().find(|c| c.slot == Slot { device, context, gesture }).unwrap().action;
        assert_eq!(noise_modes(get(device::LEFT, context::NORMAL, kind::HOLD)), Some([true, true, false]));
        assert_eq!(noise_modes(get(device::DIAL, context::NORMAL, kind::HOLD)), Some([true, false, true]));
        assert_eq!(get(device::DIAL, context::CALL, kind::TRIPLE), action::HANG_UP);
        for a in [0x0a, 0x14, 0x15, 0x16] {
            assert_eq!(noise_action(noise_modes(a).unwrap()), Some(a));
        }
        assert_eq!(noise_action([true, false, false]), None);
    }

    #[test]
    fn builds_captured_writes() {
        // First change in the capture: left double tap -> skip back.
        let f = set_gestures(0x32, &SPECS[0].changes(action::SKIP_BACK));
        assert_eq!(f.encode().unwrap(), parse_hex("55 60 01 03 f0 05 00 32 01 02 01 02 08 16 fa").unwrap());
        // Tap & hold writes both buds.
        let hold = SPECS.iter().find(|s| s.both_buds).unwrap();
        assert_eq!(set_gestures(0, &hold.changes(0x15)).payload, parse_hex("02 02 01 07 15 03 01 07 15").unwrap());
        assert_eq!(get_gestures(0x35).encode().unwrap(), parse_hex("55 60 01 18 c0 00 00 35 38 ca").unwrap());
    }
}
