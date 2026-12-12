//! Shared authorization for pairing and for both directions of delivery.

use std::collections::HashMap;
use std::future::Future;
use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use tokio::sync::{watch, Mutex as AsyncMutex, RwLock, Semaphore};

use super::peers::PeerStore;
use super::session_error::{DeliveryError, Stage};
use super::traffic::Traffic;
use super::PeerRecord;

use crate::lan::identity::DeviceId;
use crate::lan::tls::TrustedSpkis;

/// Maximum number of admitted inbound transfers from any one peer.
pub(super) const MAX_PEER_CONNECTIONS: usize = 2;
/// Maximum number of overflow replies open for one peer.
pub(super) const MAX_PEER_BUSY_REPLIES: usize = 2;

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

/// Inbound transfer state for one paired peer, including revocation shared with outbound sends.
pub(super) struct PeerTransfers {
    /// Serializes the receipt check, database write and receipt insertion for this peer.
    pub(super) commit: AsyncMutex<()>,
    /// Receipts and rate budget that survive socket retries.
    traffic: Mutex<Traffic>,
    /// Inbound transfer permits held through the reply.
    pub(super) connections: Arc<Semaphore>,
    /// Per-peer permits for the separate Busy lane.
    pub(super) busy_replies: Arc<Semaphore>,
    cancel: watch::Sender<()>,
}

/// The revocable authorization for a single transfer or send with its retry.
#[derive(Clone)]
pub(super) struct Session {
    pub(super) device_id: DeviceId,
    pub(super) transfers: Arc<PeerTransfers>,
    lan_cancel: watch::Receiver<()>,
    peer_cancel: watch::Receiver<()>,
}

/// Why a new outbound session could not be authorized.
#[allow(dead_code, reason = "The send command is wired with discovery")]
pub(super) enum SendAuthorizationError {
    /// LAN is off.
    Disabled,
    /// The selected pairing no longer exists.
    Unpaired,
    /// Local authorization state is unavailable.
    Unavailable,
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
            for (_, state) in gate
                .transfers
                .get_mut()
                .unwrap_or_else(PoisonError::into_inner)
                .drain()
            {
                state.cancel.send_replace(());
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
            if let Some(state) = gate
                .transfers
                .get_mut()
                .unwrap_or_else(PoisonError::into_inner)
                .remove(&device_id)
            {
                state.cancel.send_replace(());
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
        gate.session(device_id, lan_cancel)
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
        let session = gate
            .session(device_id.to_owned(), self.subscribe())
            .map_err(|_| SendAuthorizationError::Unavailable)?;
        Ok((peer, session))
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
    fn session(
        &self,
        device_id: DeviceId,
        lan_cancel: watch::Receiver<()>,
    ) -> Result<Session, DeliveryError> {
        let transfers = self
            .transfers
            .lock()
            .map_err(|_| DeliveryError::Unavailable)?
            .entry(device_id.clone())
            .or_insert_with(|| {
                Arc::new(PeerTransfers {
                    commit: AsyncMutex::new(()),
                    traffic: Mutex::new(Traffic::new()),
                    connections: Arc::new(Semaphore::new(MAX_PEER_CONNECTIONS)),
                    busy_replies: Arc::new(Semaphore::new(MAX_PEER_BUSY_REPLIES)),
                    cancel: watch::channel(()).0,
                })
            })
            .clone();
        Ok(Session {
            device_id,
            peer_cancel: transfers.cancel.subscribe(),
            transfers,
            lan_cancel,
        })
    }
}

impl Session {
    /// Locks this peer's receipt and rate-limit state.
    pub(super) fn traffic(&self) -> Result<MutexGuard<'_, Traffic>, DeliveryError> {
        self.transfers
            .traffic
            .lock()
            .map_err(|_| DeliveryError::Unavailable)
    }

    /// Gives revocation priority over the next socket operation or its deadline.
    pub(super) async fn io<T, E: Into<DeliveryError>>(
        &self,
        stage: Stage,
        limit: Duration,
        operation: impl Future<Output = Result<T, E>>,
    ) -> Result<T, DeliveryError> {
        tokio::select! {
            biased;
            () = self.revoked() => Err(DeliveryError::Revoked),
            result = stage.run(limit, operation) => result,
        }
    }

    /// Waits for either revocation without consuming it for later stages or the retry.
    pub(super) async fn revoked(&self) {
        let mut lan = self.lan_cancel.clone();
        let mut peer = self.peer_cancel.clone();
        tokio::select! {
            _ = lan.changed() => {}
            _ = peer.changed() => {}
        }
    }

    /// Checks whether either revocation source has changed since session creation.
    pub(super) fn cancelled(&self) -> bool {
        has_changed(&self.lan_cancel) || has_changed(&self.peer_cancel)
    }
}

/// A dropped authorization owner invalidates the session as well.
fn has_changed(signal: &watch::Receiver<()>) -> bool {
    signal.has_changed().unwrap_or(true)
}
