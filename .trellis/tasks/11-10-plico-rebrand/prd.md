# Rebrand EcoPaste to Plico

## Goal

The app the user sees is called Plico, uses the Plico identity kit (`branding/plico/`), and keeps every
user's existing history, settings and images after the switch. Nothing visible says "EcoPaste" any more.

## Decisions (from the user, 2026-11-10)

- Bundle identifier: `app.plico` (was `com.ayangweb.eco-paste`).
- Existing data is migrated automatically on first launch; the old folder is left untouched as a backup.
- Scope: everything the user sees. Internal names (Rust crate `eco_paste_lib`, npm package `eco-paste`,
  Trellis tasks, skills, upstream changelogs) stay as they are.

## Requirements

### Name and identity
- Product name `Plico`: window titles, `index.html` title, tray tooltip and menus, native context menus,
  onboarding, preferences, update page, toasts, error messages shown to the user.
- Windows executable `Plico.exe`, macOS bundle `Plico.app`, installer and Start menu entry "Plico".
- Bundle identifier `app.plico` in `tauri.conf.json` and the per-platform configs; backup file
  association identifier `app.plico.backup`.
- Copyright / publisher no longer name the upstream author as the owner of this product (keep the
  Apache-2.0 attribution in `LICENSE` / `NOTICE` / README credits).
- All user-visible strings updated in it-IT, en-US and zh-CN.

### Graphics
- App icon from `branding/plico/` on both platforms (Dock, taskbar, installer, Alt+Tab, About).
- Tray / menu-bar icon from `branding/plico/icons/tray/`: template glyph on macOS, an icon that reads on
  both light and dark taskbars on Windows.
- In-app logos (shelf header, cards fallback, onboarding, preferences sidebar, update page, favicon) use
  the Plico mark.
- Brand colors from `branding/plico/tokens/` only where the UI shows the brand (logo areas, onboarding
  accent). The shelf's antd theme is not restyled in this task.

### Data migration (published-data contract)
- On first launch of Plico, if Plico has no data for the current environment (`prod` / `dev`) and the
  old EcoPaste location has data, copy it: database (with WAL/SHM), `config/`, `state/`, `resources/`,
  and `storage.json`.
- A custom data directory chosen in EcoPaste keeps working: its `storage.json` path and identity file are
  still accepted.
- The old folder is never modified or deleted.
- The copy is all-or-nothing: an interrupted or failed copy leaves no half-populated Plico folder, and
  the next launch retries.
- The database copy is consistent even if EcoPaste is still running (snapshot, not a raw file copy of a
  database being written).
- Logs, WebView caches and the macOS accessibility permission are not migrated (permission must be
  granted again to Plico; onboarding already asks).

### Leftovers of the old app
- Plico removes the old "EcoPaste" launch-at-login entry when it migrates, so two clipboard managers do
  not start at login. Plico's own entry follows the migrated setting.
- Windows: the old "EcoPasteAdmin" scheduled task is removed at migration; Plico creates its own
  (`PlicoAdmin`) if "run as administrator" is on.
- Backups: Plico exports `.plicobak`; it still imports `.ecopastebak` files. The file format itself is
  unchanged.

## Acceptance Criteria

- [x] No user-visible "EcoPaste" in the running app on macOS (shelf, tray, menus, onboarding,
      preferences, dialogs, About, notifications) — checked by searching the locale files and Rust i18n,
      and by looking at each screen.
- [ ] Windows build produces `Plico.exe` and an installer named Plico; macOS build produces `Plico.app`.
- [x] App, tray and in-app icons are the Plico ones on macOS (checked by the user 2026-11-10). Windows: pending.
- [x] With an existing EcoPaste data folder and no Plico folder, first launch shows the same history,
      favorites, pinboards, settings and images; the old folder's files are byte-identical afterwards.
- [x] Second launch does not copy again; deleting Plico's folder and relaunching copies again.
- [x] Simulated failure halfway through the copy leaves no Plico data folder; next launch succeeds.
- [ ] Old "EcoPaste" login item is gone after migration; Plico's follows the setting.
- [x] `.ecopastebak` from EcoPaste imports into Plico; export writes `.plicobak`. (Test `ecopaste_backup_passes_the_import_pipeline`: plain and encrypted EcoPaste backups pass every import step before the merge; not clicked through the UI.)
- [x] Gates green: biome, tsc, i18n check, cargo fmt, clippy `-D warnings`, cargo test (with new tests
      for the migration).

## Out of scope

- Renaming the Rust crate, npm package, internal comments, Trellis/skill files, upstream changelogs.
- Updater channel and code signing (separate decisions, M1/M7).
- Restyling the shelf theme to the Plico palette.
- Moving the GitHub repository name.
