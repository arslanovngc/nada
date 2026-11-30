//! The case only reports its battery now and then (when the buds are in it),
//! so remember the last reading, like the phone app does.
//! Stored as "percent unix_seconds" in $XDG_STATE_HOME/nada/case-battery.

use std::path::PathBuf;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

fn path() -> Option<PathBuf> {
    let base = std::env::var_os("XDG_STATE_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/state")))?;
    Some(base.join("nada").join("case-battery"))
}

pub fn load() -> Option<(u8, SystemTime)> {
    if disabled() {
        return None;
    }
    let text = std::fs::read_to_string(path()?).ok()?;
    let mut it = text.split_whitespace();
    let pct = it.next()?.parse().ok()?;
    let secs: u64 = it.next()?.parse().ok()?;
    Some((pct, UNIX_EPOCH + Duration::from_secs(secs)))
}

/// Preview mode shows sample data; it must never overwrite real readings.
fn disabled() -> bool {
    std::env::var_os("NADA_PREVIEW").is_some()
}

pub fn save(pct: u8) {
    if disabled() {
        return;
    }
    let Some(p) = path() else { return };
    let secs = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
    if let Some(dir) = p.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    let _ = std::fs::write(p, format!("{pct} {secs}\n"));
}
