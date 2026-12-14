//! After the local save, allow 2 seconds for Saved and 8 seconds for outbound
//! identification. Exchange Reach within the overall 12-second deadline.

use std::io::ErrorKind;
use std::time::Duration;

use tokio::time::{timeout, timeout_at, Instant};

use super::tls::PairingConnection;
use crate::lan::delivery::DeliveryEndpoint;
use crate::lan::discovery::Routes;
use crate::lan::tls::Recognition;
use crate::lan::wire::{self, Message};
use crate::lan::PeerRecord;

const SAVED_TIMEOUT: Duration = Duration::from_secs(2);
const CHECK_TIMEOUT: Duration = Duration::from_secs(8);
const EXCHANGE_TIMEOUT: Duration = Duration::from_secs(12);

/// Checks delivery only after both sides have had a chance to persist. A closed
/// pairing channel still permits the outbound check, which can diagnose one-sided trust.
pub(super) async fn exchange(
    endpoint: &DeliveryEndpoint,
    routes: &Routes,
    peer: &PeerRecord,
    connection: PairingConnection,
    inbound: bool,
    port: u16,
) -> (bool, Option<bool>) {
    let deadline = Instant::now() + EXCHANGE_TIMEOUT;
    let mut stream = connection.stream;
    let remote = stream.get_ref().0.peer_addr().ok();
    let saved = timeout(SAVED_TIMEOUT, async {
        wire::write(&mut stream, Message::Saved { port }).await?;
        wire::read(&mut stream).await
    })
    .await;

    let peer_port = match saved {
        Ok(Ok(Message::Saved { port })) => Some(port),
        _ => None,
    };
    // A timeout can mean the peer is still saving. A rejection during that
    // check is not evidence that the peer lost trust.
    let record_rejection = matches!(saved, Ok(Ok(Message::Saved { .. } | Message::Reject {})))
        || matches!(&saved, Ok(Err(error)) if matches!(error.kind(),
            ErrorKind::UnexpectedEof | ErrorKind::BrokenPipe | ErrorKind::ConnectionReset
            | ErrorKind::ConnectionAborted | ErrorKind::NotConnected));
    let can_send = timeout(CHECK_TIMEOUT, async {
        let Some(remote) = remote else {
            return false;
        };
        let addresses = routes
            .pairing_check_addresses(&peer.device_id, remote, inbound, peer_port)
            .await;
        for address in addresses {
            if !routes.allows(address) {
                continue;
            }
            match endpoint
                .identify(
                    address,
                    Some(&routes.network),
                    Some(peer.spki),
                    record_rejection,
                )
                .await
            {
                Some(Recognition::Mutual(_)) => return true,
                Some(Recognition::OneSided(_)) => return false,
                None => {}
            }
        }
        false
    })
    .await
    .unwrap_or(false);

    if peer_port.is_none() {
        return (can_send, None);
    }

    let report = timeout_at(deadline, async {
        wire::write(&mut stream, Message::Reach { ok: can_send }).await?;
        wire::read(&mut stream).await
    })
    .await;
    let can_receive = match report {
        Ok(Ok(Message::Reach { ok })) => Some(ok),
        _ => None,
    };
    (can_send, can_receive)
}
