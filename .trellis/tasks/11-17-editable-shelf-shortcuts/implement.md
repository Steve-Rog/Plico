# Implement: editable shelf shortcuts

Work on the Mac; the Windows hook part compiles in CI (`CI Windows`, one run when the PR is
marked ready) and is checked by hand on the PC later.

## Steps

1. **Rust settings** (`cs-rust-backend`)
   - `settings/model.rs`: `ShelfShortcuts` (8 `String` fields, camelCase, `#[serde(default)]`,
     defaults O E M D T Q N P), field `shelf` in `Shortcuts`. One constant list of the 8 ids.
   - `settings/store.rs`: validation in `validate_settings` (one letter or empty, not in
     `C Z F K A V X`, unique); load-time fallback per field for bad hand edits (log warning).
   - `i18n/`: `ShelfShortcutTaken`, `ShelfShortcutReserved` in it-IT / en-US / zh-CN.
   - Tests: defaults, old file without `shelf`, each rejection, fallback on load.
   - Gate: `cargo fmt`, `cargo clippy --all-targets -- -D warnings`, `cargo test --lib`.
2. **Windows hook** (`keyboard/windows.rs`)
   - `AtomicU32` letter mask, `set_shelf_letters(&ShelfShortcuts)`; called at startup and when
     settings change. `ctrl_shortcut_key`: fixed keys + mask letters.
   - Unit test the mask builder (platform-independent helper outside `cfg(windows)` if needed).
   - Gate: clippy for `x86_64-pc-windows-msvc` on the Mac if the target is installed, else CI.
3. **Frontend keymap** (`cs-frontend`)
   - Types for `shortcuts.shelf` in the settings mirror; `shelfKeymap.ts` takes the map
     (`buildCommandLetterActions`), `resolveGroupKey` and N / P handlers use it.
   - `clipboardShortcuts.ts`: keys of editable ids from the mirror; `KeyHint`, context-menu
     hints, cheat sheet follow.
   - Vitest: resolver with a remapped table, fixed keys never shadowed.
4. **Preferences UI** (`cs-frontend`, `cs-i18n`)
   - Single-letter recorder row (fixed ⌘ / Ctrl badge, record, clear, reset), conflict messages
     naming the other action; read-only rows for the fixed keys.
   - Texts in it-IT / en-US / zh-CN; `node scripts/qa/check-i18n.mjs`.
5. **Verify** (`cs-verify`): all static gates; `scripts/build-mac-app.sh`; on a throwaway data
   copy (memory: fake HOME + storage.json dataDir, `open --env`) the user checks AC1–AC5 on
   macOS. Clean-up with `df -h /` before / after.
6. **Review** (`cs-review` + `cs-rust-reviewer`, `cs-react-reviewer` in parallel); fix findings.
7. **Docs**: ROADMAP "Next" item 3, PASTE-PARITY row if any; PR as draft, `gh pr ready` once.

## Rollback points

- After step 1 (settings only, no behavior change): safe to ship alone.
- Steps 2–4 change behavior; revert them together.

## Risky files

- `src-tauri/src/keyboard/windows.rs` (hook latency: no locks, no allocation in the hot path).
- `src/pages/Clipboard/lib/shelfKeymap.ts` (order of checks: fixed keys before the map).
- `src-tauri/src/settings/store.rs` (published data: never rewrite a file on load).
