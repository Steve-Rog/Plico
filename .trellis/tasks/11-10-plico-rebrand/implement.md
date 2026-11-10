# Implement — Rebrand EcoPaste to Plico

Order matters: migration lands in the same change as the identifier switch, never after it.
Each step ends with its own commit on `main` (user's choice for this repo), gates green.

## 1. Data migration (Rust, no visible change yet)
- [ ] `core/legacy_migration.rs`: `migrate_legacy_data(app)` per design (staging dir, `VACUUM INTO`
      for the DB, recursive copy of `config/ state/ resources/ storage.json`, rewrite `storage.json`
      when it points to the old default dir, atomic rename).
- [ ] Pure helpers take paths, not `AppHandle`, so they are unit-tested with temp dirs:
      fresh user (no old dir) · already migrated · normal copy (DB rows, settings, images identical) ·
      custom data dir kept · failure mid-copy leaves no `new_env` and no staging · old dir untouched
      (hash every file before/after).
- [ ] Call it from `lib.rs` setup before the first `app_data_dir` use; on error show a native dialog
      and exit.
- [ ] Legacy login item + `EcoPasteAdmin` removal (best effort, logged).
- [ ] Constants: `LEGACY_IDENTIFIER = "com.ayangweb.eco-paste"` in one place.
- Commit: `feat: migrate ecopaste data into the plico data dir on first launch`

## 2. Identifier and names (config + Rust)
- [ ] `tauri.conf.json` / `.macos` / `.windows`: `identifier` `app.plico`, `productName` Plico,
      `mainBinaryName` Plico, window titles, `shortDescription`, `copyright`, backup association.
- [ ] `admin.rs`: early path from the identifier constant, `PlicoAdmin`, `--plico-admin-restarted`.
- [ ] `core/paths.rs`: `CUSTOM_DATA_DIR_NAME = "PlicoData"` (existing custom dirs keep working through
      `storage.json`).
- [ ] Backup: export `.plicobak`, import both; i18n error text.
- [ ] Saved image filename prefix, autostart test fixtures, Rust i18n texts (it, en, zh).
- Commit: `feat: rename the app to plico with identifier app.plico`

## 3. Frontend texts
- [ ] `index.html` title; all `src/locales/{it-IT,en-US,zh-CN}` strings naming EcoPaste.
- [ ] `node scripts/qa/check-i18n.mjs`; grep the locales for `EcoPaste` → zero.
- Commit: `feat: show plico in every user-visible text`

## 4. Graphics
- [ ] `src-tauri/assets/logo.png`, `logo-mac.png` from the kit; `scripts/buildIcon.ts` then copies the
      kit's `plico.ico` / `plico.icns` over the generated ones.
- [ ] Tray: `tray-mac.ico` (template black glyph), `tray.ico` (white glyph).
- [ ] `public/logo.png`, `logo-mac.png`, `favicon.ico`.
- [ ] Check every `<img src="/logo*.png">` site renders at its size (header 20 px, cards, onboarding).
- Commit: `feat: use the plico icon set for app, tray and in-app logos`

## 5. Verify (cs-verify) on macOS
- [ ] Gates: `pnpm exec biome check src`, `pnpm tsc`, `node scripts/qa/check-i18n.mjs`,
      `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test --lib`.
- [ ] Release build → `Plico.app`. With the current EcoPaste test data on this Mac: launch, history
      and settings present, old folder hashes unchanged, second launch does not re-copy.
- [ ] Look at: Dock icon, menu-bar icon (light and dark menu bar), shelf, onboarding, preferences,
      tray menu, About, backup export name.
- [ ] Grant the permission to Plico; paste works.
- [ ] Windows: cannot build here — list what to check on the PC in ROADMAP handover (installer name,
      `Plico.exe`, migration of the real data, old login item and `EcoPasteAdmin` gone, tray icon on
      light and dark taskbar).

## 6. Docs
- [ ] ROADMAP: M1 rebranding done (or partly), handover for Windows check; PASTE-PARITY if relevant;
      AGENTS.md / README name where it describes the product.

## Rollback points
- After 1: harmless. With the old identifier, the legacy dir and the current dir are the same
  folder, so `new_env` already exists and the migration skips.
- Steps 1+2 are pushed together. Steps 3–4 are independent and can be reverted alone.
