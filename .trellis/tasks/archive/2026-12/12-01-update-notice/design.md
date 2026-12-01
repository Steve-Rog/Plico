# Design: update notice

## Rust (`src-tauri/src/update_notice/`)

- `feed.rs` (pure): `Feed { version, date, notes, url, platforms }` from JSON (≤ 64 KiB);
  `evaluate(feed, current: &semver::Version, platform) -> Option<AvailableUpdate>`:
  stable semver only, strictly newer, platform listed, `url` must parse as
  `https://github.com/Steve-Rog/Plico/releases/tag/<tag>` (exact host and path prefix), notes
  trimmed to 500 chars. Unit tests.
- `mod.rs`: `FEED_URL = https://github.com/Steve-Rog/Plico/releases/latest/download/latest.json`.
  reqwest client like link previews (rustls, 10 s timeout, ≤ 5 redirects, https only, no cookies,
  generic UA). `init(app)`: sleep 30 s + 0–270 s jitter, then tick every hour; check when the
  setting is on, onboarding is completed and the planned wall-clock time (`SystemTime`, since
  `Instant` stops while a Mac sleeps) has come: +24 h after an answer, +3 h after a network
  failure. Versions with build metadata or over 32 chars are refused. Result kept in
  `UpdateNoticeState` (Mutex<Option<AvailableUpdate>>); on change emit `update://available`
  (payload: the update or null) and refresh the tray. Setting off → clear + emit.
  Debug builds only: `PLICO_UPDATE_FEED` env overrides the feed URL (http allowed) for tests.
- `commands/update_notice.rs`: `get_available_update` → `Option<AvailableUpdate>`;
  `open_available_update` → opens the stored URL with `tauri-plugin-opener` (no argument).
- Settings: `General.check_updates: bool` (default true, serde `checkUpdates`). The settings
  broadcast already reaches Rust; the scheduler reads `SettingsStore` each tick, and the
  settings-updated hook clears the state when turned off.
- Tray: `build_menu` reads `UpdateNoticeState`; when set, adds "Scarica Plico X" above the
  version item. i18n key `TrayKey::DownloadUpdate` ("Scarica Plico") followed by the version.
  The menu is rebuilt on the main thread (`run_on_main_thread`).

## Frontend

- Constants: command and event names in `src/constants/`.
- Preferences: `PreferenceUpdateCard` above the storage panel in the sidebar; reads
  `update_notice_get` on mount, listens to `update://available`. Button calls `update_notice_open`.
- Preferences row `control.checkUpdates` (switch, path `general.checkUpdates`).
- Onboarding done step: one note line under the cards.

## Release workflow

- After building: write `latest.json` with `node` (version = tag without `v`, ISO date, notes, URL of the tag page,
  `platforms: ["windows"]`), attach it with the installer; `--prerelease` when the tag has a
  `-suffix`.

## Compatibility

- New settings key, default true; old `update` key still ignored and dropped (existing test).
- No schema change, no migration.
