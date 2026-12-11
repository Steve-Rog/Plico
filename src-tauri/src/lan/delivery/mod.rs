//! One text card per mutually authenticated delivery connection.

pub(super) mod client;
pub(super) mod server;
mod traffic;
mod wire;

/// Deadline for each side of the mutual TLS handshake.
const HANDSHAKE_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(10);
