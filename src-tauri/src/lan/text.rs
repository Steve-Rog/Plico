//! Shared text validation for outbound and received LAN cards.

use crate::clipboard::ingest::{exceeds_limit, normalized_plain_text};
use crate::clipboard::secrets::{contains_secret, has_credential_link};

/// Maximum UTF-8 bytes allowed in a LAN text payload.
pub(super) const MAX_TEXT_BYTES: u64 = 256 * 1024;

/// Policy reasons to refuse a LAN text payload.
pub(super) enum TextRejection {
    Empty,
    TooLarge,
}

/// Text that fits LAN limits. Whether a sensitive one may pass is the caller's policy.
pub(super) struct CheckedText<'a> {
    /// The normalized text for History.
    pub(super) plain: &'a str,
    /// A recognized key, token or credential link.
    pub(super) sensitive: bool,
}

/// Checks the raw byte limit, then normalizes and classifies the text.
pub(super) fn check(text: &str, limit: u64) -> Result<CheckedText<'_>, TextRejection> {
    if exceeds_limit(text.len(), Some(limit)) {
        return Err(TextRejection::TooLarge);
    }

    let plain = normalized_plain_text(text).ok_or(TextRejection::Empty)?;

    Ok(CheckedText {
        plain,
        sensitive: contains_secret(plain) || has_credential_link(plain),
    })
}
