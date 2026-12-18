//! DNS-SD supplies candidate socket addresses. Only delivery TLS can identify them.

#[cfg(target_os = "windows")]
mod dnssd;
mod heal;
#[cfg(target_os = "macos")]
mod mdns;
#[cfg(test)]
pub(super) mod memory;
mod table;

use std::collections::{HashMap, HashSet};
use std::net::SocketAddr;
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::Arc;
use std::time::Duration;

use rand::seq::SliceRandom;
use ring::rand::{SecureRandom, SystemRandom};
use tokio::sync::{mpsc, watch};
use tokio::task::{Id, JoinError, JoinHandle, JoinSet};
use tokio::time::{interval, sleep, timeout, Instant, MissedTickBehavior};

use self::heal::Heal;
use self::table::Table;
use super::authorization::Authorization;
use super::delivery::DeliveryEndpoint;
use super::identity::DeviceId;
use super::interfaces::{LocalPeer, Snapshot, Snapshots};
use super::pairing::PairingCandidate;
use super::tls::Recognition;
use super::wire::DeviceName;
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
const SCOPE_TICK: Duration = Duration::from_millis(500);
const WITHDRAW_WAIT: Duration = Duration::from_secs(2);
const INITIAL_BACKOFF: Duration = Duration::from_secs(5);
const MAX_BACKOFF: Duration = Duration::from_secs(60);
const HEALTHY_SESSION: Duration = Duration::from_secs(60);
const DROP_LOG_WINDOW: Duration = Duration::from_secs(5);
const EVENT_CAPACITY: usize = 256;

/// A versioned endpoint hint or removal reported by a DNS-SD backend.
pub(super) enum Event {
    Resolved {
        instance: String,
        version_ok: bool,
        pairing: Option<DeviceName>,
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
        pairing: Option<&DeviceName>,
    ) -> anyhow::Result<()>;
    /// Changes only the advertisement for the existing instance and bound port.
    async fn update_txt(
        &mut self,
        instance: &str,
        port: u16,
        snapshot: &Snapshot,
        pairing: Option<&DeviceName>,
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

type MutualEndpoints = HashMap<String, HashSet<SocketAddr>>;
type MutualNames = watch::Receiver<MutualEndpoints>;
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
    pub(super) routes: Routes,
    stop: watch::Sender<bool>,
    #[cfg(target_os = "macos")]
    pub(super) resolved: Arc<std::sync::atomic::AtomicBool>,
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
        let (confirmed, confirmations) = mpsc::channel(32);
        let (addresses, candidates) = watch::channel(Vec::new());
        let (picker, pairing_routes) = watch::channel(Vec::new());
        let (advertise, pairing_name) = watch::channel(None);
        let heal = Heal::new(candidates.clone());
        let routes = Routes {
            pairing_routes,
            advertise,
            confirmed,
            candidates,
            interfaces: interfaces.clone(),
            local,
            network: Network::new(changed.clone()),
            heal: heal.clone(),
        };
        let network = routes.network.clone();
        let (presence, online) = watch::channel(HashSet::new());
        #[cfg(target_os = "macos")]
        let resolved = Arc::new(std::sync::atomic::AtomicBool::new(false));
        #[cfg(target_os = "macos")]
        let observed = resolved.clone();
        let task = tokio::spawn(async move {
            let mut random = [0; 8];
            if SystemRandom::new().fill(&mut random).is_err() {
                log::warn!("LAN discovery could not generate an instance name");
                return;
            }
            let instance = format!("p{}", hex::encode(random));
            let (events, incoming) = mpsc::channel(EVENT_CAPACITY);
            let (generation, current) = watch::channel(0_u64);
            let (mutual, recognized) = watch::channel(HashMap::new());
            let driver = Driver {
                instance: &instance,
                port,
                factory,
                signal: signal.clone(),
                interfaces: interfaces.clone(),
                events,
                generation,
                recognized,
                pairing_name,
                heal,
            };
            let run = Run {
                picker,
                addresses,
                confirmations,
                network,
                local,
                endpoint,
                authorization,
                changed,
                presence,
                signal,
                interfaces,
                mutual,
                #[cfg(target_os = "macos")]
                resolved: observed,
            };
            tokio::join!(driver.restart(), run.process(&instance, incoming, current));
        });
        Self {
            routes,
            stop,
            #[cfg(target_os = "macos")]
            resolved,
            online,
            task,
        }
    }

    /// Returns the last published set of peers confirmed by mutual TLS.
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
    pairing_name: watch::Receiver<Option<DeviceName>>,
    heal: Heal,
}

impl Driver<'_> {
    /// Recreates failed backends with bounded backoff. Network changes can rebind immediately.
    async fn restart(mut self) {
        let mut backoff = INITIAL_BACKOFF;
        let mut warned = false;
        while !*self.signal.borrow() {
            let Some(mut snapshot) = self.next_snapshot().await else {
                return;
            };
            let mut active_since = None;
            let result = match (self.factory)(self.recognized.clone()) {
                Ok(mut backend) => {
                    let result = self
                        .drain(backend.as_mut(), &mut snapshot, &mut active_since)
                        .await;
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
            if active_since.is_some_and(|started| started.elapsed() >= HEALTHY_SESSION) {
                backoff = INITIAL_BACKOFF;
                warned = false;
            }
            let Err(error) = result else {
                backoff = INITIAL_BACKOFF;
                continue;
            };
            if self.interfaces.has_changed().is_err() {
                log::warn!("LAN discovery stopped: {error:#}");
                return;
            }
            if warned {
                log::debug!("LAN discovery retry in {}s: {error:#}", backoff.as_secs());
            } else {
                log::warn!("LAN discovery retry in {}s: {error:#}", backoff.as_secs());
                warned = true;
            }
            let delay = sleep(backoff);
            tokio::pin!(delay);
            // Compare against the snapshot used by the failed backend. A failed
            // refresh has no usable scope and cannot start another registration.
            let mut unavailable = self.interfaces.borrow().is_none();
            tokio::select! {
                biased;
                _ = self.signal.changed() => return,
                changed = self.interfaces.wait_for(|current| match current {
                    Some(current) => unavailable || **current != *snapshot,
                    None => {
                        unavailable = true;
                        false
                    }
                }) => {
                    if changed.is_err() { return; }
                    backoff = INITIAL_BACKOFF;
                }
                () = &mut delay => backoff = (backoff * 2).min(MAX_BACKOFF),
            }
        }
    }

    /// Waits for the first usable refresh without delaying the delivery listener.
    async fn next_snapshot(&mut self) -> Option<Arc<Snapshot>> {
        tokio::select! {
            biased;
            _ = self.signal.changed() => None,
            result = self.interfaces.wait_for(Option::is_some) => {
                result.ok().and_then(|current| current.clone())
            }
        }
    }

    /// Forwards published records without waiting on the consumer or probing a socket.
    async fn drain(
        &mut self,
        backend: &mut dyn Discovery,
        snapshot: &mut Arc<Snapshot>,
        active_since: &mut Option<Instant>,
    ) -> anyhow::Result<()> {
        let pairing = self.pairing_name.borrow_and_update().clone();
        tokio::select! {
            biased;
            _ = self.signal.changed() => return Ok(()),
            result = backend.announce(self.instance, self.port, snapshot, pairing.as_ref()) => result?,
        }
        *active_since = Some(Instant::now());
        let generation = *self.generation.borrow();
        let mut report = interval(DROP_LOG_WINDOW);
        report.set_missed_tick_behavior(MissedTickBehavior::Skip);
        let mut dropped = 0_usize;
        let heal = self.heal.clone().wait();
        tokio::pin!(heal);
        loop {
            tokio::select! {
                biased;
                _ = self.signal.changed() => return Ok(()),
                // Ok restarts at once, without the failure backoff.
                () = &mut heal => return Ok(()),
                Ok(()) = self.pairing_name.changed() => {
                    // Windows sends a goodbye then registers the same instance and port.
                    // Native callbacks queue while we wait for the bounded acknowledgements.
                    let pairing = self.pairing_name.borrow_and_update().clone();
                    tokio::select! {
                        biased;
                        _ = self.signal.changed() => return Ok(()),
                        result = backend.update_txt(self.instance, self.port, snapshot, pairing.as_ref()) => result?,
                    }
                }
                changed = self.interfaces.changed() => {
                    anyhow::ensure!(changed.is_ok(), "interface monitor stopped");
                    if let Some(current) = self.interfaces.borrow_and_update().as_ref() {
                        if backend.interfaces_changed(current)? {
                            return Ok(());
                        }
                        *snapshot = current.clone();
                    }
                }
                _ = report.tick() => {
                    if dropped != 0 {
                        log::debug!("LAN discovery dropped {dropped} queued events");
                        dropped = 0;
                    }
                }
                result = backend.browse() => {
                    let event = result?.ok_or_else(|| anyhow::anyhow!("browse event stream closed"))?;
                    self.forward(generation, event, &mut dropped).await?;
                }
            }
        }
    }

    /// Sheds excess hints while keeping the native subscription drained.
    async fn forward(
        &self,
        generation: u64,
        event: Event,
        dropped: &mut usize,
    ) -> anyhow::Result<()> {
        match self.events.try_send((generation, event)) {
            Ok(()) => {}
            Err(mpsc::error::TrySendError::Full(_)) => *dropped = dropped.saturating_add(1),
            Err(mpsc::error::TrySendError::Closed(_)) => anyhow::bail!("browse consumer stopped"),
        }
        if self.events.capacity() <= EVENT_CAPACITY / 2 {
            tokio::task::yield_now().await;
        }
        Ok(())
    }
}

/// Applies scoped records and maintains probe and presence state across backend restarts.
struct Run {
    picker: watch::Sender<Vec<PairingRoute>>,
    addresses: watch::Sender<Vec<(SocketAddr, Option<DeviceId>)>>,
    confirmations: mpsc::Receiver<(SocketAddr, DeviceId)>,
    network: Network,
    local: LocalPeer,
    endpoint: Arc<DeliveryEndpoint>,
    authorization: Arc<Authorization>,
    changed: watch::Sender<()>,
    presence: watch::Sender<HashSet<DeviceId>>,
    signal: watch::Receiver<bool>,
    interfaces: Snapshots,
    mutual: watch::Sender<MutualEndpoints>,
    #[cfg(target_os = "macos")]
    resolved: Arc<std::sync::atomic::AtomicBool>,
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
        let mut probes = Probes {
            network: Some(self.network.clone()),
            ..Default::default()
        };
        let mut tick = interval(SCOPE_TICK);
        tick.set_missed_tick_behavior(MissedTickBehavior::Skip);
        let mut last_scope = self.interfaces.borrow().clone().unwrap_or_default();

        loop {
            tokio::select! {
                biased;
                _ = self.signal.changed() => return,
                result = generation.changed() => {
                    if result.is_err() { return; }
                    table.clear();
                    self.publish_picker(Vec::new());
                    self.addresses.send_replace(Vec::new());
                    probes.reset();
                    self.mutual.send_replace(HashMap::new());
                    self.publish(HashSet::new());
                }
                _ = tick.tick() => {
                    self.refresh(&mut table, &mut probes, &mut last_scope);
                }
                result = probes.running.join_next_with_id(), if !probes.running.is_empty() => {
                    if let Some(result) = result {
                        probes.finish(result);
                        let now = Instant::now();
                        self.publish(probes.online(&table, &self.authorization, now));
                        self.update_mutual(&table, &probes);
                    }
                }
                Some((address, id)) = self.confirmations.recv() => {
                    if table.contains(address) && self.authorization.find(&id).is_some() {
                        let now = Instant::now();
                        probes.identified.insert(address, (Recognition::Mutual(id), now + RECOGNITION_TTL));
                        self.update_mutual(&table, &probes);
                        self.publish(probes.online(&table, &self.authorization, now));
                    }
                }
                event = events.recv() => {
                    let Some((source, event)) = event else { return };
                    if source != *generation.borrow() {
                        continue;
                    }
                    self.apply(event, &mut table, &probes, &mut last_scope);
                    #[cfg(target_os = "macos")]
                    if table.addresses().next().is_some() {
                        self.resolved.store(true, std::sync::atomic::Ordering::Relaxed);
                    }
                    self.update_mutual(&table, &probes);
                }
            }
        }
    }

    /// Expires stale hints, refreshes the probe budget and publishes presence.
    fn refresh(&self, table: &mut Table, probes: &mut Probes, last_scope: &mut Arc<Snapshot>) {
        let now = Instant::now();
        if let Some(snapshot) = self.interfaces.borrow().clone() {
            *last_scope = snapshot;
            table.retain(now, |address| last_scope.allows_probe(address, self.local));
            probes.advance(table, now, &self.authorization, &self.endpoint);
        } else {
            table.retain(now, |_| true);
        }
        self.publish(probes.online(table, &self.authorization, now));
        self.update_mutual(table, probes);
    }

    /// Applies a hint while keeping confirmed addresses in its current scope.
    fn apply(
        &self,
        event: Event,
        table: &mut Table,
        probes: &Probes,
        last_scope: &mut Arc<Snapshot>,
    ) {
        if let Some(current) = self.interfaces.borrow().clone() {
            *last_scope = current;
        }
        let now = Instant::now();
        table.apply_protected(
            event,
            now,
            |address| last_scope.allows_probe(address, self.local),
            |address| {
                probes
                    .mutual_device(address, &self.authorization, now)
                    .is_some()
            },
        );
    }

    /// Notifies the service when the picker routes change.
    fn publish_picker(&self, routes: Vec<PairingRoute>) {
        if self.picker.send_if_modified(|previous| {
            if *previous == routes {
                return false;
            }
            *previous = routes;
            true
        }) {
            self.changed.send_replace(());
        }
    }

    /// Publishes send candidates and protects mutually authenticated instances.
    fn update_mutual(&self, table: &Table, probes: &Probes) {
        let now = Instant::now();
        self.addresses.send_replace(
            table
                .addresses()
                .map(|addr| {
                    let id = probes
                        .identified
                        .get(&addr)
                        .filter(|(_, end)| *end > now)
                        .map(|(result, _)| device(result).clone());
                    (addr, id)
                })
                .collect(),
        );
        self.publish_picker(table.pairing_routes(now, |address| {
            probes
                .identified
                .get(&address)
                .is_some_and(|(result, expires)| {
                    *expires > now && self.authorization.find(device(result)).is_some()
                })
        }));
        self.mutual.send_if_modified(|previous| {
            let current = table.mutual_endpoints(|address| {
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

    /// Notifies listeners only when the set of online devices changes.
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
    network: Option<Network>,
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

        for address in self.due(table, now, authorization) {
            if self.running.len() >= MAX_PROBES {
                break;
            }
            self.reserve(address, now);
            let endpoint = endpoint.clone();
            let network = self.network.clone();
            let task = self.running.spawn(async move {
                endpoint
                    .identify(address, network.as_ref(), None, true)
                    .await
            });
            self.pending.insert(task.id(), address);
        }
    }

    /// Gives refreshes precedence over new hints, even when cooldown storage is full.
    fn due(&self, table: &Table, now: Instant, authorization: &Authorization) -> Vec<SocketAddr> {
        let mut seen = HashSet::new();
        let mut due: Vec<_> = table
            .addresses()
            .filter(|address| {
                seen.insert(*address)
                    && !self.attempts.contains_key(address)
                    && !self.pending.values().any(|pending| pending == address)
            })
            .collect();
        due.sort_unstable_by_key(|address| {
            (
                self.mutual_device(*address, authorization, now).is_none(),
                !self.identified.contains_key(address),
                *address,
            )
        });
        due
    }

    /// Makes room by retiring the oldest cooldown, keeping the map bounded.
    fn reserve(&mut self, address: SocketAddr, now: Instant) {
        if self.attempts.len() >= MAX_COOLDOWNS {
            if let Some((&oldest, _)) = self
                .attempts
                .iter()
                .min_by_key(|(address, deadline)| (**deadline, **address))
            {
                self.attempts.remove(&oldest);
            }
        }
        self.attempts.insert(address, now + PROBE_INTERVAL);
    }

    /// Clears endpoint hints and throttles inherited from an old backend generation.
    fn reset(&mut self) {
        self.identified.clear();
        self.running.abort_all();
        self.pending.clear();
        self.attempts.clear();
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
                self.pending.remove(&error.id());
                log::debug!("LAN identification outcome=task_ended");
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

    /// Returns trusted devices with a fresh mutual confirmation in the current table.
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

const DENIAL_THRESHOLD: u8 = 3;
/// Replaces the failure count once a peer authenticated in this run.
const GRANTED: u8 = u8::MAX;

/// Counts unreachable errors until the first authenticated connection of a listener run, which
/// proves the permission: later errors come from peers that went to sleep or left the network.
#[derive(Clone)]
pub(super) struct Network {
    failures: Arc<AtomicU8>,
    changed: watch::Sender<()>,
}

impl Network {
    fn new(changed: watch::Sender<()>) -> Self {
        Self {
            failures: Arc::default(),
            changed,
        }
    }

    /// Reports a suspected macOS permission denial after repeated failures.
    pub(super) fn denied(&self) -> bool {
        self.failures.load(Ordering::Relaxed) == DENIAL_THRESHOLD
    }

    /// Counts the errors macOS returns both without the permission and for an absent peer.
    pub(super) fn connect_error(&self, error: std::io::ErrorKind) {
        if !cfg!(target_os = "macos") || error != std::io::ErrorKind::HostUnreachable {
            return;
        }
        self.unreachable();
    }

    /// Saturates at the threshold so stale addresses cannot repeatedly emit status.
    fn unreachable(&self) {
        let previous = self
            .failures
            .fetch_update(Ordering::Relaxed, Ordering::Relaxed, |n| {
                (n < DENIAL_THRESHOLD).then(|| n + 1)
            });
        if previous == Ok(DENIAL_THRESHOLD - 1) {
            self.changed.send_replace(());
        }
    }

    /// A correlated reply or mutual identification ends the count until the next restart.
    pub(super) fn authenticated(&self) {
        if self.failures.swap(GRANTED, Ordering::Relaxed) == DENIAL_THRESHOLD {
            self.changed.send_replace(());
        }
    }
}

/// A discovery hint. Recognition changes retry policy but never replaces key pinning.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::lan) struct Candidate {
    pub address: SocketAddr,
    pub known: bool,
}

/// One picker hint and its private, scoped connection candidates.
#[derive(Clone, PartialEq, Eq)]
pub(super) struct PairingRoute {
    pub(super) summary: PairingCandidate,
    pub(super) addresses: Vec<SocketAddr>,
}

/// Live addresses and interface scope for one discovery run.
#[derive(Clone)]
pub(super) struct Routes {
    pairing_routes: watch::Receiver<Vec<PairingRoute>>,
    advertise: watch::Sender<Option<DeviceName>>,
    candidates: watch::Receiver<Vec<(SocketAddr, Option<DeviceId>)>>,
    confirmed: mpsc::Sender<(SocketAddr, DeviceId)>,
    interfaces: Snapshots,
    local: LocalPeer,
    pub(super) network: Network,
    pub(super) heal: Heal,
}

impl Routes {
    /// Sets the desired TXT name for the discovery worker, or clears pairing metadata.
    pub(super) fn advertise_pairing(&self, name: Option<DeviceName>) {
        self.advertise.send_replace(name);
    }

    /// Returns only currently scoped candidates and strips the addresses.
    pub(super) fn picker(&self) -> Vec<PairingCandidate> {
        self.pairing_routes
            .borrow()
            .iter()
            .filter(|route| route.addresses.iter().any(|address| self.allows(*address)))
            .map(|route| route.summary.clone())
            .collect()
    }

    pub(super) fn pairing_route(&self, id: &str) -> Option<PairingRoute> {
        self.pairing_routes
            .borrow()
            .iter()
            .find(|route| route.summary.id == id)
            .cloned()
    }

    /// Rejects addresses removed from this instance even when another instance still lists them.
    pub(super) fn allows_pair(&self, id: &str, address: SocketAddr) -> bool {
        self.allows(address)
            && self
                .pairing_routes
                .borrow()
                .iter()
                .any(|route| route.summary.id == id && route.addresses.contains(&address))
    }

    /// Finds current delivery endpoints for the confirmed pairing socket. The responder
    /// matches the announced listening port against discovery on the inbound socket's link.
    pub(super) async fn pairing_check_addresses(
        &self,
        id: &DeviceId,
        remote: SocketAddr,
        inbound: bool,
        peer_port: Option<u16>,
    ) -> Vec<SocketAddr> {
        let remote = table::canonical(remote);
        if !inbound {
            return self.allows(remote).then_some(remote).into_iter().collect();
        }
        let mut candidates = self.candidates.clone();
        loop {
            let scope = self.interfaces.borrow().clone();
            let mut addresses: Vec<_> = candidates
                .borrow_and_update()
                .iter()
                .filter(|(address, owner)| {
                    address.ip() == remote.ip()
                        && peer_port.is_none_or(|port| port == address.port())
                        && scope
                            .as_ref()
                            .is_some_and(|scope| scope.allows_probe(*address, self.local))
                        && owner.as_ref().is_none_or(|owner| owner == id)
                        && match (remote, address) {
                            (SocketAddr::V6(remote), SocketAddr::V6(address)) => {
                                remote.scope_id() == 0 || remote.scope_id() == address.scope_id()
                            }
                            _ => true,
                        }
                })
                .map(|(address, owner)| (owner.is_none(), *address))
                .collect();
            addresses.sort_unstable();
            addresses.dedup();
            let addresses: Vec<_> = addresses
                .into_iter()
                .map(|(_, address)| address)
                .filter(|address| self.allows(*address))
                .collect();
            if !addresses.is_empty() {
                return addresses;
            }
            if candidates.changed().await.is_err() {
                return Vec::new();
            }
        }
    }

    /// Prefer known sockets, then at most three distinct unknown sockets.
    pub(super) fn candidates(&self, id: &DeviceId) -> Vec<Candidate> {
        let mut known = Vec::new();
        let mut unknown = Vec::new();
        for (addr, peer) in self.candidates.borrow().iter() {
            match peer {
                Some(peer) if peer == id => known.push(*addr),
                None => unknown.push(*addr),
                _ => {}
            }
        }
        known.sort_unstable();
        known.dedup();
        unknown.sort_unstable();
        unknown.dedup();
        // Sample after deduplication to avoid favouring low IPs or repeated aliases.
        unknown.shuffle(&mut rand::thread_rng());
        known
            .into_iter()
            .take(4)
            .map(|address| Candidate {
                address,
                known: true,
            })
            .chain(unknown.into_iter().take(3).map(|address| Candidate {
                address,
                known: false,
            }))
            .collect()
    }
    /// Recheck live scope before every attempt, including a retry after a dropped socket.
    pub(super) fn allows(&self, address: SocketAddr) -> bool {
        // has_changed returns an error when the discovery sender has shut down.
        self.candidates.has_changed().is_ok()
            && self
                .candidates
                .borrow()
                .iter()
                .any(|(addr, _)| *addr == address)
            && self
                .interfaces
                .borrow()
                .as_ref()
                .is_some_and(|scope| scope.allows_probe(address, self.local))
    }
    /// A correlated reply proves mutual recognition even when a probe is cooling down.
    pub(super) fn confirm(&self, address: SocketAddr, id: &DeviceId) {
        self.network.authenticated();
        let _ = self.confirmed.try_send((address, id.clone()));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A heal that never asks for a recreate: its list always holds one device.
    fn idle_heal() -> Heal {
        let address = "192.0.2.1:1".parse().unwrap();
        Heal::new(watch::channel(vec![(address, None)]).1)
    }
    use crate::db::{test_support::memory_pool, DatabaseState};
    use crate::lan::keystore::memory::MemoryKeyStore;
    use crate::lan::tls::tests::identity;
    use crate::lan::wire::DeviceName;
    use crate::lan::{identity::DeviceIdentity, PeerRecord};
    use crate::settings::Clipboard;

    #[test]
    fn candidates_prefer_known_ipv4_keep_scope_and_limit_unknowns() {
        let key = identity().unwrap();
        let other = identity().unwrap();
        let v6 = SocketAddr::from(std::net::SocketAddrV6::new(
            "fe80::1".parse().unwrap(),
            9,
            0,
            3,
        ));
        let v4 = |port| SocketAddr::from(([192, 0, 2, 2], port));
        let (_, candidates) = watch::channel(vec![
            (v6, Some(key.device_id().clone())),
            (v4(8), Some(key.device_id().clone())),
            (v4(1), Some(other.device_id().clone())),
            (v4(2), None),
            (v4(2), None),
            (v4(3), None),
            (v4(4), None),
            (v4(5), None),
        ]);
        let routes = Routes {
            pairing_routes: watch::channel(Vec::new()).1,
            advertise: watch::channel(None).0,
            candidates,
            confirmed: mpsc::channel(1).0,
            interfaces: watch::channel(None).1,
            local: |_, _| true,
            network: Network::new(watch::channel(()).0),
            heal: idle_heal(),
        };
        let result = routes.candidates(key.device_id());
        assert_eq!(result.len(), 5);
        assert_eq!(
            result[0],
            Candidate {
                address: v4(8),
                known: true
            }
        );
        assert_eq!(
            result[1],
            Candidate {
                address: v6,
                known: true
            }
        );
        let unknown: HashSet<_> = result[2..]
            .iter()
            .map(|candidate| {
                assert!(!candidate.known);
                candidate.address
            })
            .collect();
        assert_eq!(unknown.len(), 3);
        assert!(unknown.is_subset(&HashSet::from([v4(2), v4(3), v4(4), v4(5)])));
    }

    #[tokio::test]
    async fn pairing_fallback_keeps_multiple_scoped_ports_in_probe_order() {
        let key = identity().unwrap();
        let other = identity().unwrap();
        let addr = |port| SocketAddr::from(([192, 0, 2, 2], port));
        let (_sender, candidates) = watch::channel(vec![
            (addr(10), None),
            (addr(11), Some(other.device_id().clone())),
            (addr(12), None),
            (addr(13), Some(key.device_id().clone())),
        ]);
        let routes = Routes {
            pairing_routes: watch::channel(Vec::new()).1,
            advertise: watch::channel(None).0,
            candidates,
            confirmed: mpsc::channel(1).0,
            interfaces: watch::channel(Some(Arc::new(Snapshot::default()))).1,
            local: |_, _| true,
            network: Network::new(watch::channel(()).0),
            heal: idle_heal(),
        };
        let collect = |port| routes.pairing_check_addresses(key.device_id(), addr(90), true, port);
        assert_eq!(collect(None).await, [addr(13), addr(10), addr(12)]);
        assert_eq!(collect(Some(12)).await, [addr(12)]);
    }

    #[test]
    fn unreachable_addresses_suggest_a_denial_only_before_the_first_authenticated_peer() {
        let (changed, mut status) = watch::channel(());
        let network = Network::new(changed);
        for _ in 1..DENIAL_THRESHOLD {
            network.unreachable();
        }
        assert!(!network.denied());
        assert!(!status.has_changed().unwrap());
        network.unreachable();
        assert!(network.denied());
        assert!(status.has_changed().unwrap());

        status.mark_unchanged();
        network.authenticated();
        assert!(!network.denied());
        assert!(status.has_changed().unwrap());

        // A peer that later disappears says nothing about the permission.
        status.mark_unchanged();
        for _ in 0..=DENIAL_THRESHOLD {
            network.unreachable();
        }
        assert!(!network.denied());
        assert!(!status.has_changed().unwrap());
    }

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

    #[tokio::test(start_paused = true)]
    async fn backoff_grows_resets_after_health_and_wakes_on_network_change() {
        let memory = memory::Memory::default();
        memory.fail_next_announce();
        let (stop, signal) = watch::channel(false);
        let (scope, interfaces) = watch::channel(Some(Arc::new(Snapshot::default())));
        let (events, _incoming) = mpsc::channel(EVENT_CAPACITY);
        let (generation, mut current) = watch::channel(0);
        let (_, recognized) = watch::channel(HashMap::new());
        let driver = tokio::spawn(
            Driver {
                instance: "own",
                port: 4321,
                factory: memory.factory(),
                signal,
                interfaces,
                events,
                generation,
                recognized,
                pairing_name: watch::channel(None).1,
                heal: idle_heal(),
            }
            .restart(),
        );
        tokio::task::yield_now().await;
        assert_eq!(memory.starts(), 1);
        assert!(memory.announcement().is_none());

        memory.fail_next_announce();
        tokio::time::advance(INITIAL_BACKOFF).await;
        tokio::task::yield_now().await;
        assert_eq!(memory.starts(), 2);
        tokio::time::advance(INITIAL_BACKOFF).await;
        assert_eq!(memory.starts(), 2);

        scope.send_replace(Some(Arc::new(Snapshot {
            own: ["192.0.2.1".parse().unwrap()].into(),
            ..Snapshot::default()
        })));
        tokio::task::yield_now().await;
        assert_eq!(memory.starts(), 3);
        assert!(memory.announcement().is_some());

        current.borrow_and_update();
        memory.overflow();
        timeout(Duration::from_secs(1), current.changed())
            .await
            .unwrap()
            .unwrap();
        assert!(memory.announcement().is_none());
        tokio::time::advance(INITIAL_BACKOFF).await;
        tokio::task::yield_now().await;
        assert_eq!(memory.starts(), 4);
        tokio::time::advance(HEALTHY_SESSION).await;
        current.borrow_and_update();
        memory.overflow();
        timeout(Duration::from_secs(1), current.changed())
            .await
            .unwrap()
            .unwrap();
        assert!(memory.announcement().is_none());
        tokio::time::advance(INITIAL_BACKOFF).await;
        tokio::task::yield_now().await;
        assert_eq!(memory.starts(), 5);

        memory.rebind_on_change();
        scope.send_replace(Some(Arc::new(Snapshot::default())));
        tokio::task::yield_now().await;
        assert_eq!(memory.starts(), 6);

        stop.send_replace(true);
        driver.await.unwrap();
        assert!(memory.announcement().is_none());
    }

    #[tokio::test]
    async fn full_handoff_drops_hints_without_failing_the_driver() {
        let (_, signal) = watch::channel(false);
        let (_, interfaces) = watch::channel(None);
        let (events, mut incoming) = mpsc::channel(1);
        let (generation, _current) = watch::channel(0);
        let (_, recognized) = watch::channel(HashMap::new());
        let driver = Driver {
            instance: "own",
            port: 4321,
            factory: memory::Memory::default().factory(),
            signal,
            interfaces,
            events,
            generation,
            recognized,
            pairing_name: watch::channel(None).1,
            heal: idle_heal(),
        };
        let mut dropped = 0;
        for _ in 0..3 {
            driver
                .forward(0, Event::Goodbye("peer".to_owned()), &mut dropped)
                .await
                .unwrap();
        }
        assert_eq!(dropped, 2);
        assert!(matches!(incoming.try_recv(), Ok((0, Event::Goodbye(_)))));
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
            .announce("own", 4321, &Snapshot::default(), None)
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
        probes.pending.clear();
        // Saturate cooldown storage with unrelated sockets. The confirmed
        // endpoint goes first even though its address sorts after the new hints.
        probes.attempts.clear();
        for port in 100..100 + MAX_COOLDOWNS as u16 {
            probes.attempts.insert(
                SocketAddr::from(([192, 0, 2, 1], port)),
                start + Duration::from_secs(port.into()),
            );
        }
        let oldest = SocketAddr::from(([192, 0, 2, 1], 100));
        for port in 10..20 {
            table.apply(
                Event::Resolved {
                    instance: format!("hint{port}"),
                    version_ok: true,
                    pairing: None,
                    addresses: vec![SocketAddr::from(([127, 0, 0, 1], port))],
                    ttl: None,
                },
                start,
                |_| true,
            );
        }
        assert_eq!(probes.due(&table, start, &auth)[0], replacement);
        probes.advance(&table, start, &auth, &endpoint);
        assert_eq!(probes.running.len(), MAX_PROBES);
        assert!(probes
            .pending
            .values()
            .any(|address| *address == replacement));
        assert_eq!(probes.attempts.len(), MAX_COOLDOWNS);
        assert!(!probes.attempts.contains_key(&oldest));

        probes.running.shutdown().await;
        backend.withdraw().await;
        backend.shutdown();
        assert!(memory.announcement().is_none());
    }
}
