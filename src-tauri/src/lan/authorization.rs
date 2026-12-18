//! Shared authorization for pairing and for both directions of delivery.

use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use tokio::sync::{watch, RwLock};

use super::peers::PeerStore;
use super::service::auto_send::AutoDispatch;
use super::session::{has_changed, PeerTransfers, Session};
use super::session_error::DeliveryError;
use super::PeerRecord;

use crate::core::sync::LockExt;
use crate::lan::identity::DeviceId;
use crate::lan::tls::TrustedSpkis;

/// Owns the installation's LAN state, peer trust and cancellation signals.
pub(super) struct Authorization {
    pub(super) gate: Arc<RwLock<Gate>>,
    /// Changed only under the write gate, so a commit sees one value; read without waiting on it.
    allow_sensitive: AtomicBool,
    peers: Arc<PeerStore>,
    auto_dispatch: Arc<AutoDispatch>,
    lan_cancel: watch::Sender<()>,
    peers_changed: watch::Sender<()>,
    trust_changed: watch::Sender<()>,
}

/// Serializes policy changes with authorized History writes.
pub(super) struct Gate {
    pub(super) enabled: bool,
    transfers: Mutex<HashMap<DeviceId, Arc<PeerTransfers>>>,
    suspension: Arc<AtomicUsize>,
}

/// Keeps inbound History commits suspended until the last overlapping import ends.
pub(crate) struct ReceivePause(Arc<AtomicUsize>);

impl ReceivePause {
    /// Called while the write gate is held, or before the authorization owner is installed.
    pub(super) fn begin(suspension: &Arc<AtomicUsize>) -> Self {
        suspension.fetch_add(1, Ordering::Relaxed);
        Self(suspension.clone())
    }
}

impl Drop for ReceivePause {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::Relaxed);
    }
}

/// Why a new outbound session could not be authorized.
pub(super) enum SendAuthorizationError {
    /// LAN is off.
    Disabled,
    /// The selected pairing no longer exists.
    Unpaired,
}

impl Authorization {
    #[cfg(test)]
    pub(super) fn open(bootstrap_dir: &Path) -> anyhow::Result<Self> {
        Ok(Self::new(
            PeerStore::open(bootstrap_dir)?,
            Arc::default(),
            watch::channel(()).0,
            Arc::default(),
        ))
    }

    /// Retains an empty, resettable store when on-disk records failed validation.
    pub(super) fn open_recoverable(
        bootstrap_dir: &Path,
        suspension: Arc<AtomicUsize>,
        peers_changed: watch::Sender<()>,
        auto_dispatch: Arc<AutoDispatch>,
    ) -> (Self, Option<anyhow::Error>) {
        match PeerStore::open(bootstrap_dir) {
            Ok(peers) => (
                Self::new(peers, suspension, peers_changed, auto_dispatch),
                None,
            ),
            Err(error) => (
                Self::new(
                    PeerStore::unavailable(bootstrap_dir),
                    suspension,
                    peers_changed,
                    auto_dispatch,
                ),
                Some(error),
            ),
        }
    }

    fn new(
        peers: PeerStore,
        suspension: Arc<AtomicUsize>,
        peers_changed: watch::Sender<()>,
        auto_dispatch: Arc<AutoDispatch>,
    ) -> Self {
        Self {
            gate: Arc::new(RwLock::new(Gate {
                enabled: false,
                transfers: Mutex::new(HashMap::new()),
                suspension,
            })),
            allow_sensitive: AtomicBool::new(false),
            peers: Arc::new(peers),
            auto_dispatch,
            lan_cancel: watch::channel(()).0,
            peers_changed,
            trust_changed: watch::channel(()).0,
        }
    }

    /// Waits for active commits, then refuses new History writes until import completes.
    pub(super) async fn suspend(&self) -> ReceivePause {
        let gate = self.gate.write().await;
        ReceivePause::begin(&gate.suspension)
    }

    /// Removes all saved trust and revokes sessions after active commits finish.
    pub(super) async fn reset_trust(&self) -> anyhow::Result<()> {
        let trust_changed = self.trust_changed.clone();
        let auto_dispatch = self.auto_dispatch.clone();
        self.with_store_write(move |peers, gate| {
            peers.reset()?;
            auto_dispatch.retain_devices(HashSet::new());
            trust_changed.send_replace(());
            for (_, state) in gate.transfers.lock_or_recover().drain() {
                state.revoke();
            }
            Ok(())
        })
        .await
    }

    /// Returns the live trust set for both TLS roles.
    pub(super) fn trusted_spkis(&self) -> TrustedSpkis {
        self.peers.trusted_spkis()
    }

    /// Subscribes before an inbound handshake so LAN shutdown cancels it too.
    pub(super) fn subscribe(&self) -> watch::Receiver<()> {
        self.lan_cancel.subscribe()
    }

    /// Reads the paired record. Policy decisions keep the authorization gate held.
    pub(super) fn find(&self, device_id: &DeviceId) -> Option<PeerRecord> {
        self.peers.find(device_id)
    }

    /// Persists a mutually confirmed pairing through the same gate as delivery.
    pub(super) async fn save_peer(&self, peer: PeerRecord) -> anyhow::Result<()> {
        let changed = self.peers_changed.clone();
        let trust_changed = self.trust_changed.clone();
        let auto_dispatch = self.auto_dispatch.clone();
        self.with_store_write(move |peers, gate| {
            peers.save(peer)?;
            if gate.enabled {
                auto_dispatch.retain_devices(peers.auto_send_devices());
            }
            trust_changed.send_replace(());
            changed.send_replace(());
            Ok(())
        })
        .await
    }

    /// Snapshots committed records and recognition hints without queuing behind History writes.
    pub(super) fn list_with_recognition(&self) -> Vec<(PeerRecord, bool)> {
        self.peers.list_with_recognition()
    }

    /// Paired devices the user opted in to automatic sends.
    pub(super) fn auto_send_devices(&self) -> HashSet<DeviceId> {
        self.peers.auto_send_devices()
    }

    /// Captures the trust generation before a connection observes recognition.
    pub(super) fn observe_trust(&self) -> watch::Receiver<()> {
        self.trust_changed.subscribe()
    }

    /// Discards an authenticated result if trust changed while its connection was in flight.
    pub(super) async fn set_recognized(
        &self,
        id: &DeviceId,
        recognized: bool,
        trust: &watch::Receiver<()>,
    ) {
        let gate = self.gate.read().await;
        if !gate.enabled || has_changed(trust) || self.find(id).is_none() {
            return;
        }

        if self.peers.set_recognized(id, recognized) {
            self.peers_changed.send_replace(());
        }
    }

    /// Changes LAN state after authorized commits finish. Disabling closes open sessions.
    pub(super) async fn set_enabled(&self, enabled: bool) {
        let mut gate = self.gate.write().await;
        self.update_enabled(&mut gate, enabled);
    }

    /// Restores the saved choice before the owner is shared.
    pub(super) fn restore_sensitive(&mut self, allow: bool) {
        *self.allow_sensitive.get_mut() = allow;
    }

    /// Changes the choice after authorized commits finish. A send checks it again before writing.
    pub(super) async fn set_sensitive(&self, allow: bool) {
        let _gate = self.gate.write().await;
        self.allow_sensitive.store(allow, Ordering::Relaxed);
    }

    /// Whether the user lets recognized secrets leave and enter this device.
    pub(super) fn allows_sensitive(&self) -> bool {
        self.allow_sensitive.load(Ordering::Relaxed)
    }

    /// Closes admission atomically with the idle check, so a transfer cannot enter before restart.
    #[cfg(target_os = "macos")]
    pub(super) async fn disable_if_idle(&self) -> bool {
        let mut gate = self.gate.write().await;
        if gate
            .transfers
            .lock_or_recover()
            .values()
            .any(|peer| peer.has_live_session())
        {
            return false;
        }

        self.update_enabled(&mut gate, false);
        true
    }

    fn update_enabled(&self, gate: &mut Gate, enabled: bool) {
        if gate.enabled && !enabled {
            self.lan_cancel.send_replace(());
            self.trust_changed.send_replace(());
        }
        self.auto_dispatch.retain_devices(if enabled {
            self.peers.auto_send_devices()
        } else {
            HashSet::new()
        });
        gate.enabled = enabled;
    }

    /// Persists a peer's receive preference after already authorized commits finish.
    pub(super) async fn set_receive_enabled(
        &self,
        device_id: DeviceId,
        enabled: bool,
    ) -> anyhow::Result<bool> {
        self.with_store_write(move |peers, _| peers.set_receive_enabled(&device_id, enabled))
            .await
    }

    /// Commits the choice and cancels any queued or active automatic send when disabled.
    pub(super) async fn set_auto_send(
        &self,
        device_id: DeviceId,
        enabled: bool,
    ) -> anyhow::Result<bool> {
        let auto_dispatch = self.auto_dispatch.clone();
        self.with_store_write(move |peers, gate| {
            let changed = peers.set_auto_send(&device_id, enabled)?;
            if changed && gate.enabled {
                auto_dispatch.retain_devices(peers.auto_send_devices());
            }
            Ok(changed)
        })
        .await
    }

    /// Revokes trust, forgets the peer's receipts and cancels open sessions after any commit drains.
    pub(super) async fn remove_peer(&self, device_id: DeviceId) -> anyhow::Result<bool> {
        let trust_changed = self.trust_changed.clone();
        let auto_dispatch = self.auto_dispatch.clone();
        self.with_store_write(move |peers, gate| {
            let removed = peers.remove(&device_id)?;
            if removed {
                trust_changed.send_replace(());
                if gate.enabled {
                    auto_dispatch.retain_devices(peers.auto_send_devices());
                }
            }
            if let Some(state) = gate.transfers.lock_or_recover().remove(&device_id) {
                state.revoke();
            }
            Ok(removed)
        })
        .await
    }

    /// Keeps the write gate held even if the caller drops the future while the store is writing.
    async fn with_store_write<T: Send + 'static>(
        &self,
        edit: impl FnOnce(&PeerStore, &mut Gate) -> anyhow::Result<T> + Send + 'static,
    ) -> anyhow::Result<T> {
        let mut gate = self.gate.clone().write_owned().await;
        let peers = self.peers.clone();
        tokio::task::spawn_blocking(move || edit(&peers, &mut gate)).await?
    }

    /// Authorizes an inbound TLS key and preserves cancellation from before the handshake.
    pub(super) async fn start_receive(
        &self,
        device_id: DeviceId,
        lan_cancel: watch::Receiver<()>,
    ) -> Result<Session, DeliveryError> {
        let gate = self.gate.read().await;
        if !gate.enabled || has_changed(&lan_cancel) || self.find(&device_id).is_none() {
            return Err(DeliveryError::Revoked);
        }
        Ok(gate.session(device_id, lan_cancel))
    }

    /// Snapshots the recipient and subscribes to both revocation sources before any socket opens.
    pub(super) async fn start_send(
        &self,
        device_id: &DeviceId,
    ) -> Result<(PeerRecord, Session), SendAuthorizationError> {
        let gate = self.gate.read().await;
        if !gate.enabled {
            return Err(SendAuthorizationError::Disabled);
        }
        let peer = self
            .find(device_id)
            .ok_or(SendAuthorizationError::Unpaired)?;
        Ok((peer, gate.session(device_id.to_owned(), self.subscribe())))
    }

    /// Checks current LAN and peer state immediately before writing the request.
    pub(super) async fn may_send(&self, session: &Session) -> bool {
        let gate = self.gate.read().await;
        gate.enabled && !session.cancelled() && self.find(&session.device_id).is_some()
    }
}

impl Gate {
    pub(super) fn suspended(&self) -> bool {
        self.suspension.load(Ordering::Relaxed) != 0
    }

    /// Obtains the peer's shared transfer state under the read side of the gate.
    fn session(&self, device_id: DeviceId, lan_cancel: watch::Receiver<()>) -> Session {
        let transfers = self
            .transfers
            .lock_or_recover()
            .entry(device_id.clone())
            .or_insert_with(|| Arc::new(PeerTransfers::new()))
            .clone();
        Session::new(device_id, transfers, lan_cancel)
    }
}
