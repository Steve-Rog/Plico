//! The `plico-lan/1` ALPN uses bounded JSON envelopes and an unescaped UTF-8 request body.

use serde::{de::DeserializeOwned, Deserialize, Serialize};
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};

use crate::lan::frame;
use crate::lan::session_error::DeliveryError;
use crate::lan::text::MAX_TEXT_BYTES;
pub(super) use crate::lan::traffic::{Outcome, TransferId};

/// Upper bound for either JSON envelope, excluding the big-endian size prefix.
pub(super) const MAX_FRAME_BYTES: usize = 1024;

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
) -> Result<T, DeliveryError> {
    Ok(frame::read::<T, MAX_FRAME_BYTES>(input).await?)
}

/// Reads and validates UTF-8 with a second size check at the allocation boundary.
pub(super) async fn read_text(
    input: &mut (impl AsyncRead + Unpin),
    len: u64,
) -> Result<String, DeliveryError> {
    if len > MAX_TEXT_BYTES {
        return Err(DeliveryError::Protocol);
    }

    let mut bytes = vec![0; len as usize];
    input.read_exact(&mut bytes).await?;
    String::from_utf8(bytes).map_err(|_| DeliveryError::Protocol)
}

/// Writes one framed JSON envelope.
pub(super) async fn write_frame(
    output: &mut (impl AsyncWrite + Unpin),
    value: &impl Serialize,
) -> Result<(), DeliveryError> {
    Ok(frame::write::<MAX_FRAME_BYTES>(output, value).await?)
}

/// Writes the header and raw UTF-8 body, then flushes the TLS stream.
pub(super) async fn write_request(
    output: &mut (impl AsyncWrite + Unpin),
    transfer_id: TransferId,
    text: &str,
) -> Result<(), DeliveryError> {
    let header = Header {
        transfer_id,
        kind: Kind::Text,
        len: text.len() as u64,
    };
    write_frame(output, &header).await?;
    output.write_all(text.as_bytes()).await?;
    Ok(output.flush().await?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lan::receive::RefusalReason;

    #[tokio::test]
    async fn v1_header_and_reply_match_the_wire_contract() {
        let transfer_id =
            serde_json::from_str::<TransferId>(r#""abababababababababababababababab""#).unwrap();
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
