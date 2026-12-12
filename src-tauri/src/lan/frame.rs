//! Length-prefixed JSON shared by LAN delivery and pairing.

use std::io;

use serde::{de::DeserializeOwned, Serialize};
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};

#[derive(Debug, thiserror::Error)]
pub(super) enum FrameError {
    #[error("invalid LAN frame length")]
    Length,
    #[error("invalid LAN frame JSON")]
    Json,
    #[error(transparent)]
    Io(#[from] io::Error),
}

impl From<FrameError> for io::Error {
    fn from(error: FrameError) -> Self {
        match error {
            FrameError::Io(error) => error,
            error => Self::new(io::ErrorKind::InvalidData, error),
        }
    }
}

/// Reads one complete envelope, checking its length before reading any JSON bytes.
pub(super) async fn read<T: DeserializeOwned, const MAX: usize>(
    input: &mut (impl AsyncRead + Unpin),
) -> Result<T, FrameError> {
    let len = input.read_u32().await?;
    read_body::<T, MAX>(input, len).await
}

/// Reads an envelope whose prefix has already been consumed. JSON errors stay redacted.
pub(super) async fn read_body<T: DeserializeOwned, const MAX: usize>(
    input: &mut (impl AsyncRead + Unpin),
    len: u32,
) -> Result<T, FrameError> {
    let len = len as usize;
    if !(1..=MAX).contains(&len) {
        return Err(FrameError::Length);
    }

    let mut buffer = [0; MAX];
    input.read_exact(&mut buffer[..len]).await?;
    serde_json::from_slice(&buffer[..len]).map_err(|_| FrameError::Json)
}

/// Writes one envelope. The caller flushes at the end of its protocol message.
pub(super) async fn write<const MAX: usize>(
    output: &mut (impl AsyncWrite + Unpin),
    value: &impl Serialize,
) -> Result<(), FrameError> {
    let bytes = serde_json::to_vec(value).map_err(|_| FrameError::Json)?;
    if bytes.len() > MAX {
        return Err(FrameError::Length);
    }

    output.write_u32(bytes.len() as u32).await?;
    output.write_all(&bytes).await?;
    Ok(())
}
