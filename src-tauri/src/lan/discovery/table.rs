//! Bounded, unauthenticated DNS-SD endpoint hints.

use std::collections::{HashMap, HashSet};
use std::net::SocketAddr;

use tokio::time::Instant;

use super::{Event, MAX_ENDPOINTS};

struct Entry {
    addresses: HashSet<SocketAddr>,
    expires: Option<Instant>,
}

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

    /// Replaces a resolved instance atomically and refreshes identical records in place.
    pub(super) fn apply(&mut self, event: Event, now: Instant, local: impl Fn(SocketAddr) -> bool) {
        let (instance, version_ok, addresses, ttl) = match event {
            Event::Goodbye(instance) => {
                self.entries.remove(&instance);
                return;
            }
            Event::Resolved {
                instance,
                version_ok,
                addresses,
                ttl,
            } => (instance, version_ok, addresses, ttl),
        };
        if instance == self.own {
            return;
        }
        let old = self.entries.remove(&instance);
        if !version_ok || ttl.is_some_and(|ttl| ttl.is_zero()) {
            return;
        }

        let available = MAX_ENDPOINTS
            - self
                .entries
                .values()
                .map(|entry| entry.addresses.len())
                .sum::<usize>();
        let mut usable: Vec<_> = addresses
            .into_iter()
            .map(canonical)
            .filter(|address| address.port() != 0 && local(*address))
            .collect();
        usable.sort_unstable();
        usable.dedup();

        if usable.len() > available {
            if !self.full_logged {
                log::debug!("LAN discovery endpoint table reached capacity");
                self.full_logged = true;
            }
            // Keep an existing endpoint ahead of new addresses when the table is full.
            if let Some(old) = &old {
                usable.sort_by_key(|address| !old.addresses.contains(address));
            }
            usable.truncate(available);
        }
        if usable.is_empty() {
            return;
        }

        let addresses: HashSet<_> = usable.into_iter().collect();
        if old.as_ref().is_none_or(|old| old.addresses != addresses) {
            log::debug!("LAN discovery updated {instance:?}: {addresses:?}");
        }
        self.entries.insert(
            instance,
            Entry {
                addresses,
                expires: ttl.map(|ttl| now + ttl),
            },
        );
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

/// IPv4-mapped IPv6 and IPv4 must share the same socket slot and probe cooldown.
fn canonical(address: SocketAddr) -> SocketAddr {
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
            addresses: vec![SocketAddr::from(([192, 0, 2, 1], port)); 2],
            ttl: Some(Duration::from_secs(ttl)),
        }
    }

    #[test]
    fn bounded_table_dedupes_repeats_and_expires_at_the_refreshed_ttl() {
        let start = Instant::now();
        let mut table = Table::new("own");
        for port in 1..=MAX_ENDPOINTS as u16 + 1 {
            table.apply(resolved(&port.to_string(), port, 10), start, |_| true);
        }
        assert_eq!(table.addresses().count(), MAX_ENDPOINTS);
        assert!(table.contains(SocketAddr::from(([192, 0, 2, 1], 1))));
        assert!(!table.contains(SocketAddr::from(([192, 0, 2, 1], MAX_ENDPOINTS as u16 + 1))));

        let refreshed = start + Duration::from_secs(8);
        table.apply(resolved("1", 1, 10), refreshed, |_| true);
        table.retain(start + Duration::from_secs(10), |_| true);
        assert_eq!(table.addresses().count(), 1);
        table.retain(refreshed + Duration::from_secs(10), |_| true);
        assert_eq!(table.addresses().count(), 0);
    }

    #[test]
    fn mapped_ipv4_shares_the_native_ipv4_endpoint() {
        let mut table = Table::new("own");
        let ipv4 = SocketAddr::from(([192, 0, 2, 1], 1234));
        table.apply(
            Event::Resolved {
                instance: "dual".into(),
                version_ok: true,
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
