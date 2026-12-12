//! Delivery V1 uses bounded JSON envelopes and an unescaped UTF-8 request body.

use std::io;

use rand::{rngs::OsRng, RngCore};
use serde::{de::DeserializeOwned, Deserialize, Deserializer, Serialize, Serializer};
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};

use crate::lan::receive::RefusalReason;

/// Version of both delivery envelopes.
pub(super) const VERSION: u32 = 1;
/// Upper bound for either JSON envelope, excluding the big-endian size prefix.
pub(super) const MAX_FRAME_BYTES: usize = 1024;
/// Number of random bytes in a transfer ID.
const ID_BYTES: usize = 16;

/// A random ID shared by the initial request and its retry.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub(super) struct TransferId(#[serde(with = "transfer_hex")] [u8; ID_BYTES]);

impl TransferId {
    /// Generates an ID with the system CSPRNG. Randomness failure prevents the send.
    pub(super) fn random() -> Result<Self, rand::Error> {
        let mut bytes = [0; ID_BYTES];
        OsRng.try_fill_bytes(&mut bytes)?;
        Ok(Self(bytes))
    }
}

mod transfer_hex {
    use super::*;

    pub(super) fn serialize<S: Serializer>(
        bytes: &[u8; ID_BYTES],
        serializer: S,
    ) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(&hex::encode(bytes))
    }

    /// Requires exactly 16 hex-encoded bytes.
    pub(super) fn deserialize<'de, D: Deserializer<'de>>(
        deserializer: D,
    ) -> Result<[u8; ID_BYTES], D::Error> {
        let value = <std::borrow::Cow<'_, str>>::deserialize(deserializer)?;
        let mut bytes = [0; ID_BYTES];
        hex::decode_to_slice(value.as_bytes(), &mut bytes)
            .map_err(|_| serde::de::Error::custom("invalid delivery transfer ID"))?;
        Ok(bytes)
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
    /// Delivery protocol version.
    pub(super) v: u32,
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
    /// The receiver cannot read the requested protocol version.
    Incompatible,
}

/// The single response to one delivery request.
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Reply {
    /// Delivery protocol version.
    pub(super) v: u32,
    /// Echo of the request ID.
    pub(super) transfer_id: TransferId,
    /// Result of this request.
    pub(super) outcome: Outcome,
}

/// Reads a JSON envelope without allocating based on an untrusted length.
pub(super) async fn read_frame<T: DeserializeOwned>(
    input: &mut (impl AsyncRead + Unpin),
) -> io::Result<T> {
    let len = input.read_u32().await? as usize;
    if !(1..=MAX_FRAME_BYTES).contains(&len) {
        return Err(invalid("invalid delivery envelope length"));
    }

    let mut buffer = [0; MAX_FRAME_BYTES];
    input.read_exact(&mut buffer[..len]).await?;
    serde_json::from_slice(&buffer[..len]).map_err(|_| invalid("invalid delivery envelope"))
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
    let bytes = serde_json::to_vec(value).map_err(|_| invalid("invalid delivery envelope"))?;
    if bytes.len() > MAX_FRAME_BYTES {
        return Err(invalid("invalid delivery envelope length"));
    }

    output.write_u32(bytes.len() as u32).await?;
    output.write_all(&bytes).await
}

/// Writes the header and raw UTF-8 body, then flushes the TLS stream.
pub(super) async fn write_request(
    output: &mut (impl AsyncWrite + Unpin),
    transfer_id: TransferId,
    text: &str,
) -> io::Result<()> {
    let header = Header {
        v: VERSION,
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
        let transfer_id = TransferId([0xab; ID_BYTES]);
        let header_json =
            br#"{"v":1,"transfer_id":"abababababababababababababababab","kind":"text","len":4}"#;
        let reply_json = br#"{"v":1,"transfer_id":"abababababababababababababababab","outcome":{"type":"refused","reason":"receive_off"}}"#;

        let mut request = Vec::new();
        write_request(&mut request, transfer_id, "🧪")
            .await
            .unwrap();
        assert_eq!(&request[..4], &(header_json.len() as u32).to_be_bytes());
        assert_eq!(&request[4..][..header_json.len()], header_json);
        assert_eq!(&request[4 + header_json.len()..], "🧪".as_bytes());

        let reply = Reply {
            v: VERSION,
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
