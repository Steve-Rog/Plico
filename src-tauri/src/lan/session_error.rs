//! Typed delivery failures shared by both directions of a session.

use std::io;

use super::frame::FrameError;
use super::session::Stage;

/// Failures before a delivery reply can be exchanged.
#[derive(Debug, thiserror::Error)]
pub(super) enum DeliveryError {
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
