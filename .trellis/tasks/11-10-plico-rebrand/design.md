# Design — Rebrand EcoPaste to Plico

## Where the names live today (research, 2026-11-10)

368 case-insensitive matches of `ecopaste|eco-paste|eco_paste` outside `branding/`. Relevant ones:

| Area | Today | After |
|---|---|---|
| `tauri.conf.json` | `productName` EcoPaste, `identifier` com.ayangweb.eco-paste, window `title` EcoPaste, `shortDescription`, `copyright` ayangweb, file association `com.ayangweb.eco-paste.backup` | Plico, `app.plico`, Plico, `app.plico.backup`; add `mainBinaryName: "Plico"` |
| `tauri.macos.conf.json`, `tauri.windows.conf.json` | `identifier` com.ayangweb.eco-paste | `app.plico` |
| `Cargo.toml` `[package] name = "EcoPaste"` | binary name | unchanged (`mainBinaryName` renames the shipped binary) |
| `index.html` `<title>` | EcoPaste | Plico |
| `src/locales/*/*.json` | ~11 files, logo alt, onboarding, backup dialogs, permission hints | Plico |
| `src-tauri/src/i18n/` | tray / menu / toast texts | Plico |
| `core/paths.rs` | `CUSTOM_DATA_DIR_NAME = "EcoPasteData"`, identity file `.ecopaste-storage.json` | new custom dirs `PlicoData`; identity filename unchanged (internal, already on users' disks) |
| `admin.rs` (Windows) | `TASK_NAME = "EcoPasteAdmin"`, `--ecopaste-admin-restarted`, early path `%LOCALAPPDATA%/com.ayangweb.eco-paste` | `PlicoAdmin`, `--plico-admin-restarted`, early path from the identifier constant |
| `autostart/mod.rs` | entry name = `package_info().name` (productName) | becomes "Plico" automatically; legacy "EcoPaste" entry removed by migration |
| `backup/mod.rs` | `BACKUP_EXTENSION = "ecopastebak"`, magic `ECOPASTEBAK1`, "不是有效的 EcoPaste 备份文件" | export `plicobak`, accept both extensions; magic unchanged; message via i18n |
| `commands/clipboard.rs:895` | saved image name `EcoPaste-image-…png` | `Plico-image-…png` |
| `src-tauri/assets/` | `logo.png`, `logo-mac.png` (source for `pnpm build:icon`), `tray.ico`, `tray-mac.ico` | Plico PNGs / tray glyphs |
| `public/` | `logo.png`, `logo-mac.png`, `favicon.ico` | Plico |

Temp-file prefixes in tests (`ecopaste-ingest-…`) and code comments stay (internal).

## Data directory and why migration is needed

`core::paths::bootstrap_dir` = `app_local_data_dir()/<env>` where `app_local_data_dir` is derived from
the identifier:
- macOS `~/Library/Application Support/com.ayangweb.eco-paste/prod`
- Windows `%LOCALAPPDATA%\com.ayangweb.eco-paste\prod`

Inside: `storage.json` (manifest; may point to a custom data dir), `db/clipboard.db(+-wal,-shm)`,
`config/settings.json`, `state/`, `resources/` (images, app icons). On Windows the same root also holds
`logs/` and `EBWebView/` (WebView2 profile) — not copied.

Changing the identifier to `app.plico` makes Plico look in a new, empty place. Without migration the
user starts with an empty history.

## Migration design (`core/legacy_migration.rs`, Rust)

Runs in `setup`, before anything resolves `app_data_dir` (settings store, DB pool, window state,
asset scope). The log plugin may already have created `<new root>/logs`, so the "already migrated" test
looks at `<new root>/<env>`, not the root.

```
legacy_root = app_local_data_dir().parent() / "com.ayangweb.eco-paste"   // same base dir, old name
new_env     = app_local_data_dir() / <env>
old_env     = legacy_root / <env>

if new_env exists            -> skip (already migrated or fresh Plico data)
if old_env missing           -> skip (new user)
staging = app_local_data_dir() / ".<env>.migrating"   (remove leftovers first)
copy old_env -> staging:
   storage.json, config/, state/, resources/  : plain recursive copy
   db/clipboard.db                             : `VACUUM INTO staging/db/clipboard.db` on a read-only
                                                 connection to the old DB (consistent snapshot, works
                                                 while EcoPaste runs, no WAL/SHM to copy)
if storage.json points to the old default dir (old_env) -> rewrite it to point to new_env
if storage.json points to a custom dir                  -> keep it (custom dir is shared, identity
                                                           file unchanged); copy nothing else of the
                                                           custom dir
rename staging -> new_env   (atomic on the same volume)
remove legacy login item; on Windows remove `EcoPasteAdmin` task
log one INFO line with counts; never touch old_env
```

Failure anywhere before the rename: delete the staging folder and stop startup with a native error
dialog ("Plico could not import your EcoPaste data: <reason>. Your old data is untouched.") and exit.
Continuing with an empty folder is not an option: it would create `new_env` and the next launch would
never retry. Because only the final rename creates `new_env`, a crash or kill mid-copy also leaves
nothing behind and the next launch starts over.

`dev` builds use the same code with `<env> = dev`, so it can be tested without touching `prod`.

### Legacy leftovers
- Login item: `auto-launch` crate keyed by app name. Build a second `AutoLaunch` with name "EcoPaste"
  and the old exe path, call `disable()` if `is_enabled()`. macOS: LaunchAgent / login item named
  EcoPaste. Errors are logged, not fatal.
- Windows scheduled task `EcoPasteAdmin`: `schtasks /Delete /TN EcoPasteAdmin /F`, only if it exists.
  Not fatal.

## Backup compatibility
- `BACKUP_EXTENSION = "plicobak"`, new `LEGACY_BACKUP_EXTENSION = "ecopastebak"`.
- Import dialog filter lists both; `normalize_backup_path` adds `.plicobak` only on export.
- Magic bytes and format unchanged, so files are interchangeable.
- Error text "not a valid backup" moves to Rust i18n (`i18n/`), named Plico.

## Icons
- `branding/plico/icons/png/dark/plico-1024.png` → `src-tauri/assets/logo.png` and `logo-mac.png`
  (source for `pnpm build:icon`, which generates `src-tauri/icons/`). macOS uses the same dark tile
  (the kit's macOS iconset is the dark master).
- Prefer the kit's hand-made `icons/windows/plico.ico` and `icons/macos/plico.icns` over regenerated
  ones: `build:icon` then copies them over `src-tauri/icons/icon.ico` / `icon.icns` (script change).
- Tray: macOS `tray-mac` ← `icons/tray/plico-black-*.png` as template (black glyph, alpha only);
  Windows `tray.ico` ← `icons/tray/plico-white.ico` (Windows 11 taskbar default is dark; a light-theme
  variant can follow later — noted as a risk).
- `public/logo.png`, `public/logo-mac.png` ← dark 512 PNG; `public/favicon.ico` ← kit favicon.

## Compatibility and rollback
- Identifier change is one-way for users: once Plico has its folder, going back to an EcoPaste build
  shows the old (frozen) EcoPaste data. Acceptable: no public release of this fork yet.
- Rollback of the code: revert the commits; data folders are independent, nothing is lost.
- macOS TCC: permissions are per identifier; Plico asks again (onboarding covers it).

## Not chosen
- Renaming the crate / npm package: large diff, painful upstream merges, no user benefit.
- Moving (not copying) the old folder: loses the safety net if migration misbehaves.
- Keeping `com.ayangweb.eco-paste`: user wants a clean brand; easier now than after a release.
