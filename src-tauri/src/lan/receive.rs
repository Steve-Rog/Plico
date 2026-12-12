//! Receiver policy and History persistence for authenticated LAN text.

use std::fmt;
use std::time::Duration;

use anyhow::Context;
use chrono::Utc;
use serde::{Deserialize, Serialize};
use tokio::time::timeout;

use super::text::{self, TextRejection, MAX_TEXT_BYTES};
use super::PeerRecord;
use crate::clipboard::ingest::build_received_text;
use crate::clipboard::ClipboardUpdated;
use crate::core::{AppError, Result};
use crate::db::items::{upsert_item_in_transaction, ItemMatch, UpsertResult};
use crate::db::models::ClipboardItem;
use crate::db::DatabaseState;
use crate::settings::Capture;

const DATABASE_WAIT: Duration = Duration::from_secs(2);

/// Result of applying receive policy and persisting accepted text.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum ReceiveOutcome {
    /// History accepted the text.
    Delivered,
    /// Local receive policy declined the transfer.
    Refused {
        /// Receiver policy that declined the transfer.
        reason: RefusalReason,
    },
    /// The History database did not grant a write transaction in time.
    Busy,
    /// History returned a persistence error.
    Failed,
}

/// Receiver policies that can refuse a delivery.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum RefusalReason {
    /// The incoming text contains a secret or credential link.
    Secret,
    /// The incoming text has no content after trimming.
    Empty,
    /// The incoming text exceeds the receiver's byte limit.
    TooLarge,
    /// LAN, receiving from this peer, or plaintext capture is off.
    ReceiveOff,
}

impl fmt::Display for RefusalReason {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Secret => "secret",
            Self::Empty => "empty",
            Self::TooLarge => "too_large",
            Self::ReceiveOff => "receive_off",
        })
    }
}

/// Checks whether LAN and plaintext receiving are enabled for this peer.
pub(super) fn receive_allowed(peer: &PeerRecord, lan_enabled: bool, capture: &Capture) -> bool {
    lan_enabled && peer.receive_enabled && capture.text
}

/// Takes the locally trusted record for the authenticated sender and text from a size-bounded
/// delivery frame. The delivery service holds its receive-authorization guard across this call,
/// including the database commit.
pub(super) async fn receive_text(
    db: &DatabaseState,
    peer: &PeerRecord,
    lan_enabled: bool,
    capture: &Capture,
    text: &str,
    notify: impl FnOnce(ClipboardUpdated),
) -> ReceiveOutcome {
    receive_text_with(db, peer, lan_enabled, capture, text, DATABASE_WAIT, notify).await
}

/// Applies the local receive policy before looking up any History content. The refresh is local
/// and runs only after a committed change. The caller sees the same outcome for any match.
async fn receive_text_with(
    db: &DatabaseState,
    peer: &PeerRecord,
    lan_enabled: bool,
    capture: &Capture,
    text: &str,
    database_wait: Duration,
    notify: impl FnOnce(ClipboardUpdated),
) -> ReceiveOutcome {
    if !receive_allowed(peer, lan_enabled, capture) {
        return ReceiveOutcome::Refused {
            reason: RefusalReason::ReceiveOff,
        };
    }
    // Measure the incoming UTF-8 bytes before normalization or classification.
    let limit = capture
        .max_text_bytes()
        .unwrap_or(MAX_TEXT_BYTES)
        .min(MAX_TEXT_BYTES);
    let plain = match text::check(text, limit) {
        Ok(plain) => plain,
        Err(rejection) => {
            let reason = match rejection {
                TextRejection::Empty => RefusalReason::Empty,
                TextRejection::TooLarge => RefusalReason::TooLarge,
                TextRejection::Secret => RefusalReason::Secret,
            };
            return ReceiveOutcome::Refused { reason };
        }
    };

    let item = build_received_text(
        plain,
        Utc::now(),
        peer.device_id.as_str(),
        peer.name.as_str(),
    );

    match persist(db, &item, database_wait).await {
        Ok(Some(saved)) => {
            if saved.changed {
                notify(ClipboardUpdated::received(
                    &saved.id,
                    item.kind,
                    saved.deduplicated,
                ));
            }
            ReceiveOutcome::Delivered
        }
        Ok(None) => ReceiveOutcome::Busy,
        Err(err) => {
            log_persist_failure(&err);
            ReceiveOutcome::Failed
        }
    }
}

/// Bounds the wait for database replacement or a write lock. Once writing starts, wait for
/// the commit result so a receive that persisted successfully can be acknowledged as delivered.
async fn persist(
    db: &DatabaseState,
    item: &ClipboardItem,
    database_wait: Duration,
) -> Result<Option<UpsertResult>> {
    let Ok(transaction) = timeout(database_wait, async {
        db.pool().await.begin_with("BEGIN IMMEDIATE").await
    })
    .await
    else {
        return Ok(None);
    };
    let transaction = transaction.context("failed to start LAN receive transaction")?;
    let saved =
        upsert_item_in_transaction(transaction, item, item.updated_at, ItemMatch::LanReceive)
            .await?;
    Ok(Some(saved))
}

/// Logs the operation and SQLite error code. Raw SQLite messages can contain user text,
/// including a message raised by a trigger in an imported database.
fn log_persist_failure(error: &AppError) {
    let cause = match error {
        AppError::Other(err) => err.downcast_ref::<sqlx::Error>(),
        AppError::Clipboard(_) => None,
    };
    match cause {
        Some(sqlx::Error::PoolClosed) => log::warn!("LAN receive failed: {error} (pool closed)"),
        Some(sqlx::Error::Database(database_error)) => {
            let code = database_error.code();
            log::warn!("LAN receive failed: {error} (SQLite code {code:?})");
        }
        _ => log::warn!("LAN receive failed: {error}"),
    }
}

#[cfg(test)]
mod tests;
