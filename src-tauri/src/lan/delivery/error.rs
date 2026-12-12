//! Typed delivery failures and deadlines for individual transfer stages.

use std::future::Future;
use std::io;
use std::time::Duration;

use super::super::frame::FrameError;

/// Identifies the operation that exceeded its delivery deadline.
#[derive(Clone, Copy, Debug)]
pub(in crate::lan) enum Stage {
    Connect,
    Handshake,
    Request,
    Header,
    Body,
    Reply,
    ReplyWrite,
}

impl Stage {
    /// Distinguishes an application deadline from an error reported by the socket.
    pub(in crate::lan) async fn run<T, E: Into<DeliveryError>>(
        self,
        limit: Duration,
        operation: impl Future<Output = Result<T, E>>,
    ) -> Result<T, DeliveryError> {
        tokio::time::timeout(limit, operation)
            .await
            .map_err(|_| DeliveryError::Timeout(self))?
            .map_err(Into::into)
    }
}

/// Failures before a delivery reply can be exchanged.
#[derive(Debug, thiserror::Error)]
pub(in crate::lan) enum DeliveryError {
    #[error("LAN session ended")]
    Revoked,
    #[error("LAN delivery deadline expired during {0:?}")]
    Timeout(Stage),
    #[error("LAN delivery at capacity")]
    AtCapacity,
    #[error("invalid LAN delivery data")]
    Protocol,
    #[error("LAN delivery TLS failed")]
    Tls(#[source] rustls::Error),
    #[error("LAN delivery I/O failed")]
    Io(#[source] io::Error),
    #[error("LAN delivery state unavailable")]
    Unavailable,
}

impl From<io::Error> for DeliveryError {
    /// Tokio-rustls carries TLS alerts inside an I/O error, even after the handshake.
    fn from(error: io::Error) -> Self {
        match error
            .get_ref()
            .and_then(|cause| cause.downcast_ref::<rustls::Error>())
        {
            Some(tls) => Self::Tls(tls.clone()),
            None => Self::Io(error),
        }
    }
}

impl From<FrameError> for DeliveryError {
    fn from(error: FrameError) -> Self {
        match error {
            FrameError::Io(error) => error.into(),
            FrameError::Length | FrameError::Json => Self::Protocol,
        }
    }
}
