use std::collections::HashSet;
use std::fmt;
use std::io;
use std::sync::{Arc, RwLock};

use rustls::client::danger::{HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier};
use rustls::client::{AlwaysResolvesClientRawPublicKeys, Resumption};
use rustls::crypto::ring::{default_provider, sign::any_eddsa_type};
use rustls::crypto::{verify_tls13_signature_with_raw_key, WebPkiSupportedAlgorithms};
use rustls::pki_types::{CertificateDer, PrivatePkcs8KeyDer, ServerName, UnixTime};
use rustls::server::danger::{ClientCertVerified, ClientCertVerifier};
use rustls::server::{AlwaysResolvesServerRawPublicKeys, NoServerSessionStorage};
use rustls::sign::CertifiedKey;
use rustls::{
    version::TLS13, CertificateError, ClientConfig, CommonState, DigitallySignedStruct,
    DistinguishedName, Error, PeerMisbehaved, ServerConfig, SignatureScheme,
};
use tokio::net::TcpStream;
use tokio_rustls::{StartHandshake, TlsAcceptor, TlsConnector, TlsStream};

use super::identity::{DeviceIdentity, Spki};
use super::pairing::PairingPolicy;

// ALPN is the sole wire version for delivery and pairing. A new version gets a
// new ALPN identifier, offered alongside the old one by clients supporting both.
pub(super) const DELIVERY_ALPN: &[u8] = b"plico-lan/1";
pub(super) const PAIRING_ALPN: &[u8] = b"plico-pair/1";

/// An in-memory set of trusted DER SPKIs, consulted during every delivery handshake.
pub(super) type TrustedSpkis = Arc<RwLock<HashSet<Spki>>>;

pub(super) struct DeliveryTls(RpkTls);

impl DeliveryTls {
    /// Pins both TLS roles to the live trusted set. A poisoned set fails closed.
    pub(super) fn new(identity: &DeviceIdentity, trusted: TrustedSpkis) -> Result<Self, Error> {
        RpkTls::new(identity, PeerPolicy::Trusted(trusted)).map(Self)
    }

    /// Authenticates the peer and binds the connection to the selected recipient's key.
    pub(super) async fn connect(
        &self,
        io: TcpStream,
        recipient_spki: &Spki,
    ) -> io::Result<TlsStream<TcpStream>> {
        let stream = self.0.connect(io).await?;
        if peer_spki(stream.get_ref().1)? != *recipient_spki {
            return Err(invalid_data(Error::InvalidCertificate(
                CertificateError::UnknownIssuer,
            )));
        }
        Ok(stream)
    }

    /// Finishes a delivery handshake after selecting its ALPN from the ClientHello.
    pub(super) async fn accept_started(
        &self,
        start: StartHandshake<TcpStream>,
    ) -> io::Result<TlsStream<TcpStream>> {
        let stream = TlsStream::from(start.into_stream(self.0.server_config()).await?);
        self.0.check_alpn(stream.get_ref().1)?;
        Ok(stream)
    }

    /// Accepts a delivery connection from a peer in the trusted set.
    #[cfg(test)]
    pub(super) async fn accept(&self, io: TcpStream) -> io::Result<TlsStream<TcpStream>> {
        self.0.accept(io).await
    }
}

pub(super) struct RpkTls {
    client: TlsConnector,
    server: TlsAcceptor,
    alpn: &'static [u8],
}

impl RpkTls {
    /// Builds both TLS roles with the supplied SPKI policy and mandatory proof of possession.
    pub(super) fn new(identity: &DeviceIdentity, policy: PeerPolicy) -> Result<Self, Error> {
        let alpn = match &policy {
            PeerPolicy::Trusted(_) => DELIVERY_ALPN,
            PeerPolicy::Pairing(_) => PAIRING_ALPN,
        };
        let provider = Arc::new(default_provider());
        let verifier = Arc::new(RpkVerifier {
            policy,
            algorithms: provider.signature_verification_algorithms,
        });
        let signing_key = any_eddsa_type(&PrivatePkcs8KeyDer::from(identity.pkcs8()))?;
        let key = Arc::new(CertifiedKey::new(
            vec![CertificateDer::from(identity.spki().as_bytes().to_vec())],
            signing_key,
        ));

        let mut client = ClientConfig::builder_with_provider(provider.clone())
            .with_protocol_versions(&[&TLS13])?
            .dangerous()
            .with_custom_certificate_verifier(verifier.clone())
            .with_client_cert_resolver(Arc::new(AlwaysResolvesClientRawPublicKeys::new(
                key.clone(),
            )));
        client.alpn_protocols = vec![alpn.to_vec()];
        client.enable_sni = false;
        client.enable_early_data = false;
        client.resumption = Resumption::disabled();

        let mut server = ServerConfig::builder_with_provider(provider)
            .with_protocol_versions(&[&TLS13])?
            .with_client_cert_verifier(verifier)
            .with_cert_resolver(Arc::new(AlwaysResolvesServerRawPublicKeys::new(key)));
        server.alpn_protocols = vec![alpn.to_vec()];
        server.max_early_data_size = 0;
        server.session_storage = Arc::new(NoServerSessionStorage {});
        server.send_tls13_tickets = 0;

        Ok(Self {
            client: TlsConnector::from(Arc::new(client)),
            server: TlsAcceptor::from(Arc::new(server)),
            alpn,
        })
    }

    /// Completes the client handshake and rejects a missing or unexpected ALPN.
    pub(super) async fn connect(&self, io: TcpStream) -> io::Result<TlsStream<TcpStream>> {
        let name = ServerName::from(io.peer_addr()?.ip());
        let stream = TlsStream::from(self.client.connect(name, io).await?);
        self.check_alpn(stream.get_ref().1)?;
        Ok(stream)
    }

    fn server_config(&self) -> Arc<ServerConfig> {
        self.server.config().clone()
    }

    /// Completes the server handshake and rejects a missing or unexpected ALPN.
    pub(super) async fn accept(&self, io: TcpStream) -> io::Result<TlsStream<TcpStream>> {
        let stream = TlsStream::from(self.server.accept(io).await?);
        self.check_alpn(stream.get_ref().1)?;
        Ok(stream)
    }

    fn check_alpn(&self, state: &CommonState) -> io::Result<()> {
        if state.alpn_protocol() != Some(self.alpn) {
            return Err(invalid_data(Error::NoApplicationProtocol));
        }
        Ok(())
    }
}

/// Extracts the single authenticated raw key after a successful handshake.
pub(super) fn peer_spki(state: &CommonState) -> io::Result<Spki> {
    match state.peer_certificates() {
        Some([spki]) => Spki::parse(spki.as_ref())
            .map_err(|_| invalid_data(Error::InvalidCertificate(CertificateError::BadEncoding))),
        _ => Err(invalid_data(Error::NoCertificatesPresented)),
    }
}

fn invalid_data(error: Error) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, error)
}

pub(super) enum PeerPolicy {
    Trusted(TrustedSpkis),
    Pairing(PairingPolicy),
}

struct RpkVerifier {
    policy: PeerPolicy,
    algorithms: WebPkiSupportedAlgorithms,
}

impl fmt::Debug for RpkVerifier {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("RpkVerifier").finish_non_exhaustive()
    }
}

impl RpkVerifier {
    /// Checks the peer key policy. The CertificateVerify hook validates possession separately.
    fn verify_spki(
        &self,
        spki: &CertificateDer<'_>,
        intermediates: &[CertificateDer<'_>],
    ) -> Result<(), Error> {
        if !intermediates.is_empty() {
            return Err(Error::InvalidCertificate(CertificateError::BadEncoding));
        }
        let authorized = match &self.policy {
            PeerPolicy::Trusted(trusted) => Spki::parse(spki.as_ref())
                .is_ok_and(|spki| trusted.read().is_ok_and(|peers| peers.contains(&spki))),
            PeerPolicy::Pairing(_) => true,
        };
        if !authorized {
            return Err(Error::InvalidCertificate(CertificateError::UnknownIssuer));
        }
        Ok(())
    }
}

impl ServerCertVerifier for RpkVerifier {
    fn requires_raw_public_keys(&self) -> bool {
        true
    }

    fn verify_server_cert(
        &self,
        spki: &CertificateDer<'_>,
        intermediates: &[CertificateDer<'_>],
        _server_name: &ServerName<'_>,
        _ocsp: &[u8],
        _now: UnixTime,
    ) -> Result<ServerCertVerified, Error> {
        self.verify_spki(spki, intermediates)?;
        Ok(ServerCertVerified::assertion())
    }

    fn verify_tls12_signature(
        &self,
        _message: &[u8],
        _spki: &CertificateDer<'_>,
        _signature: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, Error> {
        Err(PeerMisbehaved::SignedHandshakeWithUnadvertisedSigScheme.into())
    }

    fn verify_tls13_signature(
        &self,
        message: &[u8],
        spki: &CertificateDer<'_>,
        signature: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, Error> {
        if signature.scheme != SignatureScheme::ED25519 {
            return Err(PeerMisbehaved::SignedHandshakeWithUnadvertisedSigScheme.into());
        }
        verify_tls13_signature_with_raw_key(
            message,
            &spki.as_ref().into(),
            signature,
            &self.algorithms,
        )
    }

    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        vec![SignatureScheme::ED25519]
    }
}

impl ClientCertVerifier for RpkVerifier {
    fn requires_raw_public_keys(&self) -> bool {
        true
    }

    fn root_hint_subjects(&self) -> &[DistinguishedName] {
        &[]
    }

    fn verify_client_cert(
        &self,
        spki: &CertificateDer<'_>,
        intermediates: &[CertificateDer<'_>],
        _now: UnixTime,
    ) -> Result<ClientCertVerified, Error> {
        self.verify_spki(spki, intermediates)?;
        Ok(ClientCertVerified::assertion())
    }

    fn verify_tls12_signature(
        &self,
        message: &[u8],
        spki: &CertificateDer<'_>,
        signature: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, Error> {
        ServerCertVerifier::verify_tls12_signature(self, message, spki, signature)
    }

    fn verify_tls13_signature(
        &self,
        message: &[u8],
        spki: &CertificateDer<'_>,
        signature: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, Error> {
        ServerCertVerifier::verify_tls13_signature(self, message, spki, signature)
    }

    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        ServerCertVerifier::supported_verify_schemes(self)
    }
}

#[cfg(test)]
pub(super) mod tests;
