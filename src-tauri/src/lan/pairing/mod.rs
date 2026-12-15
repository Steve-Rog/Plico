//! Pairing owns the TLS policy for peers whose keys still need user confirmation.

mod controller;
mod inbound;
mod reach;
mod session;
mod tls;
mod transcript;
mod window;

pub(crate) use controller::PairingState;
pub(super) use controller::{Pairing, PairingCandidate};
pub(super) use window::PairingWindow;

/// Only pairing can authorize TLS with a key awaiting user confirmation.
pub(super) struct PairingPolicy(());

#[cfg(test)]
mod tests;
