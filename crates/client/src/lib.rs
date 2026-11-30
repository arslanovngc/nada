//! Talking to Nothing / CMF buds over BlueZ.
//!
//! - [`Link`]: one RFCOMM connection, for one-shot requests (the CLI).
//! - [`session::run`]: a long-lived connection that reconnects, refreshes
//!   state and forwards notifications as [`session::Event`]s (the GUI).

pub mod link;
pub mod session;

pub use link::Link;

use anyhow::{anyhow, bail, Result};
use bluer::Address;

/// Which device to talk to.
#[derive(Debug, Clone, Default)]
pub struct Target {
    /// Fixed address. Otherwise: the first paired device that has the
    /// Nothing/CMF control service (or whose name contains `name`).
    pub addr: Option<Address>,
    /// Match by a substring of the device name instead of the service.
    pub name: Option<String>,
    /// Force an RFCOMM channel instead of looking it up through BlueZ.
    pub channel: Option<u8>,
}

/// Does this device look like Nothing / CMF buds?
fn has_control_service(uuids: &[String], name: &str) -> bool {
    if !uuids.is_empty() {
        return uuids.iter().any(|u| u.eq_ignore_ascii_case(nada_protocol::SERVICE_UUID));
    }
    // Service list not cached yet: fall back to the name.
    let n = name.to_lowercase();
    n.contains("cmf") || n.contains("nothing")
}

/// Find the paired buds. Connected ones win.
pub async fn find(adapter: &bluer::Adapter, target: &Target) -> Option<Found> {
    let candidates = match target.addr {
        Some(a) => vec![a],
        None => adapter.device_addresses().await.ok()?,
    };
    let mut best: Option<Found> = None;
    for addr in candidates {
        let Ok(device) = adapter.device(addr) else { continue };
        if !device.is_paired().await.unwrap_or(false) {
            continue;
        }
        let name = device.name().await.ok().flatten().unwrap_or_default();
        let ok = target.addr.is_some()
            || match &target.name {
                Some(needle) => name.to_lowercase().contains(&needle.to_lowercase()),
                None => {
                    let uuids: Vec<String> =
                        device.uuids().await.ok().flatten().map(|s| s.iter().map(|u| u.to_string()).collect()).unwrap_or_default();
                    has_control_service(&uuids, &name)
                }
            };
        if !ok {
            continue;
        }
        let connected = device.is_connected().await.unwrap_or(false);
        let alias = device.alias().await.unwrap_or_else(|_| name.clone());
        let found = Found { addr, device, name, alias, connected };
        if connected {
            return Some(found);
        }
        best.get_or_insert(found);
    }
    best
}

pub struct Found {
    pub addr: Address,
    pub device: bluer::Device,
    /// The name the buds advertise (the model, e.g. "CMF Buds Pro 2").
    pub name: String,
    /// The name shown to the user (can be renamed).
    pub alias: String,
    pub connected: bool,
}

/// Open the control channel: through BlueZ by service (any model), then
/// the B172 channel as a fallback. A forced channel skips the lookup.
pub async fn open(session: &bluer::Session, found: &Found, channel: Option<u8>) -> Result<Link> {
    if let Some(ch) = channel {
        return Link::connect(found.addr, ch).await;
    }
    let by_service = match tokio::time::timeout(std::time::Duration::from_secs(8), Link::connect_service(session, &found.device)).await {
        Ok(r) => r,
        Err(_) => Err(anyhow!("timed out")),
    };
    let debug = std::env::var_os("NADA_DEBUG").is_some();
    match by_service {
        Ok(link) => {
            if debug {
                eprintln!("control channel: opened through the BlueZ service lookup");
            }
            Ok(link)
        }
        Err(e) => {
            if debug {
                eprintln!("control channel: service lookup failed ({e:#}), trying channel {}", nada_protocol::DEFAULT_CHANNEL);
            }
            Link::connect(found.addr, nada_protocol::DEFAULT_CHANNEL)
                .await
                .map_err(|e2| anyhow!("{e2:#} (service lookup: {e:#})"))
        }
    }
}

#[derive(Debug, Clone)]
pub struct KnownDevice {
    pub addr: Address,
    pub name: String,
    pub paired: bool,
    pub connected: bool,
    pub uuids: Vec<String>,
}

pub async fn list_devices() -> Result<Vec<KnownDevice>> {
    let session = bluer::Session::new().await?;
    let adapter = session.default_adapter().await?;
    let mut out = Vec::new();
    for addr in adapter.device_addresses().await? {
        let dev = adapter.device(addr)?;
        out.push(KnownDevice {
            addr,
            name: dev.name().await?.unwrap_or_default(),
            paired: dev.is_paired().await.unwrap_or(false),
            connected: dev.is_connected().await.unwrap_or(false),
            uuids: dev.uuids().await.ok().flatten().map(|s| s.iter().map(|u| u.to_string()).collect()).unwrap_or_default(),
        });
    }
    Ok(out)
}

/// Find and connect the buds (for one-shot use, like the CLI).
pub async fn connect(target: &Target) -> Result<(Link, Found)> {
    let session = bluer::Session::new().await?;
    let adapter = session.default_adapter().await?;
    if !adapter.is_powered().await.unwrap_or(false) {
        bail!("Bluetooth is turned off");
    }
    let found = find(&adapter, target).await.ok_or_else(|| match &target.name {
        Some(n) => anyhow!("no paired device named {n:?}"),
        None => anyhow!("no paired Nothing or CMF buds found; pair them in Bluetooth settings first"),
    })?;
    let link = open(&session, &found, target.channel).await?;
    Ok((link, found))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recognises_buds_by_service_or_name() {
        let ours = vec!["0000110b-0000-1000-8000-00805f9b34fb".into(), nada_protocol::SERVICE_UUID.to_uppercase()];
        assert!(has_control_service(&ours, "Anything"));
        assert!(!has_control_service(&["0000110b-0000-1000-8000-00805f9b34fb".into()], "CMF Buds Pro 2"));
        assert!(has_control_service(&[], "Nothing Ear (a)"));
        assert!(!has_control_service(&[], "Pixel Buds"));
    }
}
