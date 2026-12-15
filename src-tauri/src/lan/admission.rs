//! Decides which connections may start a TLS handshake while nobody has proved a key yet.
//!
//! A place here is only a turn in the queue: the key check in `tls` decides who gets in. Strangers
//! on the same network can fill their own share, never the part kept for paired devices.

use std::collections::HashMap;
use std::net::{IpAddr, Ipv6Addr};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use tokio::time::Instant;

use crate::core::sync::LockExt;

/// Connections allowed to perform TLS at once.
pub(super) const MAX_HANDSHAKES: usize = 8;
/// Places only an address that recently proved a paired key can take.
const RESERVED: usize = 2;
/// Places one source may hold.
const MAX_PER_SOURCE: usize = 2;
/// One deadline from accept to the end of the handshake, or to the first message when pairing.
pub(super) const ADMISSION_TIMEOUT: Duration = Duration::from_secs(4);
/// Paired devices that are online identify each other every 30 seconds, which renews the proof.
const PROOF_TTL: Duration = Duration::from_secs(10 * 60);
/// Bounds the memory a paired device with changing addresses can use.
const MAX_PROOFS: usize = 64;

/// Places held by connections whose handshake has not finished.
#[derive(Clone, Default)]
pub(super) struct Admission(Arc<Mutex<State>>);

#[derive(Default)]
struct State {
    held: HashMap<IpAddr, usize>,
    strangers: usize,
    proofs: HashMap<IpAddr, Instant>,
}

/// One admitted connection. Its place is free again once this is dropped.
pub(super) struct Entry {
    admission: Admission,
    ip: IpAddr,
    place: Place,
    deadline: Instant,
    proved: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Place {
    key: IpAddr,
    stranger: bool,
}

impl Admission {
    /// Takes a place for a new connection, or refuses it when its share is full.
    pub(super) fn enter(&self, ip: IpAddr) -> Option<Entry> {
        let ip = ip.to_canonical();
        let now = Instant::now();
        let place = self.0.lock_or_recover().take(ip, now)?;
        Some(Entry {
            admission: self.clone(),
            ip,
            place,
            deadline: now + ADMISSION_TIMEOUT,
            proved: false,
        })
    }

    /// Remembers an address where a paired device has just proved its key.
    pub(super) fn prove(&self, ip: IpAddr) {
        self.0
            .lock_or_recover()
            .prove(ip.to_canonical(), Instant::now());
    }

    #[cfg(test)]
    pub(super) fn is_empty(&self) -> bool {
        self.0.lock_or_recover().held.is_empty()
    }
}

impl State {
    fn take(&mut self, ip: IpAddr, now: Instant) -> Option<Place> {
        let stranger = self
            .proofs
            .get(&ip)
            .is_none_or(|proved| now.duration_since(*proved) >= PROOF_TTL);
        // A proved address counts alone, so strangers on its IPv6 network cannot use up its share.
        let key = if stranger { source(ip) } else { ip };
        let share_full = stranger && self.strangers >= MAX_HANDSHAKES - RESERVED;
        if share_full
            || self.held.values().sum::<usize>() >= MAX_HANDSHAKES
            || self.held.get(&key).is_some_and(|n| *n >= MAX_PER_SOURCE)
        {
            return None;
        }

        *self.held.entry(key).or_default() += 1;
        self.strangers += usize::from(stranger);
        Some(Place { key, stranger })
    }

    fn release(&mut self, place: Place) {
        self.strangers -= usize::from(place.stranger);
        if let Some(count) = self.held.get_mut(&place.key) {
            *count -= 1;
            if *count == 0 {
                self.held.remove(&place.key);
            }
        }
    }

    fn prove(&mut self, ip: IpAddr, now: Instant) {
        self.proofs
            .retain(|_, proved| now.duration_since(*proved) < PROOF_TTL);
        if self.proofs.len() >= MAX_PROOFS && !self.proofs.contains_key(&ip) {
            let oldest = self.proofs.iter().min_by_key(|(_, proved)| **proved);
            if let Some(oldest) = oldest.map(|(ip, _)| *ip) {
                self.proofs.remove(&oldest);
            }
        }
        self.proofs.insert(ip, now);
    }
}

impl Entry {
    /// Who is asking, as `source` groups addresses.
    pub(super) fn source(&self) -> IpAddr {
        source(self.ip)
    }

    pub(super) fn deadline(&self) -> Instant {
        self.deadline
    }

    /// Ends the handshake of a paired device and remembers its address.
    pub(super) fn prove(mut self) {
        self.proved = true;
        self.admission.prove(self.ip);
    }
}

impl Drop for Entry {
    /// An address that stops proving its key loses the reserved places. Otherwise a stranger that
    /// relays one identification to a paired device would keep them.
    fn drop(&mut self) {
        let mut state = self.admission.0.lock_or_recover();
        state.release(self.place);
        if !self.proved {
            state.proofs.remove(&self.ip);
        }
    }
}

/// One computer can use any address of its IPv6 /64, so the whole network counts as one source.
fn source(ip: IpAddr) -> IpAddr {
    match ip {
        IpAddr::V4(_) => ip,
        IpAddr::V6(ip) => Ipv6Addr::from_bits(ip.to_bits() & (u128::MAX << 64)).into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ip(value: &str) -> IpAddr {
        value.parse().unwrap()
    }

    fn v4(host: usize) -> IpAddr {
        ip(&format!("192.0.2.{host}"))
    }

    #[test]
    fn each_source_holds_a_bounded_number_of_places() {
        let admission = Admission::default();
        let held: Vec<_> = (0..MAX_PER_SOURCE)
            .map(|_| admission.enter(v4(1)).unwrap())
            .collect();
        assert!(admission.enter(v4(1)).is_none());
        assert!(admission.enter(ip("::ffff:192.0.2.1")).is_none());
        let other = admission.enter(v4(2)).unwrap();

        drop(held);
        assert!(admission.enter(v4(1)).is_some());
        drop(other);
        assert!(admission.is_empty());
        assert_eq!(admission.0.lock_or_recover().strangers, 0);
    }

    #[test]
    fn addresses_of_one_ipv6_network_count_as_one_source() {
        let admission = Admission::default();
        let _held: Vec<_> = (1..=MAX_PER_SOURCE)
            .map(|host| admission.enter(ip(&format!("2001:db8::{host:x}"))).unwrap())
            .collect();

        assert!(admission.enter(ip("2001:db8::ffff:1")).is_none());
        let elsewhere = admission.enter(ip("2001:db8:0:1::1")).unwrap();
        assert_eq!(elsewhere.source(), ip("2001:db8:0:1::"));
    }

    #[test]
    fn strangers_never_take_the_places_kept_for_paired_devices() {
        let admission = Admission::default();
        admission.prove(v4(200));
        admission.prove(ip("2001:db8::200"));
        let strangers: Vec<_> = (1..=MAX_HANDSHAKES)
            .filter_map(|host| admission.enter(v4(host)))
            .collect();
        assert_eq!(strangers.len(), MAX_HANDSHAKES - RESERVED);

        let _paired = admission.enter(v4(200)).unwrap();
        let _other = admission.enter(ip("2001:db8::200")).unwrap();
        assert!(admission.enter(v4(200)).is_none());
    }

    #[test]
    fn a_paired_device_is_not_counted_with_strangers_of_its_ipv6_network() {
        let admission = Admission::default();
        admission.prove(ip("fe80::200"));
        let _strangers = [
            admission.enter(ip("fe80::1")).unwrap(),
            admission.enter(ip("fe80::2")).unwrap(),
        ];
        assert!(admission.enter(ip("fe80::3")).is_none());
        assert!(admission.enter(ip("fe80::200")).is_some());
    }

    #[test]
    fn an_address_keeps_its_proof_only_while_it_proves_the_key() {
        let admission = Admission::default();
        admission.prove(v4(200));
        admission.enter(v4(200)).unwrap().prove();
        let again = admission.enter(v4(200)).unwrap();
        assert!(!again.place.stranger);

        drop(again);
        assert!(admission.enter(v4(200)).unwrap().place.stranger);
    }

    #[test]
    fn a_proof_expires_and_the_list_of_proofs_is_bounded() {
        let start = Instant::now();
        let mut state = State::default();
        state.prove(v4(1), start);
        let fresh = state.take(v4(1), start).unwrap();
        assert!(!fresh.stranger);
        assert!(state.take(v4(1), start + PROOF_TTL).unwrap().stranger);

        for host in 0..=MAX_PROOFS {
            state.prove(v4(host), start + Duration::from_secs(host as u64));
        }
        assert_eq!(state.proofs.len(), MAX_PROOFS);
        assert!(!state.proofs.contains_key(&v4(0)));
        assert!(state.proofs.contains_key(&v4(MAX_PROOFS)));
    }
}
