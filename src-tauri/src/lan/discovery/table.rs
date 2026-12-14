//! Bounded, unauthenticated DNS-SD endpoint hints.

use std::collections::{HashMap, HashSet};
use std::net::SocketAddr;

use tokio::time::Instant;

use super::{
    DeviceName, Event, MutualEndpoints, PairingCandidate, PairingRoute, MAX_ADDRESSES,
    MAX_ENDPOINTS,
};

/// One instance and its bounded set of resolved sockets.
struct Entry {
    pairing: Option<DeviceName>,
    addresses: HashSet<SocketAddr>,
    /// None delegates expiry to the backend's goodbye or cache removal.
    expires: Option<Instant>,
    learned: Instant,
}

/// Bounds untrusted discovery hints and protects mutually authenticated endpoints.
pub(super) struct Table {
    own: String,
    entries: HashMap<String, Entry>,
    full_logged: bool,
}

impl Table {
    pub(super) fn new(own: &str) -> Self {
        Self {
            own: own.into(),
            entries: HashMap::new(),
            full_logged: false,
        }
    }

    #[cfg(test)]
    pub(super) fn apply(&mut self, event: Event, now: Instant, local: impl Fn(SocketAddr) -> bool) {
        self.apply_protected(event, now, local, |_| false);
    }

    /// Updates a hint, evicting the oldest non-mutual entries when new addresses need space.
    pub(super) fn apply_protected(
        &mut self,
        event: Event,
        now: Instant,
        local: impl Fn(SocketAddr) -> bool,
        mutual: impl Fn(SocketAddr) -> bool,
    ) {
        let (instance, version_ok, pairing, addresses, ttl) = match event {
            Event::Goodbye(instance) => {
                self.entries.remove(&instance);
                return;
            }
            Event::Resolved {
                instance,
                version_ok,
                pairing,
                addresses,
                ttl,
            } => (instance, version_ok, pairing, addresses, ttl),
        };
        if instance == self.own {
            return;
        }
        let old = self.entries.remove(&instance);
        if !version_ok || ttl.is_some_and(|ttl| ttl.is_zero()) {
            return;
        }

        let mut usable: Vec<_> = addresses
            .into_iter()
            .map(canonical)
            .chain(old.iter().flat_map(|entry| {
                entry
                    .addresses
                    .iter()
                    .copied()
                    .filter(|address| mutual(*address))
            }))
            .filter(|address| address.port() != 0 && local(*address))
            .collect();
        usable.sort_unstable();
        usable.dedup();
        usable.sort_by_key(|address| {
            (
                !mutual(*address),
                old.as_ref()
                    .is_none_or(|old| !old.addresses.contains(address)),
            )
        });
        usable.truncate(MAX_ADDRESSES);
        if usable.is_empty() {
            return;
        }

        let used = self
            .entries
            .values()
            .map(|entry| entry.addresses.len())
            .sum::<usize>();
        let mut available = MAX_ENDPOINTS - used;
        while available < usable.len() {
            if !self.full_logged {
                log::debug!("LAN discovery endpoint table reached capacity");
                self.full_logged = true;
            }
            // Refreshes use their previous slots. Only new addresses can displace an old entry.
            let Some(victim) = oldest_unprotected(self.entries.iter().map(|(name, entry)| {
                (
                    name,
                    entry.learned,
                    entry.addresses.iter().copied().any(&mutual),
                )
            })) else {
                break;
            };
            if let Some(removed) = self.entries.remove(&victim) {
                available += removed.addresses.len();
            }
        }
        usable.truncate(available);
        if usable.is_empty() {
            return;
        }

        let addresses: HashSet<_> = usable.into_iter().collect();
        if old.as_ref().is_none_or(|old| old.addresses != addresses) {
            log::debug!("LAN discovery updated {instance:?}: {addresses:?}");
        }
        let learned = old.map_or(now, |entry| entry.learned);
        self.entries.insert(
            instance,
            Entry {
                addresses,
                pairing,
                expires: ttl.map(|ttl| now + ttl),
                learned,
            },
        );
    }

    /// Builds a bounded picker from the same hints and expiry as delivery discovery.
    pub(super) fn pairing_routes(
        &self,
        now: Instant,
        known: impl Fn(SocketAddr) -> bool,
    ) -> Vec<PairingRoute> {
        let mut routes: Vec<_> = self
            .entries
            .iter()
            .filter_map(|(id, entry)| {
                if entry.expires.is_some_and(|end| end <= now) {
                    return None;
                }
                let name = entry.pairing.clone()?;
                let mut addresses: Vec<_> = entry.addresses.iter().copied().collect();
                addresses.sort_unstable();
                Some(PairingRoute {
                    summary: PairingCandidate {
                        id: id.clone(),
                        name,
                        known: addresses.iter().copied().any(&known),
                    },
                    addresses,
                })
            })
            .collect();
        routes.sort_unstable_by(|a, b| a.summary.id.cmp(&b.summary.id));
        routes
    }

    pub(super) fn clear(&mut self) {
        self.entries.clear();
    }

    /// Maps each protected instance to its addresses confirmed by mutual delivery TLS.
    pub(super) fn mutual_endpoints(&self, mutual: impl Fn(SocketAddr) -> bool) -> MutualEndpoints {
        self.entries
            .iter()
            .filter_map(|(name, entry)| {
                let addresses: HashSet<_> = entry
                    .addresses
                    .iter()
                    .copied()
                    .filter(|address| mutual(*address))
                    .collect();
                (!addresses.is_empty()).then(|| (name.clone(), addresses))
            })
            .collect()
    }

    /// Deletes stale hints and addresses whose interface disappeared or changed scope.
    pub(super) fn retain(&mut self, now: Instant, local: impl Fn(SocketAddr) -> bool) {
        self.entries.retain(|_, entry| {
            entry.addresses.retain(|address| local(*address));
            !entry.addresses.is_empty() && entry.expires.is_none_or(|expiry| expiry > now)
        });
    }

    pub(super) fn addresses(&self) -> impl Iterator<Item = SocketAddr> + '_ {
        self.entries
            .values()
            .flat_map(|entry| entry.addresses.iter().copied())
    }

    pub(super) fn contains(&self, address: SocketAddr) -> bool {
        self.entries
            .values()
            .any(|entry| entry.addresses.contains(&address))
    }
}

/// Selects the oldest entry without a mutually authenticated address.
pub(super) fn oldest_unprotected<'a>(
    entries: impl Iterator<Item = (&'a String, Instant, bool)>,
) -> Option<String> {
    entries
        .filter(|(_, _, mutual)| !mutual)
        .min_by_key(|(name, date, _)| (*date, *name))
        .map(|(name, _, _)| name.clone())
}

/// IPv4-mapped IPv6 and IPv4 must share the same socket slot and probe cooldown.
pub(super) fn canonical(address: SocketAddr) -> SocketAddr {
    if let SocketAddr::V6(v6) = address {
        if let Some(ip) = v6.ip().to_ipv4_mapped() {
            return SocketAddr::from((ip, v6.port()));
        }
    }
    address
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;

    fn resolved(instance: &str, port: u16, ttl: u64) -> Event {
        Event::Resolved {
            instance: instance.into(),
            version_ok: true,
            pairing: None,
            addresses: vec![SocketAddr::from(([192, 0, 2, 1], port)); 2],
            ttl: Some(Duration::from_secs(ttl)),
        }
    }

    #[test]
    fn bounded_table_dedupes_repeats_and_expires_at_the_refreshed_ttl() {
        let start = Instant::now();
        let mut table = Table::new("own");
        for port in 1..=MAX_ENDPOINTS as u16 + 1 {
            table.apply(
                resolved(&port.to_string(), port, 10),
                start + Duration::from_millis(port.into()),
                |_| true,
            );
        }
        assert_eq!(table.addresses().count(), MAX_ENDPOINTS);
        assert!(!table.contains(SocketAddr::from(([192, 0, 2, 1], 1))));
        assert!(table.contains(SocketAddr::from(([192, 0, 2, 1], MAX_ENDPOINTS as u16 + 1))));

        let refreshed = start + Duration::from_secs(8);
        table.apply(resolved("2", 2, 10), refreshed, |_| true);
        table.retain(start + Duration::from_secs(11), |_| true);
        assert_eq!(table.addresses().count(), 1);
        table.retain(refreshed + Duration::from_secs(10), |_| true);
        assert_eq!(table.addresses().count(), 0);
    }

    #[test]
    fn protects_mutual_entries_and_caps_each_instance() {
        let start = Instant::now();
        let mut table = Table::new("own");
        let protected = SocketAddr::from(([192, 0, 2, 1], 1));
        for port in 1..=MAX_ENDPOINTS as u16 {
            table.apply(
                resolved(&port.to_string(), port, 30),
                start + Duration::from_millis(port.into()),
                |_| true,
            );
        }
        let addresses = (100..110)
            .map(|port| SocketAddr::from(([192, 0, 2, 1], port)))
            .collect();
        table.apply_protected(
            Event::Resolved {
                instance: "new".into(),
                version_ok: true,
                pairing: None,
                addresses,
                ttl: None,
            },
            start + Duration::from_secs(1),
            |_| true,
            |address| address == protected,
        );
        assert_eq!(table.addresses().count(), MAX_ENDPOINTS);
        assert_eq!(table.entries["new"].addresses.len(), MAX_ADDRESSES);
        assert!(table.contains(protected));
        assert!(!table.contains(SocketAddr::from(([192, 0, 2, 1], 2))));
    }

    #[test]
    fn replayed_name_keeps_mutual_addresses_when_hints_replace_its_sockets() {
        let start = Instant::now();
        let mut table = Table::new("own");
        let protected = SocketAddr::from(([192, 0, 2, 1], 1));
        table.apply(resolved("peer", protected.port(), 120), start, |_| true);
        let broadcast = |port| SocketAddr::from(([192, 0, 2, 1], port));
        table.apply_protected(
            Event::Resolved {
                instance: "peer".to_owned(),
                version_ok: true,
                pairing: None,
                addresses: (10..20).map(broadcast).collect(),
                ttl: None,
            },
            start + Duration::from_secs(1),
            |_| true,
            |address| address == protected,
        );
        assert_eq!(table.addresses().count(), MAX_ADDRESSES);
        assert!(table.contains(protected));
        assert!(table.contains(broadcast(10)));
    }

    #[test]
    fn mapped_ipv4_shares_the_native_ipv4_endpoint() {
        let mut table = Table::new("own");
        let ipv4 = SocketAddr::from(([192, 0, 2, 1], 1234));
        table.apply(
            Event::Resolved {
                instance: "dual".into(),
                version_ok: true,
                pairing: None,
                addresses: vec![ipv4, "[::ffff:192.0.2.1]:1234".parse().unwrap()],
                ttl: None,
            },
            Instant::now(),
            |_| true,
        );
        assert_eq!(table.addresses().collect::<Vec<_>>(), [ipv4]);
    }

    #[test]
    fn filters_own_version_port_and_scope_and_removes_goodbyes() {
        let now = Instant::now();
        let mut table = Table::new("own");
        table.apply(resolved("own", 1, 60), now, |_| true);
        table.apply(resolved("zero", 0, 60), now, |_| true);
        table.apply(resolved("wrong-scope", 1, 60), now, |_| false);
        table.apply(
            Event::Resolved {
                instance: "bad-version".to_owned(),
                version_ok: false,
                pairing: None,
                addresses: vec![SocketAddr::from(([192, 0, 2, 1], 1))],
                ttl: None,
            },
            now,
            |_| true,
        );
        assert_eq!(table.addresses().count(), 0);

        table.apply(resolved("other", 1, 60), now, |_| true);
        table.apply(resolved("other", 2, 60), now, |_| true);
        assert_eq!(
            table.addresses().collect::<Vec<_>>(),
            [SocketAddr::from(([192, 0, 2, 1], 2))]
        );
        table.apply(resolved("other", 2, 0), now, |_| true);
        assert_eq!(table.addresses().count(), 0);
        table.apply(resolved("other", 2, 60), now, |_| true);
        table.apply(Event::Goodbye("other".to_owned()), now, |_| true);
        assert_eq!(table.addresses().count(), 0);
    }
}
