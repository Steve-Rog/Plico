<div align="center">
  <img src="./public/logo.png" alt="Plico" width="96" height="96" />

# Plico

**A Paste-style clipboard manager for Windows and macOS. Local, offline, no account.**

  <br />

  <img alt="Tauri v2" src="https://img.shields.io/badge/Tauri-v2-24c8db?style=flat-square" />
  <img alt="Rust first" src="https://img.shields.io/badge/Rust-first-b7410e?style=flat-square" />
  <img alt="React 19" src="https://img.shields.io/badge/React-19-61dafb?style=flat-square" />
  <img alt="Windows" src="https://img.shields.io/badge/Windows-11-0078d4?style=flat-square&logo=windows&logoColor=white" />
  <img alt="macOS" src="https://img.shields.io/badge/macOS-supported-000000?style=flat-square&logo=apple&logoColor=white" />
</div>

## About

Plico brings the feel of Paste for macOS to Windows 11 (and keeps working on macOS): a shelf of
cards slides up from the bottom of the screen, you type to search, and Enter pastes into the app
you were using, which keeps the focus.

Everything stays on your machine: history, images, settings and backups are stored locally.
Plico goes online only to check for updates and to load link previews; both can be turned off
(see the [privacy policy](./PRIVACY.md)).

## Download

Get the latest version from [Releases](https://github.com/Steve-Rog/Plico/releases/latest):

- **Windows 11:** run the `-setup.exe` installer. It is not code-signed yet, so SmartScreen may
  ask you to confirm (More info → Run anyway).
- **macOS:** open the `.dmg` and drag Plico to Applications. It is not notarized, so the first
  launch of each downloaded version is blocked: System Settings → Privacy & Security → Open
  Anyway. Grant Accessibility when asked (needed to paste); it stays granted across updates.
  To check a download, run `codesign -dr- /Applications/Plico.app`: the requirement must end with
  `certificate leaf = H"7556f2c6b9281e405acb787e3d2e480096d06e13"`.

Plico checks once a day whether a newer version is out and tells you with a notification and a
dot on its tray icon; choose
**Update and restart** (in the notification, the tray menu or Preferences) and it downloads the update, checks its
signature, installs it and restarts. Your history and settings are kept.

## Code signing policy

Free code signing provided by [SignPath.io](https://about.signpath.io/), certificate by
[SignPath Foundation](https://signpath.org/).

- Committers and reviewers: [Steve-Rog](https://github.com/Steve-Rog)
- Approvers: [Steve-Rog](https://github.com/Steve-Rog)

The Windows installer is built from this repository by GitHub Actions
([`release.yml`](./.github/workflows/release.yml)) and is signed only after the maintainer
approves each release. Privacy: see the [privacy policy](./PRIVACY.md).

## Features

- History of text, rich text (HTML / RTF), images, files and folders, with the source app.
- Bottom shelf with square cards tinted by content type; type-to-search with SQLite FTS5; type
  and app filter chips.
- Pinboards (an item can be in several), favorites, items pinned to the top, titles and notes.
- Paste, paste as plain text, Ctrl+1…9 quick paste, multi-select paste, drag out to other apps,
  drag a card onto a pinboard, edit text, undo delete (Ctrl+Z).
- Space preview, rich link previews (never for sensitive items, local addresses or links that
  carry tokens).
- Privacy: password managers and concealed copies are ignored; keys and tokens are detected and
  masked.
- Encrypted `.plicobak` backups; `.ecopastebak` backups and EcoPaste data are imported.
- Interface in Italian, English and Simplified Chinese.

## Development

See the [contribution guide](./CONTRIBUTING.md) and [AGENTS.md](./AGENTS.md). Project status and
next steps: [docs/ROADMAP.md](./docs/ROADMAP.md).

## Credits and license

Plico is a fork of [EcoPaste](https://github.com/EcoPasteHub/EcoPaste) by ayangweb, licensed
under the [Apache License 2.0](./LICENSE); Plico keeps that license. The interface is inspired by
Paste for macOS; Plico is not affiliated with Paste or its makers.
