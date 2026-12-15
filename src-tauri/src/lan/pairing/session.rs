use std::fmt;
use std::future::Future;
use std::io;
use std::time::Duration;

use ring::rand::{SecureRandom, SystemRandom};
use tokio::io::{AsyncRead, AsyncWrite};

use crate::lan::hex_bytes::HexBytes;
use crate::lan::identity::Spki;
use crate::lan::wire::{self, DeviceName, Message};
use crate::lan::PeerRecord;

use super::tls::PairingConnection;
use super::transcript::{self, Participant};

const COMMIT_TIMEOUT: Duration = Duration::from_secs(3);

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
    /// The peer rejected or disconnected during comparison.
    CancelledRemote,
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
            Self::CancelledRemote => "cancelled_remote",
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
            io::ErrorKind::InvalidData => Self::ProtocolError,
            _ => Self::Interrupted,
        }
    }
}

/// The initiator's first message. It binds the name and nonce it will reveal later.
pub(super) struct Commit {
    commitment: HexBytes<32>,
    name: DeviceName,
}

/// Reads the first message of an incoming request. Nothing has been sent to the peer yet.
pub(super) async fn read_commit(stream: &mut (impl AsyncRead + Unpin)) -> io::Result<Commit> {
    match wire::read_with_timeout(stream, COMMIT_TIMEOUT).await? {
        Message::Commit { commitment, name } if DeviceName::visible(name.as_str()) => {
            Ok(Commit { commitment, name })
        }
        _ => Err(unexpected_frame()),
    }
}

/// Advances through nonce and reveal, then asks for local confirmation. The initiator starts
/// without a commit; the responder brings the one it has read.
/// Borrows the window's spent counter so the charge survives cancellation of this future.
pub(super) async fn run<F, A>(
    connection: &mut PairingConnection,
    commit: Option<Commit>,
    local_spki: &Spki,
    local_name: &DeviceName,
    spent: &mut u8,
    ask: impl FnOnce(DeviceName) -> A,
    decide: impl FnOnce(Comparison, u8) -> F,
) -> io::Result<Outcome>
where
    F: Future<Output = Option<UserDecision>>,
    A: Future<Output = bool>,
{
    let PairingConnection {
        stream,
        peer_spki,
        exporter,
    } = connection;
    if *peer_spki == *local_spki {
        return Err(unexpected_frame());
    }

    let mut nonce = HexBytes([0; 32]);
    SystemRandom::new()
        .fill(&mut nonce.0)
        .map_err(|_| io::Error::other("LAN nonce generation failed"))?;

    let is_initiator = commit.is_none();
    let exchange = match commit {
        None => {
            exchange_as_initiator(stream, local_spki.as_bytes(), local_name, nonce, spent).await?
        }
        Some(commit) => {
            let peer = peer_spki.as_bytes();
            exchange_as_responder(stream, commit, peer, local_name, nonce, spent, ask).await?
        }
    };
    let (peer_name, peer_nonce) = match exchange {
        Ok(peer) => peer,
        Err(outcome) => return Ok(outcome),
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
    let code = transcript::sas(exporter, initiator, responder);
    let comparison = Comparison {
        code,
        peer_name: peer_name.clone(),
    };

    let (reader, writer) = tokio::io::split(stream);
    match confirm(reader, writer, decide(comparison, *spent)).await? {
        Confirmation::Both => Ok(Outcome::Paired(PeerRecord::paired(*peer_spki, peer_name))),
        Confirmation::Mismatch => Ok(Outcome::Mismatch),
        Confirmation::Rejected => Ok(Outcome::CancelledRemote),
        Confirmation::Closed => Ok(Outcome::Closed),
    }
}

/// Commits before receiving the responder's nonce, then reveals the initiator's nonce.
async fn exchange_as_initiator(
    stream: &mut (impl AsyncRead + AsyncWrite + Unpin),
    local_spki: &[u8],
    local_name: &DeviceName,
    nonce: HexBytes<32>,
    spent: &mut u8,
) -> io::Result<Exchange> {
    let commitment = transcript::commit(local_spki, local_name.as_str(), nonce);
    wire::write(
        stream,
        Message::Commit {
            commitment,
            name: local_name.clone(),
        },
    )
    .await?;
    let (nonce_b, name) = match wire::read_when_ready(stream).await? {
        Message::Nonce { nonce_b, name } if DeviceName::visible(name.as_str()) => (nonce_b, name),
        Message::Reject {} => return Ok(Err(Outcome::Rejected)),
        _ => return Err(unexpected_frame()),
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
    Ok(Ok((name, nonce_b)))
}

type Exchange = Result<(DeviceName, HexBytes<32>), Outcome>;

/// Prompts on the committed name before releasing the responder nonce.
async fn exchange_as_responder<A: Future<Output = bool>>(
    stream: &mut (impl AsyncRead + AsyncWrite + Unpin),
    commit: Commit,
    peer_spki: &[u8],
    local_name: &DeviceName,
    nonce: HexBytes<32>,
    spent: &mut u8,
    ask: impl FnOnce(DeviceName) -> A,
) -> io::Result<Exchange> {
    let Commit {
        commitment,
        name: requested_name,
    } = commit;

    let (mut reader, mut writer) = tokio::io::split(&mut *stream);
    let accepted = tokio::select! {
        biased;
        message = wire::read_when_ready(&mut reader) => {
            return match message? {
                Message::Reject {} => Ok(Err(Outcome::CancelledRemote)),
                _ => Err(unexpected_frame()),
            };
        }
        accepted = ask(requested_name.clone()) => accepted,
    };
    if !accepted {
        wire::write(&mut writer, Message::Reject {}).await?;
        return Ok(Err(Outcome::Rejected));
    }
    reader.unsplit(writer);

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
    let (nonce_a, name) = match wire::read(stream).await? {
        Message::Reveal { nonce_a, name } => (nonce_a, name),
        Message::Reject {} => return Ok(Err(Outcome::CancelledRemote)),
        _ => return Err(unexpected_frame()),
    };

    if requested_name != name
        || !transcript::verifies(commitment, peer_spki, name.as_str(), nonce_a)
    {
        let _ = wire::write(stream, Message::Reject {}).await;
        return Ok(Err(Outcome::Mismatch));
    }
    Ok(Ok((name, nonce_a)))
}

enum Confirmation {
    Both,
    Closed,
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
    {
        let mut incoming = std::pin::pin!(wire::read_when_ready(&mut reader));
        tokio::select! {
            biased;
            message = &mut incoming => {
                if !peer_confirmed(message?)? {
                    return Ok(Confirmation::Rejected);
                }
            }
            decision = &mut decision => {
                if !matches!(decision, Some(UserDecision::Confirmed)) {
                    let _ = wire::write(&mut writer, Message::Reject {}).await;
                    return Ok(if decision.is_some() { Confirmation::Mismatch } else { Confirmation::Closed });
                }
                wire::write(&mut writer, Message::Confirm {}).await?;
                return Ok(if peer_confirmed(incoming.await?)? { Confirmation::Both } else { Confirmation::Rejected });
            }
        }
    }
    // The first confirmer can still cancel while the other user compares.
    let decision = tokio::select! {
        biased;
        message = wire::read_when_ready(&mut reader) => {
            return match message? {
                Message::Reject {} => Ok(Confirmation::Rejected),
                _ => Err(unexpected_frame()),
            };
        }
        decision = &mut decision => decision,
    };

    if !matches!(decision, Some(UserDecision::Confirmed)) {
        let _ = wire::write(&mut writer, Message::Reject {}).await;
        return Ok(if decision.is_some() {
            Confirmation::Mismatch
        } else {
            Confirmation::Closed
        });
    }

    wire::write(&mut writer, Message::Confirm {}).await?;
    Ok(Confirmation::Both)
}

fn unexpected_frame() -> io::Error {
    io::Error::new(
        io::ErrorKind::InvalidData,
        "invalid pairing input for session state",
    )
}
