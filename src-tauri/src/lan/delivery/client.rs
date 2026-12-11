use std::io;
use std::net::SocketAddr;
use std::time::Duration;

use rustls::{AlertDescription, CertificateError, Error as TlsError};
use tokio::net::TcpStream;
use tokio::time::timeout;

use super::wire::{self, Outcome, Reply, TransferId};
use super::HANDSHAKE_TIMEOUT;
use crate::clipboard::ingest::{exceeds_limit, normalized_plain_text};
use crate::clipboard::is_excluded;
use crate::clipboard::secrets::{contains_secret, has_credential_link};
use crate::db::items::find_item_by_id;
use crate::db::models::{ClipboardItem, ClipboardKind, ClipboardSubKind};
use crate::db::DatabaseState;
use crate::lan::peers::PeerStore;
use crate::lan::receive::{RefusalReason, MAX_RECEIVE_TEXT_BYTES};
use crate::lan::tls::DeliveryTls;
use crate::settings::Filters;

/// Time allowed for each TCP connect.
const CONNECT_TIMEOUT: Duration = Duration::from_secs(5);
/// Time allowed to write the entire framed request.
const REQUEST_TIMEOUT: Duration = Duration::from_secs(10);
/// Time allowed for a reply once the request is written.
const REPLY_TIMEOUT: Duration = Duration::from_secs(15);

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
    /// A local or receiver error prevented delivery.
    Failed,
    /// The peer uses an incompatible delivery protocol.
    Incompatible,
    /// A request may have arrived, but no correlated reply was received.
    Unconfirmed,
    /// The TCP connection could not be established.
    Offline,
    /// The selected pairing is missing or mutual authentication was refused.
    NotPaired,
    /// The card is ineligible under local privacy policy.
    Sensitive,
    /// The plaintext exceeds the local delivery byte limit.
    TooLarge,
    /// The card has no usable plaintext representation.
    NotText,
}

enum Attempt {
    Reply(Outcome),
    Rejected(SendOutcome),
    ConnectFailed,
    HandshakeInterrupted,
    NoReply,
}

/// Loads the card and the recipient from local state. The caller supplies the current filters
/// and an address on an eligible local interface. A retry reuses only the in-memory plaintext
/// and the original transfer ID.
pub(in crate::lan) async fn send_text(
    tls: &DeliveryTls,
    peers: &PeerStore,
    db: &DatabaseState,
    filters: &Filters,
    item_id: &str,
    device_id: &str,
    address: SocketAddr,
) -> SendOutcome {
    let Ok(Some(item)) = find_item_by_id(&db.pool().await, item_id).await else {
        return SendOutcome::Failed;
    };
    let text = match eligible_text(&item, filters) {
        Ok(text) => text,
        Err(outcome) => return outcome,
    };
    let Some(peer) = peers.find(device_id) else {
        return SendOutcome::NotPaired;
    };
    let (Ok(spki), Ok(id)) = (peer.checked_spki(), TransferId::random()) else {
        return SendOutcome::Failed;
    };

    let first = send_once(tls, address, &spki, id, text).await;
    if matches!(first, Attempt::Reply(_) | Attempt::Rejected(_)) {
        return first.outcome();
    }

    let second = send_once(tls, address, &spki, id, text).await;
    if matches!(first, Attempt::NoReply) && !matches!(second, Attempt::Reply(_)) {
        return SendOutcome::Unconfirmed;
    }

    second.outcome()
}

/// Reuses capture's source matching and secret detectors on the authoritative History record.
/// The watcher records recognized password-manager markers in `is_sensitive`.
fn eligible_text<'a>(item: &'a ClipboardItem, filters: &Filters) -> Result<&'a str, SendOutcome> {
    if item.kind != ClipboardKind::Text {
        return Err(SendOutcome::NotText);
    }
    if item.is_sensitive
        || item
            .source_app_id
            .as_deref()
            .is_some_and(|id| is_excluded(item.platform, id, &filters.excluded_app_ids))
    {
        return Err(SendOutcome::Sensitive);
    }

    let plain = match item.sub_kind {
        Some(ClipboardSubKind::Html | ClipboardSubKind::Rtf) => item.search_text.as_deref(),
        _ => Some(item.content.as_str()),
    };
    let Some(text) = plain.filter(|text| normalized_plain_text(text).is_some()) else {
        return Err(SendOutcome::NotText);
    };
    if exceeds_limit(text.len(), Some(MAX_RECEIVE_TEXT_BYTES)) {
        return Err(SendOutcome::TooLarge);
    }
    if contains_secret(text) || has_credential_link(text) {
        return Err(SendOutcome::Sensitive);
    }

    Ok(text)
}

/// Drives a single connection, preserving which stage failed for retry and reporting.
async fn send_once(
    tls: &DeliveryTls,
    address: SocketAddr,
    spki: &[u8],
    id: TransferId,
    text: &str,
) -> Attempt {
    let Ok(Ok(socket)) = timeout(CONNECT_TIMEOUT, TcpStream::connect(address)).await else {
        return Attempt::ConnectFailed;
    };
    let mut stream = match timeout(HANDSHAKE_TIMEOUT, tls.connect(socket, spki)).await {
        Ok(Ok(stream)) => stream,
        Ok(Err(err)) => return tls_rejection(&err).unwrap_or(Attempt::HandshakeInterrupted),
        Err(_) => return Attempt::HandshakeInterrupted,
    };

    match timeout(REQUEST_TIMEOUT, wire::write_request(&mut stream, id, text)).await {
        Ok(Ok(())) => {}
        Ok(Err(err)) => return tls_rejection(&err).unwrap_or(Attempt::NoReply),
        Err(_) => return Attempt::NoReply,
    }

    match timeout(REPLY_TIMEOUT, wire::read_frame::<Reply>(&mut stream)).await {
        Ok(Ok(reply)) if reply.transfer_id == id && reply.v == wire::VERSION => {
            Attempt::Reply(reply.outcome)
        }
        Ok(Err(err)) => tls_rejection(&err).unwrap_or(Attempt::NoReply),
        _ => Attempt::NoReply,
    }
}

/// TLS 1.3 may deliver the server's client-certificate alert after connect returns.
fn tls_rejection(err: &io::Error) -> Option<Attempt> {
    let error = err.get_ref()?.downcast_ref::<TlsError>()?;
    let outcome = match error {
        TlsError::InvalidCertificate(CertificateError::UnknownIssuer)
        | TlsError::AlertReceived(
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
    Some(Attempt::Rejected(outcome))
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
                Outcome::Incompatible => SendOutcome::Incompatible,
            },
            Self::Rejected(outcome) => outcome,
            Self::ConnectFailed => SendOutcome::Offline,
            Self::HandshakeInterrupted => SendOutcome::Failed,
            Self::NoReply => SendOutcome::Unconfirmed,
        }
    }
}
