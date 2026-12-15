//! Incoming pairing requests before they reach the user.
//!
//! Anyone on the network can connect while the window is open. TLS and the first message run here,
//! without the window's single lane, so a stranger who stalls holds up neither the user nor a
//! real device: `admission` limits how many can wait and for how long. A source that keeps failing,
//! or that the user refused, is ignored until the window closes.

use std::collections::HashMap;
use std::io;
use std::net::IpAddr;
use std::sync::Mutex;

use tokio::net::TcpStream;
use tokio::time::timeout_at;
use tokio_rustls::StartHandshake;

use super::session::{self, Commit};
use super::tls::{PairingConnection, PairingTls};
use crate::core::sync::LockExt;
use crate::lan::admission::Entry;

/// Failed requests before a source is ignored. A weak signal can break a real one.
const MAX_FAULTS: u8 = 3;
/// Bounds the memory that failed requests from many addresses can use.
const MAX_SOURCES: usize = 256;

/// A complete request: TLS is done and the peer has committed to its name and nonce.
pub(super) struct Request {
    pub(super) connection: PairingConnection,
    pub(super) commit: Commit,
}

/// Failed requests per source in one pairing window.
#[derive(Default)]
pub(super) struct Faults(Mutex<HashMap<IpAddr, u8>>);

impl Faults {
    pub(super) fn ignores(&self, source: IpAddr) -> bool {
        let faults = self.0.lock_or_recover();
        faults.get(&source).is_some_and(|n| *n >= MAX_FAULTS)
    }

    /// Counts a request that ended before the user accepted it.
    pub(super) fn add(&self, source: IpAddr) {
        let mut faults = self.0.lock_or_recover();
        if faults.len() < MAX_SOURCES || faults.contains_key(&source) {
            let count = faults.entry(source).or_default();
            *count = count.saturating_add(1);
        }
    }

    /// The user declined or did not answer: this source cannot ask again in this window.
    pub(super) fn ignore(&self, source: IpAddr) {
        self.0.lock_or_recover().insert(source, MAX_FAULTS);
    }
}

/// Finishes TLS and reads the first message within the one deadline of the admission.
pub(super) async fn receive(
    tls: &PairingTls,
    hello: StartHandshake<TcpStream>,
    entry: Entry,
) -> io::Result<Request> {
    timeout_at(entry.deadline(), async {
        let mut connection = tls.accept_started(hello).await?;
        let commit = session::read_commit(&mut connection.stream).await?;
        Ok(Request { connection, commit })
    })
    .await?
}

#[cfg(test)]
mod tests;
