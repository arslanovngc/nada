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

## Install

### Prebuilt (x86_64 Linux)

Download `nada-<version>-x86_64-linux.tar.gz` from the
[latest release](https://github.com/arslanovngc/nada/releases/latest), then:

```bash
tar xzf nada-*-x86_64-linux.tar.gz
cd nada-*-x86_64-linux && ./install.sh
```

Open **Nada** from the app grid. This installs for your user only (no sudo):
`nada` and `nada-gtk` go to `~/.local/bin`, plus a menu entry and icon.
`./install.sh --uninstall` removes them again.

Needs a distro with glibc 2.34+, GTK 4.14+ and libadwaita 1.5+ (Ubuntu 24.04
or newer, Fedora 40 or newer) and BlueZ. Each release also has a `.sha256`
file to check the download:

```bash
sha256sum -c nada-*-x86_64-linux.tar.gz.sha256
```

### From crates.io

```bash
sudo apt install build-essential pkg-config libdbus-1-dev libgtk-4-dev libadwaita-1-dev
cargo install nada-gtk nada-buds
```

This installs the binaries only, without a menu entry; start the app with
`nada-gtk`.

### From source

```bash
git clone https://github.com/arslanovngc/nada && cd nada
./scripts/install-local.sh
```

Same result as the prebuilt install, built on your machine (needs the
packages above). `./scripts/uninstall-local.sh` removes it.

## Desktop app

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
configure anything.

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

## Development

With Rust and the packages from [From crates.io](#from-cratesio) installed:

```bash
cargo build --release
cargo test --workspace
NADA_PREVIEW=main cargo run -p nada-gtk   # the app with sample data, no buds needed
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

Have other Nothing or CMF buds? Please
[open an issue](https://github.com/arslanovngc/nada/issues/new) saying what
works and what doesn't, even if everything works.

## Contributing

Contributions are welcome, especially from people with other Nothing / CMF
buds: test reports, fixes, support for more models and new features. Open an
issue to report or discuss something, or send a pull request.

See [CONTRIBUTING.md](https://github.com/arslanovngc/nada/blob/main/CONTRIBUTING.md)
for how to test with your buds and what a pull request needs.

## License

MIT, see [LICENSE](https://github.com/arslanovngc/nada/blob/main/LICENSE).
