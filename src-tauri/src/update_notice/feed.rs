//! The `latest.json` feed attached to each GitHub Release, and the rules that decide whether it
//! names an update for this copy of Plico. Pure: no network, no app state.

use serde::{Deserialize, Serialize};
use url::Url;

/// Largest feed body accepted; a real one is a few hundred bytes.
pub const MAX_FEED_BYTES: usize = 64 * 1024;

/// Longer version strings are refused: they end up in the tray label and the card title.
const MAX_VERSION_CHARS: usize = 32;

/// Release notes are shown as plain text and cut to this many characters.
const MAX_NOTES_CHARS: usize = 500;

/// Every release page lives under this prefix; any other URL in the feed is refused.
const RELEASE_PAGE_PREFIX: &str = "https://github.com/Steve-Rog/Plico/releases/tag/";

/// `latest.json` as written by `.github/workflows/release.yml`.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Feed {
    version: String,
    #[serde(default)]
    notes: String,
    url: String,
    platforms: Vec<String>,
}

/// A newer release this platform can install. Sent to the frontend as is.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AvailableUpdate {
    pub version: String,
    pub notes: String,
    pub url: String,
}

/// Parses a feed body and returns the update it offers to `current` on `platform`
/// (`std::env::consts::OS`), or `None` when it offers nothing usable.
///
/// Refused: malformed JSON, a version that is not plain semver, a pre-release, a version not
/// newer than `current`, build metadata, a feed that does not list `platform`, and a page URL outside this
/// repository's releases.
pub fn evaluate(
    body: &[u8],
    current: &semver::Version,
    platform: &str,
) -> Result<Option<AvailableUpdate>, FeedError> {
    if body.len() > MAX_FEED_BYTES {
        return Err(FeedError::TooLarge);
    }
    let feed: Feed = serde_json::from_slice(body).map_err(|_| FeedError::Malformed)?;

    if feed.version.len() > MAX_VERSION_CHARS {
        return Err(FeedError::BadVersion);
    }
    let raw = feed.version.strip_prefix('v').unwrap_or(&feed.version);
    let version = semver::Version::parse(raw).map_err(|_| FeedError::BadVersion)?;
    // Build metadata (`+ci`) would make `1.1.0+x` sort after `1.1.0` and carry free text.
    if !version.build.is_empty() {
        return Err(FeedError::BadVersion);
    }
    if !version.pre.is_empty() || version.cmp_precedence(current).is_le() {
        return Ok(None);
    }
    if !feed.platforms.iter().any(|p| p == platform) {
        return Ok(None);
    }
    let url = release_page(&feed.url).ok_or(FeedError::BadUrl)?;

    Ok(Some(AvailableUpdate {
        version: version.to_string(),
        notes: plain_notes(&feed.notes),
        url,
    }))
}

/// Why a feed was refused; logged by kind only (the body is never echoed).
#[derive(Debug, PartialEq, Eq, thiserror::Error)]
pub enum FeedError {
    #[error("feed larger than {MAX_FEED_BYTES} bytes")]
    TooLarge,
    #[error("feed is not valid JSON of the expected shape")]
    Malformed,
    #[error("feed version is not semver")]
    BadVersion,
    #[error("feed url is not a Plico release page")]
    BadUrl,
}

/// The release page URL, normalized, when it is a tag page of this repository over HTTPS.
fn release_page(raw: &str) -> Option<String> {
    let url = Url::parse(raw).ok()?;
    let normalized = url.as_str();
    let tag = normalized.strip_prefix(RELEASE_PAGE_PREFIX)?;
    let tag_ok = !tag.is_empty()
        && tag
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_' | '+'));
    if !tag_ok || url.query().is_some() || url.fragment().is_some() {
        return None;
    }
    Some(normalized.to_owned())
}

/// Notes as one plain-text paragraph: control characters dropped, whitespace collapsed, cut to
/// [`MAX_NOTES_CHARS`] characters.
fn plain_notes(notes: &str) -> String {
    let collapsed = notes
        .split_whitespace()
        .map(|word| word.chars().filter(|c| !c.is_control()).collect::<String>())
        .filter(|word| !word.is_empty())
        .collect::<Vec<_>>()
        .join(" ");
    if collapsed.chars().count() <= MAX_NOTES_CHARS {
        return collapsed;
    }
    let cut: String = collapsed.chars().take(MAX_NOTES_CHARS - 1).collect();
    format!("{}…", cut.trim_end())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn current() -> semver::Version {
        semver::Version::new(1, 1, 0)
    }

    fn feed(version: &str, url: &str, platforms: &str) -> Vec<u8> {
        format!(
            r#"{{"version":"{version}","date":"2026-12-01T10:00:00Z","notes":"Fixes",
               "url":"{url}","platforms":{platforms}}}"#
        )
        .into_bytes()
    }

    const PAGE: &str = "https://github.com/Steve-Rog/Plico/releases/tag/v1.2.0";

    #[test]
    fn newer_version_for_this_platform_is_offered() {
        let update = evaluate(
            &feed("1.2.0", PAGE, r#"["windows"]"#),
            &current(),
            "windows",
        )
        .unwrap()
        .unwrap();
        assert_eq!(update.version, "1.2.0");
        assert_eq!(update.url, PAGE);
        assert_eq!(update.notes, "Fixes");
    }

    #[test]
    fn leading_v_is_accepted() {
        let update = evaluate(&feed("v1.1.1", PAGE, r#"["macos"]"#), &current(), "macos").unwrap();
        assert_eq!(update.unwrap().version, "1.1.1");
    }

    #[test]
    fn same_or_older_version_offers_nothing() {
        for version in ["1.1.0", "1.0.9", "0.9.0"] {
            let result = evaluate(
                &feed(version, PAGE, r#"["windows"]"#),
                &current(),
                "windows",
            );
            assert_eq!(result, Ok(None), "{version}");
        }
    }

    #[test]
    fn pre_release_offers_nothing() {
        let result = evaluate(
            &feed("1.2.0-beta.1", PAGE, r#"["windows"]"#),
            &current(),
            "windows",
        );
        assert_eq!(result, Ok(None));
    }

    #[test]
    fn other_platform_offers_nothing() {
        let result = evaluate(&feed("1.2.0", PAGE, r#"["windows"]"#), &current(), "macos");
        assert_eq!(result, Ok(None));
        let empty = evaluate(&feed("1.2.0", PAGE, "[]"), &current(), "windows");
        assert_eq!(empty, Ok(None));
    }

    #[test]
    fn foreign_or_odd_urls_are_refused() {
        for url in [
            "https://evil.example/Steve-Rog/Plico/releases/tag/v1.2.0",
            "http://github.com/Steve-Rog/Plico/releases/tag/v1.2.0",
            "https://github.com/Steve-Rog/Other/releases/tag/v1.2.0",
            "https://github.com/Steve-Rog/Plico/releases/download/v1.2.0/x.exe",
            "https://github.com/Steve-Rog/Plico/releases/tag/",
            "https://github.com/Steve-Rog/Plico/releases/tag/v1.2.0?x=1",
            "https://github.com/Steve-Rog/Plico/releases/tag/v1.2.0#a",
            "https://github.com/Steve-Rog/Plico/releases/tag/../../../evil",
            "https://github.com.evil.example/Steve-Rog/Plico/releases/tag/v1.2.0",
            "https://user@github.com/Steve-Rog/Plico/releases/tag/v1.2.0",
            "javascript:alert(1)",
        ] {
            let result = evaluate(&feed("1.2.0", url, r#"["windows"]"#), &current(), "windows");
            assert_eq!(result, Err(FeedError::BadUrl), "{url}");
        }
    }

    #[test]
    fn malformed_feeds_are_errors() {
        assert_eq!(
            evaluate(b"not json", &current(), "windows"),
            Err(FeedError::Malformed)
        );
        assert_eq!(
            evaluate(br#"{"version":"1.2.0"}"#, &current(), "windows"),
            Err(FeedError::Malformed)
        );
        for version in [
            "latest",
            "vv1.2.0",
            "1.2.0+ci",
            "1.1.0+x",
            "1.2.0-alpha.aaaaaaaaaaaaaaaaaaaaaaaaaa",
        ] {
            assert_eq!(
                evaluate(
                    &feed(version, PAGE, r#"["windows"]"#),
                    &current(),
                    "windows"
                ),
                Err(FeedError::BadVersion),
                "{version}"
            );
        }
        let big = vec![b' '; MAX_FEED_BYTES + 1];
        assert_eq!(
            evaluate(&big, &current(), "windows"),
            Err(FeedError::TooLarge)
        );
    }

    #[test]
    fn notes_are_flattened_and_cut() {
        assert_eq!(plain_notes("  a\n\nb\tc\u{7}d  "), "a b cd");
        let long = "x".repeat(MAX_NOTES_CHARS + 50);
        let cut = plain_notes(&long);
        assert_eq!(cut.chars().count(), MAX_NOTES_CHARS);
        assert!(cut.ends_with('…'));
    }
}
