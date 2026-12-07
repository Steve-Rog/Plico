# Contributing to Plico

Thank you for helping improve Plico. This guide covers the project scope,
development setup, architecture boundaries, quality checks, and contribution
expectations for code and documentation changes.

## Project Status

Plico is a fork of EcoPaste 1.1 and takes over its users' data. Changes evolve the current app
directly and include migrations or upgrade handling for existing user data (including data imported
from EcoPaste) when storage, settings, or database contracts change.

## Platform Scope

Plico supports Windows and macOS only. Windows 11 is the main target; macOS code paths stay behind
`#[cfg(target_os = "macos")]` and must keep building.

Linux is not supported, and new code, dependencies, builds, and documentation
should stay focused on macOS and Windows.

## Before You Change Code

Read the [AGENTS.md](./AGENTS.md) first. It is the source of truth for architecture,
platform scope, coding conventions, and quality expectations in this repository.

Respect the current working tree. Do not overwrite or roll back changes you did
not make.

Use single-line Conventional Commits for commit messages, such as `feat:`,
`fix:`, `refactor:`, or `docs:`.

## Architecture

Plico uses a Rust-first Tauri architecture:

- `src-tauri/src/clipboard/` owns clipboard capture, content detection,
  writeback, source apps, resource storage, and loop suppression.
- `src-tauri/src/db/` owns SQLite repositories, models, migrations, and FTS
  search.
- `src-tauri/src/settings/`, `window/`, `shortcut/`, `tray/`, `menu/`,
  `autostart/`, and `backup/` own native behavior and persistent app state.
- `src/` contains the React UI, Ant Design components, UnoCSS styling, Valtio
  UI/settings mirrors, i18n resources, and typed Tauri command wrappers.

The frontend calls Rust through Tauri commands and receives refresh signals
through namespaced events such as `clipboard://updated`, `settings://updated`,
and `window://visibility`.

## Tech Stack

| Area          | Stack                                          |
| ------------- | ---------------------------------------------- |
| Desktop shell | Tauri v2                                       |
| Frontend      | React 19, Ant Design 6, UnoCSS `presetWind4`   |
| State         | Valtio for UI state and settings mirrors       |
| Backend       | Rust, sqlx, SQLite                             |
| Build         | Vite, pnpm                                     |
| Quality       | Biome, TypeScript, rustfmt, clippy, cargo test |

## Getting Started

### Prerequisites

- macOS or Windows.
- Node.js 20 or newer.
- pnpm 10 or newer.
- Rust toolchain from `rust-toolchain.toml` (`1.96.0`, with `rustfmt` and
  `clippy`).
- Native dependencies required by Tauri v2. See the
  [Tauri prerequisites](https://tauri.app/start/prerequisites/) for your
  operating system.

### Install

```bash
pnpm install
```

### Run in Development

```bash
pnpm tauri dev
```

### Build

```bash
pnpm tauri build
```

## Quality Checks

Frontend (Biome, TypeScript, i18n keys, Vitest):

```bash
pnpm check
```

Rust (rustfmt, clippy, unit tests):

```bash
pnpm check:rust
```

These are the gates CI runs on every ready pull request.

Format frontend files:

```bash
pnpm format
```

## Repository Layout

```text
src-tauri/
  src/
    commands/    # Tauri command entry points
    clipboard/   # clipboard read/write, capture, detection, storage
    db/          # SQLite repositories, models, migrations
    settings/    # settings model and persistence
    window/      # window state, positioning, lifecycle
    shortcut/    # global shortcuts
    tray/        # tray menu
    menu/        # item context menus
    backup/      # backup import/export
    i18n/        # Rust-side user-visible text
  migrations/
src/
  commands/      # typed Tauri invoke wrappers
  components/    # shared React components
  constants/     # mirrored cross-layer constants
  hooks/         # shared hooks
  locales/       # it-IT (default), en-US and zh-CN translations
  pages/         # Clipboard, Preference, Preview, ContextMenu
  stores/        # Valtio UI state and settings mirrors
  types/         # TypeScript contract mirrors
```

## AI-Assisted Development

The maintainer works with Claude Code. `AGENTS.md` holds the project rules for any AI tool, and
`.claude/` holds the skills and review agents used day to day; `docs/dev/` has the layer
guidelines they rely on. Contributors may ignore all of it: it is documentation, not a required
workflow. Whoever opens a pull request is responsible for every line in it, generated or not:
read it, run the checks below, and be ready to explain it.

## Contribution Checklist

- Keep business logic, native capabilities, database access, storage, settings
  persistence, and platform integration in Rust unless the existing architecture
  clearly says otherwise.
- Keep React focused on rendering, interaction, UI state, frontend i18n, and
  previews.
- Mirror cross-layer constants in both Rust and `src/constants/` when command
  names, event names, channels, or storage keys are reused across layers.
- Add migrations for released schema changes. Do not edit released migrations in
  place.
- Update `it-IT`, `en-US` and `zh-CN` locale resources for user-facing frontend text
  (`node scripts/qa/check-i18n.mjs` checks they are in sync).
- Use Rust-side `i18n/` for short user-visible native strings such as tray
  labels, native menus, and command-returned toast text.
- Run focused checks for the files you changed, and broaden validation when the
  change touches shared behavior or cross-layer contracts.
