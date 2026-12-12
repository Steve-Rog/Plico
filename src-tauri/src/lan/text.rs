use crate::clipboard::ingest::{exceeds_limit, normalized_plain_text};
use crate::clipboard::secrets::{contains_secret, has_credential_link};

/// Maximum UTF-8 bytes allowed in a LAN text payload.
pub(super) const MAX_TEXT_BYTES: u64 = 256 * 1024;

pub(super) enum TextRejection {
    Empty,
    TooLarge,
    Secret,
}

/// Checks the raw byte limit and returns the normalized text for History on success.
pub(super) fn check(text: &str, limit: u64) -> Result<&str, TextRejection> {
    if exceeds_limit(text.len(), Some(limit)) {
        return Err(TextRejection::TooLarge);
    }

    let plain = normalized_plain_text(text).ok_or(TextRejection::Empty)?;
    if contains_secret(plain) || has_credential_link(plain) {
        return Err(TextRejection::Secret);
    }

    Ok(plain)
}
