//! Receives one text card per authenticated connection and acknowledges its outcome.

pub(super) mod authorization;

use std::io;
use std::sync::Arc;
use std::time::Duration;

use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;
use tokio::sync::{OwnedSemaphorePermit, Semaphore};
use tokio::time::timeout;
use tokio_rustls::TlsStream;

use super::wire::{self, Header, Outcome, Reply, TransferId};
use super::{short_device_id, HANDSHAKE_TIMEOUT};
use crate::clipboard::ClipboardUpdated;
use crate::db::DatabaseState;
use crate::lan::identity::{device_id_for_spki, DeviceIdentity};
use crate::lan::receive::{
    receive_allowed, receive_text, ReceiveOutcome, RefusalReason, MAX_RECEIVE_TEXT_BYTES,
};
use crate::lan::tls::{peer_spki, DeliveryTls};
use crate::settings::Capture;
use authorization::{cancelled, unavailable, Session};
pub(in crate::lan) use authorization::{Authorization, PeerRecord};

/// Unauthenticated connections allowed to perform TLS at once.
const MAX_HANDSHAKES: usize = 8;
/// Authenticated connections allowed to handle a transfer at once.
const MAX_CONNECTIONS: usize = 4;
/// Time to read the entire length-prefixed request header.
const HEADER_TIMEOUT: Duration = Duration::from_secs(10);
/// Time to read the announced body once the header has been accepted.
const BODY_TIMEOUT: Duration = Duration::from_secs(10);
/// Time to flush the reply after processing, independent of the database wait.
const REPLY_WRITE_TIMEOUT: Duration = Duration::from_secs(2);
/// Bounds the separate lane draining rejected requests to send a Busy reply.
const MAX_BUSY_REPLIES: usize = MAX_HANDSHAKES;

/// Handles already accepted sockets. The owner supplies local policy and the History notifier.
pub(in crate::lan) struct DeliveryServer {
    pub(super) tls: DeliveryTls,
    pub(super) authorization: Arc<Authorization>,
    pub(super) db: Arc<DatabaseState>,
    capture: Box<dyn Fn() -> Capture + Send + Sync>,
    notify: Box<dyn Fn(ClipboardUpdated) + Send + Sync>,
    handshakes: Semaphore,
    connections: Arc<Semaphore>,
    busy_replies: Arc<Semaphore>,
}

/// Bounds admitted and overflow connections separately until the reply finishes.
enum Slots {
    Admitted {
        _global: OwnedSemaphorePermit,
        _peer: OwnedSemaphorePermit,
    },
    Busy {
        _reply: OwnedSemaphorePermit,
    },
}

enum Admission {
    Cached(Outcome),
    ReadText,
    RateLimited,
}

enum Incoming {
    Text(String),
    RateLimited,
}

impl DeliveryServer {
    /// Uses the installation's shared authorization and reads capture preferences at commit.
    pub(in crate::lan) fn new(
        identity: &DeviceIdentity,
        authorization: Arc<Authorization>,
        db: Arc<DatabaseState>,
        capture: impl Fn() -> Capture + Send + Sync + 'static,
        notify: impl Fn(ClipboardUpdated) + Send + Sync + 'static,
    ) -> Result<Self, rustls::Error> {
        Ok(Self {
            tls: DeliveryTls::new(identity, authorization.trusted_spkis())?,
            authorization,
            db,
            capture: Box::new(capture),
            notify: Box::new(notify),
            handshakes: Semaphore::new(MAX_HANDSHAKES),
            connections: Arc::new(Semaphore::new(MAX_CONNECTIONS)),
            busy_replies: Arc::new(Semaphore::new(MAX_BUSY_REPLIES)),
        })
    }

    /// Handshakes, authorizes the TLS peer, processes one request and writes one reply.
    pub(in crate::lan) async fn handle(self: &Arc<Self>, socket: TcpStream) -> io::Result<()> {
        let (mut stream, session) = self.accept(socket).await?;
        let result = self.handle_request(&mut stream, &session).await;
        if let Err(error) = &result {
            let peer = short_device_id(&session.device_id);
            log::debug!("LAN receive peer={peer} error_kind={:?}", error.kind());
        }

        result
    }

    /// Holds the selected lane open through the acknowledgement.
    async fn handle_request(
        self: &Arc<Self>,
        stream: &mut TlsStream<TcpStream>,
        session: &Session,
    ) -> io::Result<()> {
        let slots = self.reserve_slots(session)?;
        let admitted = matches!(slots, Slots::Admitted { .. });
        let reply = self.receive(stream, session, admitted).await?;
        session
            .io(REPLY_WRITE_TIMEOUT, write_reply(stream, &reply))
            .await
    }

    /// Reserves both transfer slots or a bounded slot for a Busy reply.
    fn reserve_slots(&self, session: &Session) -> io::Result<Slots> {
        if let Ok(peer) = session.transfers.connections.clone().try_acquire_owned() {
            if let Ok(global) = self.connections.clone().try_acquire_owned() {
                return Ok(Slots::Admitted {
                    _global: global,
                    _peer: peer,
                });
            }
        }

        let reply = self
            .busy_replies
            .clone()
            .try_acquire_owned()
            .map_err(at_capacity)?;
        Ok(Slots::Busy { _reply: reply })
    }

    /// Authenticates under the handshake cap and resolves the still-paired TLS key.
    async fn accept(&self, socket: TcpStream) -> io::Result<(TlsStream<TcpStream>, Session)> {
        let mut lan_cancel = self.authorization.subscribe();
        let handshake = self.handshakes.try_acquire().map_err(at_capacity)?;
        let stream = tokio::select! {
            biased;
            _ = lan_cancel.changed() => return Err(cancelled()),
            result = timeout(HANDSHAKE_TIMEOUT, self.tls.accept(socket)) => result??,
        };
        drop(handshake);

        let device_id = device_id_for_spki(peer_spki(stream.get_ref().1)?);
        let session = self
            .authorization
            .start_receive(device_id, lan_cancel)
            .await?;
        Ok((stream, session))
    }

    /// Validates the header, reads at most its declared size, then produces a correlated reply.
    async fn receive(
        self: &Arc<Self>,
        stream: &mut TlsStream<TcpStream>,
        session: &Session,
        admitted: bool,
    ) -> io::Result<Reply> {
        let header: Header = session.io(HEADER_TIMEOUT, wire::read_frame(stream)).await?;
        let early_outcome = if header.v != wire::VERSION {
            Some(Outcome::Incompatible)
        } else if header.len > MAX_RECEIVE_TEXT_BYTES {
            Some(Outcome::Refused {
                reason: RefusalReason::TooLarge,
            })
        } else if !admitted {
            Some(
                self.cached(session, header.transfer_id)
                    .await?
                    .unwrap_or(Outcome::Busy),
            )
        } else {
            None
        };
        let outcome = if let Some(outcome) = early_outcome {
            if header.len <= MAX_RECEIVE_TEXT_BYTES {
                session
                    .io(BODY_TIMEOUT, drain_body(stream, header.len))
                    .await?;
            }
            outcome
        } else {
            self.receive_body(stream, session, &header).await?
        };

        let short_id = short_device_id(&session.device_id);
        log::info!(
            "LAN receive peer={short_id} outcome={outcome:?} bytes={}",
            header.len
        );
        Ok(Reply {
            v: wire::VERSION,
            transfer_id: header.transfer_id,
            outcome,
        })
    }

    /// Looks up a receipt even when the connection can only send a Busy reply.
    async fn cached(&self, session: &Session, id: TransferId) -> io::Result<Option<Outcome>> {
        let _gate = self.authorization.gate.read().await;
        let mut traffic = session
            .transfers
            .traffic
            .lock()
            .map_err(|_| unavailable())?;
        Ok(traffic.cached(id))
    }

    /// Reserves rate budget before allocating or decoding text. Known or denied requests still
    /// drain bounded bytes so the sender can flush its request and read the reply.
    async fn receive_body(
        self: &Arc<Self>,
        stream: &mut TlsStream<TcpStream>,
        session: &Session,
        header: &Header,
    ) -> io::Result<Outcome> {
        let admission = {
            let _gate = self.authorization.gate.read().await;
            let mut traffic = session
                .transfers
                .traffic
                .lock()
                .map_err(|_| unavailable())?;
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
                session
                    .io(BODY_TIMEOUT, drain_body(stream, header.len))
                    .await?;
                return Ok(outcome);
            }
            Admission::ReadText => Incoming::Text(
                session
                    .io(BODY_TIMEOUT, wire::read_text(stream, header.len))
                    .await?,
            ),
            Admission::RateLimited => {
                session
                    .io(BODY_TIMEOUT, drain_body(stream, header.len))
                    .await?;
                Incoming::RateLimited
            }
        };

        // A listener dropping this socket task must not drop authorization during a queued commit.
        let server = self.clone();
        let session = session.clone();
        let id = header.transfer_id;
        tokio::spawn(async move { server.commit(&session, id, incoming).await })
            .await
            .map_err(|_| unavailable())?
    }

    /// Serializes receipt lookup and persistence. Revocation can take the gate while transports
    /// wait for bytes or wait their turn to commit.
    async fn commit(
        &self,
        session: &Session,
        id: TransferId,
        incoming: Incoming,
    ) -> io::Result<Outcome> {
        let _serial = tokio::select! {
            biased;
            () = session.revoked() => return Err(cancelled()),
            guard = session.transfers.commit.lock() => guard,
        };
        let gate = self.authorization.gate.read().await;
        if session.cancelled() {
            return Err(cancelled());
        }
        let peer = self
            .authorization
            .find(&session.device_id)
            .ok_or_else(cancelled)?;
        if let Some(outcome) = session
            .transfers
            .traffic
            .lock()
            .map_err(|_| unavailable())?
            .cached(id)
        {
            return Ok(outcome);
        }

        let capture = (self.capture)();
        let outcome = match incoming {
            Incoming::Text(text) => {
                receive_text(&self.db, &peer, gate.enabled, &capture, &text, &self.notify)
                    .await
                    .into()
            }
            Incoming::RateLimited if !receive_allowed(&peer, gate.enabled, &capture) => {
                Outcome::Refused {
                    reason: RefusalReason::ReceiveOff,
                }
            }
            Incoming::RateLimited => Outcome::Busy,
        };

        session
            .transfers
            .traffic
            .lock()
            .map_err(|_| unavailable())?
            .remember(id, outcome);
        Ok(outcome)
    }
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

/// Discards only the checked number of bytes, using a fixed buffer in Tokio's copy.
async fn drain_body(stream: &mut TlsStream<TcpStream>, len: u64) -> io::Result<()> {
    let count = tokio::io::copy(&mut stream.take(len), &mut tokio::io::sink()).await?;
    if count != len {
        return Err(io::Error::from(io::ErrorKind::UnexpectedEof));
    }
    Ok(())
}

/// Flushes the reply and sends TLS close_notify.
async fn write_reply(stream: &mut TlsStream<TcpStream>, reply: &Reply) -> io::Result<()> {
    wire::write_frame(stream, reply).await?;
    stream.shutdown().await
}

fn at_capacity(_: tokio::sync::TryAcquireError) -> io::Error {
    io::Error::new(io::ErrorKind::WouldBlock, "LAN delivery at capacity")
}

#[cfg(test)]
#[path = "tests.rs"]
mod tests;
