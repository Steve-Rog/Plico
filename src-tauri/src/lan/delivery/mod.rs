//! One text card per mutually authenticated delivery connection.

pub(super) mod client;
pub(super) mod server;
mod traffic;
mod wire;

/// Deadline for each side of the mutual TLS handshake.
const HANDSHAKE_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(10);

/// Limits logs to a short device ID, even if an untrusted caller supplied the ID.
fn short_device_id(device_id: &str) -> &str {
    const LOG_DEVICE_ID_CHARS: usize = 12;

    device_id.get(..LOG_DEVICE_ID_CHARS).unwrap_or_default()
}
