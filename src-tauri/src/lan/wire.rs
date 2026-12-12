use std::io;
use std::sync::LazyLock;
use std::time::Duration;

use regex::Regex;
use serde::{Deserialize, Serialize};
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};
use tokio::time::timeout;

use super::{frame, hex_bytes::HexBytes};

pub(super) const READ_TIMEOUT: Duration = Duration::from_secs(10);
const MAX_BODY: usize = 4 * 1024;
static FORBIDDEN_NAME_CHARACTERS: LazyLock<Result<Regex, regex::Error>> =
    LazyLock::new(|| Regex::new(r"[\p{Cc}\p{Cf}\p{Zl}\p{Zp}]"));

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
    message: Message,
}

#[derive(Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub(super) enum Message {
    Commit {
        commitment: HexBytes<32>,
    },
    Nonce {
        nonce_b: HexBytes<32>,
        name: DeviceName,
    },
    Reveal {
        nonce_a: HexBytes<32>,
        name: DeviceName,
    },
    Confirm {},
    Reject {},
}

/// Reads the complete frame within one deadline covering both the header and body.
pub(super) async fn read(input: &mut (impl AsyncRead + Unpin)) -> io::Result<Message> {
    timeout(READ_TIMEOUT, async {
        let frame: Frame = frame::read::<_, MAX_BODY>(input).await?;
        Ok(frame.message)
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
        let frame: Frame =
            frame::read_body::<_, MAX_BODY>(input, u32::from_be_bytes(header)).await?;
        Ok(frame.message)
    })
    .await?
}

/// Writes and flushes one V1 frame under the pairing window deadline.
pub(super) async fn write(
    output: &mut (impl AsyncWrite + Unpin),
    message: Message,
) -> io::Result<()> {
    frame::write::<MAX_BODY>(output, &Frame { message }).await?;
    output.flush().await
}

#[cfg(test)]
mod tests;
