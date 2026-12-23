# Commands and Events

## Command Registration

Every public Tauri command must be registered in `tauri::generate_handler!` in
`src-tauri/src/lib.rs`, re-exported by `src-tauri/src/commands/mod.rs`, mirrored
in `src/constants/commands.ts`, and wrapped once in `src/commands/index.ts`.

The frontend rule is strict: callers import wrappers from `@/commands`. They do
not call `invoke` directly or import `TAURI_COMMAND` outside `src/commands`.

Reference files:
- `src-tauri/src/lib.rs`
- `src-tauri/src/commands/mod.rs`
- `src/constants/commands.ts`
- `src/commands/index.ts`

## Command Boundary Responsibilities

Commands may:

- Validate external strings, paths, IDs, and enum inputs.
- Acquire `State<DatabaseState>`, `State<SettingsStore>`, resource stores, and
  `AppHandle`.
- Coordinate one-off side effects such as hiding a window before paste.
- Convert repository models into frontend-ready response models.
- Emit events after successful persistence.

Commands should not:

- Open new database connections.
- Reimplement repository filtering or persistence rules inline.
- Let native non-`Send` handles cross an `await`.
- Return raw file names when the frontend needs an absolute path. See
  `get_clipboard_image_path`, `get_clipboard_app_icon_path`, and list item
  enrichment.

Good local examples:
- `commands::clipboard::paste_clipboard_item` forwards to `clipboard::paste`,
  which handles the writeback, hide/resign timing, paste simulation, and reuse
  update.
- `commands::settings::update_settings` applies `SettingsStore::update`, then
  re-registers shortcuts and tray behavior when relevant sections changed.
- `commands::window::open_preference_with_highlight` delegates to the Rust
  pending-slot mechanism instead of asking React to emit into a rebuilding
  window.

## Event Naming and Payloads

Event names use `domain://action`. Keep Rust constants close to emit sites and
mirror them in `src/constants/events.ts`.

Current high-value events:

| Event | Rust Emitters | Frontend Consumers |
| --- | --- | --- |
| `clipboard://updated` | `clipboard::emit_updated` with a typed `ClipboardUpdated` (constant and constructors in `clipboard/updated.rs`; TS mirror `ClipboardUpdatedPayload`) | Clipboard list refresh and deferred reload logic |
| `clipboard-groups://updated` | `commands/clipboard.rs` | Group lists and empty state labels |
| `settings://updated` | `settings::emit_updated` (constant in `settings/mod.rs`) | `src/stores/settings.ts` mirror |
| `window://visibility` | `window/mod.rs` | Clipboard focus/search and dormant refresh gates |
| `window://before-destroy` | `window/lifecycle/mod.rs` | Destroy protection (phases are not broadcast; diagnostics read `get_window_lifecycle_snapshot`) |
| `keyboard://nav` | `keyboard/windows.rs` | `useKeyboardEvent` on Windows clipboard window |
| `backup://received` | `backup/mod.rs` | Preference backup import flow |
| `clipboard://pause` | `clipboard/pause.rs` (payload: `PauseStatus`) | the tray panel, with `get_capture_pause` for the first value |
| `update://available` | `update_notice/mod.rs` (payload: `AvailableUpdate` or `null`) | `useAvailableUpdate` (Preferences update card); the tray menu, icon dot and tooltip read the state directly |
| `update://progress` | `update_notice/mod.rs` (payload: `UpdateProgress` or `null` when no install runs) | `useUpdateProgress` (Preferences update card) |

When adding an event, define the payload shape in Rust and in TypeScript near
the consumer. Prefer small payloads that let the frontend fetch the latest state
with an existing command when payloads would otherwise grow large.

## Error Surface

`src/commands/index.ts` normalizes rejected values into `AppError`, logs through
`@/utils/log`, shows a localized command error toast, and rethrows. Callers
should catch only when they need local control flow, not to show another generic
error toast.

Rust command errors should be user-readable at the message level. Avoid action
prefixes like "save settings failed"; the frontend toast already supplies the
action label from `src/locales/*/commands.json`.

## Contract Checklist

When adding or renaming a command:

- Register it in `src-tauri/src/lib.rs`.
- Export it from `src-tauri/src/commands/mod.rs`.
- Add `TAURI_COMMAND` in `src/constants/commands.ts`.
- Add one wrapper in `src/commands/index.ts` with a command label key.
- Add `commands:labels.*` entries in both `src/locales/zh-CN/commands.json` and
  `src/locales/en-US/commands.json`.
- Update TypeScript types when Rust returns a new shape.

When adding an event:

- Add a Rust constant near the emitter.
- Add `TAURI_EVENT` in `src/constants/events.ts`.
- Define a typed payload at the consuming module.
- Decide whether hidden or dormant windows should process it immediately or
  defer work until `window://visibility`.

## Network Requests Outside Clipboard Content

Only two features talk to the internet: link previews (`clipboard/link_preview/`, triggered by a
copied URL) and self-update (`update_notice/`, a daily `GET` of `updater.json`; the package is
downloaded only when the user chooses to update, and installed only if its minisign signature
matches `plugins.updater.pubkey`). Any new
one follows the update notice's rules: off-switch in settings, disclosed on first run, generic
User-Agent, no clipboard data or identifiers, HTTPS only, capped body, and any URL it later opens
validated in Rust (the frontend never passes it).

LAN sharing is the one approved exception that carries clipboard text: a direct, opt-in,
authenticated transfer to a device the user paired, on the local link only. Manual send is in
place, automatic sharing (per-device opt-in) comes later. It lives in a Rust LAN service (`lan/`) that
owns discovery, pairing, transfers and policy; commands carry only a card ID and a device ID, and
Rust loads the item itself. The rules are in `.claude/skills/cs-security/SKILL.md` (Network).

The Windows update notification uses protocol activation: `update_notice/toast.rs` registers
`plico://` for the current user (`HKCU\Software\Classes\plico`) and the toast opens
`plico://update/open` (click) or `plico://update/install?token=…` (button). Windows starts a
second `Plico.exe` with the link; the single-instance callback hands it to
`update_notice::handle_link_args`. Any program can open such a link, so only a link with the
running process's random token installs (and only the update already found and signed); anything
else opens Preferences. A Plico running as administrator shows the plain notification instead
(the `Plico.exe` a link starts has no administrator rights and cannot reach it). A link launch
never asks for elevation: `admin::handle_startup_auto_elevation` lets it through to a running Plico
it can reach and drops it when the running Plico is elevated (its single-instance mutex cannot be
opened, so it would start a second Plico) or when "Run as administrator" is on and none runs. The
uninstaller deletes the `plico` key. macOS uses the notification plugin's in-process actions.
