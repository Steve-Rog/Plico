//! Windows discovery scheduling and its bounded browse/resolve cache.

use std::collections::{HashMap, HashSet, VecDeque};
use std::net::SocketAddr;
use std::sync::atomic::Ordering;
use std::sync::Arc;
use std::time::Duration;

use tokio::sync::mpsc;
use tokio::time::{interval, Instant, Interval, MissedTickBehavior};

use super::super::table::{canonical, oldest_unprotected};
use super::super::{
    Discovery, Event, MutualNames, DROP_LOG_WINDOW, MAX_ADDRESSES, MAX_ENDPOINTS, SERVICE_NAME,
};
use super::native::{BrowseStatus, NativeEvent, Operation, Resolved};
use super::registration::Registration;
use crate::lan::interfaces::Snapshot;

const MAX_RESOLVES: usize = 4;
const CALLBACK_CAPACITY: usize = 128;
const RESOLVE_TICK: Duration = Duration::from_millis(250);
const RESOLVE_WAIT: Duration = Duration::from_secs(3);
const RESOLVE_INTERVAL: Duration = Duration::from_secs(10);
/// The first answers for a new device often carry no address yet, so ask again soon. The limit
/// keeps a broken device from holding the resolve slots.
const ADDRESS_RETRY: Duration = Duration::from_millis(1500);
const MAX_ADDRESS_RETRIES: u8 = 5;
const MAX_PTR_TTL: u64 = 75 * 60;
// Keep enough time for a complete rotation of the bounded resolve queue. A PTR refresh
// cannot keep stale addresses or version data alive if the DNS Client stops resolving them.
const RESOLVED_TTL: Duration = Duration::from_secs(45);

/// A browsed PTR with independently expiring resolved addresses.
struct Candidate {
    pairing: Option<crate::lan::wire::DeviceName>,
    expires: Instant,
    learned: Instant,
    next_resolve: Instant,
    /// Quick retries in a row since the last answer with an address.
    address_retries: u8,
    active: Option<Resolve>,
    addresses: HashMap<SocketAddr, Instant>,
}

impl Candidate {
    /// Keeps the instance through its last live address. The resolve tick emits removals
    /// for individual addresses without expiring the remaining endpoints.
    fn event(&self, instance: String, now: Instant) -> Option<Event> {
        let deadline = self.addresses.values().copied().max()?.min(self.expires);
        Some(Event::Resolved {
            instance,
            version_ok: true,
            pairing: self.pairing.clone(),
            addresses: self.addresses.keys().copied().collect(),
            ttl: Some(deadline.saturating_duration_since(now)),
        })
    }

    /// Brings the next lookup forward while the device has no address, a few times in a row.
    fn schedule_retry(&mut self, now: Instant) {
        if !self.addresses.is_empty() {
            self.address_retries = 0;
        } else if self.address_retries < MAX_ADDRESS_RETRIES {
            self.address_retries += 1;
            self.next_resolve = now + ADDRESS_RETRY;
        }
    }

    /// Addresses expire independently. Mutual addresses win when a result would exceed the cap.
    fn merge(
        &mut self,
        addresses: Vec<SocketAddr>,
        now: Instant,
        mutual: Option<&HashSet<SocketAddr>>,
    ) {
        self.addresses.retain(|_, expiry| *expiry > now);
        for address in addresses {
            self.addresses.insert(address, now + RESOLVED_TTL);
        }
        if self.addresses.len() > MAX_ADDRESSES {
            let mut addresses: Vec<_> = self.addresses.drain().collect();
            addresses.sort_unstable_by_key(|(address, deadline)| {
                (
                    !mutual.is_some_and(|mutual| mutual.contains(&canonical(*address))),
                    std::cmp::Reverse(*deadline),
                    *address,
                )
            });
            self.addresses
                .extend(addresses.into_iter().take(MAX_ADDRESSES));
        }
    }
}

/// A pending one-shot lookup with its native cancellation deadline.
struct Resolve {
    query: Operation,
    deadline: Instant,
}

/// Windows DNS-SD registration and the bounded native browse/resolve state.
pub(in crate::lan::discovery) struct DnsSd {
    tx: mpsc::Sender<NativeEvent>,
    rx: mpsc::Receiver<NativeEvent>,
    tick: Interval,
    own: String,
    registration: Option<Registration>,
    browser: Option<Operation>,
    names: HashMap<String, Candidate>,
    mutual: MutualNames,
    status: Arc<BrowseStatus>,
    report_at: Instant,
    pending: VecDeque<Event>,
    full_logged: bool,
}

impl DnsSd {
    /// Creates an idle backend; `announce` registers and starts browsing.
    pub(in crate::lan::discovery) fn new(mutual: MutualNames) -> Self {
        let (tx, rx) = mpsc::channel(CALLBACK_CAPACITY);
        let mut tick = interval(RESOLVE_TICK);
        tick.set_missed_tick_behavior(MissedTickBehavior::Skip);
        Self {
            tx,
            rx,
            tick,
            own: String::new(),
            registration: None,
            browser: None,
            names: HashMap::new(),
            mutual,
            status: Arc::default(),
            report_at: Instant::now() + DROP_LOG_WINDOW,
            pending: VecDeque::new(),
            full_logged: false,
        }
    }

    /// Expires old hints and pending resolves, then starts the highest-priority due lookups.
    fn resolve_due(&mut self, now: Instant) {
        self.expire(now);
        let active = self
            .names
            .values()
            .filter(|candidate| candidate.active.is_some())
            .count();
        let mutual = self.mutual.borrow();
        let mut due: Vec<_> = self
            .names
            .iter_mut()
            .filter(|(_, candidate)| candidate.active.is_none() && candidate.next_resolve <= now)
            .collect();
        due.sort_unstable_by_key(|(name, candidate)| {
            (!mutual.contains_key(*name), candidate.next_resolve)
        });
        for (instance, candidate) in due.into_iter().take(MAX_RESOLVES - active) {
            candidate.next_resolve = now + RESOLVE_INTERVAL;
            let fullname = format!("{instance}.{SERVICE_NAME}");
            match Operation::resolve(&self.tx, self.status.clone(), &fullname) {
                Ok(query) => {
                    candidate.active = Some(Resolve {
                        query,
                        deadline: now + RESOLVE_WAIT,
                    })
                }
                Err(error) => log::debug!("LAN DNS-SD resolve: {error}"),
            }
        }
    }

    /// Removes expired addresses without discarding other endpoints for the same name.
    fn expire(&mut self, now: Instant) {
        // No Goodbye is needed: `Candidate::event` caps the reported ttl at `expires`, so the
        // shared table drops the same name on its own.
        self.names.retain(|_, candidate| candidate.expires > now);
        for (instance, candidate) in &mut self.names {
            let count = candidate.addresses.len();
            candidate.addresses.retain(|_, expiry| *expiry > now);
            if count != candidate.addresses.len() {
                self.pending.push_back(
                    candidate
                        .event(instance.clone(), now)
                        .unwrap_or_else(|| Event::Goodbye(instance.clone())),
                );
            }
            if candidate
                .active
                .as_ref()
                .is_some_and(|active| active.deadline <= now)
            {
                candidate.active = None;
            }
        }
    }

    /// Dispatches a browse result or a one-shot resolution by its native token.
    fn event(&mut self, event: NativeEvent, now: Instant) -> anyhow::Result<Option<Event>> {
        match event {
            NativeEvent::Status(status) => anyhow::bail!("DNS-SD browse failed ({status})"),
            NativeEvent::Ptr { instance, ttl } => Ok(self.ptr(instance, ttl, now)),
            NativeEvent::Resolved { token, record } => Ok(self.resolved(token, record, now)),
        }
    }

    /// Refreshes a PTR without shortening the lifetime of a protected resolution.
    fn ptr(&mut self, instance: String, ttl: u32, now: Instant) -> Option<Event> {
        if instance == self.own {
            return None;
        }
        if ttl == 0 {
            self.names.remove(&instance);
            return Some(Event::Goodbye(instance));
        }
        let expires = now + Duration::from_secs(u64::from(ttl).min(MAX_PTR_TTL));
        let mutual = self.mutual.borrow();
        if let Some(candidate) = self.names.get_mut(&instance) {
            candidate.expires = if mutual.contains_key(&instance) {
                candidate.expires.max(expires)
            } else {
                expires
            };
            candidate.addresses.retain(|_, expiry| *expiry > now);
            return candidate.event(instance, now);
        }
        if self.names.len() == MAX_ENDPOINTS {
            if !self.full_logged {
                log::debug!("LAN DNS-SD candidate table reached capacity");
                self.full_logged = true;
            }
            let victim =
                oldest_unprotected(self.names.iter().map(|(name, candidate)| {
                    (name, candidate.learned, mutual.contains_key(name))
                }))?;
            self.names.remove(&victim);
            self.pending.push_back(Event::Goodbye(victim));
        }
        self.names.insert(
            instance,
            Candidate {
                pairing: None,
                expires,
                learned: now,
                next_resolve: now,
                address_retries: 0,
                active: None,
                addresses: HashMap::new(),
            },
        );
        None
    }

    /// Merges the matching resolution, preserving confirmed addresses under the per-name cap.
    fn resolved(&mut self, token: usize, record: Option<Resolved>, now: Instant) -> Option<Event> {
        let (instance, candidate) = self.names.iter_mut().find(|(_, candidate)| {
            candidate
                .active
                .as_ref()
                .is_some_and(|active| active.query.ticket.id == token)
        })?;
        if let Some(mut completed) = candidate.active.take() {
            completed.query.active = false;
        }
        if candidate.expires <= now {
            return None;
        }
        let Some(record) = record else {
            candidate.schedule_retry(now);
            return None;
        };
        if !record.version_ok {
            candidate.addresses.clear();
            return Some(Event::Goodbye(instance.clone()));
        }
        let mutual = self.mutual.borrow();
        let protected = mutual.get(instance);
        candidate.pairing = record.pairing;
        candidate.merge(record.addresses, now, protected);
        candidate.schedule_retry(now);
        candidate.event(instance.clone(), now)
    }

    /// Counts callback bursts without cycling the native browse subscription.
    fn tick(&mut self, now: Instant) {
        if now >= self.report_at {
            self.report_at = now + DROP_LOG_WINDOW;
            let dropped = self.status.dropped.swap(0, Ordering::Relaxed);
            if dropped != 0 {
                log::debug!("LAN DNS-SD dropped {dropped} queued callbacks");
            }
        }
        self.resolve_due(now);
    }
}

#[async_trait::async_trait]
impl Discovery for DnsSd {
    async fn announce(
        &mut self,
        instance: &str,
        port: u16,
        snapshot: &Snapshot,
        pairing: Option<&crate::lan::wire::DeviceName>,
    ) -> anyhow::Result<()> {
        self.update_txt(instance, port, snapshot, pairing).await?;
        self.own = instance.to_owned();
        self.browser = Some(Operation::browse(&self.tx, self.status.clone())?);
        Ok(())
    }

    async fn update_txt(
        &mut self,
        instance: &str,
        port: u16,
        snapshot: &Snapshot,
        pairing: Option<&crate::lan::wire::DeviceName>,
    ) -> anyhow::Result<()> {
        let announcement = snapshot
            .announce
            .ok_or_else(|| anyhow::anyhow!("no eligible interface for DNS-SD"))?;
        if let Some(registration) = self.registration.take() {
            registration.withdraw().await?;
        }
        Registration::announce(
            &mut self.registration,
            instance,
            port,
            announcement,
            pairing,
        )
        .await
    }

    async fn browse(&mut self) -> anyhow::Result<Option<Event>> {
        loop {
            let status = self.status.error.load(Ordering::Acquire);
            anyhow::ensure!(status == 0, "DNS-SD browse failed ({status})");
            if let Some(event) = self.pending.pop_front() {
                return Ok(Some(event));
            }
            tokio::select! {
                biased;
                _ = self.tick.tick() => self.tick(Instant::now()),
                event = self.rx.recv() => {
                    let Some(event) = event else { return Ok(None) };
                    if let Some(event) = self.event(event, Instant::now())? {
                        return Ok(Some(event));
                    }
                }
            }
        }
    }

    async fn withdraw(&mut self) {
        if let Some(registration) = self.registration.take() {
            if let Err(error) = registration.withdraw().await {
                log::debug!("LAN DNS-SD withdrawal: {error}");
            }
        }
    }

    fn interfaces_changed(&mut self, snapshot: &Snapshot) -> anyhow::Result<bool> {
        Ok(self
            .registration
            .as_ref()
            .map(|registration| registration.announcement)
            != snapshot.announce)
    }

    fn shutdown(&mut self) {
        self.browser = None;
        self.names.clear();
    }
}

impl Drop for DnsSd {
    fn drop(&mut self) {
        if let Some(registration) = self.registration.take() {
            registration.withdraw_on_drop();
        }
        self.shutdown();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn repeated_ptrs_cannot_keep_a_stale_resolution_alive() {
        let mut backend = DnsSd::new(tokio::sync::watch::channel(Default::default()).1);
        let start = Instant::now();
        let ptr = || NativeEvent::Ptr {
            instance: "peer".to_owned(),
            ttl: 120,
        };
        assert!(backend.event(ptr(), start).unwrap().is_none());
        let candidate = backend.names.get_mut("peer").unwrap();
        candidate
            .addresses
            .insert("192.0.2.5:4680".parse().unwrap(), start + RESOLVED_TTL);

        let near_expiry = start + RESOLVED_TTL - Duration::from_secs(1);
        assert!(matches!(
            backend.event(ptr(), near_expiry).unwrap(),
            Some(Event::Resolved { ttl: Some(ttl), .. }) if ttl == Duration::from_secs(1)
        ));
        assert!(backend
            .event(ptr(), start + RESOLVED_TTL)
            .unwrap()
            .is_none());
    }

    #[tokio::test]
    async fn resolve_events_match_tokens_merge_addresses_and_reject_wrong_versions() {
        let mut backend = DnsSd::new(tokio::sync::watch::channel(Default::default()).1);
        let now = Instant::now();
        let name = "peer".to_owned();
        backend
            .event(
                NativeEvent::Ptr {
                    instance: name.clone(),
                    ttl: 120,
                },
                now,
            )
            .unwrap();
        let first = "192.0.2.1:4680".parse().unwrap();
        let second = "[fe80::a%2]:4680".parse().unwrap();
        for (address, valid) in [(first, true), (second, true), (second, false)] {
            let query = Operation::new(&backend.tx, Some("peer"), None);
            let token = query.ticket.id;
            let candidate = backend.names.get_mut(&name).unwrap();
            candidate.active = Some(Resolve {
                query,
                deadline: now + RESOLVE_WAIT,
            });
            let wrong = backend
                .event(
                    NativeEvent::Resolved {
                        token: 0,
                        record: None,
                    },
                    now,
                )
                .unwrap();
            assert!(wrong.is_none());
            assert!(backend.names[&name].active.is_some());

            let event = backend
                .event(
                    NativeEvent::Resolved {
                        token,
                        record: Some(Resolved {
                            version_ok: valid,
                            pairing: None,
                            addresses: vec![address],
                        }),
                    },
                    now,
                )
                .unwrap();
            assert!(backend.names[&name].active.is_none());
            if !valid {
                assert!(matches!(event, Some(Event::Goodbye(instance)) if instance == name));
                assert!(backend.names[&name].addresses.is_empty());
            } else {
                assert!(matches!(event, Some(Event::Resolved { .. })));
                assert!(backend.names[&name].addresses.contains_key(&first));
                assert!(backend.names[&name].addresses.contains_key(&address));
            }
        }
    }

    /// Completes the pending lookup of `peer` with the given addresses.
    fn answer(backend: &mut DnsSd, addresses: Option<Vec<SocketAddr>>, now: Instant) {
        let query = Operation::new(&backend.tx, Some("peer"), None);
        let token = query.ticket.id;
        let candidate = backend.names.get_mut("peer").unwrap();
        candidate.next_resolve = now + RESOLVE_INTERVAL;
        candidate.active = Some(Resolve {
            query,
            deadline: now + RESOLVE_WAIT,
        });
        let record = addresses.map(|addresses| Resolved {
            version_ok: true,
            pairing: None,
            addresses,
        });
        backend.resolved(token, record, now);
    }

    #[tokio::test]
    async fn answers_without_an_address_are_asked_again_soon_a_few_times() {
        let mut backend = DnsSd::new(tokio::sync::watch::channel(Default::default()).1);
        let now = Instant::now();
        backend.ptr("peer".to_owned(), 120, now);
        let next = |backend: &DnsSd| backend.names["peer"].next_resolve - now;

        for attempt in 0..MAX_ADDRESS_RETRIES {
            let empty = (attempt % 2 == 0).then(Vec::new);
            answer(&mut backend, empty, now);
            assert_eq!(next(&backend), ADDRESS_RETRY);
        }
        answer(&mut backend, Some(Vec::new()), now);
        assert_eq!(next(&backend), RESOLVE_INTERVAL);

        answer(
            &mut backend,
            Some(vec!["192.0.2.1:4680".parse().unwrap()]),
            now,
        );
        assert_eq!(next(&backend), RESOLVE_INTERVAL);
        backend.names.get_mut("peer").unwrap().addresses.clear();
        answer(&mut backend, None, now);
        assert_eq!(next(&backend), ADDRESS_RETRY);
    }

    #[tokio::test]
    async fn replayed_ptr_and_resolution_keep_mutual_addresses_under_the_caps() {
        let (mutual, rx) = tokio::sync::watch::channel(Default::default());
        let mut backend = DnsSd::new(rx);
        let now = Instant::now();
        let name = "peer".to_owned();
        let protected = "192.0.2.1:4680".parse().unwrap();
        mutual.send_replace([(name.clone(), HashSet::from([protected]))].into());
        backend.ptr(name.clone(), u32::MAX, now);
        let candidate = backend.names.get_mut(&name).unwrap();
        assert_eq!(candidate.expires, now + Duration::from_secs(MAX_PTR_TTL));
        candidate.addresses.insert(protected, now + RESOLVED_TTL);

        let next = now + Duration::from_secs(1);
        assert!(matches!(
            backend.ptr(name.clone(), 1, next),
            Some(Event::Resolved { ttl: Some(ttl), .. }) if ttl == RESOLVED_TTL - Duration::from_secs(1)
        ));
        let candidate = backend.names.get_mut(&name).unwrap();
        let addresses = (10..20)
            .map(|ip| SocketAddr::from(([192, 0, 2, ip], 4680)))
            .collect();
        candidate.merge(addresses, next, Some(&HashSet::from([protected])));
        assert_eq!(candidate.addresses.len(), MAX_ADDRESSES);
        assert_eq!(candidate.addresses[&protected], now + RESOLVED_TTL);
    }

    #[tokio::test]
    async fn native_name_eviction_protects_mutual_instances() {
        let (mutual, rx) = tokio::sync::watch::channel(Default::default());
        let mut backend = DnsSd::new(rx);
        let start = Instant::now();
        mutual.send_replace([("peer0".to_owned(), HashSet::new())].into());
        for index in 0..=MAX_ENDPOINTS {
            backend
                .event(
                    NativeEvent::Ptr {
                        instance: format!("peer{index}"),
                        ttl: 120,
                    },
                    start + Duration::from_millis(index as u64),
                )
                .unwrap();
        }
        assert_eq!(backend.names.len(), MAX_ENDPOINTS);
        assert!(backend.names.contains_key("peer0"));
        assert!(!backend.names.contains_key("peer1"));
        assert!(
            matches!(backend.pending.pop_front(), Some(Event::Goodbye(name)) if name == "peer1")
        );
    }
}
