//! Receipt retention and admission limits for one authenticated peer.

use std::collections::VecDeque;
use std::time::Duration;

use tokio::time::Instant;

use super::wire::{Outcome, TransferId};

/// Number of saved replies per peer, in completion order.
const RECEIPT_LIMIT: usize = 256;
/// Time a completed transfer remains eligible for retry deduplication.
pub(in crate::lan) const RECEIPT_TTL: Duration = Duration::from_secs(10 * 60);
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

struct Receipt {
    id: TransferId,
    outcome: Outcome,
    completed_at: Instant,
}

/// The small in-memory admission and receipt state for a paired peer.
pub(in crate::lan) struct Traffic {
    receipts: VecDeque<Receipt>,
    credit: Duration,
    refilled_at: Instant,
}

impl Traffic {
    /// Starts with a full token bucket and no saved replies.
    pub(in crate::lan) fn new() -> Self {
        Self {
            receipts: VecDeque::new(),
            credit: BURST_CREDIT,
            refilled_at: Instant::now(),
        }
    }

    /// Returns the original outcome for an unexpired transfer.
    pub(in crate::lan) fn cached(&mut self, id: TransferId) -> Option<Outcome> {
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
    pub(in crate::lan) fn remember(&mut self, id: TransferId, outcome: Outcome) {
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
    pub(in crate::lan) fn admit(&mut self) -> bool {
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
