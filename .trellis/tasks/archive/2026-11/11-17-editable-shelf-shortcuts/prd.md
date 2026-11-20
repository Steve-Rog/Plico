# Editable shelf shortcuts

## Goal

Let the user change the keys of the shelf's own ⌘/Ctrl actions from Preferences → Scorciatoie,
where they are listed read-only today (task `11-11-shelf-shortcuts-preferences`, ROADMAP "Next"
item 3). Decisions below were taken with the user on 2026-11-17.

## Background (from the code, 2026-11-17)

- One text table of the clipboard-window shortcuts: `src/constants/clipboardShortcuts.ts`
  (`CLIPBOARD_SHORTCUTS`), feeding the Preferences list and the vertical list's cheat sheet.
- The bindings are hard-coded: `src/pages/Clipboard/lib/shelfKeymap.ts`
  (`COMMAND_LETTER_ACTIONS`: d e m o t; `resolveGroupKey`: q) and, for N / P, the handlers in
  `List.tsx` / `Group.tsx` / `Header.tsx` and the `KeyHint`s.
- Windows: the shelf never takes focus; the low-level hook (`src-tauri/src/keyboard/windows.rs`,
  `ctrl_shortcut_key` at line 172) forwards only a fixed set of Ctrl+keys (c z d e f k m n o p q
  t "," 0–9 Enter Backspace Delete). Any other Ctrl+key reaches the app behind.
- Global shortcuts are already editable (`src/components/ShortcutRecorder`,
  `ShortcutRecorderControl.tsx`, `settings::model::Shortcuts`, validated in
  `settings::store::validate_settings`). `Shortcuts` has no `deny_unknown_fields`.

## Requirements

- R1 Editable actions, defaults = today's keys: Apri `openSelected` (O), Modifica testo
  `editSelected` (E), Nota `noteSelected` (M), Preferito `favoriteSelected` (D), Fissa in alto
  `pinSelected` (T), Intervallo `toggleRange` (Q), Nuova raccolta `createGroup` (N), Fissa
  finestra `pinWindow` (P). One binding per action, used by the shelf and the vertical list.
- R2 The user picks only the key, a letter A–Z; the modifier stays ⌘ on macOS and Ctrl on
  Windows. No Shift / Alt combos (Alt+letter opens menus in the app behind, AltGr types
  characters on Windows).
- R3 Fixed, shown read-only and never assignable: Enter, Shift+Enter, Space, arrows,
  Shift+arrows, Escape, Tab / Shift+Tab, ⌘/Ctrl+1…0, ⌘/Ctrl+Backspace / Delete (delete), and the
  letters C (copy), Z (undo delete), F (search), K (cheat sheet), A / V / X (text editing in the
  search box); "," (Preferences).
- R4 A key already used by another shelf action, or a fixed one, is refused and nothing is saved;
  the message names the action that has it ("⌘E è già usato da Modifica testo"). No swapping.
- R5 An action's key can be cleared (no key; the action stays in the context menu) and reset to
  its default.
- R6 After a change the new key works at once, without a restart, on both platforms; on Windows
  the old key is no longer taken from the app behind and the new one is.
- R7 The cheat sheet, the Preferences list, the context-menu hints and the `KeyHint`s show the
  current keys.
- R8 Existing settings files load unchanged (new fields default to today's keys); invalid values
  in a hand-edited file fall back to the default for that action.
- R9 Texts in it-IT, en-US, zh-CN.

## Acceptance Criteria

- [x] AC1 Preferences → Scorciatoie: the 8 actions of R1 have a key recorder, the R3 keys are
      listed read-only; light and dark, macOS and Windows. (R1, R2, R3)
- [x] AC2 Pin moved from T to G: ⌘G / Ctrl+G pins the active card in the shelf and in the list;
      ⌘T / Ctrl+T does nothing in the shelf and, on Windows, reaches the app behind. (R6)
- [x] AC3 E chosen for Preferito: refused with the message naming Modifica testo; C, V, F
      refused as fixed; settings file unchanged. (R4)
- [x] AC4 Clear and reset per row work; a cleared action has no hint and no key. (R5)
- [ ] AC5 Cheat sheet, context-menu hints and `KeyHint`s show the new key. (R7)
- [x] AC6 Rust tests: defaults, old file without the field, invalid / duplicate / fixed key
      rejected by `validate_settings`, bad hand edit falls back on load; Vitest: resolver with a
      remapped table. (R8)
- [ ] AC7 Gates green (biome, tsc, Vitest, i18n, fmt, clippy `-D warnings`, cargo test); release
      build checked on macOS by the user; Windows hook checked on the PC. (R9 via i18n check)

## Out of scope

- Remapping Enter, Space, arrows, Escape, Tab, ⌘/Ctrl+1…0 or any fixed key of R3.
- Shift / Alt / multi-modifier combos for shelf actions.
- Changing the modifier of quick paste (⌘/Ctrl+1…0).

## Checked 2026-11-17 (macOS, release build on a throwaway data copy, driven by Claude)

- AC1: Preferences → Scorciatoie → "Nella barra in basso": 8 key fields, other rows read-only.
- AC2 (macOS part): Fissa → G saved (`pinSelected: "G"`); in the shelf ⌘G pins / unpins the active
  card, ⌘T does nothing; the context menu shows "Fissa in cima ⌘G". Windows: not run (no PC).
- AC3: E on Preferito → "⌘ + E è già usata da "Modifica il testo""; C → "⌘ + C è riservata e non
  si può assegnare"; settings file hash unchanged.
- AC4: ✕ shows "Nessun tasto" and saves `""`; ↺ restores M; the context menu has no accelerator
  for the cleared note action.
- AC5: context-menu hint checked; the ⌘-held badges (filter, new pinboard, pin window) not seen
  (a held modifier cannot be captured by the screenshot tool).
- AC6 / AC7: 339 Rust tests, 108 Vitest, clippy, biome, tsc, i18n green on the Mac; Windows code
  read by `cs-rust-reviewer`, not compiled (no Windows target, CI minutes blocked).

## Windows check (2026-11-20, PC, installed `ce3344f` build, elevated)

Driven through UI Automation, real data:
- Windows clippy `-D warnings` and `cargo test --lib` (353 passed) clean on the first try.
- Preferences → Scorciatoie → "Nella barra in basso": Fissa field clicked, G pressed →
  `settings.json` rewritten with `shortcuts.shelf.pinSelected = "G"`.
- Shelf open over Notepad: Ctrl+G pinned the active card (`is_pinned` 1, `updated_at` unchanged);
  Ctrl+T reached Notepad (tabs 1 → 2).
- E on Preferito: "Ctrl + E è già usata da "Modifica il testo""; C: "Ctrl + C è riservata e non
  si può assegnare"; `favoriteSelected` stayed D.
- ↺ on Fissa → T in `settings.json`; Ctrl+T with the shelf open then unpinned the card at once and
  Notepad got no new tab.
- Not checked on Windows: the context-menu accelerator text, ✕ (clear), the Ctrl-held badges.
