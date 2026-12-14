use std::io;

use rustls::Error;
use tokio::net::TcpStream;
use tokio_rustls::{StartHandshake, TlsStream};
use zeroize::Zeroizing;

use crate::lan::identity::{DeviceIdentity, Spki};
use crate::lan::tls::{peer_spki, PeerPolicy, RpkTls};

use super::PairingPolicy;

const EXPORTER_LABEL: &[u8] = b"EXPORTER-plico-pair-v1";

pub(super) struct PairingTls(RpkTls);

pub(super) struct PairingConnection {
    pub(super) stream: TlsStream<TcpStream>,
    pub(super) peer_spki: Spki,
    pub(super) exporter: Zeroizing<[u8; 32]>,
}

impl PairingTls {
    /// Builds the pairing window's TLS configs for keys whose trust is pending user confirmation.
    pub(super) fn new(identity: &DeviceIdentity) -> Result<Self, Error> {
        RpkTls::new(identity, PeerPolicy::Pairing(PairingPolicy(()))).map(Self)
    }

    /// Connects as initiator and returns the TLS inputs for numeric comparison.
    pub(super) async fn connect(&self, io: TcpStream) -> io::Result<PairingConnection> {
        PairingConnection::from_stream(self.0.connect(io).await?)
    }

    /// Completes the listener's pairing ClientHello as responder.
    pub(super) async fn accept_started(
        &self,
        start: StartHandshake<TcpStream>,
    ) -> io::Result<PairingConnection> {
        PairingConnection::from_stream(self.0.accept_started(start).await?)
    }

    #[cfg(test)]
    /// Accepts as responder and returns the TLS inputs for numeric comparison.
    pub(super) async fn accept(&self, io: TcpStream) -> io::Result<PairingConnection> {
        PairingConnection::from_stream(self.0.accept(io).await?)
    }
}

impl PairingConnection {
    /// Captures the handshake-authenticated peer key and the exporter for this session.
    fn from_stream(stream: TlsStream<TcpStream>) -> io::Result<Self> {
        let peer_spki = peer_spki(stream.get_ref().1)?;
        let mut exporter = Zeroizing::new([0; 32]);

        match &stream {
            TlsStream::Client(client) => {
                client
                    .get_ref()
                    .1
                    .export_keying_material(&mut *exporter, EXPORTER_LABEL, None)
            }
            TlsStream::Server(server) => {
                server
                    .get_ref()
                    .1
                    .export_keying_material(&mut *exporter, EXPORTER_LABEL, None)
            }
        }
        .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))?;

        Ok(Self {
            stream,
            peer_spki,
            exporter,
        })
    }
}

#[cfg(test)]
mod tests;
