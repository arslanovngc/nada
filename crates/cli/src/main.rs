use anyhow::{anyhow, Context, Result};
use nada_client::Target;
use nada_protocol::{self as proto, hex, AncMode, EqPreset, Frame};
use clap::{Parser, Subcommand, ValueEnum};
use std::time::Duration;

#[derive(Parser)]
#[command(name = "nada", version, about = "Nada: control Nothing / CMF buds over Bluetooth")]
struct Cli {
    /// Bluetooth address of the buds (AA:BB:CC:DD:EE:FF). Otherwise the
    /// first paired Nothing/CMF buds.
    #[arg(long, global = true)]
    addr: Option<String>,
    /// Pick the buds by a substring of their name instead.
    #[arg(long, global = true)]
    name: Option<String>,
    /// Force an RFCOMM channel (normally looked up through BlueZ).
    #[arg(long, short, global = true)]
    channel: Option<u8>,
    /// Print the frames that would be sent, without connecting.
    #[arg(long, global = true)]
    dry_run: bool,
    /// Print every frame sent and received as hex.
    #[arg(long, short, global = true)]
    verbose: bool,
    #[command(subcommand)]
    cmd: Cmd,
}

#[derive(Subcommand)]
enum Cmd {
    /// List paired/known Bluetooth devices and their service UUIDs.
    Devices,
    /// Read battery levels (read-only, safe).
    Battery,
    /// Read or set noise control.
    Anc { mode: Option<Anc> },
    /// Read or set the EQ preset: dirac, pop, rock, classical, electronic, vocals, custom (or a number).
    Eq { preset: Option<String> },
    /// Send a raw command: nada raw c007 [payload-hex]
    Raw { command: String, payload: Option<String> },
    /// Print every frame the buds send, until Ctrl-C.
    Listen,
    /// Decode captured frames offline: a hex string, or a file (rfcomm.tsv or
    /// one hex packet per line). Reads stdin when given "-".
    Decode { input: String },
}

#[derive(Clone, Copy, ValueEnum)]
enum Anc {
    High,
    Mid,
    Low,
    Adaptive,
    Transparency,
    Off,
}

impl From<Anc> for AncMode {
    fn from(a: Anc) -> Self {
        match a {
            Anc::High => AncMode::High,
            Anc::Mid => AncMode::Mid,
            Anc::Low => AncMode::Low,
            Anc::Adaptive => AncMode::Adaptive,
            Anc::Transparency => AncMode::Transparency,
            Anc::Off => AncMode::Off,
        }
    }
}

#[tokio::main]
async fn main() -> Result<()> {
    let cli = Cli::parse();

    match &cli.cmd {
        Cmd::Devices => return list_devices().await,
        Cmd::Decode { input } => return decode(input),
        _ => {}
    }

    let request = match &cli.cmd {
        Cmd::Battery => Some(proto::get_battery(1)),
        Cmd::Anc { mode: None } => Some(proto::get_anc(1)),
        Cmd::Anc { mode: Some(m) } => Some(proto::set_anc(1, (*m).into())),
        Cmd::Eq { preset: None } => Some(proto::get_eq(1)),
        Cmd::Eq { preset: Some(p) } => {
            let preset = EqPreset::from_name(p).ok_or_else(|| {
                let names: Vec<_> = EqPreset::ALL.iter().map(|(n, _, _)| *n).collect();
                anyhow!("unknown preset {p:?}; use one of: {}", names.join(", "))
            })?;
            Some(proto::set_eq(1, preset))
        }
        Cmd::Raw { command, payload } => {
            let c = u16::from_str_radix(command.trim_start_matches("0x"), 16)
                .context("command must be hex, e.g. c007")?;
            let p = match payload {
                Some(s) => proto::parse_hex(s).map_err(|e| anyhow!(e))?,
                None => vec![],
            };
            Some(Frame::request(c, 1, p))
        }
        Cmd::Listen => None,
        Cmd::Devices | Cmd::Decode { .. } => unreachable!(),
    };

    if cli.dry_run {
        match &request {
            Some(f) => println!("{}", hex(&f.encode()?)),
            None => println!("(listen sends nothing)"),
        }
        return Ok(());
    }

    let target = Target {
        addr: cli.addr.as_deref().map(|a| a.parse().map_err(|_| anyhow!("bad address {a}"))).transpose()?,
        name: cli.name.clone(),
        channel: cli.channel,
    };
    let (mut link, found) = nada_client::connect(&target).await?;
    eprintln!("connected to {} ({})", printable(&found.alias), found.addr);
    link.verbose = cli.verbose;

    let Some(req) = request else {
        eprintln!("listening; Ctrl-C to stop");
        loop {
            print_frame(&Ok(link.recv().await?));
        }
    };

    let verbose = cli.verbose;
    let reply = link
        .request(req, Duration::from_secs(3), |f| {
            if verbose {
                print_frame(&Ok(f.clone()));
            }
        })
        .await?;
    if verbose {
        print_frame(&Ok(reply.clone()));
    }
    report(&cli.cmd, &reply)
}

fn report(cmd: &Cmd, f: &Frame) -> Result<()> {
    match cmd {
        Cmd::Battery => match proto::parse_battery(&f.payload) {
            Some(levels) => {
                for l in levels {
                    println!(
                        "{:<12} {:>3}%{}",
                        format!("{:?}", l.slot),
                        l.percent,
                        if l.charging { "  (charging)" } else { "" }
                    );
                }
            }
            None => println!("could not parse battery payload: {}", hex(&f.payload)),
        },
        Cmd::Anc { mode: None } => match proto::parse_anc(&f.payload) {
            Some(m) => println!("{m:?}"),
            None => println!("unknown ANC payload: {}", hex(&f.payload)),
        },
        Cmd::Eq { preset: None } => match proto::parse_eq(&f.payload) {
            Some(p) => match p.display_name() {
                Some(name) => println!("{name}"),
                None => println!("unknown preset {}", p.0),
            },
            None => println!("unknown EQ payload: {}", hex(&f.payload)),
        },
        Cmd::Anc { mode: Some(m) } => println!("ANC set to {:?}", AncMode::from(*m)),
        Cmd::Eq { preset: Some(p) } => {
            let p = EqPreset::from_name(p).expect("validated above");
            println!("EQ set to {}", p.display_name().map(str::to_string).unwrap_or_else(|| format!("preset {}", p.0)));
        }
        _ => print_frame(&Ok(f.clone())),
    }
    Ok(())
}

fn print_frame(f: &Result<Frame, proto::FrameError>) {
    match f {
        Ok(f) => println!(
            "frame cmd=0x{:04x} op={} flags={:02x}{:02x} payload=[{}]",
            f.command, f.op_id, f.flags[0], f.flags[1], hex(&f.payload)
        ),
        Err(e) => println!("bad frame: {e}"),
    }
}

/// Device names are chosen by whoever owns the device: drop control
/// characters so a name can't send escape sequences to the terminal.
fn printable(s: &str) -> String {
    s.chars().map(|c| if c.is_control() { '\u{FFFD}' } else { c }).collect()
}

async fn list_devices() -> Result<()> {
    for d in nada_client::list_devices().await? {
        println!("{}  {}  paired={} connected={}", d.addr, printable(&d.name), d.paired, d.connected);
        for u in d.uuids {
            println!("    {u}");
        }
    }
    Ok(())
}

/// Offline decoder for captures. Accepts:
/// - a literal hex string: `nada decode "55 60 01 07 c0 00 00 01 ac df"`
/// - a file with one packet per line; for tab-separated lines (rfcomm.tsv from
///   tshark) the last column is the hex payload and the others are shown as-is
/// - `-` for stdin
fn decode(input: &str) -> Result<()> {
    let text = if input == "-" {
        std::io::read_to_string(std::io::stdin())?
    } else if std::path::Path::new(input).is_file() {
        std::fs::read_to_string(input).with_context(|| format!("reading {input}"))?
    } else {
        input.to_string()
    };

    let (mut ok, mut bad, mut other) = (0usize, 0usize, 0usize);
    for (lineno, line) in text.lines().enumerate() {
        let line = line.trim_end();
        if line.is_empty() || line.starts_with("frame.number") {
            continue;
        }
        let (meta, hexpart) = match line.rsplit_once('\t') {
            Some((m, h)) => (m.replace('\t', " | "), h),
            None => (String::new(), line),
        };
        let Ok(bytes) = proto::parse_hex(hexpart) else {
            continue;
        };
        if bytes.is_empty() {
            continue;
        }
        let label = if meta.is_empty() { format!("#{}", lineno + 1) } else { meta };

        if bytes[0] != proto::frame::SYNC {
            other += 1;
            println!("{label}\n    not a 0x55 frame: {}", hex(&bytes));
            continue;
        }
        let mut rest: &[u8] = &bytes;
        while !rest.is_empty() {
            match Frame::decode(rest) {
                Ok((f, kind, used)) => {
                    ok += 1;
                    println!(
                        "{label}\n    cmd=0x{:04x} op={:<3} flags={:02x}{:02x} len={:<3} payload=[{}]  crc={:?}",
                        f.command, f.op_id, f.flags[0], f.flags[1], f.payload.len(), hex(&f.payload), kind
                    );
                    rest = &rest[used..];
                }
                Err(e) => {
                    bad += 1;
                    println!("{label}\n    {e}: {}", hex(rest));
                    break;
                }
            }
        }
    }
    eprintln!("\n{ok} frames with valid CRC, {bad} rejected, {other} non-0x55 packets");
    Ok(())
}
