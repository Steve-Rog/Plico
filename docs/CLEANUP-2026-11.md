# Code cleanup audit (2026-11-12, Mac)

Audit of `main` at `7161dbd` for EcoPaste / OpenPaste leftovers, dead code, sloppy code and file
size. Found with `grep`, the Rust compiler, Biome and small one-off scripts (no new tools).
Rule for every slice: **no behavior change**, no released migration or data format touched.

Legend for the action column: **keep** (stays as is), **fix** (done in this branch),
**follow-up** (listed, not done here).

## 1. EcoPaste / OpenPaste / ayangweb names

`grep -rniE "ecopaste|eco-paste|eco_paste|openpaste|ayangweb" src src-tauri/src`: 72 matches in
17 files. The attribution "Based on EcoPaste by ayangweb (Apache-2.0)" lives in
`src-tauri/tauri.conf.json` (`bundle.copyright`, shown in the macOS About panel), README and
CONTRIBUTING; it stays.

| Where | Matches | Category | Action |
|---|---|---|---|
| `src-tauri/src/core/legacy_migration.rs` | 17 | data contract: `com.ayangweb.eco-paste` → `app.plico` migration | keep |
| `src-tauri/src/core/paths.rs:38-44` | 3 | data contract: `.ecopaste-storage.json`, `EcoPasteData` | keep |
| `src-tauri/src/admin.rs:23` | 1 | data contract: old `EcoPasteAdmin` scheduled task (Windows) | keep |
| `src-tauri/src/backup/mod.rs` (3, 33, 36, 259, 410, tests) | 10 | data contract: `.ecopastebak`, `ECOPASTEBAK1`, EcoPaste backup test | keep |
| `src/constants/backup.ts:8` | 1 | data contract: `ecopastebak` extension | keep |
| `src-tauri/src/commands/backup.rs:78`, `src/pages/Preference/components/settingControls/ActionControl.tsx:269` | 2 | doc comments on the `.ecopastebak` import | keep |
| `src-tauri/src/commands/onboarding.rs` (575-649, tests 1081-1119) | 22 | data contract: EcoPaste v1 import paths (`com.ayangweb.EcoPaste`, `EcoPaste*.db`) | keep (logic placement: see §4) |
| `src-tauri/src/commands/storage.rs:657,666` | 2 | test of the `.ecopaste-storage.json` manifest | keep |
| `src/commands/index.ts:463` | 1 | doc of `detectLegacyData` | keep |
| `src-tauri/src/i18n/{it_it,en_us,zh_cn}/commands.rs:15,22,41` | 9 | user-visible, names the app the user imports from (import error, backup picker, no DB found) | keep |
| `src/locales/{en-US,zh-CN}/onboarding.json:34` | 2 | user-visible, names the old app on the import step (it-IT says "vecchia cartella dati") | keep |
| `src-tauri/src/db/items.rs:465` | 1 | cosmetic: "Paste/OpenPaste-style" in a comment | fix |
| `src-tauri/src/clipboard/trash.rs:1` | 1 | cosmetic: "Paste / OpenPaste-style" in a comment | fix |

Nothing persisted needs renaming: every persisted EcoPaste name is a contract listed in AGENTS.md.

## 2. Dead code

### Rust `allow(dead_code)` / `allow(unused…)` (9)

| Where | Finding | Action |
|---|---|---|
| `db/apps.rs:16` `find_app_by_id` | only tests call it | fix: `#[cfg(test)]` |
| `db/items.rs:349` `delete_items` | only its own test calls it | fix: remove with its test |
| `clipboard/storage.rs:43` `StoredImage::content_digest` | only tests read it (the digest is the file name stem) | fix: remove the field, tests use the file name |
| `menu/clipboard_item.rs:508,554` `allow(unused_variables)` | `app` is unused on Windows only | fix: `cfg_attr(not(target_os = "macos"), …)` |
| `window/mod.rs:4` `slide` | used by macOS only, Windows slide is a TODO | keep (already scoped by `cfg_attr`) |
| `drag_out/tracker.rs:20,208,211` | fields read by one platform only | keep (already scoped by `cfg_attr`) |

### Tauri commands registered but never invoked from `src/` (9)

`lib.rs` registers 96 commands, `src/constants/commands.ts` lists 88. Never invoked by the
frontend: `read_clipboard`, `get_clipboard_image_path`, `get_clipboard_app_icon_path`,
`get_file_icon_path`, `list_clipboard_apps`, `get_clipboard_item`, `update_clipboard_item_group`
(`commands/clipboard.rs`), `toggle_window`, `position_window` (`commands/window.rs`). The
underlying `window::*` functions stay (shortcuts and paste use them); `get_clipboard_item` stays
as a plain function (`update_clipboard_item_text` reuses it).
`set_clipboard_window_auto_hide_suspended` looked unused to a first scan but is called by the
pinboard dialog (its `TAURI_COMMAND` entry spans two lines): it stays.
Action: **fix**, unregister and delete the wrappers (less IPC surface, same behavior), plus the
three unused `TAURI_COMMAND` constants (`GET_CLIPBOARD_IMAGE_PATH`, `GET_CLIPBOARD_ITEM`,
`UPDATE_CLIPBOARD_ITEM_GROUP`). The compiler then flagged what only those commands used:
`db::apps::list_apps_by_ids`, `db::items::update_item_group` (+ its test), the `PinboardMissing`
i18n key, three `clipboard::` re-exports; all removed.

### Frontend

| Where | Finding | Action |
|---|---|---|
| `src/commands/index.ts` `getAutostart` | never called; with it `get_autostart` has no caller | fix: remove wrapper, constant, Rust command, `autostart::is_enabled` and the `loadAutostart` label |
| `src/commands/index.ts` `getUpdateStatus` | never called | removed 2026-11-14 (`/update` stays with the gated updater, M7) |
| `src/hooks/useWindowLifecycle.ts` | hook never used | fix: remove |
| `src/stores/windowLifecycle.ts` | only the unused hook read the state it mirrors from `window://lifecycle` | fix: remove the store and its import in `App.tsx` (the Rust emit was dropped 2026-11-14) |
| `src/constants/urls.ts` `SVG_ICON_HELP_URL` | never used | fix: remove |
| `src/constants/{commands,events}.ts` `TauriCommand`, `TauriEvent` types | never used | fix: remove |
| locale keys (all three locales) | `clipboard:groups.iconHelp`, `clipboard:groups.uploadSvg`, `commands:labels.moveToGroup`, `commands:messages.deleted`, `common:actions.open`, `common:app.tagline`, `onboarding:actions.close`, `onboarding:steps.*`, `onboarding:legacyImport.summary.itemUnit`, `commands:labels.loadAutostart`, `onboarding:legacyImport.importSummary`, `onboarding:legacyImport.safeNote`, `onboarding:legacyImport.summary.detected`, `onboarding:legacyImport.summary.importable`, `preferences:backup.received.*`, `preferences:schema.numberSuffixes.gb` | fix: remove (each checked by hand against literal and template-built keys) |

### Dependencies

npm: every dependency is imported or used by a script / UnoCSS preset (`@iconify-json/*`, `sass`,
`tsx`, `npm-run-all`). Cargo: every crate in `[dependencies]` is used. Nothing to remove.

## 3. Sloppy code

| Where | Finding | Action |
|---|---|---|
| `src/utils/cn.ts:10`, `src/hooks/useClipboardItems.ts:43`, `src/commands/index.ts:1221-1222`, `src/pages/Clipboard/components/ShortcutList.tsx:33,41` | implicit-return arrow functions (the only 6 in `src/`) | fix |
| `src/pages/Clipboard/components/List.tsx:1537` | `=== undefined` value check | fix: `void 0` |
| `.then()` chains, bare `console.*`, `getCurrentWindow()` | none (`utils/log.ts` fallback is the logger itself) | keep |
| `src-tauri/src/commands/drag.rs:240-290` | drag ghost labels hard-coded per language (incl. zh text) instead of `i18n/` | fix: `i18n` keys |
| Chinese text elsewhere | only zh locales, zh i18n and test data | keep |
| `clipboard/{storage,app_store,file_icon_store}.rs` | `blake3_hex` + `write_if_absent` copied three times | fix: one shared helper |
| `clipboard/{read,write,storage}.rs` | `clip_err` copied three times | fix: one helper |
| `commands/{settings,storage}.rs`, `backup/mod.rs` | `emit_settings_updated` copied three times; `"settings://updated"` / `"clipboard://updated"` declared in 4 places and written inline in `backup/mod.rs:1533,1545` | fix: one constant each, one helper |
| `commands/drag.rs:386`, `clipboard/ingest.rs:40` | `current_platform()` copied | fix: `Platform::current()` |
| `src/components/ClipboardGroup{Icon,Modal}` | `isCustomSvgIcon` copied | fix: one export |
| `src/pages/Preview/components/PreviewContent.tsx:390`, `src/pages/Preference/utils/storageUsage.ts:11` | identical `formatBytes` | fix: one helper in `utils/` |
| `src/pages/Preview/{geometry,layout}.ts` | identical `clamp` | fix: one export |
| `src/hooks/{useKeyboardEvent,useClipboardWindowEditableFocus}.ts` `findEditableElement` | same name, different rules | keep (merging would change behavior) |
| `src/pages/Update/index.tsx:370` `formatBytes` | different format (B/KB/MB) | keep, goes with the `/update` follow-up |
| `window/preview.rs:242`, `window/mod.rs:334`, `db/models.rs:112`, `commands/clipboard.rs:903` | history comments ("no longer …") | fix: describe the current behavior |
| `menu/clipboard_item.rs:298,319,323,480` | `lock().unwrap()` on a runtime path (macOS menu) | fix: recover a poisoned lock like the drag tracker |
| `expect("… poisoned")` in settings / shortcut / hooks, `expect` on constant regexes | deliberate (poisoned lock = earlier panic; regexes are literals) | keep |
| doc comments broken mid-sentence by the translation pass (e.g. `commands/clipboard.rs:410-418`) | cosmetic | follow-up: reflow when the file is touched |
| ~240 Rust functions without `///` | most are obvious one-liners | follow-up: add docs when touching a module |

## 4. Size

| File | Lines | Proposal | Action |
|---|---|---|---|
| `src-tauri/src/commands/clipboard.rs` | 2169 | pinboard commands → `commands/groups.rs` | fix |
| | | `paste_clipboard_item(s)` flow (hide / resign key, ⌘V, restore key) → `clipboard/paste.rs`, commands stay thin | fix |
| | | list / preview view building (`attach_*`, `compute_available_actions`) → `clipboard/view.rs` | fix (round 2: 1493 → 757 lines) |
| `src/pages/Clipboard/components/List.tsx` | 1939 | extract ring placement, wheel scroll, multi-select into hooks | follow-up (shelf keyboard paths, needs Windows check) |
| `src-tauri/src/backup/mod.rs` | 1838 (250 tests) | container format / crypto vs import-merge | fix (round 2: `container.rs` 457, `merge.rs` 535, `mod.rs` 876 incl. tests) |
| `src-tauri/src/db/items.rs` | 1788 (1020 tests) | code part is 765 lines | keep |
| `src/commands/index.ts` | 1664 | split by domain behind the same `@/commands` entry | fix (round 2: `clipboard`, `data`, `onboarding`, `settings`, `update`, `window`, `types`, `core`; largest 518 lines) |
| `src/pages/Preference/config/preferenceSchema.ts` | 1045 | one file per tab | fix |
| `src-tauri/src/commands/onboarding.rs` | 1164 | legacy data detection / import logic → `core/legacy_import.rs` (thin commands) | fix (round 2: 1163 → 112 lines) |

## 5. Bundle split (round 2)

Every window loaded one 1.82 MB JS chunk (586 kB gzip), so the shelf parsed Preferences,
Onboarding, Preview and Update too. `src/router/index.ts` now keeps the shelf route in the entry and
loads every other page with the router's `lazy`.

| | Before (`d6160d5`) | After |
|---|---|---|
| Entry chunk | 1,822.8 kB (586.5 kB gzip) | 1,331.4 kB (438.5 kB gzip) |
| Page chunks | none | Preferences + Onboarding shared 377.8 kB, Preview 56.2 kB, Update 22.0 kB, others < 18 kB |
| Plico RSS 15 s after launch | 106.1 / 106.8 MB | 104.4 / 104.8 MB |
| Shelf WebContent RSS | 105.1 / 98.7 MB | 95.9 / 94.8 MB |
| Shelf WebContent CPU to idle | 0.59 / 0.46 s | 0.45 / 0.40 s |

Two launches each, signed release builds, `ps -o rss,time`. The shelf webview is created hidden at
launch, so the bundle cost is paid at launch and the first ⌘⇧V shows an already-loaded page (no
visible change). What is left in the entry is what the shelf itself uses: antd (~690 kB of
source), react-dom, react-router, motion, @tauri-apps/api, DOMPurify (pinboard SVG icons),
virtuoso. No `manualChunks`: in a local Tauri app vendor chunks only add requests.

## 6. Not compiled on this Mac

Windows-only code (`cfg(target_os = "windows")`) is not built here. Files touched only for
renames / text: listed in the PR.
