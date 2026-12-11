use std::future::Future;
use std::sync::Arc;
use std::time::Duration;

use anyhow::Result;
use tokio::net::TcpStream;
use tokio::time::{sleep_until, timeout, Instant};

use crate::lan::identity::{device_id_for_spki, DeviceIdentity};
use crate::lan::peers::PeerStore;
use crate::lan::wire::DeviceName;

use super::session::{self, Comparison, Outcome, UserDecision};
use super::tls::PairingTls;

const WINDOW_DURATION: Duration = Duration::from_secs(120);
const HANDSHAKE_TIMEOUT: Duration = Duration::from_secs(10);
const MAX_ATTEMPTS: u8 = 3;

/// An established TCP connection with the TLS role assigned by its caller.
pub(in crate::lan) enum PairingSocket {
    /// An outbound connection for the initiator's TLS client.
    Connect(TcpStream),
    /// An inbound connection for the responder's TLS server.
    Accept(TcpStream),
}

/// Owns the accept-any TLS policy for one explicitly opened, short-lived pairing window.
pub(in crate::lan) struct PairingWindow {
    tls: Option<PairingTls>,
    local_spki: Vec<u8>,
    local_name: DeviceName,
    peers: Arc<PeerStore>,
    deadline: Instant,
    spent: u8,
}

impl PairingWindow {
    /// Opens a window without starting a listener. The caller supplies established TCP sockets.
    pub(in crate::lan) fn open(
        identity: &DeviceIdentity,
        name: DeviceName,
        peers: Arc<PeerStore>,
    ) -> Result<Self> {
        Ok(Self {
            tls: Some(PairingTls::new(identity)?),
            local_spki: identity.spki().to_vec(),
            local_name: name,
            peers,
            deadline: Instant::now() + WINDOW_DURATION,
            spent: 0,
        })
    }

    pub(in crate::lan) fn cancel(&mut self) {
        self.tls = None;
    }

    #[cfg(test)]
    pub(super) fn spent(&self) -> u8 {
        self.spent
    }

    /// Drives one session at a time. Dropping an in-flight attempt closes the window.
    /// The cancellation future also closes the window, including during TLS and comparison.
    pub(in crate::lan) async fn attempt<F>(
        &mut self,
        socket: PairingSocket,
        decide: impl FnOnce(Comparison) -> F,
        cancelled: impl Future<Output = ()>,
    ) -> Result<Outcome>
    where
        F: Future<Output = Option<UserDecision>>,
    {
        let Some(tls) = self.tls.take() else {
            return Ok(Outcome::Closed);
        };
        if Instant::now() >= self.deadline {
            return Ok(Outcome::TimedOut);
        }

        let mut peer_id = None;
        let exchange = async {
            let connection = timeout(HANDSHAKE_TIMEOUT, async {
                match socket {
                    PairingSocket::Connect(io) => tls.connect(io).await,
                    PairingSocket::Accept(io) => tls.accept(io).await,
                }
            })
            .await??;

            peer_id = Some(device_id_for_spki(&connection.peer_spki));
            session::run(
                connection,
                &self.local_spki,
                &self.local_name,
                &mut self.spent,
                decide,
            )
            .await
        };

        let (outcome, close_window) = tokio::select! {
            biased;
            _ = cancelled => (Outcome::Rejected, true),
            _ = sleep_until(self.deadline) => (Outcome::TimedOut, true),
            result = exchange => match result {
                Err(error) => (Outcome::from_io(error), false),
                Ok(outcome) => (outcome, true),
            }
        };

        if !close_window && self.spent < MAX_ATTEMPTS && Instant::now() < self.deadline {
            self.tls = Some(tls);
        }

        self.save_and_log(outcome, peer_id.as_deref()).await
    }

    /// Saves mutually confirmed trust and logs the result with a shortened device ID.
    async fn save_and_log(&self, outcome: Outcome, peer_id: Option<&str>) -> Result<Outcome> {
        let peer = peer_id.and_then(|id| id.get(..12)).unwrap_or("-");
        if let Outcome::Paired(record) = &outcome {
            let record = record.clone();
            let peers = Arc::clone(&self.peers);
            let saved = tokio::task::spawn_blocking(move || peers.save(record))
                .await
                .map_err(anyhow::Error::from)
                .flatten();
            if let Err(error) = saved {
                log::warn!(
                    "LAN pairing peer={peer} outcome=save_failed spent={}",
                    self.spent
                );
                return Err(error);
            }
        }

        log::info!(
            "LAN pairing peer={peer} outcome={} spent={}",
            outcome.label(),
            self.spent
        );
        Ok(outcome)
    }
}
