# Nada

Control your **Nothing / CMF buds** from Linux, without the phone app:
battery, noise control, EQ (presets and your own bass / mid / treble),
touch and Smart dial controls, and device info.

> Status: built and tested with **CMF Buds Pro 2**. Other Nothing and CMF
> buds should connect too; anything they don't support is turned off.
> Every protocol detail is checked against real captures, see
> [VERIFIED.md](https://github.com/arslanovngc/nada/blob/main/VERIFIED.md).

Nada talks to the buds directly over Bluetooth Classic (RFCOMM) through BlueZ.
It is an independent project, not affiliated with or endorsed by Nothing
Technology Ltd. "Nothing" and "CMF" are trademarks of their owners.

<p align="center"><img src="https://raw.githubusercontent.com/arslanovngc/nada/main/docs/screenshot.png" alt="Nada window: battery, noise control and equalizer" width="400"></p>

## Desktop app

Install for your user (no sudo), then open **Nada** from the app grid:

```bash
./scripts/install-local.sh
```

This puts `nada` and `nada-gtk` in `~/.local/bin` and adds a menu entry and
icon. `./scripts/uninstall-local.sh` removes them again.

What it does:

- **Battery** of each bud and the case (the case only reports while a bud is
  in it with the lid open; Nada remembers the last reading).
- **Noise control**: noise cancelling (low / mid / high), adaptive,
  transparency, off. Follows changes you make on the buds.
- **Equalizer**: the presets, or your own bass / mid / treble (−6 to +6 dB).
- **Controls**: what each tap, hold and Smart dial gesture does.
- **About**: rename, model, Bluetooth address, firmware, paired devices.
- **Disconnect / reconnect** from the window.

Nada finds paired buds by their control service, so you don't have to
configure anything. Needs `libgtk-4-dev` and `libadwaita-1-dev` to build.

## Command line

```bash
nada devices                 # list known Bluetooth devices
nada battery                 # left / right / case battery
nada anc high                # high | mid | low | adaptive | transparency | off
nada eq rock                 # dirac | pop | rock | classical | electronic | vocals | custom
nada listen                  # print everything the buds send
nada decode rfcomm.tsv       # decode captured packets offline
```

Pair and connect the buds in your system Bluetooth settings first.

## Building

Requires Rust plus the D-Bus, GTK4 and libadwaita development headers:

```bash
sudo apt install build-essential pkg-config libdbus-1-dev libgtk-4-dev libadwaita-1-dev
cargo build --release
```

## Crates

| Crate | What |
|---|---|
| [`nada-buds`](https://github.com/arslanovngc/nada/tree/main/crates/cli) | the `nada` command-line tool |
| [`nada-gtk`](https://github.com/arslanovngc/nada/tree/main/crates/gtk) | the desktop app |
| [`nada-client`](https://github.com/arslanovngc/nada/tree/main/crates/client) | Bluetooth connection: one-shot requests and a long-lived session |
| [`nada-protocol`](https://github.com/arslanovngc/nada/tree/main/crates/protocol) | packet framing, CRC and commands; no I/O, usable on its own |

## Supported devices

| Device | Model | Status |
|---|---|---|
| CMF Buds Pro 2 | B172 | everything above, tested |
| Other Nothing / CMF buds | | untested: Nada connects and turns off what the buds don't answer. Preset and gesture names may differ |

Have other Nothing or CMF buds? Please open an issue saying what works.

## License

MIT, see [LICENSE](https://github.com/arslanovngc/nada/blob/main/LICENSE).
