# Shelf shortcuts in Preferences (read-only)

## Goal

Preferences → Scorciatoie lists only the global shortcuts (open shelf, open Preferences, Win+V).
Show the keys that work inside the shelf too, so the user can find them without guessing
(user request 2026-11-11, ROADMAP "Next" item 4, read-only part).

## Requirements

- A new section in the Shortcuts tab, after "Scorciatoie globali": one row per shelf shortcut,
  title + key badges, no editable control.
- Keys shown for the current platform (⌘ / ⌥ / ⇧ on macOS, Ctrl / Alt / Shift on Windows).
- Only shortcuts that really work in the shelf (bottom bar), including on Windows where the shelf
  is not focusable and keys arrive through the keyboard hook.
- One table of shortcuts shared with the vertical list's cheat sheet (footer popover), so the two
  cannot drift; the cheat sheet gains the keys it was missing (edit text, undo delete).
- The rows are found by the Preferences search (by their title).
- Texts in it-IT, en-US, zh-CN.

## Acceptance Criteria

- [x] Section visible in Preferences → Scorciatoie with: Enter, Shift+Enter, Ctrl/⌘+1…0, Space,
      ←/→, Shift+←/→, Ctrl/⌘ + C, O, E, M, D, T, ⌫, Z, F, Q, N, P, ",", Tab / Shift+Tab, Esc.
- [x] Footer cheat sheet (vertical list) built from the same table, plus edit text and undo
      delete (type-checked; the popover itself not opened).
- [x] Gates green: biome (src), tsc, i18n check. Rendered in Chromium with a mocked Tauri:
      Windows light, macOS dark, search "annulla" finds the row.
- [ ] Looked at in the running app on Windows and macOS (cannot be done in the Linux cloud session).

## Out of scope

- Changing the shelf shortcuts (needs a settings field per action, the recorder, conflict checks
  and the Windows hook reading them): a later task.

## Closed 2026-11-17

Superseded by `11-17-editable-shelf-shortcuts` (PR #40): the read-only list is now the editable
one. Looked at in the running app on macOS on 2026-11-17; the Windows look is part of that task's
PC check.
