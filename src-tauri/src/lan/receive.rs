//! Receiver policy and History persistence for authenticated LAN text.

use std::time::Duration;

use anyhow::Context;
use chrono::Utc;
use tauri::AppHandle;
use tokio::time::timeout;

use super::peers::PeerRecord;
use crate::clipboard::ingest::{build_received_text, exceeds_limit, normalized_plain_text};
use crate::clipboard::secrets::{contains_secret, has_credential_link};
use crate::clipboard::{emit_updated, ClipboardUpdated};
use crate::core::{AppError, Result};
use crate::db::items::{upsert_item_in, ItemMatch, UpsertResult};
use crate::db::models::ClipboardItem;
use crate::db::DatabaseState;
use crate::settings::Capture;

const DATABASE_WAIT: Duration = Duration::from_secs(2);
/// Plaintext limit to enforce both here and when decoding delivery frames.
pub(super) const MAX_RECEIVE_TEXT_BYTES: u64 = 256 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum ReceiveOutcome {
    Delivered,
    Refused { reason: RefusalReason },
    Busy,
    Failed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum RefusalReason {
    Secret,
    TooLarge,
    ReceiveOff,
}

/// Takes the locally trusted record for the authenticated sender and text from a size-bounded
/// delivery frame. The delivery service holds its receive-authorization guard across this call,
/// including the database commit.
#[cfg_attr(
    test,
    allow(
        dead_code,
        reason = "The service entry point is used by LAN delivery wiring"
    )
)]
pub(super) async fn receive_text(
    app: &AppHandle,
    db: &DatabaseState,
    peer: &PeerRecord,
    lan_enabled: bool,
    capture: &Capture,
    text: &str,
) -> ReceiveOutcome {
    receive_text_with(
        db,
        peer,
        lan_enabled,
        capture,
        text,
        DATABASE_WAIT,
        |payload| emit_updated(app, payload),
    )
    .await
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
    if !lan_enabled || !peer.receive_enabled || !capture.text {
        return ReceiveOutcome::Refused {
            reason: RefusalReason::ReceiveOff,
        };
    }
    // Measure the incoming UTF-8 bytes before normalization or classification.
    let limit = capture
        .max_text_bytes()
        .unwrap_or(MAX_RECEIVE_TEXT_BYTES)
        .min(MAX_RECEIVE_TEXT_BYTES);
    if exceeds_limit(text.len(), Some(limit)) {
        return ReceiveOutcome::Refused {
            reason: RefusalReason::TooLarge,
        };
    }
    let Some(plain) = normalized_plain_text(text) else {
        return ReceiveOutcome::Delivered;
    };
    if contains_secret(plain) || has_credential_link(plain) {
        return ReceiveOutcome::Refused {
            reason: RefusalReason::Secret,
        };
    }

    let item = build_received_text(plain, Utc::now(), &peer.device_id, peer.name.as_str());

    match persist(db, &item, database_wait).await {
        Ok(Some(saved)) => {
            if saved.changed {
                notify(ClipboardUpdated::copied(
                    &saved.id,
                    item.kind,
                    saved.deduplicated,
                    None,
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
    let mut transaction = transaction.context("failed to start LAN receive transaction")?;
    let saved = upsert_item_in(
        &mut transaction,
        item,
        item.updated_at,
        ItemMatch::LanReceive,
    )
    .await?;
    transaction
        .commit()
        .await
        .context("failed to commit LAN receive transaction")?;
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
