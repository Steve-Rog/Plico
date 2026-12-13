//! Shared authorization for pairing and for both directions of delivery.

use std::collections::HashMap;
use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use tokio::sync::{watch, RwLock};

use super::peers::PeerStore;
use super::session::{has_changed, PeerTransfers, Session};
use super::session_error::DeliveryError;
use super::PeerRecord;

use crate::core::sync::LockExt;
use crate::lan::identity::DeviceId;
use crate::lan::tls::TrustedSpkis;

/// Owns the installation's LAN state, peer trust and cancellation signals.
pub(super) struct Authorization {
    pub(super) gate: Arc<RwLock<Gate>>,
    peers: Arc<PeerStore>,
    lan_cancel: watch::Sender<()>,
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
#[allow(dead_code, reason = "The send command is wired with discovery")]
pub(super) enum SendAuthorizationError {
    /// LAN is off.
    Disabled,
    /// The selected pairing no longer exists.
    Unpaired,
}

impl Authorization {
    #[cfg(test)]
    pub(super) fn open(bootstrap_dir: &Path) -> anyhow::Result<Self> {
        Ok(Self::new(PeerStore::open(bootstrap_dir)?, Arc::default()))
    }

    /// Retains an empty, resettable store when on-disk records failed validation.
    pub(super) fn open_recoverable(
        bootstrap_dir: &Path,
        suspension: Arc<AtomicUsize>,
    ) -> (Self, Option<anyhow::Error>) {
        match PeerStore::open(bootstrap_dir) {
            Ok(peers) => (Self::new(peers, suspension), None),
            Err(error) => (
                Self::new(PeerStore::unavailable(bootstrap_dir), suspension),
                Some(error),
            ),
        }
    }

    fn new(peers: PeerStore, suspension: Arc<AtomicUsize>) -> Self {
        Self {
            gate: Arc::new(RwLock::new(Gate {
                enabled: false,
                transfers: Mutex::new(HashMap::new()),
                suspension,
            })),
            peers: Arc::new(peers),
            lan_cancel: watch::channel(()).0,
        }
    }

    pub(super) fn list(&self) -> anyhow::Result<Vec<PeerRecord>> {
        self.peers.list()
    }

    /// Waits for active commits, then refuses new History writes until import completes.
    pub(super) async fn suspend(&self) -> ReceivePause {
        let gate = self.gate.write().await;
        ReceivePause::begin(&gate.suspension)
    }

    /// Removes all saved trust and revokes sessions after active commits finish.
    pub(super) async fn reset_trust(&self) -> anyhow::Result<()> {
        self.with_store_write(|peers, gate| {
            peers.reset()?;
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
    #[allow(dead_code, reason = "The pairing window is wired in a later slice")]
    pub(super) async fn save_peer(&self, peer: PeerRecord) -> anyhow::Result<()> {
        self.with_store_write(move |peers, _| peers.save(peer))
            .await
    }

    /// Changes LAN state after authorized commits finish. Disabling closes open sessions.
    pub(super) async fn set_enabled(&self, enabled: bool) {
        let mut gate = self.gate.write().await;
        if gate.enabled && !enabled {
            self.lan_cancel.send_replace(());
        }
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

    /// Revokes trust, forgets the peer's receipts and cancels open sessions after any commit drains.
    pub(super) async fn remove_peer(&self, device_id: DeviceId) -> anyhow::Result<bool> {
        self.with_store_write(move |peers, gate| {
            let removed = peers.remove(&device_id)?;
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
    #[allow(dead_code, reason = "The send command is wired with discovery")]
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
    #[allow(dead_code, reason = "The send command is wired with discovery")]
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
