//! Packet framing.
//!
//! Layout, VERIFIED against a CMF Buds Pro 2 (B172) capture, firmware 1.0.1.74:
//!
//! ```text
//! offset  size  field
//! 0       1     sync, always 0x55
//! 1       2     flags: 60 01 normally, 00 01 for bulk frames without CRC
//! 3       2     command id, little-endian
//! 5       2     payload length, little-endian
//! 7       1     operation id / sequence number
//! 8       n     payload
//! 8+n     2     CRC-16/MODBUS, little-endian (only if flags[0] & 0x40)
//! ```
//!
//! The CRC range differs by direction:
//! - phone -> buds: CRC over header + payload (155/155 frames in the capture)
//! - buds -> phone: CRC over the payload only (154/154 frames)
//!
//! Command ids: requests from the host have the top bit set (0xC007 get
//! battery, 0xF00F set ANC); the reply carries the same id with 0x8000
//! cleared (0x4007, 0x700F). Unsolicited notifications use 0xE0xx.

use crate::crc::crc16;
use thiserror::Error;

pub const SYNC: u8 = 0x55;
pub const HEADER_LEN: usize = 8;
pub const CRC_LEN: usize = 2;
/// Flags we send.
pub const HOST_FLAGS: [u8; 2] = [0x60, 0x01];
/// Bit in flags[0] that means "a CRC follows the payload" (inferred: every
/// 0x60 frame has one, every 0x00 frame has none).
pub const FLAG_CRC: u8 = 0x40;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CrcKind {
    /// CRC over header + payload (host -> buds).
    Full,
    /// CRC over payload only (buds -> host).
    Payload,
    /// No CRC present.
    None,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Frame {
    pub flags: [u8; 2],
    pub command: u16,
    pub op_id: u8,
    pub payload: Vec<u8>,
}

#[derive(Debug, Error, PartialEq, Eq)]
pub enum FrameError {
    #[error("frame too short ({0} bytes)")]
    TooShort(usize),
    #[error("bad sync byte 0x{0:02x}")]
    BadSync(u8),
    #[error("length field says {declared} payload bytes, only {available} bytes follow the header")]
    Truncated { declared: usize, available: usize },
    #[error("CRC mismatch: frame has 0x{found:04x}, expected 0x{full:04x} (full) or 0x{payload:04x} (payload)")]
    BadCrc { found: u16, full: u16, payload: u16 },
    #[error("payload too long ({0} bytes, max 65535)")]
    PayloadTooLong(usize),
}

impl Frame {
    pub fn request(command: u16, op_id: u8, payload: Vec<u8>) -> Self {
        Self { flags: HOST_FLAGS, command, op_id, payload }
    }

    pub fn has_crc(&self) -> bool {
        self.flags[0] & FLAG_CRC != 0
    }

    /// Encode as the host sends it: CRC over header + payload.
    pub fn encode(&self) -> Result<Vec<u8>, FrameError> {
        self.encode_with(CrcKind::Full)
    }

    /// Encode with an explicit CRC rule; `Payload` reproduces buds replies.
    pub fn encode_with(&self, kind: CrcKind) -> Result<Vec<u8>, FrameError> {
        let len = self.payload.len();
        if len > u16::MAX as usize {
            return Err(FrameError::PayloadTooLong(len));
        }
        let mut out = Vec::with_capacity(HEADER_LEN + len + CRC_LEN);
        out.push(SYNC);
        out.extend_from_slice(&self.flags);
        out.extend_from_slice(&self.command.to_le_bytes());
        out.extend_from_slice(&(len as u16).to_le_bytes());
        out.push(self.op_id);
        out.extend_from_slice(&self.payload);
        let crc = match kind {
            CrcKind::Full => Some(crc16(&out)),
            CrcKind::Payload => Some(crc16(&self.payload)),
            CrcKind::None => None,
        };
        if let Some(c) = crc {
            out.extend_from_slice(&c.to_le_bytes());
        }
        Ok(out)
    }

    /// Decode one frame from the start of `buf`. Returns the frame, which CRC
    /// rule matched, and the number of bytes consumed.
    pub fn decode(buf: &[u8]) -> Result<(Self, CrcKind, usize), FrameError> {
        if buf.len() < HEADER_LEN {
            return Err(FrameError::TooShort(buf.len()));
        }
        if buf[0] != SYNC {
            return Err(FrameError::BadSync(buf[0]));
        }
        let flags = [buf[1], buf[2]];
        let len = u16::from_le_bytes([buf[5], buf[6]]) as usize;
        let crc_len = if flags[0] & FLAG_CRC != 0 { CRC_LEN } else { 0 };
        let total = HEADER_LEN + len + crc_len;
        if buf.len() < total {
            return Err(FrameError::Truncated { declared: len, available: buf.len() - HEADER_LEN });
        }
        let payload = &buf[HEADER_LEN..HEADER_LEN + len];
        let kind = if crc_len == 0 {
            CrcKind::None
        } else {
            let found = u16::from_le_bytes([buf[HEADER_LEN + len], buf[HEADER_LEN + len + 1]]);
            let full = crc16(&buf[..HEADER_LEN + len]);
            let pay = crc16(payload);
            if found == full {
                CrcKind::Full
            } else if found == pay {
                CrcKind::Payload
            } else {
                return Err(FrameError::BadCrc { found, full, payload: pay });
            }
        };
        Ok((
            Frame {
                flags,
                command: u16::from_le_bytes([buf[3], buf[4]]),
                op_id: buf[7],
                payload: payload.to_vec(),
            },
            kind,
            total,
        ))
    }
}

/// Accumulates bytes from the socket and yields complete frames.
/// Skips garbage before a sync byte and drops frames with a bad CRC.
#[derive(Default)]
pub struct FrameReader {
    buf: Vec<u8>,
}

impl FrameReader {
    pub fn push(&mut self, data: &[u8]) {
        self.buf.extend_from_slice(data);
    }

    pub fn next_frame(&mut self) -> Option<Result<Frame, FrameError>> {
        let start = self.buf.iter().position(|&b| b == SYNC)?;
        self.buf.drain(..start);
        match Frame::decode(&self.buf) {
            Ok((f, _, used)) => {
                self.buf.drain(..used);
                Some(Ok(f))
            }
            Err(FrameError::TooShort(_)) | Err(FrameError::Truncated { .. }) => None,
            Err(e) => {
                // Drop this sync byte and resync on the next one.
                self.buf.drain(..1);
                Some(Err(e))
            }
        }
    }
}

pub fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect::<Vec<_>>().join(" ")
}

pub fn parse_hex(s: &str) -> Result<Vec<u8>, String> {
    let clean: String = s.chars().filter(|c| c.is_ascii_hexdigit()).collect();
    if !clean.len().is_multiple_of(2) {
        return Err("odd number of hex digits".into());
    }
    (0..clean.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&clean[i..i + 2], 16).map_err(|e| e.to_string()))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn raw(s: &str) -> Vec<u8> {
        parse_hex(s).unwrap()
    }

    #[test]
    fn roundtrip() {
        let f = Frame::request(0xC007, 3, vec![]);
        let bytes = f.encode().unwrap();
        assert_eq!(&bytes[..8], &[0x55, 0x60, 0x01, 0x07, 0xC0, 0x00, 0x00, 0x03]);
        let (d, kind, used) = Frame::decode(&bytes).unwrap();
        assert_eq!((used, kind), (bytes.len(), CrcKind::Full));
        assert_eq!(d, f);
    }

    #[test]
    fn bad_crc_rejected() {
        let mut bytes = Frame::request(0xC007, 1, vec![]).encode().unwrap();
        *bytes.last_mut().unwrap() ^= 0xFF;
        assert!(matches!(Frame::decode(&bytes), Err(FrameError::BadCrc { .. })));
    }

    #[test]
    fn reader_resyncs_and_splits() {
        let a = Frame::request(0xC007, 1, vec![]).encode().unwrap();
        let b = Frame::request(0xC01E, 2, vec![0xAA]).encode().unwrap();
        let mut r = FrameReader::default();
        r.push(&[0x00, 0x13]); // garbage
        r.push(&a);
        r.push(&b[..4]); // partial
        assert_eq!(r.next_frame().unwrap().unwrap().command, 0xC007);
        assert!(r.next_frame().is_none());
        r.push(&b[4..]);
        assert_eq!(r.next_frame().unwrap().unwrap().command, 0xC01E);
    }

    #[test]
    fn hex_parse() {
        assert_eq!(parse_hex("55 60:01").unwrap(), vec![0x55, 0x60, 0x01]);
    }

    // ---- Captured from CMF Buds Pro 2 (B172), fw 1.0.1.74, 2026-11-30 ----

    #[test]
    fn capture_reply_battery_crc_over_payload() {
        let b = raw("55 60 01 07 40 05 00 0f 02 02 64 03 64 1c bc");
        let (f, kind, used) = Frame::decode(&b).unwrap();
        assert_eq!((f.command, f.op_id, kind, used), (0x4007, 0x0f, CrcKind::Payload, b.len()));
        assert_eq!(f.payload, raw("02 02 64 03 64"));
        assert_eq!(f.encode_with(CrcKind::Payload).unwrap(), b);
    }

    #[test]
    fn capture_reply_empty_payload_crc_is_ffff() {
        let b = raw("55 60 01 0f 70 00 00 1c ff ff");
        let (f, kind, _) = Frame::decode(&b).unwrap();
        assert_eq!((f.command, kind), (0x700F, CrcKind::Payload));
    }

    #[test]
    fn capture_reply_firmware_version() {
        let b = raw("55 60 01 42 40 08 00 0e 31 2e 30 2e 31 2e 37 34 d8 35");
        let (f, _, _) = Frame::decode(&b).unwrap();
        assert_eq!(f.command, 0x4042);
        assert_eq!(std::str::from_utf8(&f.payload).unwrap(), "1.0.1.74");
    }

    #[test]
    fn capture_bulk_frame_u16_length_no_crc() {
        // Header of a 420-byte frame with flags 00 01: 16-bit length, no CRC.
        let mut b = raw("55 00 01 22 7c a4 01 00");
        b.extend(std::iter::repeat_n(0u8, 420));
        let (f, kind, used) = Frame::decode(&b).unwrap();
        assert_eq!((f.command, f.payload.len(), kind, used), (0x7C22, 420, CrcKind::None, 428));
    }
}
