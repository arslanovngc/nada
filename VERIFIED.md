# Protocol verification checklist

A value is **verified** when it matches a CMF Buds Pro 2 (B172) capture and a
unit test with the captured bytes exists. **Tentative** means it is consistent
with the capture but has only been seen once or its meaning is inferred.
**Untested** means it's verified on the wire but `nada` hasn't sent it to the
buds yet.

Capture: Nothing X 3.10.3 on an Android phone, buds firmware 1.0.1.74,
2026-11-30. 322 frames on RFCOMM channel 15, all decoded.

## Transport

| Item | Value | Status | Evidence |
|---|---|---|---|
| Service UUID | `aeac4a03-dff5-498f-843a-34487cf133eb` | verified | SDP record handle 0x00010009 |
| RFCOMM channel | 15 | verified | SDP record + all traffic on DLCI 0x1e |

## Framing

| Item | Value | Status | Evidence |
|---|---|---|---|
| Sync byte | `0x55` | verified | every frame |
| Flags | `60 01`; `00 01` for bulk frames | verified | every frame |
| CRC present | when `flags[0] & 0x40` | tentative | all `60` frames have one, all `00` frames don't |
| Command id | u16 LE at offset 3 | verified | `frame.rs` tests |
| Length | **u16 LE at offset 5** (not u8 + reserved) | verified | 420-byte frame `a4 01` |
| Op id | offset 7; replies echo the request's op id | verified | `c007` op 0x0f → `4007` op 0x0f |
| CRC algorithm | CRC-16/MODBUS, LE | verified | 309/309 frames |
| CRC range, phone → buds | header + payload | verified | 155/155 |
| CRC range, buds → phone | **payload only** | verified | 154/154 |
| Reply id | request id with `0x8000` cleared | verified | `c007→4007`, `f00f→700f` |
| Notifications | `0xE0xx`, op id 0 | verified | `e001`, `e003` |

## Commands

| Item | Value | Status | Evidence |
|---|---|---|---|
| Get battery | `0xC007`, no payload | verified, **works from Linux** | `capture_get_battery_request`; `nada battery` → L 95% R 95% |
| Battery payload | `count, (slot, level)*`; L=2, R=3 | verified | `capture_battery_reply` |
| Battery: case slot = 4, bit 7 = charging | | verified | case reading seen live in the app (buds in the open case) |
| Battery notification | `0xE001`, same payload | verified | seen when R dropped 100→95 |
| Get ANC | `0xC01E`, payload `03` | verified, **works from Linux** | `capture_get_anc_request`; `nada anc` → Off |
| ANC reply | `02 04 00 01 <mode> 00` | tentative | one reply seen |
| Set ANC | `0xF00F`, payload `01 <mode> 00` → ack `700F` | verified, **works from Linux** | `capture_set_anc_requests`; `nada anc high` → read back High |
| ANC modes | high 1, mid 2, low 3, adaptive 4, off 5, transparency 7 | verified | 8 sets in capture order + `e003` echoes |
| ANC notification | `0xE003`, payload `01 <mode> 00` | verified | after every set |
| Set EQ preset | **`0xF01D`**, payload `<id> 00` → ack `701D` | verified, **works from Linux** | `capture_set_eq_request`; `nada eq rock` → read back Rock |
| EQ preset ids | Dirac Opteo 0, Rock 1, Electronic 2, Pop 3, Enhance Vocals 4, Classical 5, Custom 6 | verified | 6 sets in the order you tapped them; Dirac Opteo was the starting state (`4050` → 00) |
| Get EQ preset | `0xC050` → 1 byte | verified, **works from Linux** | `nada eq` → Custom (where the capture ended) |
| Custom EQ | `0xF041` / reply `0x4044`, 53 bytes: `03, pregain f32, 3×(idx, gain f32, freq f32, q f32), 9×00` | verified | `capture_custom_eq` |
| Custom EQ bands | idx 0 = 140 Hz Q0.8, idx 1 = 980 Hz Q0.66, idx 2 = 3500 Hz Q1.0 | verified | |
| Custom EQ pregain | `-max(0, gains)` | tentative | matches all 8 sets |
| Get gestures | `0xC018`, no payload → `count, (device, context, gesture, action)*` | verified, **works from Linux** | `parses_live_table_after_reset_to_defaults` |
| Set gestures | `0xF003`, same layout, only the changed entries; app reads `0xC018` back after the ack | verified, **works from Linux** | `builds_captured_writes` (byte for byte) |
| Devices | 2 = left bud, 3 = right bud, 4 = Smart dial (case) | verified | |
| Contexts | 1 = normal, 9 = during calls | verified | dial double press in calls = `19` (mute mic) |
| Gestures | 1 single press (dial), 2 double, 3 triple, 7 hold, 9 double tap & hold (buds), 0x0A rotate (dial) | verified | 37 captured changes made top-to-bottom in each menu + screenshots + live read after reset |
| Actions | 1 none, 2 play/pause, 8 skip back, 9 skip forward, 0x0A noise control (all 3 modes), 0x0B voice assistant, 0x11 low lag, 0x12 vol up, 0x13 vol down, 0x17 volume control (rotate), 0x19 mute mic (calls) | verified | same |
| Tap & hold on the buds | written for left and right together (`02 02 01 07 xx 03 01 07 xx`) | verified | the app keeps them in sync |
| Noise control with 2 modes | 0x14 = ANC + off, 0x15 = transparency + off, 0x16 = transparency + ANC | verified | `labelled_round_noise_pairs_and_hang_up` (set in Nothing X, read live) |
| Hang up / decline (dial triple press, calls) | action 0x1A | verified | same test |
| Firmware version | `0xC042` → ASCII | verified, **works from Linux** | "1.0.1.74" |
| Time sync | `0xF00A`, unix time u32 LE | verified | `16 4f 0d 6b` = 2026-11-30 10:25:26 UTC |
| `0xF004` `01 01 01`/`01 01 00` | a toggle, maybe in-ear detection | unknown | |
| Paired devices (dual connection) | `0xC028`, payload `00` → `01 00, count, (flags, addr LE[6], name_len, name)*`; flags bit 0x10 = connected | verified, **works from Linux** | `capture_device_list`; live: this PC (`0x11`, connected) and the phone (`0x01`) |
| Feature list | `0xC00E` → `count, (id, value)*` | unknown | live: `0e 01 00 02 00 03 01 07 01 09 01 0a 00 0b 00 0c 01 0e 01 0f 01 12 01 15 01 16 01 18 01`; probably in-ear / low lag / ultra bass flags, needs a labelled capture |
| `0xF070`, `0xFC21`, `0xFC22`, `0xC00D`, `0xC00A`, `0xC027`, `0xC029`, `0xC041`, `0xC04E/4F`, `0xC063` | | unknown | live replies: `c00d` `46 6b 32 00`, `c00a` `03 02 8c 03 8c 04 00`, `c027` `01`, `c029` `00`, `c041` `02`, `c04e` `00 04`, `c04f` `00`, `c063` empty |
| Serial number, model string | | not found | not in the first capture; open About in Nothing X during a capture |
