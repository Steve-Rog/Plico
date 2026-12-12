use anyhow::Result;
use rustls::{AlertDescription, HandshakeKind, ProtocolVersion};

use super::*;
use crate::lan::tls::{
    tests::{expect_tls_error, identity, loopback, trust},
    DeliveryTls, PAIRING_ALPN,
};

#[tokio::test]
async fn pairing_authenticates_unpaired_keys_and_exports_unique_session_material() -> Result<()> {
    let a = identity()?;
    let b = identity()?;
    let a_tls = PairingTls::new(&a)?;
    let b_tls = PairingTls::new(&b)?;

    let (client, server) = loopback(|io| a_tls.connect(io), |io| b_tls.accept(io)).await?;
    let client = client?;
    let server = server?;
    assert_eq!(client.peer_spki, *b.spki());
    assert_eq!(server.peer_spki, *a.spki());
    assert!(*client.exporter == *server.exporter);
    for stream in [&client.stream, &server.stream] {
        let state = stream.get_ref().1;
        assert_eq!(state.alpn_protocol(), Some(PAIRING_ALPN));
        assert_eq!(state.protocol_version(), Some(ProtocolVersion::TLSv1_3));
        assert_eq!(state.handshake_kind(), Some(HandshakeKind::Full));
    }

    let (client_next, server_next) =
        loopback(|io| a_tls.connect(io), |io| b_tls.accept(io)).await?;
    let client_next = client_next?;
    let server_next = server_next?;
    assert!(*client_next.exporter == *server_next.exporter);
    assert!(*client.exporter != *client_next.exporter);
    assert_eq!(
        client_next.stream.get_ref().1.handshake_kind(),
        Some(HandshakeKind::Full)
    );
    assert_eq!(
        server_next.stream.get_ref().1.handshake_kind(),
        Some(HandshakeKind::Full)
    );
    Ok(())
}

#[tokio::test]
async fn pairing_and_delivery_refuse_cross_connections() -> Result<()> {
    let a = identity()?;
    let b = identity()?;
    let a_pairing = PairingTls::new(&a)?;
    let a_delivery = DeliveryTls::new(&a, trust(&b))?;
    let b_pairing = PairingTls::new(&b)?;
    let b_delivery = DeliveryTls::new(&b, trust(&a))?;
    let alert = Error::AlertReceived(AlertDescription::NoApplicationProtocol);

    let (client, server) = loopback(|io| a_pairing.connect(io), |io| b_delivery.accept(io)).await?;
    expect_tls_error(client, alert.clone());
    expect_tls_error(server, Error::NoApplicationProtocol);

    let (client, server) = loopback(
        |io| a_delivery.connect(io, b.spki()),
        |io| b_pairing.accept(io),
    )
    .await?;
    expect_tls_error(client, alert);
    expect_tls_error(server, Error::NoApplicationProtocol);
    Ok(())
}
