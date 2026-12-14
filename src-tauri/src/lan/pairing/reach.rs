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
    let can_send = timeout(CHECK_TIMEOUT, async {
        let address = routes
            .pairing_check_address(&peer.device_id, remote?, inbound, peer_port)
            .await?;
        endpoint
            .identify(address, Some(&routes.network), Some(peer.spki))
            .await
    })
    .await
    .is_ok_and(|result| matches!(result, Some(Recognition::Mutual(_))));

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
