# Changelog

All notable changes to Plico are listed here. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/) and versions follow
[Semantic Versioning](https://semver.org/).

## [Unreleased]

## [1.2.3] - 2026-12-03

### Added

- The tray icon shows an orange dot while a new version is ready to install; its tooltip names the
  version.

## [1.2.2] - 2026-12-03

### Added

- In-app updates on Windows and macOS: when a new version is out, Plico shows a system
  notification (once per version); **Update and restart** in the tray menu or in Preferences
  downloads it, checks its signature, installs it and restarts Plico. Nothing installs without
  your click. Plico 1.2.0 and 1.2.1 still need this version installed by hand once.

## [1.2.1] - 2026-12-02

### Added

- macOS builds in the release: a universal `.dmg` (Apple Silicon and Intel), not notarized,
  signed with a stable certificate so the Accessibility permission survives updates.

### Changed

- Dependencies: Tauri 2.12.7 with matching plugins, React 19.3, Ant Design 6.7.

## [1.2.0] - 2026-12-01

### Added

- Update notice: once a day Plico checks GitHub Releases and, when a newer version exists, shows
  a tray item and a Preferences card that open the release page. Turn it off in Preferences →
  Interface → System ("Check for updates"). Nothing you copy is sent.
- Security policy with private vulnerability reporting, issue and pull request templates.

### Changed

- History cleanup and "Clear history" never delete items saved in a pinboard.
- The Windows installer offers Italian first.

### Removed

- The inherited auto-updater (it pointed at EcoPaste's endpoint and signing key).

## [1.1.0]

First version as Plico, forked from EcoPaste 1.1 and reworked to feel like Paste for macOS on
Windows 11 and macOS:

- Bottom shelf on the cursor's monitor that never steals focus, with horizontal cards, large
  previews (text, images, colors, links, files), translucent panel and light / dark theme.
- Keyboard first: type to search without focusing, arrows, Enter to paste, Shift+Enter for plain
  text, Space for a full preview, Ctrl/⌘+1…9 quick paste, multi-select, Paste Stack.
- Pinboards (named, colored, an item can be in several), custom titles, text editing, undo
  delete, pin to the top, drag out to other apps, drag onto a pinboard.
- Search: full-text, by type, by app, by date, plus text recognized in images (OCR).
- Privacy: everything stays local; password-manager markers respected, apps can be excluded,
  secrets are hidden, link previews skip sensitive and local links.
- Retention, backup / restore (`.plicobak`, `.ecopastebak` import), EcoPaste data migration.
- Italian (default), English and Simplified Chinese.
