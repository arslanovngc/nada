//! Wire protocol for the Nothing / CMF earbud control channel.
//! Pure code: no I/O, so everything here is unit-testable from captures.

pub mod command;
pub mod crc;
pub mod frame;
pub mod gesture;

pub use command::*;
pub use frame::{hex, parse_hex, CrcKind, Frame, FrameError, FrameReader};
