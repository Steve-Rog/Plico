//! One text card per mutually authenticated delivery connection.

pub(super) mod client;
mod server;
mod wire;

pub(super) use self::wire::{Outcome, TransferId};

use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Duration;

use tokio::net::TcpStream;
use tokio::sync::Semaphore;
use tokio::time::timeout;

use super::authorization::Authorization;
use super::identity::DeviceIdentity;
use super::tls::{DeliveryTls, Recognition};
use crate::clipboard::ClipboardUpdated;
use crate::db::DatabaseState;
use crate::settings::Clipboard;

const IDENTIFY_TIMEOUT: Duration = Duration::from_secs(3);

/// Unauthenticated connections allowed to perform TLS at once.
const MAX_HANDSHAKES: usize = 8;
/// Authenticated connections allowed to handle a transfer at once.
const MAX_CONNECTIONS: usize = 4;
/// Bounds the separate lane draining rejected requests to send a Busy reply.
const MAX_BUSY_REPLIES: usize = MAX_HANDSHAKES;
/// Maximum number of socket tasks across all three admission lanes.
pub(super) const MAX_SOCKET_TASKS: usize = MAX_HANDSHAKES + MAX_CONNECTIONS + MAX_BUSY_REPLIES;

/// Shared transport, authorization and History state for outgoing and incoming delivery.
pub(in crate::lan) struct DeliveryEndpoint {
    tls: DeliveryTls,
    authorization: Arc<Authorization>,
    db: DatabaseState,
    settings: Box<dyn Fn() -> Clipboard + Send + Sync>,
    notify: Box<dyn Fn(ClipboardUpdated) + Send + Sync>,
    handshakes: Semaphore,
    connections: Arc<Semaphore>,
    busy_replies: Arc<Semaphore>,
}

impl DeliveryEndpoint {
    /// Identifies a scoped endpoint without opening a delivery session or sending a request.
    pub(super) async fn identify(
        &self,
        address: SocketAddr,
        network: Option<&super::discovery::Network>,
    ) -> Option<Recognition> {
        let mut revoke = self.authorization.subscribe();
        let result = tokio::select! {
            biased;
            _ = revoke.changed() => return None,
            result = timeout(IDENTIFY_TIMEOUT, async {
                let result = TcpStream::connect(address).await;
                if let (Some(network), Err(error)) = (network, &result) {
                    network.connect_error(error.kind());
                }
                let stream = result?;
                Ok::<_, std::io::Error>(self.tls.identify(stream).await)
            }) => result,
        };
        match result {
            Ok(Ok(recognition)) => {
                if matches!(recognition, Some(Recognition::Mutual(_))) {
                    if let Some(network) = network {
                        network.authenticated();
                    }
                } else if recognition.is_none() {
                    log::debug!("LAN identification found no trusted peer at {address}");
                }
                recognition
            }
            Ok(Err(error)) => {
                log::debug!(
                    "LAN identification connect failed at {address}: {:?}",
                    error.kind()
                );
                None
            }
            Err(_) => {
                log::debug!("LAN identification timed out at {address}");
                None
            }
        }
    }

    /// Uses the installation's shared authorization and reads capture preferences at commit.
    pub(in crate::lan) fn new(
        identity: &DeviceIdentity,
        authorization: Arc<Authorization>,
        db: DatabaseState,
        settings: impl Fn() -> Clipboard + Send + Sync + 'static,
        notify: impl Fn(ClipboardUpdated) + Send + Sync + 'static,
    ) -> Result<Self, rustls::Error> {
        Ok(Self {
            tls: DeliveryTls::new(identity, authorization.trusted_spkis())?,
            authorization,
            db,
            settings: Box::new(settings),
            notify: Box::new(notify),
            handshakes: Semaphore::new(MAX_HANDSHAKES),
            connections: Arc::new(Semaphore::new(MAX_CONNECTIONS)),
            busy_replies: Arc::new(Semaphore::new(MAX_BUSY_REPLIES)),
        })
    }
}
