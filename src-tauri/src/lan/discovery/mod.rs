//! DNS-SD supplies candidate socket addresses. Only delivery TLS can identify them.

#[cfg(target_os = "windows")]
mod dnssd;
#[cfg(target_os = "macos")]
mod mdns;
#[cfg(test)]
pub(super) mod memory;
mod table;

use std::collections::{HashMap, HashSet};
use std::future::Future;
use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Duration;

use ring::rand::{SecureRandom, SystemRandom};
use tokio::sync::watch;
use tokio::task::{JoinHandle, JoinSet};
use tokio::time::{interval, timeout, Instant, MissedTickBehavior};

use self::table::Table;
use super::authorization::Authorization;
use super::delivery::DeliveryEndpoint;
use super::identity::DeviceId;
use super::listener::{read_interfaces, LocalPeer};
use super::tls::Recognition;
use crate::core::sync::RwLockExt;

const SERVICE: &str = "_plico._tcp.local.";
const VERSION: &str = "1";
const MAX_ENDPOINTS: usize = 32;
const MAX_PROBES: usize = 4;
const MAX_COOLDOWNS: usize = MAX_ENDPOINTS * 2;
const PROBE_INTERVAL: Duration = Duration::from_secs(30);
const REFRESH: Duration = Duration::from_millis(500);
const WITHDRAW_WAIT: Duration = Duration::from_secs(2);

enum Event {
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
    let name = fullname.trim_end_matches('.');
    if name.len() > 255 {
        return None;
    }
    let lower = name.to_ascii_lowercase();
    let instance = lower
        .strip_suffix(SERVICE.trim_end_matches('.'))?
        .strip_suffix('.')?;
    (!instance.is_empty()).then_some(instance.to_owned())
}

/// The worker owns a backend from announcement through withdrawal and query cancellation.
trait Discovery: Send {
    fn announce(
        &mut self,
        instance: &str,
        port: u16,
    ) -> impl Future<Output = anyhow::Result<()>> + Send;
    fn browse(&mut self) -> impl Future<Output = anyhow::Result<Option<Event>>> + Send;
    fn withdraw(&mut self) -> impl Future<Output = ()> + Send;
    fn shutdown(&mut self);
}

pub(super) struct DiscoveryRun {
    stop: watch::Sender<bool>,
    online: watch::Receiver<HashSet<DeviceId>>,
    task: JoinHandle<()>,
}

impl DiscoveryRun {
    /// Starts discovery after the delivery socket is listening. Native errors stay in the worker.
    pub(super) fn start(
        port: u16,
        local: LocalPeer,
        endpoint: Arc<DeliveryEndpoint>,
        authorization: Arc<Authorization>,
        changed: Option<watch::Sender<()>>,
        #[cfg(test)] memory: Option<memory::Memory>,
    ) -> Self {
        let (stop, signal) = watch::channel(false);
        let (presence, online) = watch::channel(HashSet::new());
        let task = tokio::spawn(async move {
            let result: anyhow::Result<()> = async {
                let mut random = [0; 8];
                SystemRandom::new()
                    .fill(&mut random)
                    .map_err(|_| anyhow::anyhow!("could not generate a discovery name"))?;
                let instance = format!("p{}", hex::encode(random));
                let run = Run {
                    instance: &instance,
                    port,
                    local,
                    endpoint,
                    authorization,
                    changed,
                    presence,
                    signal,
                };

                #[cfg(test)]
                if let Some(memory) = memory {
                    return run.serve(memory.backend()).await;
                }
                #[cfg(target_os = "macos")]
                let backend = mdns::Mdns::new()?;
                #[cfg(target_os = "windows")]
                let backend = dnssd::DnsSd::new();
                run.serve(backend).await
            }
            .await;
            if let Err(error) = result {
                log::warn!("LAN discovery stopped: {error:#}");
            }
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

struct Run<'a> {
    instance: &'a str,
    port: u16,
    local: LocalPeer,
    endpoint: Arc<DeliveryEndpoint>,
    authorization: Arc<Authorization>,
    changed: Option<watch::Sender<()>>,
    presence: watch::Sender<HashSet<DeviceId>>,
    signal: watch::Receiver<bool>,
}

impl Run<'_> {
    /// A failed backend is torn down without affecting the listener.
    async fn serve(mut self, mut backend: impl Discovery) -> anyhow::Result<()> {
        let result = tokio::select! {
            biased;
            _ = self.signal.changed() => Ok(()),
            result = backend.announce(self.instance, self.port) => result,
        };
        let result = match result {
            Ok(()) if !*self.signal.borrow() => self.browse(&mut backend).await,
            result => result,
        };

        backend.withdraw().await;
        backend.shutdown();
        self.publish(HashSet::new());
        result
    }

    /// Runs DNS events, probe completions and coalesced presence publication on one worker.
    async fn browse(&mut self, backend: &mut impl Discovery) -> anyhow::Result<()> {
        let mut table = Table::new(self.instance);
        let mut probes = Probes::default();
        let mut tick = interval(REFRESH);
        tick.set_missed_tick_behavior(MissedTickBehavior::Skip);
        let mut interfaces = Vec::new();
        let mut interfaces_failing = false;

        loop {
            tokio::select! {
                biased;
                _ = self.signal.changed() => return Ok(()),
                _ = tick.tick() => {
                    let current = tokio::select! {
                        biased;
                        _ = self.signal.changed() => return Ok(()),
                        result = read_interfaces() => result,
                    };
                    let now = Instant::now();
                    match current {
                        Ok(current) => {
                            interfaces_failing = false;
                            interfaces = current;
                            let local = self.local;
                            table.retain(now, |address| local(address, &interfaces));
                            probes.advance(&table, now, &self.authorization, &self.endpoint);
                        }
                        Err(error) => {
                            if !interfaces_failing {
                                log::warn!("LAN discovery cannot refresh network interfaces: {error}");
                            }
                            interfaces_failing = true;
                            // Expire old DNS records, but keep the last scope-qualified snapshot.
                            // No new TLS probe starts until we can confirm the current interfaces.
                            table.retain(now, |_| true);
                        }
                    }
                    self.publish(probes.online(&table, &self.authorization));
                }
                result = probes.running.join_next(), if !probes.running.is_empty() => {
                    if let Some(Ok((address, result))) = result {
                        probes.finish(address, result);
                    }
                }
                event = backend.browse() => match event? {
                    Some(event) => table.apply(event, Instant::now(), |address| (self.local)(address, &interfaces)),
                    None => return Ok(()),
                },
            }
        }
    }

    fn publish(&self, online: HashSet<DeviceId>) {
        let changed = self.presence.send_if_modified(|previous| {
            if *previous == online {
                return false;
            }
            *previous = online;
            true
        });
        if let Some(notify) = self.changed.as_ref().filter(|_| changed) {
            notify.send_replace(());
        }
    }
}

#[derive(Default)]
struct Probes {
    attempts: HashMap<SocketAddr, Instant>,
    identified: HashMap<SocketAddr, Recognition>,
    running: JoinSet<(SocketAddr, Option<Recognition>)>,
    pending: HashSet<SocketAddr>,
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
        self.identified.retain(|address, result| {
            table.contains(*address) && authorization.find(device(result)).is_some()
        });
        if authorization.trusted_spkis().read_or_recover().is_empty() {
            return;
        }

        for address in table.addresses() {
            if self.running.len() == MAX_PROBES || self.attempts.len() == MAX_COOLDOWNS {
                break;
            }
            if self.attempts.contains_key(&address)
                || self.pending.contains(&address)
                || matches!(self.identified.get(&address), Some(Recognition::Mutual(_)))
            {
                continue;
            }

            self.attempts.insert(address, now + PROBE_INTERVAL);
            self.pending.insert(address);
            let endpoint = endpoint.clone();
            self.running
                .spawn(async move { (address, endpoint.identify(address).await) });
        }
    }

    fn finish(&mut self, address: SocketAddr, result: Option<Recognition>) {
        self.pending.remove(&address);
        if let Some(result) = result {
            self.identified.insert(address, result);
        } else {
            self.identified.remove(&address);
        }
    }

    fn online(&self, table: &Table, authorization: &Authorization) -> HashSet<DeviceId> {
        self.identified
            .iter()
            .filter(|(address, _)| table.contains(**address))
            .map(|(_, result)| device(result))
            .filter(|device| authorization.find(device).is_some())
            .cloned()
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
        backend.announce("own", 4321).await.unwrap();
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

        probes.running.shutdown().await;
        backend.withdraw().await;
        backend.shutdown();
        assert!(memory.announcement().is_none());
    }
}
