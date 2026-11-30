# Contributing to Nada

Thanks for helping! Nada is built and tested with CMF Buds Pro 2 only, so
reports and changes from people with other Nothing / CMF buds are the most
useful thing you can send.

## Reporting how your buds work

Open an issue with:

- the buds' model name, and the firmware version shown in Nada's About page
- your distro and version
- what works, what doesn't, and what Nada shows as turned off
- the output of `NADA_DEBUG=1 nada-gtk` (close Nada first), or of
  `nada listen` while you change settings on the buds

Before posting logs, **remove anything personal**: Bluetooth addresses
(`AA:BB:CC:DD:EE:FF`, which also appear reversed as raw bytes in the frames)
and device names, such as your phone's or computer's name.

Only one app can hold the buds' control connection: close Nada before using
the `nada` command line, and close the phone app or turn off Bluetooth on
the phone.

## Pull requests

1. Fork the repository and make a branch.
2. Keep the change focused: one fix or feature per pull request.
3. Before sending it, run:

   ```bash
   cargo clippy --workspace --all-targets
   cargo test --workspace
   ```

4. Describe what you changed, which buds you tested on, and how.

### Protocol changes

Everything Nada sends to the buds is backed by evidence, so it can't harm
anyone's buds by guessing:

- New commands, payloads or model differences need a capture from real buds,
  with personal data removed. A Bluetooth HCI snoop log from Android works:
  turn on "Enable Bluetooth HCI snoop log" in Developer options, use the
  official app, then pull the log. `nada decode` reads captured frames.
- Add a unit test with the captured bytes, as in
  `crates/protocol/src/command.rs`, and a row in
  [VERIFIED.md](VERIFIED.md) with its status.
- Write the code yourself. Other open-source projects may be read for
  reference, but don't copy their code, and don't add third-party binaries.
- Be careful with `nada raw`: it sends any command you give it. Only send
  commands that a capture shows the official app sending.

### Design

- Rust only. Bluetooth goes through BlueZ (`bluer`); the GUI is GTK4 /
  libadwaita.
- Features a model doesn't support should be turned off in the UI, never
  fail loudly.
- Text from the buds or from Bluetooth (device names, versions) must be shown
  as plain text, never as markup.

## License

By contributing, you agree that your contributions are licensed under the
[MIT License](LICENSE).
