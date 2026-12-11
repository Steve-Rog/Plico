use std::collections::HashMap;
use std::future::Future;
use std::io;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;
use tokio::sync::{watch, Mutex as AsyncMutex, OwnedSemaphorePermit, RwLock, Semaphore};
use tokio::time::timeout;
use tokio_rustls::TlsStream;

use super::traffic::Traffic;
use super::wire::{self, Header, Outcome, Reply, TransferId};
use super::HANDSHAKE_TIMEOUT;
use crate::clipboard::ClipboardUpdated;
use crate::db::DatabaseState;
use crate::lan::identity::{device_id_for_spki, DeviceIdentity};
use crate::lan::peers::PeerStore;
use crate::lan::receive::{receive_text, ReceiveOutcome, RefusalReason, MAX_RECEIVE_TEXT_BYTES};
use crate::lan::tls::{peer_spki, DeliveryTls};
use crate::settings::Capture;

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
/// Number of device ID characters written to delivery logs.
const LOG_DEVICE_ID_CHARS: usize = 12;

/// Handles already accepted sockets. The owner supplies local policy and the History notifier.
pub(in crate::lan) struct DeliveryServer {
    tls: DeliveryTls,
    peers: Arc<PeerStore>,
    db: Arc<DatabaseState>,
    capture: Capture,
    notify: Box<dyn Fn(ClipboardUpdated) + Send + Sync>,
    gate: Arc<RwLock<Gate>>,
    lan_cancel: watch::Sender<()>,
    handshakes: Semaphore,
    connections: Arc<Semaphore>,
}

struct Gate {
    enabled: bool,
    transfers: Mutex<HashMap<String, Arc<PeerTransfers>>>,
}

struct PeerTransfers {
    /// Serializes the receipt check, database write and receipt insertion for this peer.
    commit: AsyncMutex<()>,
    traffic: Mutex<Traffic>,
    cancel: watch::Sender<()>,
}

#[derive(Clone)]
struct Session {
    device_id: String,
    transfers: Arc<PeerTransfers>,
    lan_cancel: watch::Receiver<()>,
    peer_cancel: watch::Receiver<()>,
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
    /// Builds both TLS trust and application authorization from the same installation store.
    /// The caller can enable LAN after construction.
    pub(in crate::lan) fn new(
        identity: &DeviceIdentity,
        peers: Arc<PeerStore>,
        db: Arc<DatabaseState>,
        capture: Capture,
        notify: impl Fn(ClipboardUpdated) + Send + Sync + 'static,
    ) -> Result<Self, rustls::Error> {
        Ok(Self {
            tls: DeliveryTls::new(identity, peers.trusted_spkis())?,
            peers,
            db,
            capture,
            notify: Box::new(notify),
            gate: Arc::new(RwLock::new(Gate {
                enabled: false,
                transfers: Mutex::new(HashMap::new()),
            })),
            lan_cancel: watch::channel(()).0,
            handshakes: Semaphore::new(MAX_HANDSHAKES),
            connections: Arc::new(Semaphore::new(MAX_CONNECTIONS)),
        })
    }

    /// Handshakes, authorizes the TLS peer, processes one request and writes one reply.
    pub(in crate::lan) async fn handle(self: &Arc<Self>, socket: TcpStream) -> io::Result<()> {
        let (mut stream, mut session, _connection) = self.accept(socket).await?;
        let reply = self.receive(&mut stream, &mut session).await?;
        session
            .io(REPLY_WRITE_TIMEOUT, write_reply(&mut stream, &reply))
            .await
    }

    /// Changes LAN state after authorized commits finish. Disabling closes open sessions.
    pub(in crate::lan) async fn set_enabled(&self, enabled: bool) {
        let mut gate = self.gate.write().await;
        if gate.enabled && !enabled {
            self.lan_cancel.send_replace(());
        }
        gate.enabled = enabled;
    }

    /// Persists a peer's receive preference after already authorized commits finish.
    pub(in crate::lan) async fn set_receive_enabled(
        &self,
        device_id: String,
        enabled: bool,
    ) -> anyhow::Result<bool> {
        let gate = self.gate.clone().write_owned().await;
        let peers = self.peers.clone();
        tokio::task::spawn_blocking(move || {
            let _gate = gate;
            peers.set_receive_enabled(&device_id, enabled)
        })
        .await?
    }

    /// Revokes trust, forgets the peer's receipts and cancels open sessions after any commit drains.
    pub(in crate::lan) async fn remove_peer(&self, device_id: String) -> anyhow::Result<bool> {
        let mut gate = self.gate.clone().write_owned().await;
        let peers = self.peers.clone();
        tokio::task::spawn_blocking(move || {
            let removed = peers.remove(&device_id)?;
            if let Some(state) = gate
                .transfers
                .get_mut()
                .map_err(|_| anyhow::anyhow!("LAN sessions unavailable"))?
                .remove(&device_id)
            {
                state.cancel.send_replace(());
            }
            Ok(removed)
        })
        .await?
    }

    /// Authenticates under the handshake cap, then reserves a slot for application traffic.
    async fn accept(
        &self,
        socket: TcpStream,
    ) -> io::Result<(TlsStream<TcpStream>, Session, OwnedSemaphorePermit)> {
        let mut lan_cancel = self.lan_cancel.subscribe();
        let handshake = self.handshakes.try_acquire().map_err(at_capacity)?;
        let stream = tokio::select! {
            biased;
            _ = lan_cancel.changed() => return Err(cancelled()),
            result = timeout(HANDSHAKE_TIMEOUT, self.tls.accept(socket)) => result??,
        };
        drop(handshake);

        let connection = self
            .connections
            .clone()
            .try_acquire_owned()
            .map_err(at_capacity)?;
        let device_id = device_id_for_spki(peer_spki(stream.get_ref().1)?);
        let gate = self.gate.read().await;
        if self.peers.find(&device_id).is_none() || changed(&lan_cancel) {
            return Err(cancelled());
        }
        let transfers = gate
            .transfers
            .lock()
            .map_err(|_| unavailable())?
            .entry(device_id.clone())
            .or_insert_with(|| {
                Arc::new(PeerTransfers {
                    commit: AsyncMutex::new(()),
                    traffic: Mutex::new(Traffic::new()),
                    cancel: watch::channel(()).0,
                })
            })
            .clone();
        let session = Session {
            device_id,
            peer_cancel: transfers.cancel.subscribe(),
            transfers,
            lan_cancel,
        };

        Ok((stream, session, connection))
    }

    /// Validates the header, reads at most its declared size, then produces a correlated reply.
    async fn receive(
        self: &Arc<Self>,
        stream: &mut TlsStream<TcpStream>,
        session: &mut Session,
    ) -> io::Result<Reply> {
        let header: Header = session.io(HEADER_TIMEOUT, wire::read_frame(stream)).await?;
        let outcome = if header.v != wire::VERSION {
            Outcome::Incompatible
        } else if header.len > MAX_RECEIVE_TEXT_BYTES {
            Outcome::Refused {
                reason: RefusalReason::TooLarge,
            }
        } else {
            self.receive_body(stream, session, &header).await?
        };

        let short_id = &session.device_id[..LOG_DEVICE_ID_CHARS];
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

    /// Reserves rate budget before allocating or decoding text. Known or denied requests still
    /// drain bounded bytes so the sender can flush its request and read the reply.
    async fn receive_body(
        self: &Arc<Self>,
        stream: &mut TlsStream<TcpStream>,
        session: &mut Session,
        header: &Header,
    ) -> io::Result<Outcome> {
        let admission = {
            let _gate = self.gate.read().await;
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
                    .io(BODY_TIMEOUT, wire::read_text(stream, header.len))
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
        let _serial = session.transfers.commit.lock().await;
        let gate = self.gate.read().await;
        if session.cancelled() {
            return Err(cancelled());
        }
        let peer = self.peers.find(&session.device_id).ok_or_else(cancelled)?;
        if let Some(outcome) = session
            .transfers
            .traffic
            .lock()
            .map_err(|_| unavailable())?
            .cached(id)
        {
            return Ok(outcome);
        }

        let outcome = if !gate.enabled || !peer.receive_enabled || !self.capture.text {
            Outcome::Refused {
                reason: RefusalReason::ReceiveOff,
            }
        } else if let Incoming::Text(text) = incoming {
            receive_text(
                &self.db,
                &peer,
                gate.enabled,
                &self.capture,
                &text,
                &self.notify,
            )
            .await
            .into()
        } else {
            Outcome::Busy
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

impl Session {
    /// Watches both revocation sources while applying a single socket I/O deadline.
    async fn io<T>(
        &mut self,
        limit: Duration,
        operation: impl Future<Output = io::Result<T>>,
    ) -> io::Result<T> {
        tokio::select! {
            biased;
            _ = self.lan_cancel.changed() => Err(cancelled()),
            _ = self.peer_cancel.changed() => Err(cancelled()),
            result = timeout(limit, operation) => result?,
        }
    }

    /// Checks revocation again after waiting for the commit turn.
    fn cancelled(&self) -> bool {
        changed(&self.lan_cancel) || changed(&self.peer_cancel)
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

fn changed(watch: &watch::Receiver<()>) -> bool {
    watch.has_changed().unwrap_or(true)
}

fn at_capacity(_: tokio::sync::TryAcquireError) -> io::Error {
    io::Error::new(io::ErrorKind::WouldBlock, "LAN delivery at capacity")
}

fn unavailable() -> io::Error {
    io::Error::other("LAN delivery state unavailable")
}

fn cancelled() -> io::Error {
    io::Error::new(io::ErrorKind::Interrupted, "LAN session ended")
}

#[cfg(test)]
#[path = "tests.rs"]
mod tests;
