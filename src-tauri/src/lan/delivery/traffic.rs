//! Receipt retention and admission limits for one authenticated peer.

use std::collections::VecDeque;
use std::time::Duration;

use tokio::time::Instant;

use super::wire::{Outcome, TransferId};

/// Number of saved replies per peer, in completion order.
const RECEIPT_LIMIT: usize = 256;
/// Time a completed transfer remains eligible for retry deduplication.
pub(super) const RECEIPT_TTL: Duration = Duration::from_secs(10 * 60);
/// Allows an initial burst of 30 transfers and then refills at 30 per minute.
const BURST_CREDIT: Duration = Duration::from_secs(60);
/// Time needed to regain one transfer from the per-peer token bucket.
const TRANSFER_CREDIT: Duration = Duration::from_secs(2);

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
    pub(super) fn new() -> Self {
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
