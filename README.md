<div align="center">
  <img src="./public/logo.png" alt="Plico" width="96" height="96" />

# Plico

**Everything you copy, one keystroke away.**<br />
A Paste-style clipboard manager for Windows 11 and macOS. Local, offline, free, no account.

[![Latest release](https://img.shields.io/github/v/release/Steve-Rog/Plico?style=flat-square&label=release&color=2f7bf6)](https://github.com/Steve-Rog/Plico/releases/latest)
[![Downloads](https://img.shields.io/github/downloads/Steve-Rog/Plico/total?style=flat-square&color=2f7bf6)](https://github.com/Steve-Rog/Plico/releases)
[![CI Windows](https://img.shields.io/github/actions/workflow/status/Steve-Rog/Plico/ci-windows.yml?branch=main&style=flat-square&label=CI%20Windows&logo=windows)](https://github.com/Steve-Rog/Plico/actions/workflows/ci-windows.yml)
[![CI macOS](https://img.shields.io/github/actions/workflow/status/Steve-Rog/Plico/ci-macos.yml?branch=main&style=flat-square&label=CI%20macOS&logo=apple)](https://github.com/Steve-Rog/Plico/actions/workflows/ci-macos.yml)
[![License](https://img.shields.io/github/license/Steve-Rog/Plico?style=flat-square&color=555)](./LICENSE)

**[Website](https://plico-site.vercel.app/)** · **[Download](#download)** · [Features](#features) · [Shortcuts](#keyboard-shortcuts) · [Privacy](./PRIVACY.md) · [Changelog](./CHANGELOG.md)

<br />

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="./docs/images/shelf-dark.jpg" />
  <img src="./docs/images/shelf-light.jpg" alt="The Plico shelf: a row of clipboard cards at the bottom of the screen" width="880" />
</picture>

</div>

## Why Plico

Press **⌥/Alt+Shift+V** and a shelf of cards slides up from the bottom of the screen. Start typing
to search, use the arrows to pick a card, press **Enter**: it is pasted into the app you were
using, which never loses the focus.

- **Free and open source.** Apache-2.0, no subscription, no account.
- **Local and offline.** History, images, settings and backups stay on your computer.
- **Made for Windows 11 too.** The feel of Paste for macOS, on both systems.
- **Private by default.** Password managers and concealed copies are ignored, keys and tokens are
  masked.

<div align="center">
  <img src="./docs/images/demo.gif" alt="Opening the shelf with Alt+Shift+V and pasting a card into the app in front" width="880" />
</div>

## Download

The [official Plico website](https://plico-site.vercel.app/) links directly to the
latest stable installer for each platform. Browse [GitHub Releases](https://github.com/Steve-Rog/Plico/releases)
for earlier versions and release notes.

| System | Installer |
| --- | --- |
| **Windows 11** (x64) | `Plico_<version>_x64-setup.exe` |
| **macOS** (Apple Silicon and Intel) | `Plico_<version>_universal.dmg` |

Plico updates itself: once a day it checks for a new version, then **Update and restart** (in the
notification, the tray menu or Preferences) downloads it, checks its signature and restarts. Your
history and settings are kept.

<details>
<summary><b>First launch on Windows</b>: SmartScreen warning</summary>

<br />

The installer is not code-signed yet, so SmartScreen may ask you to confirm: **More info → Run
anyway**.

</details>

<details>
<summary><b>First launch on macOS</b>: "Open Anyway" and Accessibility</summary>

<br />

Open the `.dmg` and drag Plico to Applications. Plico is not notarized, so macOS blocks the first
launch of each downloaded version: **System Settings → Privacy & Security → Open Anyway**.

Grant **Accessibility** when asked: Plico needs it to paste into other apps. It stays granted
across updates.

To check a download, run `codesign -dr- /Applications/Plico.app`: the requirement must end with
`certificate leaf = H"7556f2c6b9281e405acb787e3d2e480096d06e13"`.

</details>

## Features

### Capture

- Text, rich text (HTML / RTF), code, links, colors, images, files and folders, each with the app
  it came from.
- Code cards show the language and the code in color.
- Text inside images is recognized (OCR), so screenshots are searchable too.

### Find

- Type to search at once, with SQLite full-text search; filter chips for type and app.
- **Space** opens a full preview; links get a rich preview with title and image.

### Paste

- **Enter** pastes, **Shift+Enter** pastes plain text, **⌘/Ctrl+1…9** pastes the nth card.
- **Paste As** (⌥/Alt+Enter or ⌥/Alt+←/→) turns the card to show the result before you paste it, ←/→ change
  the format: one line, clean text, upper / lower / sentence case, links without
  tracking, the text of an image, Markdown, formatted text, colored code, code blocks, indented
  JSON / SQL / XML, code without terminal prompts. A link also shows its QR code, which pastes as an image.
- Multi-select several cards, gathered in a fan in paste order, and paste them, or collect them in a **Paste Stack** and
  paste one after the other.
- Drag cards out into other apps.
- See the whole history from above, grouped by day; open copied ticket numbers in Jira or Linear.

### Organize

- Pinboards with names and colors; an item can be in several. Drag a card onto a pinboard to add
  it.
- Favorites, items pinned to the top, custom titles and notes, text editing.
- Undo a delete with **⌘/Ctrl+Z**.

### Privacy and data

- Password managers and concealed copies are ignored; apps can be excluded; keys and tokens are
  detected and masked: dust covers the card until you hold Space or its eye button to read it.
- Link previews are never loaded for sensitive items, local addresses or links that carry tokens.
- Plico goes online only to check for updates and to load link previews; both can be turned off.
  Read the [privacy policy](./PRIVACY.md).
- Send a text card to another PC or Mac of yours on the same network: paired with a code, encrypted,
  no account or server. Off by default.
- Encrypted `.plicobak` backups. EcoPaste data and `.ecopastebak` backups are imported.
- Interface in Italian, English and Simplified Chinese; light and dark theme.

## Keyboard shortcuts

⌘ on macOS, Ctrl on Windows. The global shortcuts and the ⌘/Ctrl letters can be changed in
Preferences.

| Action | Keys |
| --- | --- |
| Open the shelf | ⌥/Alt+Shift+V (on Windows, optionally Win+V) |
| Search | just type |
| Move between cards | ← → |
| Overview of the whole history | ⌘/Ctrl+↑ or pinch |
| Paste / paste as plain text | Enter / Shift+Enter |
| Paste As… (turns the card) | ⌥/Alt+Enter or ⌥/Alt+←/→ |
| Quick paste the nth card | ⌘/Ctrl+1…9 |
| Preview | Space |
| Multi-select | Shift+← → |
| Next / previous tab (History, Favorites, pinboards) | ⌘/Ctrl+→ / ⌘/Ctrl+← · Tab / Shift+Tab |
| Favorite · pin to top · edit | ⌘/Ctrl+D · ⌘/Ctrl+T · ⌘/Ctrl+E |
| Delete / undo delete | ⌘/Ctrl+Backspace / ⌘/Ctrl+Z |
| Start / end a Paste Stack | ⌥/Alt+Shift+C |
| Preferences | ⌘/Ctrl+, (from the shelf) · ⌥/Alt+X |

## Development

Plico is built with Tauri v2: the logic (capture, SQLite storage, search, windows, keyboard hooks)
is in Rust, the interface in React 19 and Ant Design.

```bash
pnpm install
pnpm tauri dev
```

See the [contribution guide](./CONTRIBUTING.md) and [AGENTS.md](./AGENTS.md). Project status and
next steps: [docs/ROADMAP.md](./docs/ROADMAP.md). Security issues: [SECURITY.md](./SECURITY.md).

## Credits and license

Plico is a fork of [EcoPaste](https://github.com/EcoPasteHub/EcoPaste) by ayangweb, licensed
under the [Apache License 2.0](./LICENSE); Plico keeps that license. The interface is inspired by
Paste for macOS; Plico is not affiliated with Paste or its makers.
