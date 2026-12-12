//! Receives one text card per authenticated connection and acknowledges its outcome.

use std::io;
use std::sync::Arc;
use std::time::Duration;

use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;
use tokio::sync::OwnedSemaphorePermit;
use tokio_rustls::TlsStream;

use super::error::{DeliveryError, Stage};
use super::wire::{self, Header, Outcome, Reply, TransferId};
use super::{DeliveryEndpoint, HANDSHAKE_TIMEOUT};
use crate::lan::authorization::Session;
use crate::lan::identity::DeviceId;
use crate::lan::receive::{
    receive_allowed, receive_text, ReceiveOutcome, RefusalReason, MAX_RECEIVE_TEXT_BYTES,
};
use crate::lan::tls::peer_spki;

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

impl DeliveryEndpoint {
    /// Handshakes, authorizes the TLS peer, processes one request and writes one reply.
    pub(in crate::lan) async fn handle(
        self: &Arc<Self>,
        socket: TcpStream,
    ) -> Result<(), DeliveryError> {
        let (mut stream, session) = self.accept(socket).await?;
        let result = self.handle_request(&mut stream, &session).await;
        if let Err(error) = &result {
            let peer = session.device_id.short();
            log::debug!("LAN receive peer={peer} error={error}");
        }

        result
    }

    /// Holds the selected lane open through the acknowledgement.
    async fn handle_request(
        self: &Arc<Self>,
        stream: &mut TlsStream<TcpStream>,
        session: &Session,
    ) -> Result<(), DeliveryError> {
        let slots = self.reserve_slots(session)?;
        let admitted = matches!(slots, Slots::Admitted { .. });
        let reply = self.receive(stream, session, admitted).await?;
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

        let reply = self
            .busy_replies
            .clone()
            .try_acquire_owned()
            .map_err(|_| DeliveryError::AtCapacity)?;
        Ok(Slots::Busy { _reply: reply })
    }

    /// Authenticates under the handshake cap and resolves the still-paired TLS key.
    async fn accept(
        &self,
        socket: TcpStream,
    ) -> Result<(TlsStream<TcpStream>, Session), DeliveryError> {
        let mut lan_cancel = self.authorization.subscribe();
        let handshake = self
            .handshakes
            .try_acquire()
            .map_err(|_| DeliveryError::AtCapacity)?;
        let stream = tokio::select! {
            biased;
            _ = lan_cancel.changed() => return Err(DeliveryError::Revoked),
            result = Stage::Handshake.run(HANDSHAKE_TIMEOUT, self.tls.accept(socket)) => result?,
        };
        drop(handshake);

        let device_id = DeviceId::from_spki(&peer_spki(stream.get_ref().1)?);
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
    ) -> Result<Reply, DeliveryError> {
        let header: Header = session
            .io(Stage::Header, HEADER_TIMEOUT, wire::read_frame(stream))
            .await?;
        let early_outcome = if header.len > MAX_RECEIVE_TEXT_BYTES {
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
                    .io(Stage::Body, BODY_TIMEOUT, drain_body(stream, header.len))
                    .await?;
            }
            outcome
        } else {
            self.receive_body(stream, session, &header).await?
        };

        let short_id = session.device_id.short();
        log::info!(
            "LAN receive peer={short_id} outcome={outcome:?} bytes={}",
            header.len
        );
        Ok(Reply {
            transfer_id: header.transfer_id,
            outcome,
        })
    }

    /// Looks up a receipt even when the connection can only send a Busy reply.
    async fn cached(
        &self,
        session: &Session,
        id: TransferId,
    ) -> Result<Option<Outcome>, DeliveryError> {
        let _gate = self.authorization.gate.read().await;
        let mut traffic = session
            .transfers
            .traffic
            .lock()
            .map_err(|_| DeliveryError::Unavailable)?;
        Ok(traffic.cached(id))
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
            let mut traffic = session
                .transfers
                .traffic
                .lock()
                .map_err(|_| DeliveryError::Unavailable)?;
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
                    .io(Stage::Body, BODY_TIMEOUT, drain_body(stream, header.len))
                    .await?;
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
                session
                    .io(Stage::Body, BODY_TIMEOUT, drain_body(stream, header.len))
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
        if let Some(outcome) = session
            .transfers
            .traffic
            .lock()
            .map_err(|_| DeliveryError::Unavailable)?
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
            .map_err(|_| DeliveryError::Unavailable)?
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
