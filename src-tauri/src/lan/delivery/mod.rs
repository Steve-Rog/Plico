//! One text card per mutually authenticated delivery connection.

pub(super) mod client;
mod server;
mod wire;

pub(super) use self::wire::{Outcome, TransferId};

use std::net::{IpAddr, SocketAddr};
use std::sync::Arc;
use std::time::Duration;

use tokio::net::TcpStream;
use tokio::sync::Semaphore;
use tokio::time::timeout;

use super::admission::{Admission, Entry, MAX_HANDSHAKES};
use super::authorization::Authorization;
use super::identity::{DeviceIdentity, Spki};
use super::tls::{DeliveryTls, Recognition};
use crate::clipboard::ClipboardUpdated;
use crate::db::DatabaseState;
use crate::settings::Clipboard;

const IDENTIFY_TIMEOUT: Duration = Duration::from_secs(3);

/// Authenticated connections allowed to handle a transfer at once.
const MAX_CONNECTIONS: usize = 4;
/// Bounds the separate lane draining rejected requests to send a Busy reply.
const MAX_BUSY_REPLIES: usize = MAX_HANDSHAKES;
/// Authenticated connections that can be open at once, transfers and Busy replies together.
pub(super) const MAX_SESSIONS: usize = MAX_CONNECTIONS + MAX_BUSY_REPLIES;

/// Shared transport, authorization and History state for outgoing and incoming delivery.
pub(in crate::lan) struct DeliveryEndpoint {
    tls: DeliveryTls,
    authorization: Arc<Authorization>,
    db: DatabaseState,
    settings: Box<dyn Fn() -> Clipboard + Send + Sync>,
    notify: Box<dyn Fn(ClipboardUpdated) + Send + Sync>,
    admission: Admission,
    connections: Arc<Semaphore>,
    busy_replies: Arc<Semaphore>,
}

impl DeliveryEndpoint {
    /// Takes a place for an inbound connection before anything is read from it.
    pub(super) fn admit(&self, ip: IpAddr) -> Option<Entry> {
        self.admission.enter(ip)
    }

    /// Identifies a scoped endpoint without opening a delivery session or sending a request.
    pub(super) async fn identify(
        &self,
        address: SocketAddr,
        network: Option<&super::discovery::Network>,
        expected: Option<Spki>,
        record_rejection: bool,
    ) -> Option<Recognition> {
        let mut revoke = self.authorization.subscribe();
        let trust = self.authorization.observe_trust();
        let result = tokio::select! {
            biased;
            _ = revoke.changed() => return None,
            result = timeout(IDENTIFY_TIMEOUT, async {
                let result = TcpStream::connect(address).await;
                if let (Some(network), Err(error)) = (network, &result) {
                    network.connect_error(error.kind());
                }
                let stream = result?;
                Ok::<_, std::io::Error>(self.tls.identify(stream, expected).await)
            }) => result,
        };
        let recognition = match result {
            Ok(Ok(recognition)) => recognition,
            Ok(Err(_)) => {
                log::debug!("LAN identification outcome=connect_failed");
                return None;
            }
            Err(_) => {
                log::debug!("LAN identification outcome=timeout");
                return None;
            }
        };
        match &recognition {
            Some(Recognition::Mutual(id)) => {
                self.admission.prove(address.ip());
                if let Some(network) = network {
                    network.authenticated();
                }
                self.authorization.set_recognized(id, true, &trust).await;
            }
            Some(Recognition::OneSided(id)) if record_rejection => {
                self.authorization.set_recognized(id, false, &trust).await
            }
            Some(Recognition::OneSided(_)) | None => {}
        }
        recognition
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
            admission: Admission::default(),
            connections: Arc::new(Semaphore::new(MAX_CONNECTIONS)),
            busy_replies: Arc::new(Semaphore::new(MAX_BUSY_REPLIES)),
        })
    }
}
