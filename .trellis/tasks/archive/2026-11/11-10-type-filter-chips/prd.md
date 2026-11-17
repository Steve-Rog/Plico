# Paste-style type filter chips in the shelf search bar

## Goal

Filter the shelf by content type and by source app the way Paste does: from the search bar, with the
active filters shown as removable chips next to the typed text.

## Decisions (user, 2026-11-10)

- Types: Testo, Link, Immagine, File, Colore.
- Changed after the first build (user, 2026-11-10): the top bar keeps quick type icons, now one per
  type (five), sharing state with the type chip.
- Starter pinboard "Appunti utili" (en "Useful snippets", zh "常用片段"), empty, created once when the
  user has no pinboard (new installs and updates); not recreated after deletion
  (`onboarding.defaultPinboardCreated`).
- The app filter becomes a chip too; typing `app:name` keeps working.

## Requirements

- A filter button in the search bar opens a menu with two sections: Tipo (the five types) and App
  (apps that have items in the history, with icon and name).
- Choosing a type shows a chip "Link" (icon + label) inside the search bar and filters the list;
  choosing another type replaces it (one type at a time). Choosing an app adds an app chip; one app
  at a time, like the type.
- Each chip has a close control; Backspace in an empty search field removes the last chip.
- Type filter, app filter, typed text, Preferiti and a pinboard combine (AND).
- Type meaning: Link = text recognised as URL; Colore = text recognised as a color; Testo = other text
  (not link, not color); Immagine = images; File = files.
- The setting "on open, select category" keeps its stored values (`text` / `image` / `files` /
  `all` / `preserve`): they now preselect the type chip. No settings migration.
- Chips and filter menu work on Windows with the non-focusable shelf (type-to-search path) and on
  macOS.
- Empty state names the active filters (as today for categories).
- Texts in it-IT, en-US, zh-CN.

## Acceptance Criteria

- [x] Each of the five types shows only matching items; Testo shows no links or colors.
- [x] App chip shows only that app's items; `app:` typed by hand still works.
- [x] Type + app + text + Preferiti/pinboard combine correctly.
- [x] Close button and Backspace remove chips; Esc behaviour unchanged.
- [x] Top bar quick icons toggle the same type as the chip (icons seen by the user on macOS); open-selection setting `image` opens with
      the Immagine chip.
- [x] First launch with no pinboard shows "Appunti utili"; deleting it and relaunching does not bring it
      back.
- [x] Rust tests for the type → SQL mapping; gates green.
- [x] Checked by hand on macOS by the user (2026-11-10). Windows: on the PC later.

## Out of scope

- Date filter (P2), several types at once, color swatch previews.

## Closed 2026-11-17

Windows: type filter fixed and checked by the user on the PC (2026-11-11, ROADMAP "Current
position"); chips used in the 2026-11-16 Windows checks. Both platforms done.
