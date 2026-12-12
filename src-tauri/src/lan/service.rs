//! Owns LAN initialization, persistent opt-in and the listener's lifetime.

use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicUsize;
use std::sync::Arc;
use std::time::Duration;

use chrono::{DateTime, Utc};
use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager};
use tokio::sync::{watch, Mutex};

use super::authorization::{Authorization, ReceivePause};
use super::delivery::DeliveryEndpoint;
use super::identity::{DeviceId, DeviceIdentity};
use super::listener::{is_local, Listener, LocalPeer};
use super::wire::DeviceName;
use super::{lan_dir, state, PeerRecord};
use crate::clipboard::{emit_updated, ClipboardUpdated};
use crate::core::Result;
use crate::db::DatabaseState;
use crate::settings::{Clipboard, SettingsStore};

const LAN_STATUS_EVENT: &str = "lan://status";
const LAN_PEERS_EVENT: &str = "lan://peers";
const EXIT_WAIT: Duration = Duration::from_secs(3);

#[derive(Clone, Copy, Serialize, thiserror::Error, Debug)]
#[serde(rename_all = "camelCase")]
enum Problem {
    #[error("keyStoreUnavailable")]
    KeyStoreUnavailable,
    #[error("peerStoreUnreadable")]
    PeerStoreUnreadable,
    #[error("stateVersionUnsupported")]
    StateVersionUnsupported,
    #[cfg(target_os = "windows")]
    #[error("firewallRuleMissing")]
    FirewallRuleMissing,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct LanStatus {
    enabled: bool,
    available: bool,
    device_name: String,
    device_kind: &'static str,
    listening: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    problem: Option<Problem>,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct PairedDevice {
    device_id: DeviceId,
    name: DeviceName,
    paired_at: DateTime<Utc>,
    receive_enabled: bool,
}

impl From<PeerRecord> for PairedDevice {
    fn from(peer: PeerRecord) -> Self {
        Self {
            device_id: peer.device_id,
            name: peer.name,
            paired_at: peer.paired_at,
            receive_enabled: peer.receive_enabled,
        }
    }
}

pub(crate) enum LanChange {
    Enabled(bool),
    Receive(DeviceId, bool),
    Remove(DeviceId),
    Reset,
}

struct SavedState {
    path: PathBuf,
    enabled: bool,
}

struct Lifecycle {
    name: String,
    authorization: Option<Arc<Authorization>>,
    endpoint: Option<Arc<DeliveryEndpoint>>,
    saved: Option<SavedState>,
    invalid_state: bool,
    invalid_peers: bool,
    key_unavailable: bool,
    #[cfg(target_os = "windows")]
    firewall_missing: bool,
    listener: Option<Listener>,
    closing: bool,
}

struct Inner {
    lifecycle: Mutex<Lifecycle>,
    suspension: Arc<AtomicUsize>,
    local_peer: LocalPeer,
    initialized: watch::Sender<bool>,
}

/// The managed LAN owner. All lifecycle edits serialize with startup and shutdown.
#[derive(Clone)]
pub(crate) struct LanService(Arc<Inner>);

impl LanService {
    fn new(local_peer: LocalPeer) -> Self {
        Self(Arc::new(Inner {
            lifecycle: Mutex::new(Lifecycle::new()),
            suspension: Arc::default(),
            local_peer,
            initialized: watch::channel(false).0,
        }))
    }

    pub(crate) async fn status(&self) -> LanStatus {
        self.0.lifecycle.lock().await.status()
    }

    pub(crate) async fn peers(&self) -> Result<Vec<PairedDevice>> {
        self.0.lifecycle.lock().await.peers()
    }

    /// Lets overlap with startup or another import without opening a window for History writes.
    pub(crate) async fn suspend_receive(&self) -> ReceivePause {
        let lifecycle = self.0.lifecycle.lock().await;
        match &lifecycle.authorization {
            Some(authorization) => authorization.suspend().await,
            None => ReceivePause::begin(&self.0.suspension),
        }
    }

    /// Owns the edit to completion even if the invoke awaiting it is dropped.
    pub(crate) async fn change(&self, change: LanChange, app: AppHandle) -> Result<()> {
        let service = self.clone();
        tokio::spawn(async move {
            let _ = service
                .0
                .initialized
                .subscribe()
                .wait_for(|ready| *ready)
                .await;
            let mut lifecycle = service.0.lifecycle.lock().await;
            if lifecycle.closing {
                return Err(anyhow::anyhow!("LAN service is shutting down").into());
            }
            let result = lifecycle.apply(&change, service.0.local_peer).await;
            match change {
                LanChange::Enabled(_) => lifecycle.emit_status(&app),
                LanChange::Receive(_, _) | LanChange::Remove(_) if result.is_ok() => {
                    lifecycle.emit_peers(&app);
                }
                LanChange::Reset => {
                    lifecycle.emit_status(&app);
                    lifecycle.emit_peers(&app);
                }
                _ => {}
            }
            result
        })
        .await
        .map_err(anyhow::Error::from)?
    }

    /// Installs the loaded state, resumes the listener if opted in, and publishes before edits.
    async fn finish_initialization(&self, mut loaded: Lifecycle, publish: impl FnOnce(&Lifecycle)) {
        let mut lifecycle = self.0.lifecycle.lock().await;
        if lifecycle.closing {
            return;
        }

        if loaded.saved.as_ref().is_some_and(|saved| saved.enabled) {
            if let Err(error) = loaded.enable(self.0.local_peer, false).await {
                log::warn!("LAN startup could not resume listening: {error:#}");
            }
        }

        *lifecycle = loaded;
        self.0.initialized.send_replace(true);
        publish(&lifecycle);
    }

    async fn shutdown(&self) {
        let mut lifecycle = self.0.lifecycle.lock().await;
        lifecycle.closing = true;
        self.0.initialized.send_replace(true);
        lifecycle.stop().await;
        lifecycle.endpoint = None;
    }
}

impl Lifecycle {
    fn new() -> Self {
        Self {
            name: FALLBACK_NAME.to_owned(),
            authorization: None,
            endpoint: None,
            saved: None,
            invalid_state: false,
            invalid_peers: false,
            key_unavailable: false,
            #[cfg(target_os = "windows")]
            firewall_missing: false,
            listener: None,
            closing: false,
        }
    }

    /// Loads validated paths and trust on a blocking worker, keeping reset available on bad peers.
    fn load(
        bootstrap: &Path,
        load_key: impl FnOnce() -> anyhow::Result<DeviceIdentity>,
        suspension: Arc<AtomicUsize>,
        db: DatabaseState,
        settings: impl Fn() -> Clipboard + Send + Sync + 'static,
        notify: impl Fn(ClipboardUpdated) + Send + Sync + 'static,
    ) -> Self {
        let mut lifecycle = Self::new();
        let path = lan_dir(bootstrap).join("state.json");
        match state::read(&path) {
            Ok(enabled) => lifecycle.saved = Some(SavedState { path, enabled }),
            Err(error) => {
                log::warn!("LAN state unavailable: {error:#}");
                lifecycle.invalid_state = true;
            }
        }

        let (authorization, peer_error) = Authorization::open_recoverable(bootstrap, suspension);
        if let Some(error) = peer_error {
            log::warn!("LAN peer store unavailable: {error:#}");
            lifecycle.invalid_peers = true;
        }
        let authorization = Arc::new(authorization);
        let endpoint = load_key().and_then(|identity| {
            Ok(DeliveryEndpoint::new(
                &identity,
                authorization.clone(),
                db,
                settings,
                notify,
            )?)
        });
        lifecycle.authorization = Some(authorization);
        match endpoint {
            Ok(endpoint) => lifecycle.endpoint = Some(Arc::new(endpoint)),
            Err(error) => {
                log::warn!("LAN identity unavailable: {error:#}");
                lifecycle.key_unavailable = true;
            }
        }
        lifecycle
    }

    fn problem(&self) -> Option<Problem> {
        #[cfg(target_os = "windows")]
        if self.firewall_missing {
            return Some(Problem::FirewallRuleMissing);
        }
        if self.invalid_state {
            return Some(Problem::StateVersionUnsupported);
        }
        if self.invalid_peers {
            return Some(Problem::PeerStoreUnreadable);
        }
        if self.key_unavailable {
            return Some(Problem::KeyStoreUnavailable);
        }
        None
    }

    fn status(&self) -> LanStatus {
        let listening = self.listener.as_ref().is_some_and(Listener::is_running);
        LanStatus {
            enabled: listening,
            available: self.endpoint.is_some() && self.saved.is_some() && !self.invalid_peers,
            device_name: self.name.clone(),
            device_kind: DEVICE_KIND,
            listening,
            problem: self.problem(),
        }
    }

    fn peers(&self) -> Result<Vec<PairedDevice>> {
        let Some(authorization) = &self.authorization else {
            return Ok(Vec::new());
        };
        Ok(authorization.list()?.into_iter().map(Into::into).collect())
    }

    fn emit_status(&self, app: &AppHandle) {
        if let Err(error) = app.emit(LAN_STATUS_EVENT, self.status()) {
            log::warn!("LAN status notification failed: {error}");
        }
    }

    fn emit_peers(&self, app: &AppHandle) {
        match self.peers() {
            Ok(peers) => {
                if let Err(error) = app.emit(LAN_PEERS_EVENT, peers) {
                    log::warn!("LAN peer notification failed: {error}");
                }
            }
            Err(error) => log::warn!("LAN peers unavailable: {error}"),
        }
    }

    /// Updates the saved preference only after the atomic write is complete.
    async fn persist(&mut self, enabled: bool) -> Result<()> {
        let Some(saved) = &mut self.saved else {
            return Ok(());
        };
        if saved.enabled != enabled {
            let path = saved.path.clone();
            tokio::task::spawn_blocking(move || state::write(&path, enabled))
                .await
                .map_err(anyhow::Error::from)??;
            saved.enabled = enabled;
        }
        Ok(())
    }

    fn authorization(&self) -> Result<&Authorization> {
        self.authorization
            .as_deref()
            .ok_or_else(|| anyhow::anyhow!("LAN authorization is unavailable").into())
    }

    /// Binds first. A failed bind or persistence error cannot publish an enabled listener.
    async fn enable(&mut self, local_peer: LocalPeer, save: bool) -> Result<()> {
        #[cfg(target_os = "windows")]
        {
            let rule = check_firewall_rule();
            self.firewall_missing = rule.is_err();
            rule.map_err(anyhow::Error::new)?;
        }

        if let Some(problem) = self.problem() {
            return Err(anyhow::Error::new(problem).into());
        }
        if self.listener.as_ref().is_some_and(Listener::is_running) {
            return Ok(());
        }

        let endpoint = self
            .endpoint
            .clone()
            .ok_or_else(|| anyhow::anyhow!("LAN service is unavailable"))?;
        let socket = Listener::bind().map_err(|error| {
            log::warn!("LAN listener could not bind: {:?}", error.kind());
            anyhow::anyhow!("LAN listener could not bind")
        })?;
        if save {
            self.persist(true).await?;
        }
        self.authorization()?.set_enabled(true).await;
        self.listener = Some(Listener::start(socket, endpoint, local_peer));
        Ok(())
    }

    /// Revokes all sessions before closing the listening socket and joining transports.
    async fn stop(&mut self) {
        let listener = self.listener.take();
        if let Some(authorization) = &self.authorization {
            authorization.set_enabled(false).await;
        }
        if let Some(listener) = listener {
            listener.stop().await;
        }
    }

    async fn apply(&mut self, change: &LanChange, local_peer: LocalPeer) -> Result<()> {
        match change {
            LanChange::Enabled(true) => self.enable(local_peer, true).await,
            LanChange::Enabled(false) => {
                self.stop().await;
                self.persist(false).await
            }
            LanChange::Receive(device_id, enabled) => {
                self.authorization()?
                    .set_receive_enabled(device_id.clone(), *enabled)
                    .await?;
                Ok(())
            }
            LanChange::Remove(device_id) => {
                self.authorization()?.remove_peer(device_id.clone()).await?;
                Ok(())
            }
            LanChange::Reset => {
                self.stop().await;
                let saved = self.persist(false).await;
                self.authorization()?.reset_trust().await?;
                self.invalid_peers = false;
                saved
            }
        }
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
        .and_then(|name| DeviceName::try_from(name).ok())
        .map(DeviceName::into_string)
        .unwrap_or_else(|| FALLBACK_NAME.to_owned())
}

#[cfg(target_os = "windows")]
fn check_firewall_rule() -> std::result::Result<(), Problem> {
    // TODO: Check for Plico's inbound Private/LocalSubnet rule before allowing a bind.
    Err(Problem::FirewallRuleMissing)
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
    let service = LanService::new(is_local);
    app.manage(service.clone());

    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        let worker_app = app.clone();
        let suspension = service.0.suspension.clone();
        let loaded = tokio::task::spawn_blocking(move || {
            let mut lifecycle = load_for_app(worker_app, suspension, db);
            lifecycle.name = device_name();
            lifecycle
        })
        .await
        .unwrap_or_else(|error| {
            log::warn!("LAN initialization worker failed: {error}");
            Lifecycle {
                key_unavailable: true,
                ..Lifecycle::new()
            }
        });
        service
            .finish_initialization(loaded, |lifecycle| {
                lifecycle.emit_status(&app);
                lifecycle.emit_peers(&app);
            })
            .await;
    });
}

fn load_for_app(app: AppHandle, suspension: Arc<AtomicUsize>, db: DatabaseState) -> Lifecycle {
    let unavailable = || Lifecycle {
        key_unavailable: true,
        ..Lifecycle::new()
    };
    #[cfg(target_os = "windows")]
    if !matches!(crate::admin::process_elevation(), Ok(false)) {
        // TODO: Confine LAN file I/O against reparse-point races before using it when elevated.
        return unavailable();
    }

    let bootstrap = match crate::core::paths::bootstrap_dir(&app) {
        Ok(path) => path,
        Err(error) => {
            log::warn!("LAN bootstrap directory unavailable: {error}");
            return unavailable();
        }
    };
    let settings = app.clone();
    Lifecycle::load(
        &bootstrap,
        || load_platform_key(&bootstrap),
        suspension,
        db,
        move || settings.state::<SettingsStore>().snapshot().clipboard,
        move |payload| emit_updated(&app, payload),
    )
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
