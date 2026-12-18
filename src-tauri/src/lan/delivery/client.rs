//! Checks outbound policy and sends one card with a revocable, bounded retry.

use std::fmt;
use std::io;
use std::net::SocketAddr;
use std::time::Duration;

use rustls::{AlertDescription, CertificateError, Error as TlsError};
use tokio::net::TcpStream;

use super::wire::{self, Outcome, Reply, TransferId};
use super::DeliveryEndpoint;
use crate::clipboard::is_excluded;
use crate::db::items::find_item_by_id;
use crate::db::models::{ClipboardItem, ClipboardKind, ClipboardSubKind};
use crate::lan::authorization::SendAuthorizationError;
use crate::lan::discovery::{Candidate, Routes};
use crate::lan::identity::{DeviceId, Spki};
use crate::lan::receive::RefusalReason;
use crate::lan::session::{Session, Stage};
use crate::lan::session_error::DeliveryError;
use crate::lan::text::{self, TextRejection, MAX_TEXT_BYTES};
use crate::lan::HANDSHAKE_TIMEOUT;
use crate::settings::Filters;

/// Shared budget for the History read, all candidates, retry and reply.
const SEND_TIMEOUT: Duration = Duration::from_secs(20);
/// Time allowed for each TCP connect.
const CONNECT_TIMEOUT: Duration = Duration::from_secs(5);
/// Time allowed to write the entire framed request.
const REQUEST_TIMEOUT: Duration = Duration::from_secs(10);
/// Time allowed for a reply once the request is written.
pub(super) const REPLY_TIMEOUT: Duration = Duration::from_secs(15);

/// Final result of a manual send, including policy checks performed locally.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(in crate::lan) enum SendOutcome {
    /// The authenticated receiver acknowledged delivery.
    Delivered,
    /// The receiver declined the transfer under its local policy.
    Refused {
        /// The receiver's policy reason.
        reason: RefusalReason,
    },
    /// The receiver reported resource contention.
    Busy,
    /// The receiver reported a persistence error.
    Failed,
    /// Local History, trust data, or randomness was unavailable.
    LocalError,
    /// LAN is off, or local revocation stopped a send before it started writing.
    Cancelled,
    /// The peer uses an incompatible delivery protocol.
    Incompatible,
    /// A request may have arrived, but no correlated reply was received.
    Unconfirmed,
    /// The TCP connection or mutual TLS handshake could not be completed.
    Offline,
    /// The authenticated recipient refused our client key.
    NotPaired,
    /// The card holds a recognized secret and sending those is off.
    Sensitive,
    /// A password manager's copy or a card from an excluded app: never sent.
    Protected,
    /// The plaintext exceeds the local delivery byte limit.
    TooLarge,
    /// The card has no usable plaintext representation.
    NotText,
}

impl fmt::Display for SendOutcome {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Delivered => fmt::Display::fmt(&Outcome::Delivered, f),
            Self::Refused { reason } => fmt::Display::fmt(&Outcome::Refused { reason: *reason }, f),
            Self::Busy => fmt::Display::fmt(&Outcome::Busy, f),
            Self::Failed => fmt::Display::fmt(&Outcome::Failed, f),
            Self::LocalError => f.write_str("local_error"),
            Self::Cancelled => f.write_str("cancelled"),
            Self::Incompatible => f.write_str("incompatible"),
            Self::Unconfirmed => f.write_str("unconfirmed"),
            Self::Offline => f.write_str("offline"),
            Self::NotPaired => f.write_str("not_paired"),
            Self::Sensitive => f.write_str("sensitive"),
            Self::Protected => f.write_str("protected"),
            Self::TooLarge => f.write_str("too_large"),
            Self::NotText => f.write_str("not_text"),
        }
    }
}

/// Result of one attempt, including the transport failures eligible for a retry.
enum Attempt {
    /// The server presented a different key.
    WrongHost,
    /// Protocol negotiation failed before the request was written.
    IncompatibleHandshake,
    /// A correlated reply from the authenticated recipient.
    Reply(Outcome),
    /// TLS explicitly rejected trust or the application protocol.
    TlsRejected(SendOutcome),
    /// TCP or the handshake stalled or disconnected before any request could be written.
    Offline,
    /// The connection dropped after the request may have started reaching the recipient.
    ConnectionLost,
    /// The recipient did not reply within the deadline.
    ReplyTimeout,
    /// The request could not finish writing within its deadline.
    WriteTimeout,
    /// A reply arrived but could not be validated or correlated to this request.
    InvalidReply,
    /// Local authorization ended before any request could be written.
    CancelledBeforeWrite,
    /// Sending recognized secrets was turned off before any request could be written.
    SensitiveOff,
    /// Local authorization ended after entering the write stage, even before its first poll.
    /// A possibly started request is treated as unconfirmed.
    CancelledAfterWrite,
}

/// Test helper for a single known loopback address.
#[cfg(test)]
pub(in crate::lan) async fn send_text(
    endpoint: &DeliveryEndpoint,
    item_id: &str,
    device_id: &DeviceId,
    address: SocketAddr,
) -> SendOutcome {
    send_candidates(
        endpoint,
        item_id,
        device_id,
        vec![Candidate {
            address,
            known: true,
        }],
        None,
        None,
    )
    .await
}

struct Progress<'a> {
    routes: Option<&'a Routes>,
    /// The text holds a recognized secret.
    sensitive: bool,
    writing: bool,
    /// Whether the candidate being tried was already recognized as this peer.
    known: bool,
    /// Why each attempt ended before writing, for the `offline` log line. No addresses.
    misses: Vec<String>,
}

impl Progress<'_> {
    /// Records why an attempt to `address` ended before a request was written.
    fn miss(&mut self, address: SocketAddr, reason: impl fmt::Debug) {
        let origin = if self.known { "known" } else { "new" };
        let family = if address.is_ipv6() { "v6" } else { "v4" };
        self.misses.push(format!("{origin}-{family}:{reason:?}"));
    }
}

/// Sends a card to the first reachable candidate that proves the selected key.
///
/// `captured_hash` marks an automatic send: the card must still hold the captured plain text,
/// otherwise the send ends as `Cancelled`, and the per-send info log is skipped. Manual sends
/// pass `None`.
pub(in crate::lan) async fn send_candidates(
    endpoint: &DeliveryEndpoint,
    item_id: &str,
    device_id: &DeviceId,
    addresses: Vec<Candidate>,
    routes: Option<&Routes>,
    captured_hash: Option<blake3::Hash>,
) -> SendOutcome {
    let peer = device_id.short();
    let trust = endpoint.authorization.observe_trust();
    let mut bytes = 0;
    let candidates = addresses.len();
    let known = addresses.iter().filter(|candidate| candidate.known).count();
    if candidates == 0 {
        // On macOS discovery may be deaf after a blocked start; ask it to recreate early.
        if let Some(routes) = routes {
            routes.heal.poke();
        }
    }
    let mut progress = Progress {
        routes,
        sensitive: false,
        writing: false,
        known: false,
        misses: Vec::new(),
    };
    let send = async {
        let item = match find_item_by_id(&endpoint.db.pool().await, item_id).await {
            Ok(Some(item)) => item,
            Ok(None) => {
                log::warn!("LAN send peer={peer} card missing");
                return SendOutcome::LocalError;
            }
            Err(error) => {
                crate::lan::log_history_failure(
                    format_args!("LAN send peer={peer} History read failed"),
                    &error,
                );
                return SendOutcome::LocalError;
            }
        };
        if captured_hash.is_some_and(|hash| {
            outbound_plain_text(&item).is_none_or(|text| blake3::hash(text.as_bytes()) != hash)
        }) {
            return SendOutcome::Cancelled;
        }
        let filters = (endpoint.settings)().filters;
        let allow_sensitive = endpoint.authorization.allows_sensitive();
        let text = match eligible_text(&item, &filters, allow_sensitive) {
            Ok(eligible) => {
                progress.sensitive = eligible.sensitive;
                eligible.text
            }
            Err(outcome) => return outcome,
        };

        bytes = text.len();
        send_to_peer(endpoint, device_id, addresses, &mut progress, text).await
    };
    let outcome = match tokio::time::timeout(SEND_TIMEOUT, send).await {
        Ok(outcome) => outcome,
        Err(_) if progress.writing => SendOutcome::Unconfirmed,
        Err(_) => SendOutcome::Offline,
    };

    match outcome {
        SendOutcome::Delivered => {
            endpoint
                .authorization
                .set_recognized(device_id, true, &trust)
                .await
        }
        SendOutcome::NotPaired => {
            endpoint
                .authorization
                .set_recognized(device_id, false, &trust)
                .await
        }
        _ => {}
    }
    if outcome == SendOutcome::Offline {
        // Separates "discovery listed no address" from connect or handshake failures.
        log::info!(
            "LAN send peer={peer} offline candidates={candidates} known={known} misses={:?}",
            progress.misses
        );
    }
    if captured_hash.is_none() {
        log::info!("LAN send peer={peer} outcome={outcome} bytes={bytes}");
    }
    outcome
}

/// Authorizes the recipient before opening a socket and reuses the same session and ID on retry.
async fn send_to_peer(
    endpoint: &DeliveryEndpoint,
    device_id: &DeviceId,
    addresses: Vec<Candidate>,
    progress: &mut Progress<'_>,
    text: &str,
) -> SendOutcome {
    let short_id = device_id.short();
    let (recipient, session) = match endpoint.authorization.start_send(device_id).await {
        Ok(authorized) => authorized,
        Err(SendAuthorizationError::Disabled) => return SendOutcome::Cancelled,
        Err(SendAuthorizationError::Unpaired) => return SendOutcome::Cancelled,
    };
    let id = match TransferId::random() {
        Ok(id) => id,
        Err(error) => {
            log::warn!("LAN send peer={short_id} transfer ID generation failed: {error:#}");
            return SendOutcome::LocalError;
        }
    };

    let mut fallback = SendOutcome::Offline;
    for Candidate { address, known } in addresses {
        progress.known = known;
        let mut attempt = async || {
            send_once(
                endpoint,
                &session,
                address,
                &recipient.spki,
                id,
                text,
                progress,
            )
            .await
        };
        let first = attempt().await;
        let result = if known {
            retry_known(first, attempt()).await
        } else {
            first
        };
        match result {
            Attempt::Offline | Attempt::WrongHost => continue,
            // Negotiation can fail before or after authentication. Only attribute it to a known address.
            Attempt::IncompatibleHandshake => {
                if known {
                    fallback = SendOutcome::Incompatible;
                }
                continue;
            }
            Attempt::Reply(_) => {
                if let Some(routes) = progress.routes {
                    routes.confirm(address, device_id);
                }
            }
            _ => {}
        }
        return result.outcome();
    }
    fallback
}

/// Polls the retry only for transport failures. Once a write might have succeeded,
/// revocation or another failed attempt cannot disprove the first delivery.
async fn retry_known(first: Attempt, retry: impl std::future::Future<Output = Attempt>) -> Attempt {
    if !matches!(first, Attempt::Offline | Attempt::ConnectionLost) {
        return first;
    }
    let second = retry.await;
    if matches!(first, Attempt::ConnectionLost) && !matches!(second, Attempt::Reply(_)) {
        return Attempt::ConnectionLost;
    }
    second
}

impl DeliveryEndpoint {
    /// Runs the send's own card policy without connecting, so the menu cannot disagree with it.
    /// A card that can leave says whether it holds a recognized secret.
    pub(in crate::lan) async fn check_item(&self, item_id: &str) -> Result<bool, SendOutcome> {
        let item = match find_item_by_id(&self.db.pool().await, item_id).await {
            Ok(Some(item)) => item,
            Ok(None) => return Err(SendOutcome::LocalError),
            Err(error) => {
                crate::lan::log_history_failure(
                    format_args!("LAN menu History read failed"),
                    &error,
                );
                return Err(SendOutcome::LocalError);
            }
        };
        let filters = (self.settings)().filters;

        eligible_text(&item, &filters, self.authorization.allows_sensitive())
            .map(|eligible| eligible.sensitive)
    }
}

/// The text of a card that can leave this device.
struct Eligible<'a> {
    text: &'a str,
    sensitive: bool,
}

/// The plain representation this card would put on the wire.
pub(in crate::lan) fn outbound_plain_text(item: &ClipboardItem) -> Option<&str> {
    if item.kind != ClipboardKind::Text {
        return None;
    }
    match item.sub_kind {
        Some(ClipboardSubKind::Html | ClipboardSubKind::Rtf) => item.search_text.as_deref(),
        _ => Some(item.content.as_str()),
    }
}

/// Reuses capture's source matching and secret detectors on the authoritative History record.
/// `is_sensitive` does not say why it was set: without a recognizable secret in the text, the
/// watcher set it for a password manager's marker, and such a copy never leaves.
fn eligible_text<'a>(
    item: &'a ClipboardItem,
    filters: &Filters,
    allow_sensitive: bool,
) -> Result<Eligible<'a>, SendOutcome> {
    if item.kind != ClipboardKind::Text {
        return Err(SendOutcome::NotText);
    }
    if item
        .source_app_id
        .as_deref()
        .is_some_and(|id| is_excluded(item.platform, id, &filters.excluded_app_ids))
    {
        return Err(SendOutcome::Protected);
    }

    let text = outbound_plain_text(item).ok_or(SendOutcome::NotText)?;
    let sensitive = match text::check(text, MAX_TEXT_BYTES) {
        Ok(checked) => checked.sensitive,
        Err(TextRejection::Empty) => return Err(SendOutcome::NotText),
        Err(TextRejection::TooLarge) => return Err(SendOutcome::TooLarge),
    };
    if item.is_sensitive && !sensitive {
        return Err(SendOutcome::Protected);
    }
    if sensitive && !allow_sensitive {
        return Err(SendOutcome::Sensitive);
    }

    Ok(Eligible { text, sensitive })
}

/// Drives a single connection, preserving which stage failed for retry and reporting.
async fn send_once(
    endpoint: &DeliveryEndpoint,
    session: &Session,
    address: SocketAddr,
    spki: &Spki,
    id: TransferId,
    text: &str,
    progress: &mut Progress<'_>,
) -> Attempt {
    let routes = progress.routes;
    if routes.is_some_and(|r| !r.allows(address)) {
        progress.miss(address, "OutOfScope");
        return before_write_failure(session);
    }

    let socket = match session
        .io(Stage::Connect, CONNECT_TIMEOUT, TcpStream::connect(address))
        .await
    {
        Ok(socket) => socket,
        Err(DeliveryError::Io(error)) => {
            if let Some(routes) = routes {
                routes.network.connect_error(error.kind());
            }
            progress.miss(address, error.kind());
            return before_write_failure(session);
        }
        Err(error) => {
            progress.miss(address, ConnectMiss(&error));
            return before_write_failure(session);
        }
    };
    let mut stream = match session
        .io(
            Stage::Handshake,
            HANDSHAKE_TIMEOUT,
            endpoint.tls.connect(socket, spki),
        )
        .await
    {
        Ok(stream) => stream,
        Err(error) => {
            progress.miss(address, HandshakeMiss(&error));
            return match error {
                DeliveryError::Tls(TlsError::InvalidCertificate(
                    CertificateError::UnknownIssuer,
                )) => Attempt::WrongHost,
                DeliveryError::Tls(error)
                    if matches!(
                        tls_rejection(&error),
                        Some(Attempt::TlsRejected(SendOutcome::Incompatible))
                    ) =>
                {
                    Attempt::IncompatibleHandshake
                }
                _ => before_write_failure(session),
            };
        }
    };
    if !endpoint.authorization.may_send(session).await {
        return Attempt::CancelledBeforeWrite;
    }
    if progress.sensitive && !endpoint.authorization.allows_sensitive() {
        return Attempt::SensitiveOff;
    }

    progress.writing = true;
    if let Err(error) = session
        .io(
            Stage::Request,
            REQUEST_TIMEOUT,
            wire::write_request(&mut stream, id, text),
        )
        .await
    {
        return after_write_failure(session, error, Attempt::WriteTimeout);
    }

    match session
        .io(
            Stage::Reply,
            REPLY_TIMEOUT,
            wire::read_frame::<Reply>(&mut stream),
        )
        .await
    {
        Ok(reply) if reply.transfer_id == id => Attempt::Reply(reply.outcome),
        Ok(_) | Err(DeliveryError::Protocol) => Attempt::InvalidReply,
        Err(DeliveryError::Tls(error)) => tls_rejection(&error).unwrap_or(Attempt::InvalidReply),
        Err(DeliveryError::Io(error)) if error.kind() == io::ErrorKind::InvalidData => {
            Attempt::InvalidReply
        }
        Err(error) => after_write_failure(session, error, Attempt::ReplyTimeout),
    }
}

/// Names a non-I/O connect failure without its source.
struct ConnectMiss<'a>(&'a DeliveryError);

impl fmt::Debug for ConnectMiss<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.0 {
            DeliveryError::Timeout(_) => f.write_str("ConnectTimeout"),
            DeliveryError::Revoked => f.write_str("Revoked"),
            _ => f.write_str("ConnectOther"),
        }
    }
}

/// Names a handshake failure: the TLS error kind carries no peer data.
struct HandshakeMiss<'a>(&'a DeliveryError);

impl fmt::Debug for HandshakeMiss<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.0 {
            DeliveryError::Timeout(_) => f.write_str("HandshakeTimeout"),
            DeliveryError::Revoked => f.write_str("Revoked"),
            DeliveryError::Tls(error) => write!(f, "Tls({error:?})"),
            DeliveryError::Io(error) => write!(f, "Handshake({:?})", error.kind()),
            _ => f.write_str("HandshakeOther"),
        }
    }
}

/// A connection failure before the request can only be an offline peer or local revocation.
fn before_write_failure(session: &Session) -> Attempt {
    if session.cancelled() {
        Attempt::CancelledBeforeWrite
    } else {
        Attempt::Offline
    }
}

/// Once writing starts, only an explicit TLS rejection proves that the request was refused.
fn after_write_failure(session: &Session, error: DeliveryError, timed_out: Attempt) -> Attempt {
    if session.cancelled() {
        return Attempt::CancelledAfterWrite;
    }
    match error {
        DeliveryError::Revoked => Attempt::CancelledAfterWrite,
        DeliveryError::Timeout(_) => timed_out,
        DeliveryError::Tls(error) => tls_rejection(&error).unwrap_or(Attempt::ConnectionLost),
        // Preserve the retry policy for an OS-reported transport timeout.
        DeliveryError::Io(error) if error.kind() == io::ErrorKind::TimedOut => timed_out,
        _ => Attempt::ConnectionLost,
    }
}

/// TLS 1.3 may deliver the server's client-certificate alert after connect returns.
fn tls_rejection(error: &TlsError) -> Option<Attempt> {
    let outcome = match error {
        TlsError::AlertReceived(
            AlertDescription::UnknownCA
            | AlertDescription::AccessDenied
            | AlertDescription::CertificateRequired
            | AlertDescription::BadCertificate
            | AlertDescription::CertificateUnknown,
        ) => SendOutcome::NotPaired,
        TlsError::NoApplicationProtocol
        | TlsError::AlertReceived(
            AlertDescription::NoApplicationProtocol | AlertDescription::ProtocolVersion,
        ) => SendOutcome::Incompatible,
        _ => return None,
    };
    Some(Attempt::TlsRejected(outcome))
}

impl Attempt {
    /// Reports the final outcome once no more attempts remain.
    fn outcome(self) -> SendOutcome {
        match self {
            Self::Reply(outcome) => match outcome {
                Outcome::Delivered => SendOutcome::Delivered,
                Outcome::Refused { reason } => SendOutcome::Refused { reason },
                Outcome::Busy => SendOutcome::Busy,
                Outcome::Failed => SendOutcome::Failed,
            },
            Self::TlsRejected(outcome) => outcome,
            Self::IncompatibleHandshake => SendOutcome::Incompatible,
            Self::WrongHost | Self::Offline => SendOutcome::Offline,
            Self::CancelledBeforeWrite => SendOutcome::Cancelled,
            Self::SensitiveOff => SendOutcome::Sensitive,
            Self::ConnectionLost
            | Self::ReplyTimeout
            | Self::WriteTimeout
            | Self::InvalidReply
            | Self::CancelledAfterWrite => SendOutcome::Unconfirmed,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn revoked_between_lost_write_and_retry_is_unconfirmed() {
        let result = retry_known(Attempt::ConnectionLost, async {
            Attempt::CancelledBeforeWrite
        })
        .await;
        assert_eq!(result.outcome(), SendOutcome::Unconfirmed);
    }
}
