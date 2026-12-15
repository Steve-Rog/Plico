//! A revocable transfer session, the per-peer state it shares, and its stage deadlines.

use std::collections::VecDeque;
use std::future::Future;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

use tokio::sync::{watch, Mutex as AsyncMutex, Semaphore};
use tokio::time::Instant;

use super::delivery::{Outcome, TransferId};
use super::identity::DeviceId;
use super::session_error::DeliveryError;
use crate::core::sync::LockExt;

/// Maximum number of admitted inbound transfers from any one peer.
pub(super) const MAX_PEER_CONNECTIONS: usize = 2;
/// Maximum number of overflow replies open for one peer.
pub(super) const MAX_PEER_BUSY_REPLIES: usize = 2;

/// Number of saved replies per peer, in completion order.
const RECEIPT_LIMIT: usize = 256;
/// Time a completed transfer remains eligible for retry deduplication.
pub(super) const RECEIPT_TTL: Duration = Duration::from_secs(10 * 60);
/// Transfers a peer may start before its bucket needs to refill.
const RATE_BURST: u32 = 30;
/// Number of transfers restored to the bucket per minute.
const RATE_PER_MINUTE: u32 = 30;
/// Time needed to restore one transfer.
const TRANSFER_CREDIT: Duration = Duration::from_secs(60)
    .checked_div(RATE_PER_MINUTE)
    .expect("nonzero refill rate");
/// Maximum time credit a peer may hold.
const BURST_CREDIT: Duration = TRANSFER_CREDIT
    .checked_mul(RATE_BURST)
    .expect("burst credit fits in a duration");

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

impl PeerTransfers {
    pub(super) fn new() -> Self {
        Self {
            commit: AsyncMutex::new(()),
            traffic: Mutex::new(Traffic::new()),
            connections: Arc::new(Semaphore::new(MAX_PEER_CONNECTIONS)),
            busy_replies: Arc::new(Semaphore::new(MAX_PEER_BUSY_REPLIES)),
            cancel: watch::channel(()).0,
        }
    }

    /// Each live delivery session holds a receiver for peer revocation.
    #[cfg(target_os = "macos")]
    pub(super) fn has_live_session(&self) -> bool {
        self.cancel.receiver_count() != 0
    }

    /// Ends every session of this peer, in both directions.
    pub(super) fn revoke(&self) {
        self.cancel.send_replace(());
    }
}

/// The revocable authorization for a single transfer or send with its retry.
#[derive(Clone)]
pub(super) struct Session {
    pub(super) device_id: DeviceId,
    pub(super) transfers: Arc<PeerTransfers>,
    lan_cancel: watch::Receiver<()>,
    peer_cancel: watch::Receiver<()>,
}

impl Session {
    /// Subscribes to the peer's revocation; `lan_cancel` was taken before any handshake.
    pub(super) fn new(
        device_id: DeviceId,
        transfers: Arc<PeerTransfers>,
        lan_cancel: watch::Receiver<()>,
    ) -> Self {
        Self {
            device_id,
            peer_cancel: transfers.cancel.subscribe(),
            transfers,
            lan_cancel,
        }
    }

    /// Locks this peer's receipt and rate-limit state.
    pub(super) fn traffic(&self) -> MutexGuard<'_, Traffic> {
        self.transfers.traffic.lock_or_recover()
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
pub(super) fn has_changed(signal: &watch::Receiver<()>) -> bool {
    signal.has_changed().unwrap_or(true)
}

/// Identifies the operation that exceeded its delivery deadline.
#[derive(Clone, Copy, Debug)]
pub(super) enum Stage {
    Connect,
    ClientHello,
    Handshake,
    Request,
    Header,
    Body,
    Reply,
    ReplyWrite,
}

impl Stage {
    /// Distinguishes an application deadline from an error reported by the socket.
    pub(super) async fn run<T, E: Into<DeliveryError>>(
        self,
        limit: Duration,
        operation: impl Future<Output = Result<T, E>>,
    ) -> Result<T, DeliveryError> {
        tokio::time::timeout(limit, operation)
            .await
            .map_err(|_| DeliveryError::Timeout(self))?
            .map_err(Into::into)
    }
}

struct Receipt {
    id: TransferId,
    outcome: Outcome,
    completed_at: Instant,
}

/// The small in-memory admission and receipt state for a paired peer.
pub(super) struct Traffic {
    receipts: VecDeque<Receipt>,
    credit: Duration,
    refilled_at: Instant,
}

impl Traffic {
    /// Starts with a full token bucket and no saved replies.
    fn new() -> Self {
        Self {
            receipts: VecDeque::new(),
            credit: BURST_CREDIT,
            refilled_at: Instant::now(),
        }
    }

    /// Returns the original outcome for an unexpired transfer.
    pub(super) fn cached(&mut self, id: TransferId) -> Option<Outcome> {
        let now = Instant::now();
        while self
            .receipts
            .front()
            .is_some_and(|receipt| now - receipt.completed_at >= RECEIPT_TTL)
        {
            self.receipts.pop_front();
        }

        self.receipts
            .iter()
            .find(|receipt| receipt.id == id)
            .map(|receipt| receipt.outcome)
    }

    /// Saves the reply before any write to the socket, keeping the newest receipts.
    pub(super) fn remember(&mut self, id: TransferId, outcome: Outcome) {
        if self.receipts.len() == RECEIPT_LIMIT {
            self.receipts.pop_front();
        }
        self.receipts.push_back(Receipt {
            id,
            outcome,
            completed_at: Instant::now(),
        });
    }

    /// Reserves a token before reading a new transfer's body.
    pub(super) fn admit(&mut self) -> bool {
        let now = Instant::now();
        self.credit = BURST_CREDIT.min(self.credit + (now - self.refilled_at));
        self.refilled_at = now;

        let Some(remaining) = self.credit.checked_sub(TRANSFER_CREDIT) else {
            return false;
        };
        self.credit = remaining;
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::time::advance;

    #[tokio::test(start_paused = true)]
    async fn bucket_refills_one_transfer_at_a_time() {
        let mut traffic = Traffic::new();
        for _ in 0..RATE_BURST {
            assert!(traffic.admit());
        }
        assert!(!traffic.admit());

        advance(TRANSFER_CREDIT - Duration::from_millis(1)).await;
        assert!(!traffic.admit());
        advance(Duration::from_millis(1)).await;
        assert!(traffic.admit());
        assert!(!traffic.admit());
    }

    #[tokio::test(start_paused = true)]
    async fn full_cache_evicts_the_oldest_receipt() {
        let mut traffic = Traffic::new();
        let oldest = TransferId::random().unwrap();
        traffic.remember(oldest, Outcome::Busy);
        for _ in 1..RECEIPT_LIMIT {
            traffic.remember(TransferId::random().unwrap(), Outcome::Busy);
        }
        assert_eq!(traffic.cached(oldest), Some(Outcome::Busy));

        let newest = TransferId::random().unwrap();
        traffic.remember(newest, Outcome::Delivered);
        assert_eq!(traffic.cached(oldest), None);
        assert_eq!(traffic.cached(newest), Some(Outcome::Delivered));
    }

    #[tokio::test(start_paused = true)]
    async fn receipt_expires_at_the_ttl_boundary() {
        let mut traffic = Traffic::new();
        let id = TransferId::random().unwrap();
        traffic.remember(id, Outcome::Failed);
        advance(RECEIPT_TTL - Duration::from_millis(1)).await;
        assert_eq!(traffic.cached(id), Some(Outcome::Failed));

        advance(Duration::from_millis(1)).await;
        assert_eq!(traffic.cached(id), None);
    }
}
