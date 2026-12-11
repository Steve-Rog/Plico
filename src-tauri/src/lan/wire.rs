use std::io;
use std::sync::LazyLock;
use std::time::Duration;

use regex::Regex;
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};
use tokio::time::timeout;

pub(super) const VERSION: u8 = 1;
pub(super) const READ_TIMEOUT: Duration = Duration::from_secs(10);
const MAX_BODY: usize = 4 * 1024;
static FORBIDDEN_NAME_CHARACTERS: LazyLock<Result<Regex, regex::Error>> =
    LazyLock::new(|| Regex::new(r"[\p{Cc}\p{Cf}\p{Zl}\p{Zp}]"));

#[derive(Clone, Copy, Serialize, Deserialize)]
#[serde(transparent)]
pub(super) struct Hex32(#[serde(with = "hex_value")] pub(super) [u8; 32]);

mod hex_value {
    use super::*;

    pub(super) fn serialize<S: Serializer>(
        value: &[u8; 32],
        serializer: S,
    ) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(&hex::encode(value))
    }

    /// Requires exactly 32 bytes encoded as hex, without an intermediate decoded allocation.
    pub(super) fn deserialize<'de, D: Deserializer<'de>>(
        deserializer: D,
    ) -> Result<[u8; 32], D::Error> {
        let value = <std::borrow::Cow<'_, str>>::deserialize(deserializer)?;
        let mut bytes = [0; 32];
        hex::decode_to_slice(value.as_bytes(), &mut bytes)
            .map_err(|_| serde::de::Error::custom("expected 32 hex-encoded bytes"))?;
        Ok(bytes)
    }
}

#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "String")]
pub(super) struct DeviceName(String);

impl DeviceName {
    pub(super) fn as_str(&self) -> &str {
        &self.0
    }

    pub(super) fn into_string(self) -> String {
        self.0
    }
}

impl TryFrom<String> for DeviceName {
    type Error = &'static str;

    /// Trims surrounding whitespace and validates the UTF-8 byte limit and character rules.
    fn try_from(value: String) -> Result<Self, Self::Error> {
        let trimmed = value.trim();
        let forbidden = FORBIDDEN_NAME_CHARACTERS
            .as_ref()
            .map_err(|_| "pairing device name validation unavailable")?;
        if !(1..=64).contains(&trimmed.len()) || forbidden.is_match(trimmed) {
            return Err("invalid pairing device name");
        }
        Ok(Self(if trimmed.len() == value.len() {
            value
        } else {
            trimmed.to_owned()
        }))
    }
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Frame {
    v: u8,
    message: Message,
}

#[derive(Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub(super) enum Message {
    Commit { commitment: Hex32 },
    Nonce { nonce_b: Hex32, name: DeviceName },
    Reveal { nonce_a: Hex32, name: DeviceName },
    Confirm {},
    Reject {},
}

/// Reads the complete frame within one deadline covering both the header and body.
pub(super) async fn read(input: &mut (impl AsyncRead + Unpin)) -> io::Result<Message> {
    timeout(READ_TIMEOUT, async {
        let len = input.read_u32().await?;
        read_body(input, len).await
    })
    .await?
}

/// While users compare the code, wait for the first byte under the window's deadline.
/// Once a frame starts, apply the frame deadline even if the local decision is still pending.
pub(super) async fn read_when_ready(input: &mut (impl AsyncRead + Unpin)) -> io::Result<Message> {
    let first = input.read_u8().await?;
    timeout(READ_TIMEOUT, async {
        let mut header = [first, 0, 0, 0];
        input.read_exact(&mut header[1..]).await?;
        read_body(input, u32::from_be_bytes(header)).await
    })
    .await?
}

/// Checks the announced size before reading into a fixed buffer. JSON errors stay redacted.
async fn read_body(input: &mut (impl AsyncRead + Unpin), len: u32) -> io::Result<Message> {
    let len = len as usize;
    if !(1..=MAX_BODY).contains(&len) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "invalid pairing frame length",
        ));
    }

    let mut body = [0; MAX_BODY];
    input.read_exact(&mut body[..len]).await?;
    let frame: Frame = serde_json::from_slice(&body[..len])
        .map_err(|_| io::Error::new(io::ErrorKind::InvalidData, "invalid pairing frame JSON"))?;
    if frame.v != VERSION {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "unsupported pairing frame version",
        ));
    }
    Ok(frame.message)
}

/// Writes and flushes one V1 frame under the pairing window deadline.
pub(super) async fn write(
    output: &mut (impl AsyncWrite + Unpin),
    message: Message,
) -> io::Result<()> {
    let body = serde_json::to_vec(&Frame {
        v: VERSION,
        message,
    })?;
    if body.len() > MAX_BODY {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "invalid pairing frame length",
        ));
    }
    output.write_u32(body.len() as u32).await?;
    output.write_all(&body).await?;
    output.flush().await
}

#[cfg(test)]
mod tests;
