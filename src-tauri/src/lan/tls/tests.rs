use std::future::Future;
use std::time::Duration;

use anyhow::Result;
use rustls::{AlertDescription, HandshakeKind, ProtocolVersion};
use tokio::net::TcpListener;
use tokio::time::timeout;

use super::*;
use crate::lan::keystore::memory::MemoryKeyStore;

pub(in crate::lan) fn identity() -> Result<DeviceIdentity> {
    DeviceIdentity::load_or_create(&MemoryKeyStore::default())
}

pub(in crate::lan) fn trust(peer: &DeviceIdentity) -> TrustedSpkis {
    Arc::new(RwLock::new(HashSet::from([*peer.spki()])))
}

/// Runs a client and server on ephemeral loopback sockets, bounding failed handshakes as well.
pub(in crate::lan) async fn loopback<C, S, CF, SF>(
    connect: impl FnOnce(TcpStream) -> CF,
    accept: impl FnOnce(TcpStream) -> SF,
) -> Result<(io::Result<C>, io::Result<S>)>
where
    CF: Future<Output = io::Result<C>>,
    SF: Future<Output = io::Result<S>>,
{
    let listener = TcpListener::bind("127.0.0.1:0").await?;
    let addr = listener.local_addr()?;
    let client = async { connect(TcpStream::connect(addr).await?).await };
    let server = async { accept(listener.accept().await?.0).await };
    Ok(timeout(Duration::from_secs(5), async {
        tokio::join!(client, server)
    })
    .await?)
}

pub(in crate::lan) fn expect_tls_error<T>(result: io::Result<T>, expected: Error) {
    let Err(error) = result else {
        panic!("TLS unexpectedly connected");
    };
    assert_eq!(
        error.get_ref().and_then(|err| err.downcast_ref::<Error>()),
        Some(&expected),
        "{error}"
    );
}

#[tokio::test]
async fn delivery_authenticates_mutual_raw_public_keys() -> Result<()> {
    let a = identity()?;
    let b = identity()?;
    let a_tls = DeliveryTls::new(&a, trust(&b))?;
    let b_tls = DeliveryTls::new(&b, trust(&a))?;

    for (client, server, client_tls, server_tls) in
        [(&a, &b, &a_tls, &b_tls), (&b, &a, &b_tls, &a_tls)]
    {
        let (client_stream, server_stream) = loopback(
            |io| client_tls.connect(io, server.spki()),
            |io| server_tls.accept(io),
        )
        .await?;
        let client_stream = client_stream?;
        let server_stream = server_stream?;

        for (stream, peer) in [(&client_stream, server), (&server_stream, client)] {
            let state = stream.get_ref().1;
            assert_eq!(peer_spki(state)?, *peer.spki());
            assert_eq!(state.alpn_protocol(), Some(DELIVERY_ALPN));
            assert_eq!(state.protocol_version(), Some(ProtocolVersion::TLSv1_3));
            assert_eq!(state.handshake_kind(), Some(HandshakeKind::Full));
        }
    }
    Ok(())
}

#[tokio::test]
async fn unknown_spki_is_refused_by_each_delivery_role() -> Result<()> {
    let a = identity()?;
    let b = identity()?;
    let stranger = identity()?;
    let b_tls = DeliveryTls::new(&b, trust(&a))?;
    let stranger_tls = DeliveryTls::new(&stranger, trust(&b))?;
    let unknown = Error::InvalidCertificate(CertificateError::UnknownIssuer);

    let (_, server) = loopback(
        |io| stranger_tls.connect(io, b.spki()),
        |io| b_tls.accept(io),
    )
    .await?;
    expect_tls_error(server, unknown.clone());

    let (client, _) = loopback(
        |io| b_tls.connect(io, stranger.spki()),
        |io| stranger_tls.accept(io),
    )
    .await?;
    expect_tls_error(client, unknown);
    Ok(())
}

#[tokio::test]
async fn delivery_rejects_a_different_trusted_recipient() -> Result<()> {
    let a = identity()?;
    let b = identity()?;
    let c = identity()?;
    let a_trust = trust(&b);
    a_trust.write().expect("test trust lock").insert(*c.spki());
    let a_tls = DeliveryTls::new(&a, a_trust)?;
    let c_tls = DeliveryTls::new(&c, trust(&a))?;

    let (client, server) =
        loopback(|io| a_tls.connect(io, b.spki()), |io| c_tls.accept(io)).await?;
    expect_tls_error(
        client,
        Error::InvalidCertificate(CertificateError::UnknownIssuer),
    );
    expect_tls_error(server, Error::AlertReceived(AlertDescription::UnknownCA));
    Ok(())
}

#[tokio::test]
async fn revoked_peer_is_refused_on_the_next_connection() -> Result<()> {
    let a = identity()?;
    let b = identity()?;
    let a_trust = trust(&b);
    let b_trust = trust(&a);
    let a_tls = DeliveryTls::new(&a, a_trust.clone())?;
    let b_tls = DeliveryTls::new(&b, b_trust.clone())?;

    let (client, server) =
        loopback(|io| a_tls.connect(io, b.spki()), |io| b_tls.accept(io)).await?;
    client?;
    server?;

    assert!(a_trust.write().expect("test trust lock").remove(b.spki()));
    let (client, _) = loopback(|io| a_tls.connect(io, b.spki()), |io| b_tls.accept(io)).await?;
    expect_tls_error(
        client,
        Error::InvalidCertificate(CertificateError::UnknownIssuer),
    );

    assert!(b_trust.write().expect("test trust lock").remove(a.spki()));
    a_trust.write().expect("test trust lock").insert(*b.spki());
    let (_, server) = loopback(|io| a_tls.connect(io, b.spki()), |io| b_tls.accept(io)).await?;
    expect_tls_error(
        server,
        Error::InvalidCertificate(CertificateError::UnknownIssuer),
    );
    Ok(())
}

/// Builds a test connector with a different application protocol and the same mutual trust.
pub(in crate::lan) fn connector_with_alpn(tls: &DeliveryTls, alpn: &[u8]) -> TlsConnector {
    let mut config = tls.tls.client.config().as_ref().clone();
    config.alpn_protocols = vec![alpn.to_vec()];
    TlsConnector::from(Arc::new(config))
}

/// Builds a test acceptor with a different application protocol and the same mutual trust.
pub(in crate::lan) fn acceptor_with_alpn(tls: &DeliveryTls, alpn: &[u8]) -> TlsAcceptor {
    let mut config = tls.tls.server.config().as_ref().clone();
    config.alpn_protocols = vec![alpn.to_vec()];
    TlsAcceptor::from(Arc::new(config))
}

#[tokio::test]
async fn wrong_or_missing_alpn_is_refused() -> Result<()> {
    let a = identity()?;
    let b = identity()?;
    let a_tls = DeliveryTls::new(&a, trust(&b))?;
    let b_tls = DeliveryTls::new(&b, trust(&a))?;
    let other_protocol = connector_with_alpn(&a_tls, b"wrong/1");

    let (client, server) = loopback(
        |io| other_protocol.connect(ServerName::from(std::net::Ipv4Addr::LOCALHOST), io),
        |io| b_tls.accept(io),
    )
    .await?;
    expect_tls_error(
        client,
        Error::AlertReceived(AlertDescription::NoApplicationProtocol),
    );
    expect_tls_error(server, Error::NoApplicationProtocol);

    let mut no_alpn_client = a_tls.tls.client.config().as_ref().clone();
    no_alpn_client.alpn_protocols.clear();
    let no_alpn_client = TlsConnector::from(Arc::new(no_alpn_client));
    let (_, server) = loopback(
        |io| no_alpn_client.connect(ServerName::from(std::net::Ipv4Addr::LOCALHOST), io),
        |io| b_tls.accept(io),
    )
    .await?;
    expect_tls_error(server, Error::NoApplicationProtocol);

    let mut no_alpn_server = b_tls.tls.server.config().as_ref().clone();
    no_alpn_server.alpn_protocols.clear();
    let no_alpn_server = TlsAcceptor::from(Arc::new(no_alpn_server));
    let (client, _) = loopback(
        |io| a_tls.connect(io, b.spki()),
        |io| no_alpn_server.accept(io),
    )
    .await?;
    expect_tls_error(client, Error::NoApplicationProtocol);
    Ok(())
}

#[tokio::test]
async fn tls_12_is_refused_in_both_roles() -> Result<()> {
    // The existing HTTP stack enables rustls's TLS 1.2 feature for this negative test.
    let a = identity()?;
    let b = identity()?;
    let a_tls = DeliveryTls::new(&a, trust(&b))?;
    let b_tls = DeliveryTls::new(&b, trust(&a))?;
    let provider = Arc::new(default_provider());

    let tls12_client = ClientConfig::builder_with_provider(provider.clone())
        .with_protocol_versions(&[&rustls::version::TLS12])?
        .with_root_certificates(rustls::RootCertStore::empty())
        .with_no_client_auth();
    let tls12_client = TlsConnector::from(Arc::new(tls12_client));
    let (client, _) = loopback(
        |io| tls12_client.connect(ServerName::from(std::net::Ipv4Addr::LOCALHOST), io),
        |io| b_tls.accept(io),
    )
    .await?;
    expect_tls_error(
        client,
        Error::AlertReceived(AlertDescription::ProtocolVersion),
    );

    let b_key = PrivatePkcs8KeyDer::from(b.pkcs8());
    let tls12_server = ServerConfig::builder_with_provider(provider)
        .with_protocol_versions(&[&rustls::version::TLS12])?
        .with_no_client_auth()
        .with_cert_resolver(Arc::new(AlwaysResolvesServerRawPublicKeys::new(Arc::new(
            CertifiedKey::new(
                vec![CertificateDer::from(b.spki().as_bytes().to_vec())],
                any_eddsa_type(&b_key)?,
            ),
        ))));
    let tls12_server = TlsAcceptor::from(Arc::new(tls12_server));
    let (client, _) = loopback(
        |io| a_tls.connect(io, b.spki()),
        |io| tls12_server.accept(io),
    )
    .await?;
    expect_tls_error(
        client,
        Error::AlertReceived(AlertDescription::ProtocolVersion),
    );
    Ok(())
}

#[tokio::test]
async fn claiming_a_trusted_key_without_its_signer_is_refused() -> Result<()> {
    let a = identity()?;
    let b = identity()?;
    let other = identity()?;
    let a_tls = DeliveryTls::new(&a, trust(&b))?;
    let b_tls = DeliveryTls::new(&b, trust(&a))?;
    let other_signer = any_eddsa_type(&PrivatePkcs8KeyDer::from(other.pkcs8()))?;

    let mut wrong_server = b_tls.tls.server.config().as_ref().clone();
    wrong_server.cert_resolver = Arc::new(AlwaysResolvesServerRawPublicKeys::new(Arc::new(
        CertifiedKey::new(
            vec![CertificateDer::from(b.spki().as_bytes().to_vec())],
            other_signer.clone(),
        ),
    )));
    let wrong_server = TlsAcceptor::from(Arc::new(wrong_server));
    let (client, _) = loopback(
        |io| a_tls.connect(io, b.spki()),
        |io| wrong_server.accept(io),
    )
    .await?;
    expect_tls_error(
        client,
        Error::InvalidCertificate(CertificateError::BadSignature),
    );

    let mut wrong_client = a_tls.tls.client.config().as_ref().clone();
    wrong_client.client_auth_cert_resolver = Arc::new(AlwaysResolvesClientRawPublicKeys::new(
        Arc::new(CertifiedKey::new(
            vec![CertificateDer::from(a.spki().as_bytes().to_vec())],
            other_signer,
        )),
    ));
    let wrong_client = TlsConnector::from(Arc::new(wrong_client));
    let (_, server) = loopback(
        |io| wrong_client.connect(ServerName::from(std::net::Ipv4Addr::LOCALHOST), io),
        |io| b_tls.accept(io),
    )
    .await?;
    expect_tls_error(
        server,
        Error::InvalidCertificate(CertificateError::BadSignature),
    );
    Ok(())
}

#[tokio::test]
async fn identification_ignores_unknown_keys_and_records_a_proved_one_sided_peer() -> Result<()> {
    let a = identity()?;
    let b = identity()?;
    let stranger = identity()?;
    let a_tls = DeliveryTls::new(&a, trust(&b))?;
    let b_tls = DeliveryTls::new(&b, trust(&stranger))?;
    let stranger_tls = DeliveryTls::new(&stranger, trust(&a))?;

    let (result, server) = loopback(
        |io| async { Ok(a_tls.identify(io, None).await) },
        |io| b_tls.accept(io),
    )
    .await?;
    assert_eq!(result?, Some(Recognition::OneSided(b.device_id().clone())));
    expect_tls_error(
        server,
        Error::InvalidCertificate(CertificateError::UnknownIssuer),
    );

    let (result, server) = loopback(
        |io| async { Ok(a_tls.identify(io, None).await) },
        |io| stranger_tls.accept(io),
    )
    .await?;
    assert!(result?.is_none());
    expect_tls_error(server, Error::AlertReceived(AlertDescription::UnknownCA));
    Ok(())
}
