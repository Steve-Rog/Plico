//! Scope and announcement inputs refreshed once for each enabled LAN session.

#[cfg(target_os = "windows")]
mod windows;

use std::collections::HashSet;
use std::net::{IpAddr, SocketAddr};
use std::sync::Arc;
use std::time::Duration;

use if_addrs::{IfAddr, Interface};
use tokio::sync::watch;
use tokio::task::JoinHandle;
use tokio::time::{interval, MissedTickBehavior};

const REFRESH: Duration = Duration::from_secs(3);
const EXCLUDED_PREFIXES: &[&str] = &[
    "utun",
    "ppp",
    "ipsec",
    "tun",
    "tap",
    "wireguard",
    "wintun",
    "awdl",
    "llw",
    "bridge",
    "vmnet",
    "vmenet",
    "feth",
];

/// Decides whether a remote socket may use the delivery transport.
pub(super) type LocalPeer = fn(SocketAddr, &[Interface]) -> bool;

/// Scope and registration inputs from a single interface refresh.
#[derive(Default, PartialEq, Eq)]
pub(super) struct Snapshot {
    /// Eligible link addresses and subnet information.
    pub(super) interfaces: Vec<Interface>,
    /// All local addresses, including excluded links.
    pub(super) own: HashSet<IpAddr>,
    /// Known router addresses excluded from outbound probes.
    pub(super) gateways: HashSet<IpAddr>,
    #[cfg(target_os = "windows")]
    /// Chosen interface and addresses for native DNS-SD registration.
    pub(super) announce: Option<Announcement>,
}

pub(super) type SnapshotReader = fn() -> std::io::Result<Snapshot>;
pub(super) type Snapshots = watch::Receiver<Option<Arc<Snapshot>>>;

/// Windows registration inputs, compared when the interface snapshot changes.
#[cfg(target_os = "windows")]
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) struct Announcement {
    pub(super) index: u32,
    pub(super) v4: Option<std::net::Ipv4Addr>,
    pub(super) v6: Option<std::net::Ipv6Addr>,
}

/// Owns the sole interface refresh task. A failed refresh prevents new sockets.
pub(super) struct Monitor {
    snapshots: Snapshots,
    task: JoinHandle<()>,
}

impl Monitor {
    /// Refreshes scope off the async runtime, publishing only changes in value.
    pub(super) fn start(read: SnapshotReader) -> Self {
        let (tx, snapshots) = watch::channel(None);
        let task = tokio::spawn(async move {
            let mut tick = interval(REFRESH);
            tick.set_missed_tick_behavior(MissedTickBehavior::Skip);
            let mut failed = false;
            loop {
                tick.tick().await;
                let snapshot = tokio::task::spawn_blocking(read)
                    .await
                    .map_err(anyhow::Error::from)
                    .and_then(|result| result.map_err(anyhow::Error::from));
                let next = match snapshot {
                    Ok(snapshot) => {
                        failed = false;
                        Some(Arc::new(snapshot))
                    }
                    Err(error) => {
                        if !failed {
                            log::warn!("LAN interface refresh failed: {error}");
                            failed = true;
                        }
                        None
                    }
                };
                tx.send_if_modified(|previous| {
                    if *previous == next {
                        return false;
                    }
                    *previous = next;
                    true
                });
            }
        });
        Self { snapshots, task }
    }

    /// Subscribes to the same fail-closed scope used by the listener and discovery.
    pub(super) fn subscribe(&self) -> Snapshots {
        self.snapshots.clone()
    }
}

impl Drop for Monitor {
    fn drop(&mut self) {
        self.task.abort();
    }
}

/// Collects native adapter data on the blocking refresh worker.
pub(super) fn read_snapshot() -> std::io::Result<Snapshot> {
    let interfaces = if_addrs::get_if_addrs()?;
    let own = interfaces
        .iter()
        .map(|interface| interface.ip().to_canonical())
        .collect();
    let mut snapshot = Snapshot {
        interfaces,
        own,
        ..Snapshot::default()
    };
    #[cfg(target_os = "windows")]
    windows::configure(&mut snapshot)?;
    #[cfg(target_os = "macos")]
    {
        snapshot.interfaces.retain(eligible);
        // TODO: Read the macOS routing table to exclude default gateways from probes.
    }
    Ok(snapshot)
}

impl Snapshot {
    /// Excludes our own and router addresses before opening outbound sockets.
    pub(super) fn allows_probe(&self, address: SocketAddr, local: LocalPeer) -> bool {
        let ip = address.ip().to_canonical();
        !self.own.contains(&ip) && !self.gateways.contains(&ip) && local(address, &self.interfaces)
    }
}

/// An operational LAN interface, excluding point-to-point links and known tunnel names.
pub(super) fn eligible(interface: &Interface) -> bool {
    interface.is_oper_up()
        && !interface.is_p2p()
        && !interface.is_loopback()
        && !interface.ip().is_unspecified()
        && !EXCLUDED_PREFIXES.iter().any(|prefix| {
            interface
                .name
                .get(..prefix.len())
                .is_some_and(|name| name.eq_ignore_ascii_case(prefix))
        })
}

/// Checks unicast against eligible subnets and requires the actual IPv6 link-local zone.
pub(super) fn is_local(remote: SocketAddr, interfaces: &[Interface]) -> bool {
    let ip = remote.ip().to_canonical();
    if ip.is_loopback() || ip.is_multicast() || ip.is_unspecified() {
        return false;
    }

    interfaces
        .iter()
        .filter(|interface| eligible(interface))
        .any(|interface| match (ip, &interface.addr) {
            (IpAddr::V4(ip), IfAddr::V4(addr)) if (1..=32).contains(&addr.prefixlen) => {
                // On Windows if-addrs gets the mask from the adapter prefix list and the
                // length from the specific unicast address. Use the latter consistently.
                let mask = u32::MAX << (32 - addr.prefixlen);
                let ip = u32::from(ip);
                let network = u32::from(addr.ip) & mask;
                (addr.prefixlen >= 31 || (ip != network && ip != network | !mask))
                    && ip & mask == network
            }
            (IpAddr::V6(ip), IfAddr::V6(addr)) if ip.is_unicast_link_local() => {
                addr.ip.is_unicast_link_local()
                    && matches!(remote, SocketAddr::V6(remote)
                    if remote.scope_id() != 0 && interface.index == Some(remote.scope_id()))
            }
            (IpAddr::V6(ip), IfAddr::V6(addr)) if (1..=128).contains(&addr.prefixlen) => {
                let mask = u128::MAX << (128 - addr.prefixlen);
                u128::from(ip) & mask == u128::from(addr.ip) & mask
            }
            _ => false,
        })
}
