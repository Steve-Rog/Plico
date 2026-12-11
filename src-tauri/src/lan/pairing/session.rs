use std::future::Future;
use std::io;

use ring::rand::{SecureRandom, SystemRandom};
use tokio::io::{AsyncRead, AsyncWrite};
use tokio::time::timeout;
use tokio_rustls::TlsStream;

use crate::lan::identity::is_canonical_spki;
use crate::lan::peers::PeerRecord;
use crate::lan::wire::{self, DeviceName, Hex32, Message, READ_TIMEOUT};

use super::tls::PairingConnection;
use super::transcript::{self, Participant};

pub(in crate::lan) struct Comparison {
    pub(in crate::lan) code: String,
    pub(in crate::lan) peer_name: DeviceName,
}

pub(in crate::lan) enum UserDecision {
    UserConfirmed,
    UserRejected,
}

pub(in crate::lan) enum Outcome {
    Paired(PeerRecord),
    Mismatch,
    Rejected,
    Interrupted,
    TimedOut,
}

impl Outcome {
    pub(super) fn label(&self) -> &'static str {
        match self {
            Self::Paired(_) => "paired",
            Self::Mismatch => "mismatch",
            Self::Rejected => "rejected",
            Self::Interrupted => "interrupted",
            Self::TimedOut => "timed_out",
        }
    }

    /// Converts failures on the socket into redacted outcomes.
    pub(super) fn from_io(error: io::Error) -> Self {
        match error.kind() {
            io::ErrorKind::TimedOut => Self::TimedOut,
            io::ErrorKind::InvalidData => Self::Rejected,
            _ => Self::Interrupted,
        }
    }
}

/// Advances through commit, nonce and reveal in TLS role order, then asks for local confirmation.
pub(super) async fn run<F>(
    connection: PairingConnection,
    local_spki: &[u8],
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
    if !is_canonical_spki(&peer_spki) {
        return Err(unexpected_frame());
    }

    let mut nonce = Hex32([0; 32]);
    SystemRandom::new()
        .fill(&mut nonce.0)
        .map_err(|_| io::Error::other("LAN nonce generation failed"))?;

    let (peer_name, peer_nonce, initiator) = if matches!(stream, TlsStream::Client(_)) {
        let commitment = transcript::commit(local_spki, local_name.as_str(), nonce);
        wire::write(&mut stream, Message::Commit { commitment }).await?;
        let Message::Nonce { nonce_b, name } = wire::read(&mut stream).await? else {
            return Err(unexpected_frame());
        };

        // A failed or cancelled write may already have exposed the nonce to the peer.
        *spent += 1;
        wire::write(
            &mut stream,
            Message::Reveal {
                nonce_a: nonce,
                name: local_name.clone(),
            },
        )
        .await?;
        (name, nonce_b, true)
    } else {
        let Message::Commit { commitment } = wire::read(&mut stream).await? else {
            return Err(unexpected_frame());
        };

        // Charge before polling the write, for the same reason as the initiator.
        *spent += 1;
        wire::write(
            &mut stream,
            Message::Nonce {
                nonce_b: nonce,
                name: local_name.clone(),
            },
        )
        .await?;
        let Message::Reveal { nonce_a, name } = wire::read(&mut stream).await? else {
            return Err(unexpected_frame());
        };
        if !transcript::verifies(commitment, &peer_spki, name.as_str(), nonce_a) {
            let _ = timeout(READ_TIMEOUT, wire::write(&mut stream, Message::Reject {})).await;
            return Ok(Outcome::Mismatch);
        }
        (name, nonce_a, false)
    };

    let local = Participant {
        spki: local_spki,
        name: local_name.as_str(),
        nonce,
    };
    let peer = Participant {
        spki: &peer_spki,
        name: peer_name.as_str(),
        nonce: peer_nonce,
    };
    let (initiator, responder) = if initiator {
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
        Confirmation::Both => PeerRecord::paired(&peer_spki, peer_name)
            .map(Outcome::Paired)
            .map_err(io::Error::other),
        Confirmation::Mismatch => Ok(Outcome::Mismatch),
        Confirmation::Rejected => Ok(Outcome::Rejected),
    }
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

    if !matches!(decision, Some(UserDecision::UserConfirmed)) {
        let _ = timeout(READ_TIMEOUT, wire::write(&mut writer, Message::Reject {})).await;
        return Ok(if decision.is_some() {
            Confirmation::Mismatch
        } else {
            Confirmation::Rejected
        });
    }

    wire::write(&mut writer, Message::Confirm {}).await?;
    if already_confirmed || peer_confirmed(timeout(READ_TIMEOUT, incoming).await??)? {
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
