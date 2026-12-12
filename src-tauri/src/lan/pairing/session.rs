use std::fmt;
use std::future::Future;
use std::io;

use ring::rand::{SecureRandom, SystemRandom};
use tokio::io::{AsyncRead, AsyncWrite};
use tokio_rustls::TlsStream;

use crate::lan::hex_bytes::HexBytes;
use crate::lan::identity::Spki;
use crate::lan::wire::{self, DeviceName, Message};
use crate::lan::PeerRecord;

use super::tls::PairingConnection;
use super::transcript::{self, Participant};

/// The six-digit code and peer name shown together for the current pairing attempt.
pub(in crate::lan) struct Comparison {
    pub(in crate::lan) code: String,
    pub(in crate::lan) peer_name: DeviceName,
}

/// The local user's answer after comparing the codes on both devices.
pub(in crate::lan) enum UserDecision {
    Confirmed,
    Rejected,
}

/// The result of attempting to pair through a local pairing window.
pub(in crate::lan) enum Outcome {
    /// Both sides confirmed. The window saves the record before reporting success.
    Paired(PeerRecord),
    /// The local user reported different codes or the peer's reveal failed verification.
    Mismatch,
    /// The local user cancelled the attempt or the peer explicitly rejected it.
    Rejected,
    /// The peer sent invalid or out-of-order protocol data.
    ProtocolError,
    /// The pairing window was already closed when the attempt was submitted.
    Closed,
    /// The transport or session failed before the confirmation exchange completed.
    Interrupted,
    /// A handshake, frame read or the pairing window reached its deadline.
    TimedOut,
}

impl fmt::Display for Outcome {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Paired(_) => "paired",
            Self::Mismatch => "mismatch",
            Self::Rejected => "rejected",
            Self::ProtocolError => "protocol_error",
            Self::Closed => "closed",
            Self::Interrupted => "interrupted",
            Self::TimedOut => "timed_out",
        })
    }
}

impl Outcome {
    /// Converts failures on the socket into redacted outcomes.
    pub(super) fn from_io(error: io::Error) -> Self {
        match error.kind() {
            io::ErrorKind::TimedOut => Self::TimedOut,
            io::ErrorKind::InvalidData => Self::ProtocolError,
            _ => Self::Interrupted,
        }
    }
}

/// Advances through commit, nonce and reveal in TLS role order, then asks for local confirmation.
/// Borrows the window's spent counter so the charge survives cancellation of this future.
pub(super) async fn run<F>(
    connection: PairingConnection,
    local_spki: &Spki,
    local_name: &DeviceName,
    spent: &mut u8,
    decide: impl FnOnce(Comparison) -> F,
) -> io::Result<Outcome>
where
    F: Future<Output = Option<UserDecision>>,
{
    let PairingConnection {
        mut stream,
        peer_spki,
        exporter,
    } = connection;
    if peer_spki == *local_spki {
        return Err(unexpected_frame());
    }

    let mut nonce = HexBytes([0; 32]);
    SystemRandom::new()
        .fill(&mut nonce.0)
        .map_err(|_| io::Error::other("LAN nonce generation failed"))?;

    let is_initiator = matches!(stream, TlsStream::Client(_));
    let (peer_name, peer_nonce) = if is_initiator {
        exchange_as_initiator(&mut stream, local_spki.as_bytes(), local_name, nonce, spent).await?
    } else {
        let Some(peer) =
            exchange_as_responder(&mut stream, peer_spki.as_bytes(), local_name, nonce, spent)
                .await?
        else {
            return Ok(Outcome::Mismatch);
        };
        peer
    };

    let local = Participant {
        spki: local_spki.as_bytes(),
        name: local_name.as_str(),
        nonce,
    };
    let peer = Participant {
        spki: peer_spki.as_bytes(),
        name: peer_name.as_str(),
        nonce: peer_nonce,
    };
    let (initiator, responder) = if is_initiator {
        (local, peer)
    } else {
        (peer, local)
    };
    let code = transcript::sas(&exporter, initiator, responder);
    let comparison = Comparison {
        code,
        peer_name: peer_name.clone(),
    };

    let (reader, writer) = tokio::io::split(stream);
    match confirm(reader, writer, decide(comparison)).await? {
        Confirmation::Both => Ok(Outcome::Paired(PeerRecord::paired(peer_spki, peer_name))),
        Confirmation::Mismatch => Ok(Outcome::Mismatch),
        Confirmation::Rejected => Ok(Outcome::Rejected),
    }
}

/// Commits before receiving the responder's nonce, then reveals the initiator's nonce.
async fn exchange_as_initiator(
    stream: &mut (impl AsyncRead + AsyncWrite + Unpin),
    local_spki: &[u8],
    local_name: &DeviceName,
    nonce: HexBytes<32>,
    spent: &mut u8,
) -> io::Result<(DeviceName, HexBytes<32>)> {
    let commitment = transcript::commit(local_spki, local_name.as_str(), nonce);
    wire::write(stream, Message::Commit { commitment }).await?;
    let Message::Nonce { nonce_b, name } = wire::read(stream).await? else {
        return Err(unexpected_frame());
    };

    // A failed or cancelled write may already have exposed the nonce to the peer.
    *spent += 1;
    wire::write(
        stream,
        Message::Reveal {
            nonce_a: nonce,
            name: local_name.clone(),
        },
    )
    .await?;
    Ok((name, nonce_b))
}

/// Releases the responder's nonce after the commitment and returns None for a mismatched reveal.
async fn exchange_as_responder(
    stream: &mut (impl AsyncRead + AsyncWrite + Unpin),
    peer_spki: &[u8],
    local_name: &DeviceName,
    nonce: HexBytes<32>,
    spent: &mut u8,
) -> io::Result<Option<(DeviceName, HexBytes<32>)>> {
    let Message::Commit { commitment } = wire::read(stream).await? else {
        return Err(unexpected_frame());
    };

    // A failed or cancelled write may already have exposed the nonce to the peer.
    *spent += 1;
    wire::write(
        stream,
        Message::Nonce {
            nonce_b: nonce,
            name: local_name.clone(),
        },
    )
    .await?;
    let Message::Reveal { nonce_a, name } = wire::read(stream).await? else {
        return Err(unexpected_frame());
    };

    if !transcript::verifies(commitment, peer_spki, name.as_str(), nonce_a) {
        let _ = wire::write(stream, Message::Reject {}).await;
        return Ok(None);
    }
    Ok(Some((name, nonce_a)))
}

enum Confirmation {
    Both,
    Mismatch,
    Rejected,
}

/// Validates the peer's decision independently of the local decision.
fn peer_confirmed(message: Message) -> io::Result<bool> {
    match message {
        Message::Confirm {} => Ok(true),
        Message::Reject {} => Ok(false),
        _ => Err(unexpected_frame()),
    }
}

/// Accepts the user decision and peer confirmation in either order. Keeps the same read future
/// across the local decision, so a partially read frame keeps its framing and deadline.
async fn confirm(
    mut reader: impl AsyncRead + Unpin,
    mut writer: impl AsyncWrite + Unpin,
    decision: impl Future<Output = Option<UserDecision>>,
) -> io::Result<Confirmation> {
    let mut decision = std::pin::pin!(decision);
    let mut incoming = std::pin::pin!(wire::read_when_ready(&mut reader));
    let (decision, already_confirmed) = tokio::select! {
        biased;
        decision = &mut decision => (decision, false),
        message = &mut incoming => {
            if !peer_confirmed(message?)? {
                return Ok(Confirmation::Rejected);
            }
            (decision.await, true)
        }
    };

    if !matches!(decision, Some(UserDecision::Confirmed)) {
        let _ = wire::write(&mut writer, Message::Reject {}).await;
        return Ok(if decision.is_some() {
            Confirmation::Mismatch
        } else {
            Confirmation::Rejected
        });
    }

    wire::write(&mut writer, Message::Confirm {}).await?;
    if already_confirmed || peer_confirmed(incoming.await?)? {
        return Ok(Confirmation::Both);
    }
    Ok(Confirmation::Rejected)
}

fn unexpected_frame() -> io::Error {
    io::Error::new(
        io::ErrorKind::InvalidData,
        "invalid pairing input for session state",
    )
}
