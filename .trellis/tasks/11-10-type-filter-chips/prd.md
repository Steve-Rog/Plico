# Paste-style type filter chips in the shelf search bar

## Goal

Filter the shelf by content type and by source app the way Paste does: from the search bar, with the
active filters shown as removable chips next to the typed text.

## Decisions (user, 2026-11-10)

- Types: Testo, Link, Immagine, File, Colore.
- The text / image / files icons in the shelf top bar are removed; the top bar keeps Tutti, Preferiti
  and the pinboards.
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

- [ ] Each of the five types shows only matching items; Testo shows no links or colors.
- [ ] App chip shows only that app's items; `app:` typed by hand still works.
- [ ] Type + app + text + Preferiti/pinboard combine correctly.
- [ ] Close button and Backspace remove chips; Esc behaviour unchanged.
- [ ] Top bar no longer has the three type icons; open-selection setting `image` opens with the
      Immagine chip.
- [ ] Rust tests for the type → SQL mapping; gates green.
- [ ] Checked by hand on macOS (Windows on the PC later).

## Out of scope

- Date filter (P2), several types at once, color swatch previews.
