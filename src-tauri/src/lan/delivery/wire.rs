//! Delivery V1 uses bounded JSON envelopes and an unescaped UTF-8 request body.

use std::io;

use ring::rand::{SecureRandom, SystemRandom};
use serde::{de::DeserializeOwned, Deserialize, Serialize};
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};

use crate::lan::frame;
use crate::lan::hex_bytes::HexBytes;
use crate::lan::receive::RefusalReason;

/// Upper bound for either JSON envelope, excluding the big-endian size prefix.
pub(super) const MAX_FRAME_BYTES: usize = 1024;
/// Number of random bytes in a transfer ID.
const ID_BYTES: usize = 16;

/// A random ID shared by the initial request and its retry.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub(super) struct TransferId(HexBytes<ID_BYTES>);

impl TransferId {
    /// Generates an ID with the system CSPRNG. Randomness failure prevents the send.
    pub(super) fn random() -> Result<Self, ring::error::Unspecified> {
        let mut bytes = [0; ID_BYTES];
        SystemRandom::new().fill(&mut bytes)?;
        Ok(Self(HexBytes(bytes)))
    }
}

/// Payload format supported by the delivery protocol.
#[derive(Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Kind {
    Text,
}

/// Metadata that must be validated before the receiver reads the text.
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Header {
    /// ID to echo in the reply and use for retry deduplication.
    pub(super) transfer_id: TransferId,
    kind: Kind,
    /// Exact number of raw bytes that follow this header.
    pub(super) len: u64,
}

/// Result sent by the authenticated receiver.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub(super) enum Outcome {
    /// History accepted the text.
    Delivered,
    /// Receiver policy declined the transfer.
    Refused {
        /// Receiver policy that declined the transfer.
        reason: RefusalReason,
    },
    /// A receiver resource limit was reached.
    Busy,
    /// The receiver encountered a persistence error.
    Failed,
}

/// The single response to one delivery request.
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Reply {
    /// Echo of the request ID.
    pub(super) transfer_id: TransferId,
    /// Result of this request.
    pub(super) outcome: Outcome,
}

/// Reads a JSON envelope without allocating based on an untrusted length.
pub(super) async fn read_frame<T: DeserializeOwned>(
    input: &mut (impl AsyncRead + Unpin),
) -> io::Result<T> {
    Ok(frame::read::<T, MAX_FRAME_BYTES>(input).await?)
}

/// Reads and validates UTF-8 with a second size check at the allocation boundary.
pub(super) async fn read_text(
    input: &mut (impl AsyncRead + Unpin),
    len: u64,
) -> io::Result<String> {
    if len > crate::lan::receive::MAX_RECEIVE_TEXT_BYTES {
        return Err(invalid("invalid delivery text length"));
    }

    let mut bytes = vec![0; len as usize];
    input.read_exact(&mut bytes).await?;
    String::from_utf8(bytes).map_err(|_| invalid("invalid delivery text encoding"))
}

/// Writes one framed JSON envelope.
pub(super) async fn write_frame(
    output: &mut (impl AsyncWrite + Unpin),
    value: &impl Serialize,
) -> io::Result<()> {
    Ok(frame::write::<MAX_FRAME_BYTES>(output, value).await?)
}

/// Writes the header and raw UTF-8 body, then flushes the TLS stream.
pub(super) async fn write_request(
    output: &mut (impl AsyncWrite + Unpin),
    transfer_id: TransferId,
    text: &str,
) -> io::Result<()> {
    let header = Header {
        transfer_id,
        kind: Kind::Text,
        len: text.len() as u64,
    };
    write_frame(output, &header).await?;
    output.write_all(text.as_bytes()).await?;
    output.flush().await
}

fn invalid(message: &'static str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, message)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn v1_header_and_reply_match_the_wire_contract() {
        let transfer_id = TransferId(HexBytes([0xab; ID_BYTES]));
        let header_json =
            br#"{"transfer_id":"abababababababababababababababab","kind":"text","len":4}"#;
        let reply_json = br#"{"transfer_id":"abababababababababababababababab","outcome":{"type":"refused","reason":"receive_off"}}"#;

        let mut request = Vec::new();
        write_request(&mut request, transfer_id, "🧪")
            .await
            .unwrap();
        assert_eq!(&request[..4], &(header_json.len() as u32).to_be_bytes());
        assert_eq!(&request[4..][..header_json.len()], header_json);
        assert_eq!(&request[4 + header_json.len()..], "🧪".as_bytes());

        let reply = Reply {
            transfer_id,
            outcome: Outcome::Refused {
                reason: RefusalReason::ReceiveOff,
            },
        };
        let mut framed = Vec::new();
        write_frame(&mut framed, &reply).await.unwrap();
        assert_eq!(&framed[..4], &(reply_json.len() as u32).to_be_bytes());
        assert_eq!(&framed[4..], reply_json);
        let decoded: Reply = read_frame(&mut framed.as_slice()).await.unwrap();
        assert_eq!(decoded.transfer_id, transfer_id);
        assert_eq!(decoded.outcome, reply.outcome);
    }
}
