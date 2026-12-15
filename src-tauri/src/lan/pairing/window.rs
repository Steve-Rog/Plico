use std::future::Future;
use std::io;
use std::sync::Arc;
use std::time::Duration;

use anyhow::Result;

use tokio::net::TcpStream;
use tokio::time::{sleep_until, timeout, Instant};

use crate::lan::authorization::Authorization;
use crate::lan::discovery::{PairingRoute, Routes};
use crate::lan::identity::{DeviceId, DeviceIdentity, Spki};
use crate::lan::wire::{self, DeviceName, Message};
use crate::lan::HANDSHAKE_TIMEOUT;

use super::inbound::Request;
use super::session::{self, Commit, Comparison, Outcome, UserDecision};
use super::tls::{PairingConnection, PairingTls};

const WINDOW_DURATION: Duration = Duration::from_secs(120);
pub(super) const MAX_ATTEMPTS: u8 = 3;

/// Where the connection of an attempt comes from. Only an incoming one brings its first message.
pub(in crate::lan) enum PairingSocket {
    /// An outbound connection for the initiator's TLS client.
    #[cfg(test)]
    Connect(TcpStream),
    Discover(PairingRoute, Routes),
    Requested(Box<Request>),
    /// An inbound connection for the responder's TLS server.
    #[cfg(test)]
    Accept(TcpStream),
}

/// Owns the accept-any TLS policy for one explicitly opened, short-lived pairing window.
pub(in crate::lan) struct PairingWindow {
    tls: Option<Arc<PairingTls>>,
    local_spki: Spki,
    local_name: DeviceName,
    authorization: Arc<Authorization>,
    deadline: Instant,
    spent: u8,
    #[cfg(all(test, target_os = "macos"))]
    pub(super) before_save: Option<tokio::sync::oneshot::Receiver<()>>,
}

impl PairingWindow {
    /// Opens a window without starting a listener. The caller supplies established TCP sockets.
    pub(in crate::lan) fn open(
        identity: &DeviceIdentity,
        name: DeviceName,
        authorization: Arc<Authorization>,
    ) -> Result<Self> {
        Ok(Self {
            tls: Some(Arc::new(PairingTls::new(identity)?)),
            local_spki: *identity.spki(),
            local_name: name,
            authorization,
            deadline: Instant::now() + WINDOW_DURATION,
            spent: 0,
            #[cfg(all(test, target_os = "macos"))]
            before_save: None,
        })
    }

    #[cfg(test)]
    pub(in crate::lan) fn cancel(&mut self) {
        self.tls = None;
    }

    /// The policy for requests still in `inbound`. Their tasks end when the window closes.
    pub(super) fn tls(&self) -> Option<Arc<PairingTls>> {
        self.tls.clone()
    }

    pub(super) fn spent(&self) -> u8 {
        self.spent
    }

    pub(super) fn deadline(&self) -> Instant {
        self.deadline
    }

    #[cfg(test)]
    pub(super) async fn attempt<F>(
        &mut self,
        socket: PairingSocket,
        decide: impl FnOnce(Comparison) -> F,
        cancelled: impl Future<Output = ()>,
    ) -> Result<Outcome>
    where
        F: Future<Output = Option<UserDecision>>,
    {
        self.run(
            socket,
            |_| std::future::ready(true),
            |prompt, _| decide(prompt),
            cancelled,
        )
        .await
        .map(|(outcome, _)| outcome)
    }

    /// Drives one admitted session and keeps the remaining attempt budget on failure.
    pub(super) async fn run<F, A>(
        &mut self,
        socket: PairingSocket,
        ask: impl FnOnce(DeviceName) -> A,
        decide: impl FnOnce(Comparison, u8) -> F,
        cancelled: impl Future<Output = ()>,
    ) -> Result<(Outcome, Option<PairingConnection>)>
    where
        F: Future<Output = Option<UserDecision>>,
        A: Future<Output = bool>,
    {
        let Some(tls) = self.tls.take() else {
            return Ok((Outcome::Closed, None));
        };
        if Instant::now() >= self.deadline {
            return Ok((Outcome::TimedOut, None));
        }

        let mut cancelled = std::pin::pin!(cancelled);
        let mut deadline = std::pin::pin!(sleep_until(self.deadline));
        let result = tokio::select! {
            biased;
            _ = &mut cancelled => return Ok((Outcome::Rejected, None)),
            _ = &mut deadline => return Ok((Outcome::TimedOut, None)),
            result = handshake(&tls, socket) => result,
        };
        let (mut connection, commit) = match result {
            Ok(connection) => connection,
            Err(error) => {
                self.tls = Some(tls);
                let outcome = self.save_and_log(Outcome::from_io(error), None).await?;
                return Ok((outcome, None));
            }
        };

        let peer_id = DeviceId::from_spki(&connection.peer_spki);
        let (outcome, cancelled_locally) = tokio::select! {
            biased;
            _ = &mut cancelled => (Outcome::Rejected, true),
            _ = &mut deadline => (Outcome::TimedOut, false),
            result = async {
                let outcome = session::run(
                    &mut connection, commit, &self.local_spki, &self.local_name, &mut self.spent, ask,
                    decide,
                ).await?;
                #[cfg(all(test, target_os = "macos"))]
                if matches!(outcome, Outcome::Paired(_)) {
                    if let Some(resume) = self.before_save.take() {
                        let _ = resume.await;
                    }
                }
                Ok(outcome)
            } => (result.unwrap_or_else(Outcome::from_io), false),
        };

        if cancelled_locally {
            // The local close takes effect immediately. Give the peer a bounded chance
            // to see the explicit cancellation before the socket is dropped.
            let _ = timeout(
                Duration::from_millis(250),
                wire::write(&mut connection.stream, Message::Reject {}),
            )
            .await;
        }

        let saved = self.save_and_log(outcome, Some(&peer_id)).await;
        if !cancelled_locally
            && self.spent < MAX_ATTEMPTS
            && Instant::now() < self.deadline
            && !matches!(saved, Ok(Outcome::Paired(_)))
        {
            self.tls = Some(tls);
        }

        let outcome = saved?;
        let connection = matches!(outcome, Outcome::Paired(_)).then_some(connection);
        Ok((outcome, connection))
    }

    /// Saves mutually confirmed trust and logs the result with a shortened device ID.
    async fn save_and_log(&self, outcome: Outcome, peer_id: Option<&DeviceId>) -> Result<Outcome> {
        let peer = peer_id.map(DeviceId::short).unwrap_or("-");
        if let Outcome::Paired(record) = &outcome {
            if let Err(error) = self.authorization.save_peer(record.clone()).await {
                log::warn!(
                    "LAN pairing peer={peer} outcome=save_failed spent={}",
                    self.spent
                );
                return Err(error);
            }
        }

        log::info!(
            "LAN pairing peer={peer} outcome={outcome} spent={}",
            self.spent
        );
        Ok(outcome)
    }
}

/// Completes the TLS role of an outbound attempt, or takes over a request that already has it.
async fn handshake(
    tls: &PairingTls,
    socket: PairingSocket,
) -> io::Result<(PairingConnection, Option<Commit>)> {
    match socket {
        PairingSocket::Discover(candidate, routes) => {
            Ok((connect(tls, candidate, &routes).await?, None))
        }
        PairingSocket::Requested(request) => Ok((request.connection, Some(request.commit))),
        #[cfg(test)]
        PairingSocket::Connect(io) => {
            let connection = timeout(HANDSHAKE_TIMEOUT, tls.connect(io)).await??;
            Ok((connection, None))
        }
        #[cfg(test)]
        PairingSocket::Accept(io) => {
            let mut connection = timeout(HANDSHAKE_TIMEOUT, tls.accept(io)).await??;
            let commit = session::read_commit(&mut connection.stream).await?;
            Ok((connection, Some(commit)))
        }
    }
}

/// Rechecks the selected instance and current interface scope on every socket.
async fn connect(
    tls: &PairingTls,
    candidate: PairingRoute,
    routes: &Routes,
) -> io::Result<PairingConnection> {
    for address in candidate.addresses {
        if !routes.allows_pair(&candidate.summary.id, address) {
            continue;
        }

        let result = timeout(HANDSHAKE_TIMEOUT, async {
            let stream = TcpStream::connect(address).await?;
            tls.connect(stream).await
        })
        .await;
        if let Ok(Ok(connection)) = result {
            return Ok(connection);
        }
    }

    Err(io::Error::other("no pairing route answered"))
}
