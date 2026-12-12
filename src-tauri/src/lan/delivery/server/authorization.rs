//! Shared authorization for pairing and for both directions of delivery.

mod peers;

use std::collections::HashMap;
use std::future::Future;
use std::io;
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use tokio::sync::{watch, Mutex as AsyncMutex, RwLock, Semaphore};
use tokio::time::timeout;

pub(in crate::lan) use peers::PeerRecord;
use peers::PeerStore;

use crate::lan::identity::DeviceId;
use crate::lan::tls::TrustedSpkis;

use super::super::traffic::Traffic;

/// Maximum number of admitted inbound transfers from any one peer.
pub(super) const MAX_PEER_CONNECTIONS: usize = 2;

/// Owns the installation's LAN state, peer trust and cancellation signals.
pub(in crate::lan) struct Authorization {
    pub(super) gate: Arc<RwLock<Gate>>,
    peers: Arc<PeerStore>,
    lan_cancel: watch::Sender<()>,
}

/// Serializes policy changes with authorized History writes.
pub(super) struct Gate {
    pub(super) enabled: bool,
    transfers: Mutex<HashMap<DeviceId, Arc<PeerTransfers>>>,
}

/// State shared by both directions of delivery with one paired peer.
pub(super) struct PeerTransfers {
    /// Serializes the receipt check, database write and receipt insertion for this peer.
    pub(super) commit: AsyncMutex<()>,
    pub(super) traffic: Mutex<Traffic>,
    pub(super) connections: Arc<Semaphore>,
    cancel: watch::Sender<()>,
}

/// The revocable authorization for a single transfer or send with its retry.
#[derive(Clone)]
pub(in crate::lan::delivery) struct Session {
    pub(super) device_id: DeviceId,
    pub(super) transfers: Arc<PeerTransfers>,
    lan_cancel: watch::Receiver<()>,
    peer_cancel: watch::Receiver<()>,
}

/// Why a new outbound session could not be authorized.
pub(in crate::lan::delivery) enum SendAuthorizationError {
    /// LAN is off.
    Disabled,
    /// The selected pairing no longer exists.
    Unpaired,
    /// Local authorization state is unavailable.
    Unavailable,
}

impl Authorization {
    /// Opens the single authorization owner shared by pairing and delivery.
    pub(in crate::lan) fn open(bootstrap_dir: &Path) -> anyhow::Result<Self> {
        Ok(Self {
            gate: Arc::new(RwLock::new(Gate {
                enabled: false,
                transfers: Mutex::new(HashMap::new()),
            })),
            peers: Arc::new(PeerStore::open(bootstrap_dir)?),
            lan_cancel: watch::channel(()).0,
        })
    }

    /// Returns the live trust set for both TLS roles.
    pub(in crate::lan) fn trusted_spkis(&self) -> TrustedSpkis {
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
    pub(in crate::lan) async fn save_peer(&self, peer: PeerRecord) -> anyhow::Result<()> {
        let gate = self.gate.clone().write_owned().await;
        let peers = self.peers.clone();
        tokio::task::spawn_blocking(move || {
            let _gate = gate;
            peers.save(peer)
        })
        .await?
    }

    /// Changes LAN state after authorized commits finish. Disabling closes open sessions.
    pub(in crate::lan) async fn set_enabled(&self, enabled: bool) {
        let mut gate = self.gate.write().await;
        if gate.enabled && !enabled {
            self.lan_cancel.send_replace(());
        }
        gate.enabled = enabled;
    }

    /// Persists a peer's receive preference after already authorized commits finish.
    pub(in crate::lan) async fn set_receive_enabled(
        &self,
        device_id: DeviceId,
        enabled: bool,
    ) -> anyhow::Result<bool> {
        let gate = self.gate.clone().write_owned().await;
        let peers = self.peers.clone();
        tokio::task::spawn_blocking(move || {
            let _gate = gate;
            peers.set_receive_enabled(&device_id, enabled)
        })
        .await?
    }

    /// Revokes trust, forgets the peer's receipts and cancels open sessions after any commit drains.
    pub(in crate::lan) async fn remove_peer(&self, device_id: DeviceId) -> anyhow::Result<bool> {
        let mut gate = self.gate.clone().write_owned().await;
        let peers = self.peers.clone();
        tokio::task::spawn_blocking(move || {
            let removed = peers.remove(&device_id)?;
            if let Some(state) = gate
                .transfers
                .get_mut()
                .map_err(|_| anyhow::anyhow!("LAN sessions unavailable"))?
                .remove(&device_id)
            {
                state.cancel.send_replace(());
            }
            Ok(removed)
        })
        .await?
    }

    /// Authorizes an inbound TLS key and preserves cancellation from before the handshake.
    pub(super) async fn start_receive(
        &self,
        device_id: DeviceId,
        lan_cancel: watch::Receiver<()>,
    ) -> io::Result<Session> {
        let gate = self.gate.read().await;
        if has_changed(&lan_cancel) || self.find(&device_id).is_none() {
            return Err(cancelled());
        }
        gate.session(device_id, lan_cancel)
    }

    /// Snapshots the recipient and subscribes to both revocation sources before any socket opens.
    pub(in crate::lan::delivery) async fn start_send(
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
    pub(in crate::lan::delivery) async fn may_send(&self, session: &Session) -> bool {
        let gate = self.gate.read().await;
        gate.enabled && !session.cancelled() && self.find(&session.device_id).is_some()
    }
}

impl Gate {
    /// Obtains the peer's shared transfer state under the read side of the gate.
    fn session(&self, device_id: DeviceId, lan_cancel: watch::Receiver<()>) -> io::Result<Session> {
        let transfers = self
            .transfers
            .lock()
            .map_err(|_| unavailable())?
            .entry(device_id.clone())
            .or_insert_with(|| {
                Arc::new(PeerTransfers {
                    commit: AsyncMutex::new(()),
                    traffic: Mutex::new(Traffic::new()),
                    connections: Arc::new(Semaphore::new(MAX_PEER_CONNECTIONS)),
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
    /// Gives revocation priority over the next socket operation or its deadline.
    pub(in crate::lan::delivery) async fn io<T>(
        &self,
        limit: Duration,
        operation: impl Future<Output = io::Result<T>>,
    ) -> io::Result<T> {
        tokio::select! {
            biased;
            () = self.revoked() => Err(cancelled()),
            result = timeout(limit, operation) => result?,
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
    pub(in crate::lan::delivery) fn cancelled(&self) -> bool {
        has_changed(&self.lan_cancel) || has_changed(&self.peer_cancel)
    }
}

/// A dropped authorization owner invalidates the session as well.
fn has_changed(signal: &watch::Receiver<()>) -> bool {
    signal.has_changed().unwrap_or(true)
}

/// Reports that an explicit policy change ended a connection.
pub(super) fn cancelled() -> io::Error {
    io::Error::new(io::ErrorKind::ConnectionAborted, "LAN session ended")
}

/// Reports an unavailable in-memory authorization or transfer state.
pub(super) fn unavailable() -> io::Error {
    io::Error::other("LAN delivery state unavailable")
}
