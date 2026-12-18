//! Owns LAN initialization, persistent opt-in and the listener's lifetime.

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicUsize;
use std::sync::Arc;
use std::time::Duration;

use chrono::{DateTime, Utc};
use serde::{Serialize, Serializer};
use tauri::{AppHandle, Emitter, Manager};
use tokio::sync::{watch, Mutex};

use super::authorization::{Authorization, ReceivePause};
use super::delivery::DeliveryEndpoint;
use super::discovery::{native_factory, DiscoveryRun, Factory};
use super::firewall::{Access, Firewall};
use super::identity::{DeviceId, DeviceIdentity};
use super::interfaces::{is_local, read_snapshot, LocalPeer, Monitor, SnapshotReader};
use super::listener::Listener;
use super::pairing::{Pairing, PairingState, PairingWindow};
use super::state::{SavedChoices, StateError};
use super::wire::DeviceName;
use super::{lan_dir, state, PeerRecord};
use crate::clipboard::{emit_updated, ClipboardUpdated};
use crate::core::sync::LockExt;
use crate::core::{AppError, Result};
use crate::db::DatabaseState;
use crate::i18n::commands::Key;
use crate::settings::{Clipboard, SettingsStore};

pub(super) mod auto_send;
mod firewall;
mod labels;
mod menu;

pub(crate) use auto_send::on_captured;
pub(crate) use menu::{SendDevice, SendHint, SendMenu};

const LAN_STATUS_EVENT: &str = "lan://status";
pub(in crate::lan) const LAN_PAIRING_EVENT: &str = "lan://pairing";
const LAN_PEERS_EVENT: &str = "lan://peers";
const EXIT_WAIT: Duration = Duration::from_secs(3);

/// A condition that keeps LAN from starting or from being reached. Reported in `LanStatus` and,
/// when an edit fails, as an `AppError::Lan` carrying the same code.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Problem {
    LocalNetworkDenied,
    KeyStoreUnavailable,
    PeerStoreUnreadable,
    StateVersionUnsupported,
    StateUnreadable,
    FirewallRuleMissing,
    /// Only a hint: LAN listens, but a company policy decides who can connect.
    Managed,
    /// Only a hint: LAN listens, but Windows refuses every incoming connection.
    InboundBlocked,
    #[cfg(any(target_os = "windows", test))]
    ElevatedUnsupported,
}

impl Problem {
    /// The stable code mirrored by the frontend's `LanProblem`.
    fn code(self) -> &'static str {
        match self {
            Self::KeyStoreUnavailable => "keyStoreUnavailable",
            Self::PeerStoreUnreadable => "peerStoreUnreadable",
            Self::StateVersionUnsupported => "stateVersionUnsupported",
            Self::LocalNetworkDenied => "localNetworkDenied",
            Self::StateUnreadable => "stateUnreadable",
            Self::FirewallRuleMissing => "firewallRuleMissing",
            Self::Managed => "managed",
            Self::InboundBlocked => "inboundBlocked",
            #[cfg(any(target_os = "windows", test))]
            Self::ElevatedUnsupported => "elevatedUnsupported",
        }
    }

    fn text(self) -> Key {
        match self {
            Self::KeyStoreUnavailable => Key::LanKeyStoreUnavailable,
            Self::PeerStoreUnreadable => Key::LanPeerStoreUnreadable,
            Self::StateVersionUnsupported => Key::LanStateVersionUnsupported,
            Self::LocalNetworkDenied => Key::LanLocalNetworkDenied,
            Self::StateUnreadable => Key::LanStateUnreadable,
            Self::FirewallRuleMissing => Key::LanFirewallRuleMissing,
            Self::Managed => Key::LanManaged,
            Self::InboundBlocked => Key::LanInboundBlocked,
            #[cfg(any(target_os = "windows", test))]
            Self::ElevatedUnsupported => Key::LanElevatedUnsupported,
        }
    }
}

impl Serialize for Problem {
    fn serialize<S: Serializer>(&self, serializer: S) -> std::result::Result<S::Ok, S::Error> {
        serializer.serialize_str(self.code())
    }
}

impl From<Problem> for AppError {
    fn from(problem: Problem) -> Self {
        AppError::Lan {
            code: problem.code(),
            message: crate::i18n::text(problem.text()).to_owned(),
        }
    }
}

/// What the Devices page shows. `enabled` is the saved opt-in; `listening` is the live socket,
/// so an opt-in whose listener could not start reads as enabled but not listening.
#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct LanStatus {
    enabled: bool,
    allow_sensitive: bool,
    available: bool,
    device_name: String,
    device_kind: &'static str,
    listening: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    problem: Option<Problem>,
}

/// A saved pairing as the frontend sees it, without key material.
#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct PairedDevice {
    device_id: DeviceId,
    name: DeviceName,
    paired_at: DateTime<Utc>,
    receive_enabled: bool,
    auto_send: bool,
    online: bool,
    recognized: bool,
}

impl From<PeerRecord> for PairedDevice {
    fn from(peer: PeerRecord) -> Self {
        Self {
            device_id: peer.device_id,
            name: peer.name,
            paired_at: peer.paired_at,
            receive_enabled: peer.receive_enabled,
            auto_send: false,
            online: false,
            recognized: true,
        }
    }
}

/// One user edit, applied in order with startup and shutdown.
pub(crate) enum LanChange {
    /// Recreates discovery and the listener while preserving the saved opt-in.
    Restart,
    /// Turns LAN on (bind, then save) or off (end sessions, close, then save).
    Enabled(bool),
    /// Lets recognized secrets be sent and received, or stops it.
    AllowSensitive(bool),
    /// Turns receiving from one paired device on or off.
    Receive(DeviceId, bool),
    /// Turns automatic sends to one paired device on or off.
    AutoSend(DeviceId, bool),
    /// Forgets one paired device and ends its sessions.
    Remove(DeviceId),
    /// Forgets every paired device. LAN keeps its on/off state unless `turn_off`.
    Reset { turn_off: bool },
}

/// Events an edit publishes, decided even when the edit fails part way.
#[derive(Clone, Copy)]
struct Publish {
    status: bool,
    peers: bool,
    presence: bool,
}

impl Publish {
    const STATUS: Self = Self {
        status: true,
        peers: false,
        presence: false,
    };
    const ALL: Self = Self {
        status: true,
        peers: true,
        presence: false,
    };
    const DISABLED: Self = Self {
        presence: true,
        ..Self::STATUS
    };

    /// Publishes the peer list only when a saved record actually changed.
    fn peers_if(changed: Result<bool>) -> (Self, Result<()>) {
        let peers = matches!(changed, Ok(true));
        (
            Self {
                status: false,
                peers,
                presence: false,
            },
            changed.map(drop),
        )
    }
}

struct SavedState {
    path: PathBuf,
    choices: SavedChoices,
}

/// Everything the service owns, guarded by one mutex so edits, startup and shutdown serialize.
struct Lifecycle {
    name: String,
    authorization: Option<Arc<Authorization>>,
    identity: Option<DeviceIdentity>,
    pairing: Pairing,
    endpoint: Option<Arc<DeliveryEndpoint>>,
    saved: Option<SavedState>,
    /// Why `state.json` could not be used.
    state_problem: Option<Problem>,
    invalid_peers: bool,
    /// Why the identity or the whole LAN core is missing.
    unavailable: Option<Problem>,
    /// What the last firewall check before a bind found.
    access: Access,
    listener: Option<Listener>,
    last_port: Option<u16>,
    discovery: Option<DiscoveryRun>,
    interfaces: Option<Monitor>,
    #[cfg(target_os = "macos")]
    permission_timer_used: bool,
    #[cfg(target_os = "macos")]
    permission_focus_retry: bool,
    published_denial: bool,
    published_online: HashSet<DeviceId>,
    closing: bool,
}

struct Inner {
    sending: std::sync::Mutex<HashSet<DeviceId>>,
    send_lane_released: watch::Sender<()>,
    auto_dispatch: Arc<auto_send::AutoDispatch>,
    lifecycle: Mutex<Lifecycle>,
    pairing: Pairing,
    suspension: Arc<AtomicUsize>,
    discovery: DiscoveryConfig,
    /// Serializes rule changes, whose administrator prompt must not hold `lifecycle`.
    firewall_change: Mutex<()>,
    initialized: watch::Sender<bool>,
    peers_changed: watch::Sender<()>,
}

/// Releases the reservation even if the command future is dropped.
struct SendLane<'a>(&'a Inner, &'a DeviceId);
struct SendLaneBusy;

impl Drop for SendLane<'_> {
    fn drop(&mut self) {
        self.0.sending.lock_or_recover().remove(self.1);
        self.0.send_lane_released.send_replace(());
    }
}

type BindListener = fn(Option<u16>) -> std::io::Result<(tokio::net::TcpListener, u16)>;

/// The system services a listener needs, replaceable in tests.
struct DiscoveryConfig {
    bind: BindListener,
    firewall: Firewall,
    local: LocalPeer,
    factory: Factory,
    read_interfaces: SnapshotReader,
    changed: watch::Sender<()>,
}

/// The managed LAN owner. All lifecycle edits serialize with startup and shutdown.
#[derive(Clone)]
pub(crate) struct LanService(Arc<Inner>);

impl LanService {
    fn new(
        local: LocalPeer,
        factory: Factory,
        read_interfaces: SnapshotReader,
        firewall: Firewall,
    ) -> Self {
        let pairing = Pairing::default();
        Self(Arc::new(Inner {
            sending: Default::default(),
            send_lane_released: watch::channel(()).0,
            auto_dispatch: Arc::default(),
            lifecycle: Mutex::new(Lifecycle::new(pairing.clone())),
            pairing,
            suspension: Arc::default(),
            discovery: DiscoveryConfig {
                bind: Listener::bind,
                firewall,
                local,
                factory,
                read_interfaces,
                changed: watch::channel(()).0,
            },
            firewall_change: Mutex::default(),
            initialized: watch::channel(false).0,
            peers_changed: watch::channel(()).0,
        }))
    }

    /// Reserves one lane per recipient without holding the lifecycle lock during I/O.
    pub(crate) async fn send(&self, item: &str, id: &DeviceId) -> super::SendResult {
        self.send_card(item, id, None)
            .await
            .unwrap_or(super::SendResult::Busy)
    }

    /// Automatic sends pass the captured hash so a later edit cannot substitute other text.
    async fn send_card(
        &self,
        item: &str,
        id: &DeviceId,
        captured_hash: Option<blake3::Hash>,
    ) -> std::result::Result<super::SendResult, SendLaneBusy> {
        use super::SendResult;
        let lifecycle = self.0.lifecycle.lock().await;
        let Some((endpoint, run)) = lifecycle.sender() else {
            return Ok(SendResult::Cancelled);
        };
        // Unpaired devices never reserve a lane or receive Busy.
        if lifecycle
            .authorization
            .as_ref()
            .and_then(|a| a.find(id))
            .is_none()
        {
            return Ok(SendResult::Cancelled);
        }
        let endpoint = endpoint.clone();
        let routes = run.routes.clone();
        if !self.0.sending.lock_or_recover().insert(id.clone()) {
            return Err(SendLaneBusy);
        }
        let _lane = SendLane(&self.0, id);
        drop(lifecycle);
        let outcome = super::delivery::client::send_candidates(
            &endpoint,
            item,
            id,
            routes.candidates(id),
            Some(&routes),
            captured_hash,
        )
        .await;
        Ok(outcome.into())
    }

    /// The last confirmed presence snapshot can supersede an earlier connection failure.
    async fn peer_is_online(&self, id: &DeviceId) -> bool {
        self.0
            .lifecycle
            .lock()
            .await
            .discovery
            .as_ref()
            .is_some_and(|run| run.online().contains(id))
    }

    /// The name other devices show for this one, and a paired device's name as the menu shows it.
    pub(super) async fn names(&self, peer: &DeviceId) -> (String, Option<DeviceName>) {
        let lifecycle = self.0.lifecycle.lock().await;
        let paired = lifecycle
            .peers()
            .into_iter()
            .find(|paired| &paired.device_id == peer);
        (lifecycle.name.clone(), paired.map(|paired| paired.name))
    }

    /// The current status, after any edit already in progress.
    pub(crate) async fn status(&self) -> LanStatus {
        self.0.lifecycle.lock().await.status()
    }

    /// The saved pairings; empty until trust has loaded.
    pub(crate) async fn peers(&self) -> Vec<PairedDevice> {
        self.0.lifecycle.lock().await.peers()
    }

    /// Returns the same snapshot used by the pairing event.
    pub(crate) fn pair_state(&self) -> PairingState {
        self.0.pairing.snapshot()
    }

    /// Opens pairing only during a live opt-in, with backup imports excluded.
    pub(crate) async fn pair_open(&self, app: AppHandle) -> Result<PairingState> {
        let lifecycle = self.0.lifecycle.lock().await;
        lifecycle.open_pairing(&self.0.suspension, move |state| {
            if app.emit(LAN_PAIRING_EVENT, state).is_err() {
                log::warn!("LAN pairing notification failed");
            }
        })
    }

    /// Serializes cancellation and any finishing trust save with lifecycle edits.
    pub(crate) async fn pair_cancel(&self) -> PairingState {
        self.0.lifecycle.lock().await.pairing.cancel().await
    }

    /// Starts one attempt for a currently discovered candidate.
    pub(crate) fn pair_with(&self, id: &str) -> PairingState {
        self.0.pairing.pair_with(id)
    }

    /// Answers the incoming request before any nonce is released.
    pub(crate) fn pair_accept(&self, accept: bool) -> PairingState {
        self.0.pairing.answer(accept)
    }

    /// Records the local comparison decision for the active attempt.
    pub(crate) fn pair_confirm(&self, matches: bool) -> PairingState {
        self.0.pairing.confirm(matches)
    }

    /// Lets overlap with startup or another import without opening a window for History writes.
    pub(crate) async fn suspend_receive(&self) -> ReceivePause {
        let lifecycle = self.0.lifecycle.lock().await;
        lifecycle.pairing.cancel().await;
        match &lifecycle.authorization {
            Some(authorization) => authorization.suspend().await,
            None => ReceivePause::begin(&self.0.suspension),
        }
    }

    /// Waits until the saved state is loaded, or the service is closing.
    async fn initialized(&self) {
        let mut ready = self.0.initialized.subscribe();
        let _ = ready.wait_for(|ready| *ready).await;
    }

    /// Owns the edit to completion even if the invoke awaiting it is dropped.
    pub(crate) async fn change(&self, change: LanChange, app: AppHandle) -> Result<()> {
        let service = self.clone();
        tokio::spawn(async move {
            service.initialized().await;
            let mut lifecycle = service.0.lifecycle.lock().await;
            if lifecycle.closing {
                return Err(AppError::user(Key::LanShuttingDown));
            }
            #[cfg(target_os = "macos")]
            let first_enable =
                matches!(change, LanChange::Enabled(true)) && !lifecycle.status().enabled;
            let (publish, result) = lifecycle.apply(&change, &service.0.discovery).await;
            #[cfg(target_os = "macos")]
            {
                if first_enable && result.is_ok() && !lifecycle.permission_timer_used {
                    lifecycle.permission_focus_retry = true;
                    service.recheck_local_network(&lifecycle, &app);
                } else if matches!(change, LanChange::Enabled(false) | LanChange::Restart) {
                    lifecycle.permission_focus_retry = false;
                }
            }
            if publish.status {
                lifecycle.emit_status(&app);
            }
            if publish.peers {
                lifecycle.emit_peers(&app);
            }
            if publish.presence {
                lifecycle.emit_presence(&app);
            }
            result
        })
        .await
        .map_err(anyhow::Error::from)?
    }

    /// Only a new explicit opt-in arms a timer for that run. Startup with a saved opt-in
    /// already opens fresh sockets. A stale or skipped timer leaves the attempt budget intact.
    #[cfg(target_os = "macos")]
    fn recheck_local_network(&self, lifecycle: &Lifecycle, app: &AppHandle) {
        let Some(run) = &lifecycle.discovery else {
            return;
        };
        let original = run.resolved.clone();
        let service = Arc::downgrade(&self.0);
        let app = app.clone();
        tauri::async_runtime::spawn(Self::delayed_permission_recovery(
            service,
            original,
            move |lifecycle| {
                lifecycle.emit_status(&app);
                lifecycle.emit_peers(&app);
            },
        ));
    }

    /// Reopens only the run that started the timer, after giving the privacy prompt time to settle.
    #[cfg(target_os = "macos")]
    async fn delayed_permission_recovery(
        service: std::sync::Weak<Inner>,
        original: Arc<std::sync::atomic::AtomicBool>,
        publish: impl FnOnce(&mut Lifecycle),
    ) {
        tokio::time::sleep(Duration::from_secs(8)).await;
        let Some(service) = service.upgrade() else {
            return;
        };
        let mut lifecycle = service.lifecycle.lock().await;
        if lifecycle.permission_timer_used
            || lifecycle.status().problem == Some(Problem::LocalNetworkDenied)
            || !lifecycle
                .discovery
                .as_ref()
                .is_some_and(|run| Arc::ptr_eq(&run.resolved, &original))
        {
            return;
        }

        if lifecycle.recover_local_network(&service).await {
            publish(&mut lifecycle);
        }
    }

    /// Focus return may follow a permission change in System Settings, so it can also
    /// recover from an explicit LocalNetworkDenied status.
    #[cfg(target_os = "macos")]
    fn recheck_on_preferences_focus(&self, app: AppHandle) {
        let service = self.clone();
        tauri::async_runtime::spawn(async move {
            let mut lifecycle = service.0.lifecycle.lock().await;
            if lifecycle.recover_on_focus(&service.0).await {
                lifecycle.emit_status(&app);
                lifecycle.emit_peers(&app);
            }
        });
    }

    /// Installs the loaded state, resumes the listener if opted in, and publishes before edits.
    /// The callback keeps native Tauri event publication out of the Windows test binary.
    async fn finish_initialization(
        &self,
        mut loaded: Lifecycle,
        publish: impl AsyncFnOnce(&mut Lifecycle),
    ) {
        let mut lifecycle = self.0.lifecycle.lock().await;
        if lifecycle.closing {
            return;
        }

        if loaded.choices().enabled {
            if let Err(error) = loaded.enable(&self.0.discovery, false).await {
                log::warn!("LAN startup could not resume listening: {error:#}");
            }
        }

        *lifecycle = loaded;
        self.0.initialized.send_replace(true);
        publish(&mut lifecycle).await;
    }

    /// Refuses further edits, ends every session and joins the listener. The opt-in stays saved.
    async fn shutdown(&self) {
        let mut lifecycle = self.0.lifecycle.lock().await;
        lifecycle.closing = true;
        self.0.initialized.send_replace(true);
        lifecycle.stop().await;
        lifecycle.endpoint = None;
    }
}

impl Lifecycle {
    fn new(pairing: Pairing) -> Self {
        Self {
            name: FALLBACK_NAME.to_owned(),
            authorization: None,
            identity: None,
            pairing,
            endpoint: None,
            saved: None,
            state_problem: None,
            invalid_peers: false,
            unavailable: None,
            access: Access::Open,
            listener: None,
            last_port: None,
            discovery: None,
            interfaces: None,
            #[cfg(target_os = "macos")]
            permission_timer_used: false,
            #[cfg(target_os = "macos")]
            permission_focus_retry: false,
            published_denial: false,
            published_online: HashSet::new(),
            closing: false,
        }
    }

    /// A lifecycle with nothing loaded, reporting why.
    fn unavailable(problem: Problem, pairing: Pairing) -> Self {
        Self {
            unavailable: Some(problem),
            ..Self::new(pairing)
        }
    }

    /// Loads validated paths and trust on a blocking worker, keeping reset available on bad peers.
    fn load(
        bootstrap: &Path,
        load_key: impl FnOnce() -> anyhow::Result<DeviceIdentity>,
        owner: &Inner,
        db: DatabaseState,
        settings: impl Fn() -> Clipboard + Send + Sync + 'static,
        notify: impl Fn(ClipboardUpdated) + Send + Sync + 'static,
    ) -> Self {
        let mut lifecycle = Self::new(owner.pairing.clone());
        let path = lan_dir(bootstrap).join("state.json");
        match state::read(&path) {
            Ok(choices) => lifecycle.saved = Some(SavedState { path, choices }),
            Err(error) => {
                log::warn!("LAN state unavailable: {error:#}");
                lifecycle.state_problem = Some(match error {
                    StateError::Version => Problem::StateVersionUnsupported,
                    StateError::Unreadable(_) => Problem::StateUnreadable,
                });
            }
        }

        let (mut authorization, peer_error) = Authorization::open_recoverable(
            bootstrap,
            owner.suspension.clone(),
            owner.peers_changed.clone(),
            owner.auto_dispatch.clone(),
        );
        if let Some(error) = peer_error {
            log::warn!("LAN peer store unavailable: {error:#}");
            lifecycle.invalid_peers = true;
        }
        authorization.restore_sensitive(lifecycle.choices().allow_sensitive);
        let authorization = Arc::new(authorization);
        let endpoint = load_key().and_then(|identity| {
            let endpoint =
                DeliveryEndpoint::new(&identity, authorization.clone(), db, settings, notify)?;
            Ok((identity, endpoint))
        });
        lifecycle.authorization = Some(authorization);
        match endpoint {
            Ok((identity, endpoint)) => {
                lifecycle.identity = Some(identity);
                lifecycle.endpoint = Some(Arc::new(endpoint));
            }
            Err(error) => {
                log::warn!("LAN identity unavailable: {error:#}");
                lifecycle.unavailable = Some(Problem::KeyStoreUnavailable);
            }
        }
        lifecycle
    }

    /// Creates the accept-any configuration only after lifecycle checks pass.
    fn open_pairing(
        &self,
        suspension: &AtomicUsize,
        publish: impl Fn(&PairingState) + Send + Sync + 'static,
    ) -> Result<PairingState> {
        let unavailable = || AppError::Lan {
            code: "pairingUnavailable",
            message: crate::i18n::text(Key::LanPairingUnavailable).to_owned(),
        };
        let (Some(identity), Some(discovery), Some(endpoint), Some(listener)) = (
            &self.identity,
            &self.discovery,
            &self.endpoint,
            &self.listener,
        ) else {
            return Err(self.problem().map_or_else(unavailable, AppError::from));
        };
        let authorization = self.authorization()?;
        if self.closing
            || !self.listening()
            || suspension.load(std::sync::atomic::Ordering::Relaxed) != 0
        {
            return Err(unavailable());
        }
        if let Some(snapshot) = self.pairing.retry_picker() {
            return Ok(snapshot);
        }

        let name = DeviceName::try_from(self.name.clone()).map_err(|_| unavailable())?;
        let window = PairingWindow::open(identity, name.clone(), authorization.clone())
            .map_err(|_| unavailable())?;
        Ok(self.pairing.open(
            window,
            discovery.routes.clone(),
            name,
            endpoint.clone(),
            listener.port(),
            Box::new(publish),
        ))
    }

    /// What keeps LAN from starting, the firewall rule last: adding it would not help the others.
    fn problem(&self) -> Option<Problem> {
        self.blocking_problem().or_else(|| {
            (self.access == Access::RuleMissing).then_some(Problem::FirewallRuleMissing)
        })
    }

    /// What keeps LAN from starting whatever the firewall says.
    fn blocking_problem(&self) -> Option<Problem> {
        if let Some(problem) = self.state_problem {
            return Some(problem);
        }
        if self.invalid_peers {
            return Some(Problem::PeerStoreUnreadable);
        }
        self.unavailable
    }

    fn listening(&self) -> bool {
        self.listener.as_ref().is_some_and(Listener::is_running)
    }

    /// What a send needs while LAN runs: the delivery endpoint and the live discovery.
    fn sender(&self) -> Option<(&Arc<DeliveryEndpoint>, &DiscoveryRun)> {
        if self.closing {
            return None;
        }
        self.endpoint.as_ref().zip(self.discovery.as_ref())
    }

    /// The saved choices; all off while they could not be read.
    fn choices(&self) -> SavedChoices {
        self.saved
            .as_ref()
            .map(|saved| saved.choices)
            .unwrap_or_default()
    }

    fn status(&self) -> LanStatus {
        let choices = self.choices();
        LanStatus {
            enabled: choices.enabled,
            allow_sensitive: choices.allow_sensitive,
            available: self.endpoint.is_some() && self.saved.is_some() && !self.invalid_peers,
            device_name: self.name.clone(),
            device_kind: DEVICE_KIND,
            listening: self.listening(),
            problem: self.problem().or_else(|| self.hint()),
        }
    }

    /// What may keep a running listener from being reached.
    fn hint(&self) -> Option<Problem> {
        if self
            .discovery
            .as_ref()
            .is_some_and(|run| run.routes.network.denied())
        {
            return Some(Problem::LocalNetworkDenied);
        }
        if !self.listening() {
            return None;
        }
        match self.access {
            Access::Managed => Some(Problem::Managed),
            Access::InboundBlocked => Some(Problem::InboundBlocked),
            Access::Open | Access::RuleMissing => None,
        }
    }

    fn peers(&self) -> Vec<PairedDevice> {
        let Some(authorization) = &self.authorization else {
            return Vec::new();
        };
        let online = self
            .discovery
            .as_ref()
            .map(DiscoveryRun::online)
            .unwrap_or_default();
        let auto_send = authorization.auto_send_devices();
        let mut peers: Vec<_> = authorization
            .list_with_recognition()
            .into_iter()
            .map(|(record, recognized)| {
                let mut peer = PairedDevice::from(record);
                peer.recognized = recognized;
                peer.online = online.contains(&peer.device_id);
                peer.auto_send = auto_send.contains(&peer.device_id);
                peer
            })
            .collect();
        labels::number_repeated_names(&mut peers);
        peers
    }

    fn emit_status(&mut self, app: &AppHandle) {
        let status = self.status();
        self.published_denial = status.problem == Some(Problem::LocalNetworkDenied);
        if let Err(error) = app.emit(LAN_STATUS_EVENT, status) {
            log::warn!("LAN status notification failed: {error}");
        }
    }

    /// Publishes saved peer edits and records their associated presence.
    fn emit_peers(&mut self, app: &AppHandle) {
        let peers = self.peers();
        self.send_peers(app, peers);
    }

    /// Publishes discovery changes only when the online peer set differs.
    fn emit_presence(&mut self, app: &AppHandle) {
        let peers = self.peers();
        if Self::online_ids(&peers) != self.published_online {
            self.send_peers(app, peers);
        }
    }

    fn online_ids(peers: &[PairedDevice]) -> HashSet<DeviceId> {
        peers
            .iter()
            .filter(|peer| peer.online)
            .map(|peer| peer.device_id.clone())
            .collect()
    }

    fn send_peers(&mut self, app: &AppHandle, peers: Vec<PairedDevice>) {
        self.published_online = Self::online_ids(&peers);
        if let Err(error) = app.emit(LAN_PEERS_EVENT, peers) {
            log::warn!("LAN peer notification failed: {error}");
        }
    }

    /// Recovery must leave resolved discovery and every active pairing window alone.
    #[cfg(target_os = "macos")]
    fn can_recover_local_network(&self) -> bool {
        !self.closing
            && !self.pairing.has_open_window()
            && self
                .discovery
                .as_ref()
                .is_some_and(|run| !run.resolved.load(std::sync::atomic::Ordering::Relaxed))
    }

    /// Uses the focus retry only when a restart actually begins.
    #[cfg(target_os = "macos")]
    async fn recover_on_focus(&mut self, service: &Inner) -> bool {
        if !self.permission_focus_retry || !self.recover_local_network(service).await {
            return false;
        }

        self.permission_focus_retry = false;
        true
    }

    /// Prevents new delivery admission before stopping an idle run under the lifecycle lock.
    #[cfg(target_os = "macos")]
    async fn recover_local_network(&mut self, service: &Inner) -> bool {
        if !self.can_recover_local_network() || !service.sending.lock_or_recover().is_empty() {
            return false;
        }
        let Some(authorization) = &self.authorization else {
            return false;
        };
        if !authorization.disable_if_idle().await {
            return false;
        }

        self.permission_timer_used = true;
        let (_, result) = self.apply(&LanChange::Restart, &service.discovery).await;
        if let Err(error) = result {
            log::warn!("LAN permission recovery could not restart: {error}");
        }

        true
    }

    /// Updates the saved choices only after the atomic write is complete.
    async fn persist(&mut self, choices: SavedChoices) -> Result<()> {
        let Some(saved) = &mut self.saved else {
            return Ok(());
        };
        if saved.choices != choices {
            let path = saved.path.clone();
            tokio::task::spawn_blocking(move || state::write(&path, choices))
                .await
                .map_err(anyhow::Error::from)??;
            saved.choices = choices;
        }
        Ok(())
    }

    async fn persist_enabled(&mut self, enabled: bool) -> Result<()> {
        self.persist(SavedChoices {
            enabled,
            ..self.choices()
        })
        .await
    }

    /// Saves the choice, then applies it: a failed write leaves the one the user still sees.
    async fn allow_sensitive(&mut self, allow_sensitive: bool) -> Result<()> {
        if self.saved.is_none() {
            return Err(self.problem().map_or_else(
                || AppError::user(Key::LanServiceUnavailable),
                AppError::from,
            ));
        }
        let authorization = self.authorization()?.clone();
        self.persist(SavedChoices {
            allow_sensitive,
            ..self.choices()
        })
        .await?;
        authorization.set_sensitive(allow_sensitive).await;
        Ok(())
    }

    fn authorization(&self) -> Result<&Arc<Authorization>> {
        self.authorization
            .as_ref()
            .ok_or_else(|| AppError::user(Key::LanAuthorizationUnavailable))
    }

    /// Checks the firewall, then binds. Without the rule nothing listens, so Windows never shows
    /// its own prompt. A failed bind or persistence error cannot publish an enabled listener.
    async fn enable(&mut self, config: &DiscoveryConfig, save: bool) -> Result<()> {
        if let Some(problem) = self.blocking_problem() {
            return Err(problem.into());
        }
        if self.listening() {
            return Ok(());
        }

        let endpoint = self
            .endpoint
            .clone()
            .ok_or_else(|| AppError::user(Key::LanServiceUnavailable))?;
        self.access = tokio::task::spawn_blocking(config.firewall.check)
            .await
            .map_err(anyhow::Error::from)?;
        if self.access == Access::RuleMissing {
            return Err(Problem::FirewallRuleMissing.into());
        }
        let (socket, port) = (config.bind)(self.last_port).map_err(|error| {
            log::warn!("LAN listener could not bind: {:?}", error.kind());
            AppError::user(Key::LanBindFailed)
        })?;
        let authorization = self.authorization()?.clone();
        if save {
            self.persist_enabled(true).await?;
        }
        authorization.set_enabled(true).await;
        let interfaces = Monitor::start(config.read_interfaces);
        let listener = Listener::start(
            socket,
            port,
            endpoint.clone(),
            config.local,
            interfaces.subscribe(),
            self.pairing.clone(),
        );
        self.discovery = Some(DiscoveryRun::start(
            listener.port(),
            config.local,
            endpoint,
            authorization,
            config.changed.clone(),
            config.factory.clone(),
            interfaces.subscribe(),
        ));
        self.interfaces = Some(interfaces);
        self.listener = Some(listener);
        self.last_port = Some(port);
        Ok(())
    }

    /// Revokes all sessions before closing the listening socket and joining transports.
    async fn stop(&mut self) {
        self.pairing.cancel().await;
        let listener = self.listener.take();
        let discovery = self.discovery.take();
        tokio::join!(
            async {
                if let Some(authorization) = &self.authorization {
                    authorization.set_enabled(false).await;
                }
            },
            async {
                if let Some(discovery) = discovery {
                    discovery.stop().await;
                }
            },
        );
        if let Some(listener) = listener {
            listener.stop().await;
        }
        self.interfaces = None;
    }

    /// Applies one edit and says which events to publish, including after a failure.
    async fn apply(
        &mut self,
        change: &LanChange,
        config: &DiscoveryConfig,
    ) -> (Publish, Result<()>) {
        match change {
            LanChange::Restart => {
                if !self.status().enabled {
                    return (Publish::STATUS, Ok(()));
                }
                self.stop().await;
                (Publish::ALL, self.enable(config, false).await)
            }
            LanChange::Enabled(true) => (Publish::STATUS, self.enable(config, true).await),
            LanChange::Enabled(false) => {
                self.stop().await;
                (Publish::DISABLED, self.persist_enabled(false).await)
            }
            LanChange::AllowSensitive(allow) => {
                (Publish::STATUS, self.allow_sensitive(*allow).await)
            }
            LanChange::Receive(device_id, enabled) => {
                let changed = match self.authorization() {
                    Ok(authorization) => authorization
                        .set_receive_enabled(device_id.clone(), *enabled)
                        .await
                        .map_err(AppError::from),
                    Err(error) => Err(error),
                };
                Publish::peers_if(changed)
            }
            LanChange::AutoSend(device_id, enabled) => {
                let changed = match self.authorization() {
                    Ok(authorization) => authorization
                        .set_auto_send(device_id.clone(), *enabled)
                        .await
                        .map_err(AppError::from),
                    Err(error) => Err(error),
                };
                Publish::peers_if(changed)
            }
            LanChange::Remove(device_id) => {
                let changed = match self.authorization() {
                    Ok(authorization) => authorization
                        .remove_peer(device_id.clone())
                        .await
                        .map_err(AppError::from),
                    Err(error) => Err(error),
                };
                Publish::peers_if(changed)
            }
            LanChange::Reset { turn_off } => (Publish::ALL, self.reset(config, *turn_off).await),
        }
    }

    /// Forgets all trust and ends every session through `reset_trust`. The opt-in and a running
    /// listener stay unless `turn_off`; a saved opt-in that bad peers kept from starting resumes
    /// now.
    async fn reset(&mut self, config: &DiscoveryConfig, turn_off: bool) -> Result<()> {
        if turn_off {
            self.stop().await;
        }
        self.pairing.cancel().await;
        self.authorization()?.reset_trust().await?;
        self.invalid_peers = false;
        if turn_off {
            return self.persist_enabled(false).await;
        }
        if self.choices().enabled && !self.listening() {
            if let Err(error) = self.enable(config, false).await {
                log::warn!("LAN could not resume listening after reset: {error}");
            }
        }
        Ok(())
    }
}

#[cfg(target_os = "macos")]
const DEVICE_KIND: &str = "mac";
#[cfg(target_os = "macos")]
const FALLBACK_NAME: &str = "Mac";
#[cfg(target_os = "windows")]
const DEVICE_KIND: &str = "pc";
#[cfg(target_os = "windows")]
const FALLBACK_NAME: &str = "PC";

/// Normalizes the operating system's device label with the same rules as pairing.
fn device_name() -> String {
    whoami::devicename()
        .ok()
        .and_then(|name| DeviceName::from_system(&name))
        .map(DeviceName::into_string)
        .unwrap_or_else(|| FALLBACK_NAME.to_owned())
}

#[cfg(target_os = "macos")]
fn load_platform_key(bootstrap: &Path) -> anyhow::Result<DeviceIdentity> {
    DeviceIdentity::load_or_create(&super::keystore::macos::MacKeyStore::new(bootstrap)?)
}

#[cfg(target_os = "windows")]
fn load_platform_key(bootstrap: &Path) -> anyhow::Result<DeviceIdentity> {
    DeviceIdentity::load_or_create(&super::keystore::windows::WindowsKeyStore::new(bootstrap))
}

/// Starts LAN initialization after DatabaseState is registered, off the app startup path.
pub(crate) fn init(app: &AppHandle, db: DatabaseState) {
    let service = LanService::new(is_local, native_factory(), read_snapshot, Firewall::SYSTEM);
    app.manage(service.clone());

    let mut presence = service.0.discovery.changed.subscribe();
    let mut peers_changed = service.0.peers_changed.subscribe();
    let presence_service = Arc::downgrade(&service.0);
    let presence_app = app.clone();
    tauri::async_runtime::spawn(async move {
        loop {
            let peers_edited = tokio::select! {
                Ok(()) = presence.changed() => false,
                Ok(()) = peers_changed.changed() => true,
                else => break,
            };
            let Some(service) = presence_service.upgrade() else {
                break;
            };
            let mut lifecycle = service.lifecycle.lock().await;
            if !lifecycle.closing {
                let current = lifecycle.status().problem == Some(Problem::LocalNetworkDenied);
                if current != lifecycle.published_denial {
                    lifecycle.emit_status(&presence_app);
                }
                if peers_edited {
                    lifecycle.emit_peers(&presence_app);
                } else {
                    lifecycle.emit_presence(&presence_app);
                    lifecycle.pairing.refresh_picker();
                }
            }
        }
    });

    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        let worker_app = app.clone();
        let owner = service.0.clone();
        let loaded = tokio::task::spawn_blocking(move || {
            let mut lifecycle = load_for_app(worker_app, &owner, db);
            lifecycle.name = device_name();
            lifecycle
        })
        .await
        .unwrap_or_else(|error| {
            log::warn!("LAN initialization worker failed: {error}");
            Lifecycle::unavailable(Problem::KeyStoreUnavailable, service.0.pairing.clone())
        });
        service
            .finish_initialization(loaded, async |lifecycle| {
                lifecycle.emit_status(&app);
                lifecycle.emit_peers(&app);
            })
            .await;
    });
}

fn load_for_app(app: AppHandle, owner: &Inner, db: DatabaseState) -> Lifecycle {
    #[cfg(target_os = "windows")]
    if !matches!(crate::admin::process_elevation(), Ok(false)) {
        // TODO: Confine LAN file I/O against reparse-point races before using it when elevated.
        return Lifecycle::unavailable(Problem::ElevatedUnsupported, owner.pairing.clone());
    }

    let bootstrap = match crate::core::paths::bootstrap_dir(&app) {
        Ok(path) => path,
        Err(error) => {
            log::warn!("LAN bootstrap directory unavailable: {error}");
            return Lifecycle::unavailable(Problem::KeyStoreUnavailable, owner.pairing.clone());
        }
    };
    let settings = app.clone();
    Lifecycle::load(
        &bootstrap,
        || load_platform_key(&bootstrap),
        owner,
        db,
        move || {
            settings
                .try_state::<SettingsStore>()
                .map(|store| store.snapshot().clipboard)
                .unwrap_or_default()
        },
        move |payload| emit_updated(&app, payload),
    )
}

/// Resumes an unresolved first opt-in when macOS returns focus to Preferences.
#[cfg(target_os = "macos")]
pub(crate) fn preferences_focused(app: &AppHandle) {
    if let Some(service) = app.try_state::<LanService>() {
        service.recheck_on_preferences_focus(app.clone());
    }
}

/// Stops live LAN work on app exit while retaining the last saved preference.
pub(crate) async fn stop(app: &AppHandle) {
    if let Some(service) = app.try_state::<LanService>() {
        if tokio::time::timeout(EXIT_WAIT, service.shutdown())
            .await
            .is_err()
        {
            log::warn!("LAN shutdown exceeded its deadline");
        }
    }
}

#[cfg(test)]
mod tests;

#[cfg(test)]
#[test]
fn pairing_events_match_typescript() {
    let events = include_str!("../../../src/constants/events.ts");
    assert!(events.contains(&format!("\"{LAN_PAIRING_EVENT}\"")));
    assert!(events.contains(&format!("\"{LAN_PEERS_EVENT}\"")));
}
