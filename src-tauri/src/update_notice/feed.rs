//! Rules on top of the Tauri updater's feed (`updater.json` attached to each GitHub Release):
//! which versions are offered, and what the frontend is shown. Pure: no network, no app state.
//!
//! The older `latest.json` (read by Plico 1.2.0 and 1.2.1, which only open the release page) is
//! still attached to every release by `.github/workflows/release.yml`; this copy never reads it.

use serde::Serialize;

/// Longer version strings are refused: they end up in the tray label, the notification and the
/// card title.
const MAX_VERSION_CHARS: usize = 32;

/// Release notes are shown as plain text and cut to this many characters.
const MAX_NOTES_CHARS: usize = 500;

/// Every release page lives under this prefix.
const RELEASE_PAGE_PREFIX: &str = "https://github.com/Steve-Rog/Plico/releases/tag/v";

/// Every package the official feed may name lives under this prefix, followed by `v<version>/`.
const RELEASE_ASSET_PREFIX: &str = "https://github.com/Steve-Rog/Plico/releases/download/v";

/// A newer release this copy can install. Sent to the frontend as is.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AvailableUpdate {
    pub version: String,
    pub notes: String,
    /// The release page, opened when the user prefers to install by hand or the install fails.
    pub url: String,
}

/// Whether the feed's `offered` version is an update for `current`: plain semver, newer, no
/// pre-release (`-beta`) and no build metadata (`+ci`, which would sort `1.1.0+x` after
/// `1.1.0` and carry free text), short enough to show.
pub fn is_offered(current: &semver::Version, offered: &semver::Version) -> bool {
    offered.pre.is_empty()
        && offered.build.is_empty()
        && offered.to_string().len() <= MAX_VERSION_CHARS
        && offered.cmp_precedence(current).is_gt()
}

/// What the frontend and the tray show for an update the updater found. The page URL is built
/// from the version, never taken from the feed.
pub fn describe(version: &str, notes: Option<&str>) -> AvailableUpdate {
    AvailableUpdate {
        version: version.to_owned(),
        notes: plain_notes(notes.unwrap_or_default()),
        url: format!("{RELEASE_PAGE_PREFIX}{version}"),
    }
}

/// Whether `url` is an asset of this repository's release `v<version>`. The signature already
/// protects the package; this keeps a tampered feed from sending every client that updates to
/// another server.
pub fn is_release_asset(url: &str, version: &str) -> bool {
    let Some(file) = url
        .strip_prefix(RELEASE_ASSET_PREFIX)
        .and_then(|rest| rest.strip_prefix(version))
        .and_then(|rest| rest.strip_prefix('/'))
    else {
        return false;
    };
    !file.is_empty()
        && file
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_'))
}

/// Whether `exe` is the main binary of a macOS app bundle (`X.app/Contents/MacOS/x`), the only
/// place the updater can replace safely: it swaps the whole bundle around the binary.
#[cfg(any(target_os = "macos", test))]
pub fn is_app_bundle_executable(exe: &std::path::Path) -> bool {
    let Some(macos) = exe.parent() else {
        return false;
    };
    let Some(contents) = macos.parent() else {
        return false;
    };
    macos.file_name().is_some_and(|name| name == "MacOS")
        && contents.file_name().is_some_and(|name| name == "Contents")
        && contents
            .parent()
            .and_then(|bundle| bundle.extension())
            .is_some_and(|ext| ext == "app")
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

    fn v(raw: &str) -> semver::Version {
        semver::Version::parse(raw).unwrap()
    }

    #[test]
    fn only_newer_plain_versions_are_offered() {
        let current = v("1.2.1");
        assert!(is_offered(&current, &v("1.2.2")));
        assert!(is_offered(&current, &v("2.0.0")));
        assert!(!is_offered(&current, &v("1.2.1")));
        assert!(!is_offered(&current, &v("1.2.0")));
        assert!(!is_offered(&current, &v("1.3.0-beta.1")));
        assert!(!is_offered(&current, &v("1.3.0+ci")));
        assert!(!is_offered(
            &current,
            &v("1.3.0-aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa")
        ));
    }

    #[test]
    fn page_is_built_from_the_version() {
        let update = describe("1.2.2", Some("  Fixes\n\n- one"));
        assert_eq!(
            update.url,
            "https://github.com/Steve-Rog/Plico/releases/tag/v1.2.2"
        );
        assert_eq!(update.notes, "Fixes - one");
        assert_eq!(describe("1.2.2", None).notes, "");
    }

    #[test]
    fn packages_only_from_this_release() {
        let base = "https://github.com/Steve-Rog/Plico/releases/download/v1.2.2/";
        assert!(is_release_asset(
            &format!("{base}Plico_1.2.2_x64-setup.exe"),
            "1.2.2"
        ));
        assert!(is_release_asset(
            &format!("{base}Plico_1.2.2_universal.app.tar.gz"),
            "1.2.2"
        ));
        assert!(!is_release_asset(base, "1.2.2"));
        assert!(!is_release_asset(&format!("{base}x/../y"), "1.2.2"));
        assert!(!is_release_asset(&format!("{base}a?b"), "1.2.2"));
        assert!(!is_release_asset(
            "https://github.com/Steve-Rog/Plico/releases/download/v1.2.1/Plico.exe",
            "1.2.2"
        ));
        assert!(!is_release_asset(
            "https://evil.example/Steve-Rog/Plico/releases/download/v1.2.2/Plico.exe",
            "1.2.2"
        ));
        assert!(!is_release_asset(
            "http://github.com/Steve-Rog/Plico/releases/download/v1.2.2/Plico.exe",
            "1.2.2"
        ));
    }

    #[test]
    fn only_bundled_binaries_can_update() {
        use std::path::Path;

        assert!(is_app_bundle_executable(Path::new(
            "/Applications/Plico.app/Contents/MacOS/Plico"
        )));
        assert!(!is_app_bundle_executable(Path::new(
            "/repo/src-tauri/target/debug/plico"
        )));
        assert!(!is_app_bundle_executable(Path::new(
            "/x/Contents/MacOS/Plico"
        )));
        assert!(!is_app_bundle_executable(Path::new("/Plico")));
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
