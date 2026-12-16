//! Receives one text card per authenticated connection and acknowledges its outcome.

use std::io;
use std::sync::Arc;
use std::time::Duration;

use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;
use tokio::sync::OwnedSemaphorePermit;
use tokio::time::Instant;
use tokio_rustls::{LazyConfigAcceptor, StartHandshake, TlsStream};

use super::wire::{self, Header, Outcome, Reply, TransferId};
use super::DeliveryEndpoint;
use crate::lan::admission::Entry;
use crate::lan::identity::DeviceId;
use crate::lan::pairing::Pairing;
use crate::lan::receive::{
    receive_allowed, receive_text, ReceiveOutcome, ReceivePolicy, RefusalReason,
};
use crate::lan::session::{Session, Stage};
use crate::lan::session_error::DeliveryError;
use crate::lan::text::MAX_TEXT_BYTES;
use crate::lan::tls::{peer_spki, DELIVERY_ALPN, PAIRING_ALPN};

/// Time for an unauthenticated socket to deliver its ClientHello, inside the handshake deadline.
const CLIENT_HELLO_TIMEOUT: Duration = Duration::from_secs(2);
/// Time to read the entire length-prefixed request header.
const HEADER_TIMEOUT: Duration = Duration::from_secs(10);
/// Time to read the announced body once the header has been accepted.
const BODY_TIMEOUT: Duration = Duration::from_secs(10);
/// Time to flush the reply after processing, independent of the database wait.
const REPLY_WRITE_TIMEOUT: Duration = Duration::from_secs(2);
/// Bounds admitted and overflow connections separately until the reply finishes.
enum Slots {
    Admitted {
        _global: OwnedSemaphorePermit,
        _peer: OwnedSemaphorePermit,
    },
    // A retry can get Busy while its first attempt is still committing. Once that attempt
    // publishes a receipt, the overflow lane can return the original result.
    Busy {
        _reply: OwnedSemaphorePermit,
        _peer: OwnedSemaphorePermit,
    },
}

enum Admission {
    Cached(Outcome),
    ReadText,
    RateLimited,
}

#[allow(
    clippy::large_enum_variant,
    reason = "Both variants hold one TLS transport and delivery needs no extra allocation"
)]
enum Inbound {
    Delivery(TlsStream<TcpStream>, Session),
    Pairing(StartHandshake<TcpStream>, Entry),
}

enum Incoming {
    Text(String),
    RateLimited,
}

impl DeliveryEndpoint {
    /// Dispatches one bounded ClientHello, then serves a request only after authorization.
    pub(in crate::lan) async fn dispatch(
        self: &Arc<Self>,
        socket: TcpStream,
        entry: Entry,
        pairing: Option<&Pairing>,
    ) -> Result<(), DeliveryError> {
        let (mut stream, session) = match self.accept_inbound(socket, entry).await? {
            Inbound::Delivery(stream, session) => (stream, session),
            Inbound::Pairing(hello, entry) => {
                let Some(pairing) = pairing else {
                    return Err(DeliveryError::Tls(rustls::Error::NoApplicationProtocol));
                };
                pairing.accept(hello, entry).await;
                return Ok(());
            }
        };
        let result = self.handle(&mut stream, &session).await;
        if let Err(error) = &result {
            let peer = session.device_id.short();
            log::debug!("LAN receive peer={peer} error={error:?}");
        }

        result
    }

    /// Holds the selected lane open through the acknowledgement.
    async fn handle(
        self: &Arc<Self>,
        stream: &mut TlsStream<TcpStream>,
        session: &Session,
    ) -> Result<(), DeliveryError> {
        let slots = self.reserve_slots(session)?;
        let admitted = matches!(slots, Slots::Admitted { .. });
        let Some(header) = session
            .io(Stage::Header, HEADER_TIMEOUT, wire::read_header(stream))
            .await?
        else {
            // An identification connection ends without a request or receipt.
            return session
                .io(Stage::ReplyWrite, REPLY_WRITE_TIMEOUT, stream.shutdown())
                .await;
        };

        let reply = self.receive(stream, session, header, admitted).await?;
        session
            .io(
                Stage::ReplyWrite,
                REPLY_WRITE_TIMEOUT,
                write_reply(stream, &reply),
            )
            .await
    }

    /// Reserves both transfer slots or a bounded slot for a Busy reply.
    fn reserve_slots(&self, session: &Session) -> Result<Slots, DeliveryError> {
        if let Ok(peer) = session.transfers.connections.clone().try_acquire_owned() {
            if let Ok(global) = self.connections.clone().try_acquire_owned() {
                return Ok(Slots::Admitted {
                    _global: global,
                    _peer: peer,
                });
            }
        }

        let peer = session
            .transfers
            .busy_replies
            .clone()
            .try_acquire_owned()
            .map_err(|_| DeliveryError::AtCapacity)?;
        let reply = self
            .busy_replies
            .clone()
            .try_acquire_owned()
            .map_err(|_| DeliveryError::AtCapacity)?;
        Ok(Slots::Busy {
            _reply: reply,
            _peer: peer,
        })
    }

    #[cfg(test)]
    async fn accept(
        &self,
        socket: TcpStream,
    ) -> Result<(TlsStream<TcpStream>, Session), DeliveryError> {
        let ip = socket.peer_addr().map_err(DeliveryError::from)?.ip();
        let entry = self.admit(ip).ok_or(DeliveryError::AtCapacity)?;
        match self.accept_inbound(socket, entry).await? {
            Inbound::Delivery(stream, session) => Ok((stream, session)),
            Inbound::Pairing(..) => Err(DeliveryError::Tls(rustls::Error::NoApplicationProtocol)),
        }
    }

    /// Keeps the admitted place and its one deadline from accept through authorization.
    async fn accept_inbound(
        &self,
        socket: TcpStream,
        entry: Entry,
    ) -> Result<Inbound, DeliveryError> {
        let mut cancel = self.authorization.subscribe();
        let session_cancel = cancel.clone();
        let limit = entry.deadline().saturating_duration_since(Instant::now());

        tokio::select! {
            biased;
            _ = cancel.changed() => Err(DeliveryError::Revoked),
            result = Stage::Handshake.run(limit, async {
                let hello = LazyConfigAcceptor::new(rustls::server::Acceptor::default(), socket);
                let handshake = Stage::ClientHello.run(CLIENT_HELLO_TIMEOUT, hello).await?;
                if !handshake.client_hello().alpn().is_some_and(use_delivery_tls) {
                    return Ok::<_, DeliveryError>(Inbound::Pairing(handshake, entry));
                }

                let stream = self.tls.accept_started(handshake).await?;
                let device_id = DeviceId::from_spki(&peer_spki(stream.get_ref().1)?);
                let session = self.authorization.start_receive(device_id, session_cancel).await?;
                entry.prove();
                Ok(Inbound::Delivery(stream, session))
            }) => result,
        }
    }

    /// Validates the header, reads at most its declared size, then produces a correlated reply.
    async fn receive(
        self: &Arc<Self>,
        stream: &mut TlsStream<TcpStream>,
        session: &Session,
        header: Header,
        admitted: bool,
    ) -> Result<Reply, DeliveryError> {
        let early_outcome = if header.len > MAX_TEXT_BYTES {
            Some(Outcome::Refused {
                reason: RefusalReason::TooLarge,
            })
        } else if !admitted {
            Some(
                self.cached(session, header.transfer_id)
                    .await
                    .unwrap_or(Outcome::Busy),
            )
        } else {
            None
        };
        let outcome = if let Some(outcome) = early_outcome {
            if header.len <= MAX_TEXT_BYTES {
                drain(session, stream, header.len).await?;
            }
            outcome
        } else {
            self.receive_body(stream, session, &header).await?
        };

        let short_id = session.device_id.short();
        log::info!(
            "LAN receive peer={short_id} outcome={outcome} bytes={}",
            header.len
        );
        Ok(Reply {
            transfer_id: header.transfer_id,
            outcome,
        })
    }

    /// Looks up a receipt even when the connection can only send a Busy reply.
    async fn cached(&self, session: &Session, id: TransferId) -> Option<Outcome> {
        let _gate = self.authorization.gate.read().await;
        session.traffic().cached(id)
    }

    /// Reserves rate budget before allocating or decoding text. Known or denied requests still
    /// drain bounded bytes so the sender can flush its request and read the reply.
    async fn receive_body(
        self: &Arc<Self>,
        stream: &mut TlsStream<TcpStream>,
        session: &Session,
        header: &Header,
    ) -> Result<Outcome, DeliveryError> {
        let admission = {
            let _gate = self.authorization.gate.read().await;
            let mut traffic = session.traffic();
            if let Some(outcome) = traffic.cached(header.transfer_id) {
                Admission::Cached(outcome)
            } else if traffic.admit() {
                Admission::ReadText
            } else {
                Admission::RateLimited
            }
        };
        let incoming = match admission {
            Admission::Cached(outcome) => {
                drain(session, stream, header.len).await?;
                return Ok(outcome);
            }
            Admission::ReadText => Incoming::Text(
                session
                    .io(
                        Stage::Body,
                        BODY_TIMEOUT,
                        wire::read_text(stream, header.len),
                    )
                    .await?,
            ),
            Admission::RateLimited => {
                drain(session, stream, header.len).await?;
                Incoming::RateLimited
            }
        };

        // A listener dropping this socket task must not drop authorization during a queued commit.
        let server = self.clone();
        let session = session.clone();
        let id = header.transfer_id;
        tokio::spawn(async move { server.commit(&session, id, incoming).await })
            .await
            .map_err(|_| DeliveryError::Unavailable)?
    }

    /// Serializes receipt lookup and persistence. Revocation can take the gate while transports
    /// wait for bytes or wait their turn to commit.
    async fn commit(
        &self,
        session: &Session,
        id: TransferId,
        incoming: Incoming,
    ) -> Result<Outcome, DeliveryError> {
        let _serial = tokio::select! {
            biased;
            () = session.revoked() => return Err(DeliveryError::Revoked),
            guard = session.transfers.commit.lock() => guard,
        };
        let gate = self.authorization.gate.read().await;
        if session.cancelled() {
            return Err(DeliveryError::Revoked);
        }
        let peer = self
            .authorization
            .find(&session.device_id)
            .ok_or(DeliveryError::Revoked)?;
        if let Some(outcome) = session.traffic().cached(id) {
            return Ok(outcome);
        }

        if gate.suspended() {
            return Ok(Outcome::Busy);
        }

        let settings = (self.settings)();
        let capture = &settings.capture;
        let outcome = match incoming {
            Incoming::Text(text) => {
                let policy = ReceivePolicy {
                    lan_enabled: gate.enabled,
                    allow_sensitive: self.authorization.allows_sensitive()
                        && settings.sensitive.collect_secrets,
                    capture,
                };
                receive_text(&self.db, &peer, &policy, &text, &self.notify)
                    .await
                    .into()
            }
            Incoming::RateLimited if !receive_allowed(&peer, gate.enabled, capture) => {
                Outcome::Refused {
                    reason: RefusalReason::ReceiveOff,
                }
            }
            Incoming::RateLimited => Outcome::Busy,
        };

        session.traffic().remember(id, outcome);
        Ok(outcome)
    }
}

/// Selects pairing for pairing-only handshakes. For unsupported delivery versions,
/// rustls sends the no-application-protocol alert so the client can report incompatibility.
fn use_delivery_tls<'a>(protocols: impl Iterator<Item = &'a [u8]>) -> bool {
    let mut pairing = false;
    for protocol in protocols {
        if protocol == DELIVERY_ALPN {
            return true;
        }
        pairing |= protocol == PAIRING_ALPN;
    }
    !pairing
}

impl From<ReceiveOutcome> for Outcome {
    fn from(outcome: ReceiveOutcome) -> Self {
        match outcome {
            ReceiveOutcome::Delivered => Self::Delivered,
            ReceiveOutcome::Refused { reason } => Self::Refused { reason },
            ReceiveOutcome::Busy => Self::Busy,
            ReceiveOutcome::Failed => Self::Failed,
        }
    }
}

/// Drains a bounded body under the same deadline and revocation as a normal body read.
async fn drain(
    session: &Session,
    stream: &mut TlsStream<TcpStream>,
    len: u64,
) -> Result<(), DeliveryError> {
    session
        .io(Stage::Body, BODY_TIMEOUT, drain_body(stream, len))
        .await
}

/// Discards only the checked number of bytes, using a fixed buffer in Tokio's copy.
async fn drain_body(stream: &mut TlsStream<TcpStream>, len: u64) -> Result<(), DeliveryError> {
    let count = tokio::io::copy(&mut stream.take(len), &mut tokio::io::sink()).await?;
    if count != len {
        return Err(io::Error::from(io::ErrorKind::UnexpectedEof).into());
    }
    Ok(())
}

/// Flushes the reply and sends TLS close_notify.
async fn write_reply(
    stream: &mut TlsStream<TcpStream>,
    reply: &Reply,
) -> Result<(), DeliveryError> {
    wire::write_frame(stream, reply).await?;
    Ok(stream.shutdown().await?)
}

#[cfg(test)]
#[path = "tests.rs"]
mod tests;
