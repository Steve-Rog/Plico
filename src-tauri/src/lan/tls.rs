use std::collections::HashSet;
use std::fmt;
use std::io;
use std::sync::{Arc, OnceLock, RwLock};

use rustls::client::danger::{HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier};
use rustls::client::{AlwaysResolvesClientRawPublicKeys, Resumption};
use rustls::crypto::ring::{default_provider, sign::any_eddsa_type};
use rustls::crypto::{verify_tls13_signature_with_raw_key, WebPkiSupportedAlgorithms};
use rustls::pki_types::{CertificateDer, PrivatePkcs8KeyDer, ServerName, UnixTime};
use rustls::server::danger::{ClientCertVerified, ClientCertVerifier};
use rustls::server::{AlwaysResolvesServerRawPublicKeys, NoServerSessionStorage};
use rustls::sign::CertifiedKey;
use rustls::{
    version::TLS13, AlertDescription, CertificateError, ClientConfig, CommonState,
    DigitallySignedStruct, DistinguishedName, Error, PeerMisbehaved, ServerConfig, SignatureScheme,
};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;
use tokio_rustls::{StartHandshake, TlsAcceptor, TlsConnector, TlsStream};

use super::identity::{DeviceId, DeviceIdentity, Spki};
use super::pairing::PairingPolicy;
use crate::core::sync::RwLockExt;

// ALPN is the sole wire version for delivery and pairing. A new version gets a
// new ALPN identifier, offered alongside the old one by clients supporting both.
pub(super) const DELIVERY_ALPN: &[u8] = b"plico-lan/1";
pub(super) const PAIRING_ALPN: &[u8] = b"plico-pair/1";

/// An in-memory set of trusted DER SPKIs, consulted during every delivery handshake.
pub(super) type TrustedSpkis = Arc<RwLock<HashSet<Spki>>>;

pub(super) struct DeliveryTls {
    tls: RpkTls,
    trusted: TrustedSpkis,
    algorithms: WebPkiSupportedAlgorithms,
}

/// Endpoint identification confirmed by the server's signed TLS handshake.
/// OneSided distinguishes a known device that rejected our client key.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Recognition {
    Mutual(DeviceId),
    OneSided(DeviceId),
}

impl DeliveryTls {
    /// Pins both TLS roles to the live trusted set.
    pub(super) fn new(identity: &DeviceIdentity, trusted: TrustedSpkis) -> Result<Self, Error> {
        RpkTls::new(identity, PeerPolicy::Trusted(trusted.clone())).map(|tls| Self {
            algorithms: tls
                .client
                .config()
                .crypto_provider()
                .signature_verification_algorithms,
            tls,
            trusted,
        })
    }

    /// Authenticates the peer and binds the connection to the selected recipient's key.
    pub(super) async fn connect(
        &self,
        io: TcpStream,
        recipient_spki: &Spki,
    ) -> io::Result<TlsStream<TcpStream>> {
        self.connect_pinned(io, Some(*recipient_spki), None).await
    }

    /// Sends only close_notify and waits for the peer's authenticated close or certificate alert.
    pub(super) async fn identify(
        &self,
        io: TcpStream,
        expected: Option<Spki>,
    ) -> Option<Recognition> {
        if self.trusted.read_or_recover().is_empty() {
            return None;
        }
        let proved = Arc::new(OnceLock::new());
        let result = async {
            let mut stream = self
                .connect_pinned(io, expected, Some(proved.clone()))
                .await?;
            // Unverified on Windows: a reset can race the certificate alert.
            stream.shutdown().await?;
            stream.read(&mut [0]).await
        }
        .await;
        if let Err(error) = &result {
            log::debug!("LAN identification TLS ended: {:?}", error.kind());
        }
        let key = proved.get()?;
        let device = DeviceId::from_spki(key);
        match result {
            Ok(0) => Some(Recognition::Mutual(device)),
            Err(error) if rejected_client_key(&error) => Some(Recognition::OneSided(device)),
            _ => None,
        }
    }

    /// Checks the live trust set and, for delivery, the selected key before client authentication.
    async fn connect_pinned(
        &self,
        io: TcpStream,
        expected: Option<Spki>,
        proved: Option<Arc<OnceLock<Spki>>>,
    ) -> io::Result<TlsStream<TcpStream>> {
        let mut config = self.tls.client.config().as_ref().clone();
        config
            .dangerous()
            .set_certificate_verifier(Arc::new(RpkVerifier {
                policy: PeerPolicy::Trusted(self.trusted.clone()),
                algorithms: self.algorithms,
                expected,
                proved,
            }));
        let name = ServerName::from(io.peer_addr()?.ip());
        let client = TlsConnector::from(Arc::new(config));
        let stream = TlsStream::from(client.connect(name, io).await?);
        self.tls.check_alpn(stream.get_ref().1)?;
        Ok(stream)
    }

    /// Finishes a delivery handshake after selecting its ALPN from the ClientHello.
    pub(super) async fn accept_started(
        &self,
        start: StartHandshake<TcpStream>,
    ) -> io::Result<TlsStream<TcpStream>> {
        self.tls.accept_started(start).await
    }

    /// Accepts a delivery connection from a peer in the trusted set.
    #[cfg(test)]
    pub(super) async fn accept(&self, io: TcpStream) -> io::Result<TlsStream<TcpStream>> {
        self.tls.accept(io).await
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
            expected: None,
            proved: None,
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

    /// Completes a handshake already classified by the listener.
    pub(super) async fn accept_started(
        &self,
        start: StartHandshake<TcpStream>,
    ) -> io::Result<TlsStream<TcpStream>> {
        let stream = TlsStream::from(start.into_stream(self.server.config().clone()).await?);
        self.check_alpn(stream.get_ref().1)?;
        Ok(stream)
    }

    /// Completes the server handshake and rejects a missing or unexpected ALPN.
    #[cfg(test)]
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

/// Recognizes the TLS alert emitted when the peer rejects our client key.
fn rejected_client_key(error: &io::Error) -> bool {
    matches!(
        error
            .get_ref()
            .and_then(|error| error.downcast_ref::<Error>()),
        Some(Error::AlertReceived(
            AlertDescription::UnknownCA
                | AlertDescription::BadCertificate
                | AlertDescription::CertificateUnknown
                | AlertDescription::AccessDenied
        ))
    )
}

struct RpkVerifier {
    policy: PeerPolicy,
    algorithms: WebPkiSupportedAlgorithms,
    expected: Option<Spki>,
    proved: Option<Arc<OnceLock<Spki>>>,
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
            PeerPolicy::Trusted(trusted) => Spki::parse(spki.as_ref()).is_ok_and(|spki| {
                self.expected.is_none_or(|expected| spki == expected)
                    && trusted.read_or_recover().contains(&spki)
            }),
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
        let verified = verify_tls13_signature_with_raw_key(
            message,
            &spki.as_ref().into(),
            signature,
            &self.algorithms,
        )?;
        if let Some(proved) = &self.proved {
            // A certificate field alone is untrusted. Record only after proof of possession.
            let key = Spki::parse(spki.as_ref())
                .map_err(|_| Error::InvalidCertificate(CertificateError::BadEncoding))?;
            let _ = proved.set(key);
        }
        Ok(verified)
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
