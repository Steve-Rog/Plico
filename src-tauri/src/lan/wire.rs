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
/// Longest device name, in UTF-8 bytes.
const MAX_NAME_BYTES: usize = 64;
static FORBIDDEN_NAME_CHARACTERS: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"[\p{Cc}\p{Cf}\p{Zl}\p{Zp}]").expect("valid regex"));

#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "String")]
pub(crate) struct DeviceName(String);

impl DeviceName {
    /// Checks live display names without changing the saved peer-file format.
    pub(super) fn from_pairing(name: &str) -> Option<Self> {
        if name.len() > MAX_NAME_BYTES || !Self::visible(name) {
            return None;
        }
        Self::try_from(name.to_owned()).ok()
    }

    /// Takes this computer's own name, cut to the byte limit instead of rejected.
    pub(super) fn from_system(name: &str) -> Option<Self> {
        let name = name.trim();
        Self::from_pairing(&name[..name.floor_char_boundary(MAX_NAME_BYTES)])
    }

    /// Rejects visually blank characters other than ordinary interior spaces.
    pub(super) fn visible(name: &str) -> bool {
        !name
            .chars()
            .any(|ch| (ch != ' ' && ch.is_whitespace()) || matches!(ch, '\u{3164}' | '\u{2800}'))
    }

    /// Adds " (n)", cutting the name when both do not fit in the limit.
    pub(super) fn numbered(&self, number: usize) -> Self {
        let suffix = format!(" ({number})");
        let end = self
            .0
            .floor_char_boundary(MAX_NAME_BYTES.saturating_sub(suffix.len()));
        Self(format!("{}{suffix}", self.0[..end].trim_end()))
    }

    pub(crate) fn as_str(&self) -> &str {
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
        if !(1..=MAX_NAME_BYTES).contains(&trimmed.len())
            || FORBIDDEN_NAME_CHARACTERS.is_match(trimmed)
        {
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
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub(super) enum Message {
    Commit {
        commitment: HexBytes<32>,
        name: DeviceName,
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
    Saved {
        port: u16,
    },
    Reach {
        ok: bool,
    },
    Reject {},
}

/// Reads the complete frame within one deadline covering both the header and body.
pub(super) async fn read(input: &mut (impl AsyncRead + Unpin)) -> io::Result<Message> {
    read_with_timeout(input, READ_TIMEOUT).await
}

/// Applies a phase-specific deadline to both the frame header and body.
pub(super) async fn read_with_timeout(
    input: &mut (impl AsyncRead + Unpin),
    limit: Duration,
) -> io::Result<Message> {
    timeout(limit, frame::read::<_, MAX_BODY>(input))
        .await?
        .map_err(io::Error::from)
}

/// While users compare the code, wait for the first byte under the window's deadline.
/// Once a frame starts, apply the frame deadline even if the local decision is still pending.
pub(super) async fn read_when_ready(input: &mut (impl AsyncRead + Unpin)) -> io::Result<Message> {
    let first = input.read_u8().await?;
    timeout(READ_TIMEOUT, async {
        let mut header = [first, 0, 0, 0];
        input.read_exact(&mut header[1..]).await?;
        frame::read_body::<_, MAX_BODY>(input, u32::from_be_bytes(header)).await
    })
    .await?
    .map_err(io::Error::from)
}

/// Writes and flushes one pairing message under the pairing window deadline.
pub(super) async fn write(
    output: &mut (impl AsyncWrite + Unpin),
    message: Message,
) -> io::Result<()> {
    frame::write::<MAX_BODY>(output, &message).await?;
    output.flush().await
}

#[cfg(test)]
mod tests;
