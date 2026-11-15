# Implement — Paste Stack

Order: each step builds and passes its gates before the next. One feature commit at the end
(or one per slice if the diff grows), Conventional Commits.

## 1. Rust core
- [ ] `paste_stack/state.rs` + unit tests (push dedupe, reverse, remove, pop order, stop clears).
- [ ] `settings::Shortcuts` `paste_stack` / `paste_stack_next` + test: pre-stack settings JSON
      keeps its values and gets the defaults.
- [ ] `keystroke::wait_modifiers_released` (macOS flags poll, Windows `GetAsyncKeyState` + Alt
      menu mask key).
- [ ] `paste_stack/mod.rs` (managed state, toggle / start / stop / add / on_captured / remove /
      reverse / clear / paste_next / snapshot_view, event emit).
- [ ] `shortcut::apply` + `handle_event` for both actions.
- [ ] Watcher calls `paste_stack::on_captured`.
- [ ] `commands/paste_stack.rs` + registration in `lib.rs` + constants.
- [ ] `ClipboardMenuAction::AddToPasteStack` + Rust i18n labels (macOS menu, Windows webview menu).
- [ ] Tray item.
- Gate: `cargo fmt`, `cargo clippy --all-targets -- -D warnings`, `cargo test --lib`.

## 2. Panel window
- [ ] `window/paste_stack.rs` (builder, macOS NSPanel non-key, Windows no-activate topmost,
      placement on the cursor monitor), descriptor entry.
- [ ] Drag tracker: drop onto the panel frame adds the item.

## 3. Frontend
- [ ] `types/settings.ts`, `constants/commands.ts`, `constants/events.ts`, `constants/windows.ts`,
      `commands/pasteStack.ts`.
- [ ] Route `/paste-stack` + `pages/PasteStack` (rows, empty state, Reverse / Clear / Close).
- [ ] Shelf `Header` button + `usePasteStackStatus`.
- [ ] `useItemActions` `addToPasteStack` (multi-selection aware).
- [ ] Preferences shortcut rows + conflicts + icons; shelf shortcut list if it lists globals.
- Gate: `pnpm lint`, `pnpm exec tsc --noEmit`, `pnpm test`.

## 4. i18n
- [ ] it-IT / en-US / zh-CN keys (frontend JSON + Rust `i18n/`), `node scripts/qa/check-i18n.mjs`.

## 5. Verify (`cs-verify`)
- [ ] `df -h /` before.
- [ ] `scripts/build-mac-app.sh` in this worktree; throwaway HOME + data copy (`prod/storage.json`
      `dataDir` rewritten); `ps -axo pid,command | grep -i "[p]lico"` before quitting any Plico;
      launch with `open -n --env HOME=...`.
- [ ] Main path: ⌥⇧C, copy 3 lines in TextEdit, ⌥⇧N ×3 into TextEdit, panel closes; Reverse,
      remove, Clear, Close; menu "Add", multi-select add, drag onto panel; shelf button; tray item;
      light + dark. User looks and tries.
- [ ] Relaunch the user's Plico; delete throwaway data, `src-tauri/target` of this worktree after
      the PR is open; `df -h /` after.

## 6. Review + docs
- [ ] `cs-review` with `cs-rust-reviewer`, `cs-react-reviewer`, `cs-security-auditor` in parallel;
      fix findings.
- [ ] `docs/PASTE-PARITY.md` row → ✅ (macOS checked, Windows pending), `docs/ROADMAP.md` section
      with what was checked and the PC checks: ⌥⇧C / Alt+Shift+C toggle, Alt+Shift+N in Notepad
      and Word (no menu bar activation, focus kept), panel clicks without focus change, drag onto
      the panel, elevated app limitation.
- [ ] Commit, push, PR; message the coordinator with the PR link. No merge.

## Rollback points
- After step 1 the feature is reachable only by shortcut; reverting the commit removes it fully
  (settings fields are ignored by older builds).
