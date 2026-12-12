//! One text card per mutually authenticated delivery connection.

pub(super) mod client;
pub(super) mod error;
pub(super) mod server;
pub(super) mod traffic;
mod wire;

use std::sync::Arc;

use tokio::sync::Semaphore;

use super::authorization::Authorization;
use super::identity::DeviceIdentity;
use super::tls::DeliveryTls;
use crate::clipboard::ClipboardUpdated;
use crate::db::DatabaseState;
use crate::settings::Capture;

/// Deadline for each side of the mutual TLS handshake.
const HANDSHAKE_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(10);

/// Unauthenticated connections allowed to perform TLS at once.
const MAX_HANDSHAKES: usize = 8;
/// Authenticated connections allowed to handle a transfer at once.
const MAX_CONNECTIONS: usize = 4;
/// Bounds the separate lane draining rejected requests to send a Busy reply.
const MAX_BUSY_REPLIES: usize = MAX_HANDSHAKES;

/// Shared transport, authorization and History state for outgoing and incoming delivery.
pub(in crate::lan) struct DeliveryEndpoint {
    pub(super) tls: DeliveryTls,
    pub(super) authorization: Arc<Authorization>,
    pub(super) db: Arc<DatabaseState>,
    capture: Box<dyn Fn() -> Capture + Send + Sync>,
    notify: Box<dyn Fn(ClipboardUpdated) + Send + Sync>,
    handshakes: Semaphore,
    connections: Arc<Semaphore>,
    busy_replies: Arc<Semaphore>,
}

impl DeliveryEndpoint {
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
}
