//! Pairing owns the TLS policy for peers whose keys still need user confirmation.

mod session;
mod tls;
mod transcript;
mod window;

/// Only pairing can authorize TLS with a key awaiting user confirmation.
pub(super) struct PairingPolicy(());

#[cfg(test)]
mod tests;
