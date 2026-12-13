//! DNS-SD supplies candidate socket addresses. Only delivery TLS can identify them.

#[cfg(target_os = "windows")]
mod dnssd;
#[cfg(target_os = "macos")]
mod mdns;
#[cfg(test)]
pub(super) mod memory;
mod table;

use std::collections::{HashMap, HashSet};
use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Duration;

use ring::rand::{SecureRandom, SystemRandom};
use tokio::sync::{mpsc, watch};
use tokio::task::{Id, JoinError, JoinHandle, JoinSet};
use tokio::time::{interval, sleep, timeout, Instant, MissedTickBehavior};

use self::table::Table;
use super::authorization::Authorization;
use super::delivery::DeliveryEndpoint;
use super::identity::DeviceId;
use super::interfaces::{LocalPeer, Snapshot, Snapshots};
use super::tls::Recognition;
use crate::core::sync::RwLockExt;

const SERVICE_NAME: &str = "_plico._tcp.local";
#[cfg(target_os = "macos")]
const SERVICE: &str = "_plico._tcp.local.";
const VERSION: &str = "1";
const MAX_DNS_NAME: usize = 255;
const MAX_ENDPOINTS: usize = 32;
const MAX_ADDRESSES: usize = 4;
const MAX_PROBES: usize = 4;
const MAX_COOLDOWNS: usize = MAX_ENDPOINTS * 2;
const PROBE_INTERVAL: Duration = Duration::from_secs(30);
// Allow one full probe interval of scheduling slack before dropping a confirmation.
const RECOGNITION_TTL: Duration = Duration::from_secs(PROBE_INTERVAL.as_secs() * 2);
const REFRESH: Duration = Duration::from_millis(500);
const WITHDRAW_WAIT: Duration = Duration::from_secs(2);
const INITIAL_BACKOFF: Duration = Duration::from_secs(5);
const MAX_BACKOFF: Duration = Duration::from_secs(60);
const EVENT_CAPACITY: usize = 256;

/// A versioned endpoint hint or removal reported by a DNS-SD backend.
pub(super) enum Event {
    Resolved {
        instance: String,
        version_ok: bool,
        addresses: Vec<SocketAddr>,
        /// The native TTL, or the backend's own cache expiry via Goodbye.
        ttl: Option<Duration>,
    },
    Goodbye(String),
}

/// Only accepts names under the local Plico service and bounds the table's key size.
fn instance_key(fullname: &str) -> Option<String> {
    if fullname.len() > MAX_DNS_NAME {
        return None;
    }
    let lower = fullname.trim_end_matches('.').to_ascii_lowercase();
    let instance = lower.strip_suffix(SERVICE_NAME)?.strip_suffix('.')?;
    (!instance.is_empty()).then_some(instance.to_owned())
}

/// The driver owns one backend from announcement through withdrawal and query cancellation.
#[async_trait::async_trait]
pub(super) trait Discovery: Send {
    /// Starts advertising and opens the browse stream for the bound listener.
    async fn announce(
        &mut self,
        instance: &str,
        port: u16,
        snapshot: &Snapshot,
    ) -> anyhow::Result<()>;
    /// Reads the next hint. This operation must be cancellation-safe.
    async fn browse(&mut self) -> anyhow::Result<Option<Event>>;
    /// Requests a goodbye and allows time for the backend to confirm it.
    async fn withdraw(&mut self);
    /// Stops browse and resolve work and releases backend resources.
    fn shutdown(&mut self);
    /// Refreshes discovery scope and reports whether the registration needs replacing.
    fn interfaces_changed(&mut self, _snapshot: &Snapshot) -> anyhow::Result<bool> {
        Ok(false)
    }
}

type MutualNames = watch::Receiver<HashSet<String>>;
pub(super) type Factory =
    Arc<dyn Fn(MutualNames) -> anyhow::Result<Box<dyn Discovery>> + Send + Sync>;

/// Uses the native backend for the current desktop platform.
pub(super) fn native_factory() -> Factory {
    #[cfg(target_os = "macos")]
    let factory: Factory = Arc::new(|_| Ok(Box::new(mdns::Mdns::new()?)));
    #[cfg(target_os = "windows")]
    let factory: Factory = Arc::new(|mutual| Ok(Box::new(dnssd::DnsSd::new(mutual))));
    factory
}

/// Running discovery and the last coalesced set of mutually authenticated peers.
pub(super) struct DiscoveryRun {
    stop: watch::Sender<bool>,
    online: watch::Receiver<HashSet<DeviceId>>,
    task: JoinHandle<()>,
}

impl DiscoveryRun {
    /// Starts discovery after the delivery socket is listening.
    pub(super) fn start(
        port: u16,
        local: LocalPeer,
        endpoint: Arc<DeliveryEndpoint>,
        authorization: Arc<Authorization>,
        changed: watch::Sender<()>,
        factory: Factory,
        interfaces: Snapshots,
    ) -> Self {
        let (stop, signal) = watch::channel(false);
        let (presence, online) = watch::channel(HashSet::new());
        let task = tokio::spawn(async move {
            let mut random = [0; 8];
            if SystemRandom::new().fill(&mut random).is_err() {
                log::warn!("LAN discovery could not generate an instance name");
                return;
            }
            let instance = format!("p{}", hex::encode(random));
            let (events, incoming) = mpsc::channel(EVENT_CAPACITY);
            let (generation, current) = watch::channel(0_u64);
            let (mutual, recognized) = watch::channel(HashSet::new());
            let mut driver = Driver {
                instance: &instance,
                port,
                factory,
                signal: signal.clone(),
                interfaces: interfaces.clone(),
                events,
                generation,
                recognized,
            };
            let run = Run {
                local,
                endpoint,
                authorization,
                changed,
                presence,
                signal,
                interfaces,
                mutual,
            };
            tokio::join!(driver.restart(), run.process(&instance, incoming, current));
        });
        Self { stop, online, task }
    }

    pub(super) fn online(&self) -> HashSet<DeviceId> {
        self.online.borrow().clone()
    }

    /// Requests a goodbye and joins the worker before the listener is closed.
    pub(super) async fn stop(mut self) {
        self.stop.send_replace(true);
        if timeout(WITHDRAW_WAIT, &mut self.task).await.is_err() {
            log::warn!("LAN discovery shutdown timed out");
        }
    }
}

impl Drop for DiscoveryRun {
    fn drop(&mut self) {
        self.task.abort();
    }
}

/// Drains native events independently from interface enumeration, expiry and TLS probing.
struct Driver<'a> {
    instance: &'a str,
    port: u16,
    factory: Factory,
    signal: watch::Receiver<bool>,
    interfaces: Snapshots,
    events: mpsc::Sender<(u64, Event)>,
    generation: watch::Sender<u64>,
    recognized: MutualNames,
}

impl Driver<'_> {
    /// Recreates failed backends with bounded backoff. Network changes can rebind immediately.
    async fn restart(&mut self) {
        // Wait for the shared monitor's first refresh, without delaying listener startup.
        tokio::select! {
            biased;
            _ = self.signal.changed() => return,
            result = self.interfaces.changed() => {
                if result.is_err() { return; }
            }
        }
        let mut backoff = INITIAL_BACKOFF;
        while !*self.signal.borrow() {
            let mut active_since = None;
            let result = match (self.factory)(self.recognized.clone()) {
                Ok(mut backend) => {
                    let result = self.drain(backend.as_mut(), &mut active_since).await;
                    self.generation
                        .send_modify(|current| *current = current.wrapping_add(1));
                    backend.withdraw().await;
                    backend.shutdown();
                    result
                }
                Err(error) => Err(error),
            };
            if *self.signal.borrow() {
                return;
            }
            let Err(error) = result else {
                backoff = INITIAL_BACKOFF;
                continue;
            };
            if active_since.is_some_and(|started: Instant| started.elapsed() >= INITIAL_BACKOFF) {
                backoff = INITIAL_BACKOFF;
            }
            log::warn!(
                "LAN discovery restarting in {}s: {error:#}",
                backoff.as_secs()
            );
            tokio::select! {
                biased;
                _ = self.signal.changed() => return,
                () = sleep(backoff) => {}
            }
            backoff = (backoff * 2).min(MAX_BACKOFF);
        }
    }

    /// Forwards published records without waiting on the consumer or probing a socket.
    async fn drain(
        &mut self,
        backend: &mut dyn Discovery,
        active_since: &mut Option<Instant>,
    ) -> anyhow::Result<()> {
        let snapshot = self
            .interfaces
            .borrow_and_update()
            .clone()
            .unwrap_or_default();
        tokio::select! {
            biased;
            _ = self.signal.changed() => return Ok(()),
            result = backend.announce(self.instance, self.port, &snapshot) => result?,
        }
        *active_since = Some(Instant::now());
        let generation = *self.generation.borrow();
        loop {
            tokio::select! {
                biased;
                _ = self.signal.changed() => return Ok(()),
                changed = self.interfaces.changed() => {
                    if changed.is_err() {
                        return Ok(());
                    }
                    if let Some(snapshot) = self.interfaces.borrow_and_update().as_ref() {
                        if backend.interfaces_changed(snapshot)? {
                            return Ok(());
                        }
                    }
                }
                result = backend.browse() => {
                    let event = result?.ok_or_else(|| anyhow::anyhow!("browse event stream closed"))?;
                    self.events.try_send((generation, event))
                        .map_err(|error| anyhow::anyhow!("could not forward browse event: {}", if matches!(error, mpsc::error::TrySendError::Full(_)) { "queue full" } else { "consumer stopped" }))?;
                    // The mDNS receiver can stay ready through a burst. Give the
                    // processor a poll before it reaches the handoff limit.
                    if self.events.capacity() <= EVENT_CAPACITY / 2 {
                        tokio::task::yield_now().await;
                    }
                }
            }
        }
    }
}

/// Applies scoped records and maintains probe and presence state across backend restarts.
struct Run {
    local: LocalPeer,
    endpoint: Arc<DeliveryEndpoint>,
    authorization: Arc<Authorization>,
    changed: watch::Sender<()>,
    presence: watch::Sender<HashSet<DeviceId>>,
    signal: watch::Receiver<bool>,
    interfaces: Snapshots,
    mutual: watch::Sender<HashSet<String>>,
}

impl Run {
    /// Polls probe completions, current scope and expiry without slowing the backend.
    async fn process(
        mut self,
        instance: &str,
        mut events: mpsc::Receiver<(u64, Event)>,
        mut generation: watch::Receiver<u64>,
    ) {
        let mut table = Table::new(instance);
        let mut probes = Probes::default();
        let mut tick = interval(REFRESH);
        tick.set_missed_tick_behavior(MissedTickBehavior::Skip);
        let mut last_scope = self.interfaces.borrow().clone().unwrap_or_default();

        loop {
            tokio::select! {
                biased;
                _ = self.signal.changed() => return,
                result = generation.changed() => {
                    if result.is_err() { return; }
                    table.clear();
                    probes.identified.clear();
                    probes.running.abort_all();
                    probes.pending.clear();
                    self.mutual.send_replace(HashSet::new());
                    self.publish(HashSet::new());
                }
                _ = tick.tick() => {
                    let now = Instant::now();
                    let current = self.interfaces.borrow().clone();
                    if let Some(snapshot) = current {
                        last_scope = snapshot;
                        table.retain(now, |address| last_scope.allows_probe(address, self.local));
                        probes.advance(&table, now, &self.authorization, &self.endpoint);
                    } else {
                        table.retain(now, |_| true);
                    }
                    self.publish(probes.online(&table, &self.authorization, now));
                    self.update_mutual(&table, &probes);
                }
                result = probes.running.join_next_with_id(), if !probes.running.is_empty() => {
                    if let Some(result) = result {
                        probes.finish(result);
                        self.update_mutual(&table, &probes);
                    }
                }
                event = events.recv() => {
                    let Some((source, event)) = event else { return };
                    if source != *generation.borrow() {
                        continue;
                    }
                    if let Some(current) = self.interfaces.borrow().clone() {
                        last_scope = current;
                    }
                    let now = Instant::now();
                    table.apply_protected(event, now,
                        |address| last_scope.allows_probe(address, self.local),
                        |address| probes.mutual_device(address, &self.authorization, now).is_some());
                    self.update_mutual(&table, &probes);
                }
            }
        }
    }

    fn update_mutual(&self, table: &Table, probes: &Probes) {
        let now = Instant::now();
        self.mutual.send_if_modified(|previous| {
            let current = table.protected_names(|address| {
                probes
                    .mutual_device(address, &self.authorization, now)
                    .is_some()
            });
            if *previous == current {
                return false;
            }
            *previous = current;
            true
        });
    }

    fn publish(&self, online: HashSet<DeviceId>) {
        if self.presence.send_if_modified(|previous| {
            if *previous == online {
                return false;
            }
            *previous = online;
            true
        }) {
            self.changed.send_replace(());
        }
    }
}

/// Bounded endpoint probes and their authenticated, in-memory recognition hints.
#[derive(Default)]
struct Probes {
    attempts: HashMap<SocketAddr, Instant>,
    identified: HashMap<SocketAddr, (Recognition, Instant)>,
    running: JoinSet<Option<Recognition>>,
    pending: HashMap<Id, SocketAddr>,
}

impl Probes {
    /// Keeps the throttle across goodbye/reappearance and aliases, with a fixed memory budget.
    fn advance(
        &mut self,
        table: &Table,
        now: Instant,
        authorization: &Authorization,
        endpoint: &Arc<DeliveryEndpoint>,
    ) {
        self.attempts.retain(|_, deadline| *deadline > now);
        self.identified.retain(|address, (result, expires)| {
            *expires > now
                && table.contains(*address)
                && authorization.find(device(result)).is_some()
        });
        if authorization.trusted_spkis().read_or_recover().is_empty() {
            return;
        }

        for address in table.addresses() {
            if self.running.len() == MAX_PROBES || self.attempts.len() == MAX_COOLDOWNS {
                break;
            }
            if self.attempts.contains_key(&address)
                || self.pending.values().any(|pending| *pending == address)
            {
                continue;
            }

            self.attempts.insert(address, now + PROBE_INTERVAL);
            let endpoint = endpoint.clone();
            let task = self
                .running
                .spawn(async move { endpoint.identify(address).await });
            self.pending.insert(task.id(), address);
        }
    }

    /// Takes the task out of pending even when it did not return a result.
    fn finish(&mut self, joined: Result<(Id, Option<Recognition>), JoinError>) {
        match joined {
            Ok((id, result)) => {
                if let Some(address) = self.pending.remove(&id) {
                    if let Some(result) = result {
                        self.identified
                            .insert(address, (result, Instant::now() + RECOGNITION_TTL));
                    } else {
                        self.identified.remove(&address);
                    }
                }
            }
            Err(error) => {
                let address = self.pending.remove(&error.id());
                log::debug!("LAN identification task ended at {address:?}: {error}");
            }
        }
    }

    /// Returns mutual recognition only while its TLS confirmation is fresh and locally trusted.
    fn mutual_device(
        &self,
        address: SocketAddr,
        authorization: &Authorization,
        now: Instant,
    ) -> Option<&DeviceId> {
        match self.identified.get(&address) {
            Some((Recognition::Mutual(device), expires))
                if *expires > now && authorization.find(device).is_some() =>
            {
                Some(device)
            }
            _ => None,
        }
    }

    fn online(
        &self,
        table: &Table,
        authorization: &Authorization,
        now: Instant,
    ) -> HashSet<DeviceId> {
        self.identified
            .keys()
            .filter_map(|address| {
                if !table.contains(*address) {
                    return None;
                }
                self.mutual_device(*address, authorization, now).cloned()
            })
            .collect()
    }
}

fn device(result: &Recognition) -> &DeviceId {
    match result {
        Recognition::Mutual(device) | Recognition::OneSided(device) => device,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::{test_support::memory_pool, DatabaseState};
    use crate::lan::keystore::memory::MemoryKeyStore;
    use crate::lan::tls::tests::identity;
    use crate::lan::wire::DeviceName;
    use crate::lan::{identity::DeviceIdentity, PeerRecord};
    use crate::settings::Clipboard;

    #[test]
    fn instance_key_checks_case_suffix_and_length() {
        assert_eq!(
            instance_key("PEER._PLICo._TCP.LOCAL.").as_deref(),
            Some("peer")
        );
        assert_eq!(
            instance_key("peer._plico._tcp.local").as_deref(),
            Some("peer")
        );
        for invalid in [
            "",
            "._plico._tcp.local.",
            "_plico._tcp.local.",
            "peer._other._tcp.local.",
            "peer._plico._tcp.local.example",
            "peer-plico._tcp.local.",
        ] {
            assert!(instance_key(invalid).is_none());
        }
        let oversized = format!("{}.{SERVICE_NAME}", "a".repeat(MAX_DNS_NAME));
        assert!(instance_key(&oversized).is_none());
    }

    #[tokio::test]
    async fn aborted_probe_releases_pending_address() {
        let mut probes = Probes::default();
        let task = probes.running.spawn(std::future::pending());
        let address = "192.0.2.1:1234".parse().unwrap();
        probes.pending.insert(task.id(), address);
        task.abort();
        let result = probes.running.join_next_with_id().await.unwrap();
        assert!(result.is_err());
        probes.finish(result);
        assert!(probes.pending.is_empty());
    }

    #[tokio::test]
    async fn probe_budget_and_cooldown_survive_repeated_names_and_goodbyes() {
        let temporary = tempfile::tempdir().unwrap();
        let peer = identity().unwrap();
        let local = DeviceIdentity::load_or_create(&MemoryKeyStore::default()).unwrap();
        let auth = Arc::new(Authorization::open(temporary.path()).unwrap());
        auth.save_peer(PeerRecord {
            device_id: peer.device_id().clone(),
            spki: *peer.spki(),
            name: DeviceName::try_from("Synthetic DNS peer".to_owned()).unwrap(),
            paired_at: chrono::Utc::now(),
            receive_enabled: true,
        })
        .await
        .unwrap();
        let endpoint = Arc::new(
            DeliveryEndpoint::new(
                &local,
                auth.clone(),
                DatabaseState::new(memory_pool().await),
                Clipboard::default,
                |_| {},
            )
            .unwrap(),
        );

        let memory = memory::Memory::default();
        let mut backend = memory.backend();
        backend
            .announce("own", 4321, &Snapshot::default())
            .await
            .unwrap();
        assert_eq!(memory.announcement(), Some(("own".to_owned(), 4321)));
        let start = Instant::now();
        let mut table = Table::new("own");
        for port in 1..=5 {
            memory.resolve(
                &format!("peer{port}"),
                SocketAddr::from(([127, 0, 0, 1], port)),
            );
            table.apply(backend.browse().await.unwrap().unwrap(), start, |_| true);
        }
        let mut probes = Probes::default();
        probes.advance(&table, start, &auth, &endpoint);
        assert_eq!(probes.running.len(), MAX_PROBES);

        let address = *probes.attempts.keys().next().unwrap();
        probes.running.shutdown().await;
        probes.pending.clear();
        for port in 1..=5 {
            memory.goodbye(&format!("peer{port}"));
            table.apply(backend.browse().await.unwrap().unwrap(), start, |_| true);
        }
        memory.resolve("alias", address);
        table.apply(backend.browse().await.unwrap().unwrap(), start, |_| true);
        probes.advance(&table, start + Duration::from_secs(29), &auth, &endpoint);
        assert!(probes.running.is_empty());
        probes.advance(&table, start + PROBE_INTERVAL, &auth, &endpoint);
        assert_eq!(probes.running.len(), 1);
        let replacement = SocketAddr::new("127.0.0.2".parse().unwrap(), address.port() + 10);
        memory.resolve("alias", replacement);
        table.apply(backend.browse().await.unwrap().unwrap(), start, |_| true);
        probes.advance(&table, start + PROBE_INTERVAL, &auth, &endpoint);
        assert!(probes
            .pending
            .values()
            .any(|address| *address == replacement));
        probes.identified.insert(
            replacement,
            (
                Recognition::OneSided(peer.device_id().clone()),
                start + RECOGNITION_TTL,
            ),
        );
        assert!(probes.online(&table, &auth, start).is_empty());
        probes.identified.insert(
            replacement,
            (
                Recognition::Mutual(peer.device_id().clone()),
                start + RECOGNITION_TTL,
            ),
        );
        assert_eq!(
            probes.online(&table, &auth, start),
            HashSet::from([peer.device_id().clone()])
        );

        assert!(probes
            .online(&table, &auth, start + RECOGNITION_TTL)
            .is_empty());

        probes.running.shutdown().await;
        backend.withdraw().await;
        backend.shutdown();
        assert!(memory.announcement().is_none());
    }
}
