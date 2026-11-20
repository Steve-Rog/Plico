# Date filter chip

## Goal

Let the user narrow the shelf (and the vertical list) to items copied in a period, like the type
and app chips (PASTE-PARITY row "Filter by date", P2, ROADMAP "Next" item 4). Decisions taken
with the user on 2026-11-17.

## Background (from the code, 2026-11-17)

- Filter chips: `src/pages/Clipboard/components/FilterChips.tsx`. One menu (list-filter button
  in the search field) with groups "Tipo" and "App"; the active choice shows as a chip with ✕;
  Backspace in an empty search removes the last chip (`removeLastFilterChip`: app, then type).
- State: `clipboardViewState` (`src/stores/clipboardView.ts`), transient, not persisted:
  `category`, `appFilter`. `List/index.tsx` builds the query for `useClipboardItems` from it
  (`typeFilter`, `keyword` with the `app:` token via `composeSearchKeyword`).
- Empty state: `List/ListEmpty.tsx` names the filters that left the list empty.
- Rust query: `db/models.rs::ClipboardItemQuery` (`type_filter`, `keyword`, `group`, `sort`,
  paging), builder in `db/items.rs` (`push_type_filter`, `split_app_filters`).
- Timestamps: `created_at` is RFC 3339 UTC TEXT with microseconds and `+00:00`
  (`2026-11-15T12:16:30.987927+00:00`), so string comparison orders it. Cards show `created_at`
  (`ShelfCard.tsx`, `relativeTime`). `chrono` with `clock` is already a dependency.

## Requirements

- R1 Periods (user, 2026-11-17): Oggi, Ieri, Ultimi 7 giorni, Ultimi 30 giorni. No custom date
  range, no calendar.
- R2 The filter uses the copy time `created_at` (user, 2026-11-17), the date the card shows; a
  reuse does not move an item into "Oggi".
- R3 Days are the user's local calendar days: "Oggi" = from local midnight; "Ieri" = the previous
  local day only; "Ultimi 7 / 30 giorni" = today plus the 6 / 29 days before, from local
  midnight. Daylight-saving changes do not shift the boundaries.
- R4 UI like the other chips: a third group "Data" in the filter menu, one choice at a time
  (selected one ticked), the active one as a chip with a calendar icon and ✕; Backspace in an
  empty search removes the date chip first, then app, then type.
- R5 Combines with type, app, text search, pinboard and Preferiti; applies to pinned items too.
- R6 Transient like the other chips: not saved, not restored after a restart.
- R7 Empty state names the date filter when it is the only filter (e.g. "Niente copiato ieri").
- R8 Texts in it-IT, en-US, zh-CN.

## Acceptance Criteria

- [x] AC1 Menu shows "Data" with the 4 periods; choosing one shows the chip and filters the
      shelf and the vertical list. (R1, R4) — macOS 2026-11-17: shelf and vertical list (total 19
      = expected); the group sits between Tipo and App, the menu scrolls on the short shelf.
- [x] AC2 With items copied today, yesterday, 5 and 20 days ago: each period shows exactly the
      expected ones; an old item pasted again today is not in "Oggi". (R2, R3) — macOS: Oggi 2
      (incl. 00:00:30), Ieri 2 (incl. 23:59), 7 giorni ends at 6 days ago, the 20-day item pasted
      again today only in 30 giorni.
- [x] AC3 Date + type + app + text + pinboard combine; ✕ and Backspace remove the date chip. (R4, R5)
      — macOS: Testo + Chrome + 30 giorni + "DATATEST" = 3 expected; pinboard + 7 giorni empty,
      + 30 giorni shows its item; Backspace order date → app → type.
- [x] AC4 Across hiding and reopening the shelf the chip behaves like the app chip (it stays; the
      type chip follows `selectCategoryOnOpen`, default "preserve"), and it is gone after a
      restart. (R6) — reworded 2026-11-17: neither existing chip is cleared on hide.
- [x] AC5 Empty state text with only the date filter. (R7) — macOS: "Niente copiato ieri";
      chips combined with other filters: "Nessun elemento con questi filtri".
- [x] AC6 Rust tests: period bounds with a fixed time zone (incl. a DST day), query by period
      combined with type / app; Vitest for the chip order of `removeLastFilterChip`.
- [ ] AC7 Gates green (biome, tsc, Vitest, i18n, fmt, clippy `-D warnings`, cargo test); release
      build checked on macOS on a throwaway data copy; Windows on the PC. — macOS done 2026-11-17;
      Windows open.

## Out of scope

- Custom date ranges / calendar, filtering by last use, remembering the chip across restarts.
- A date column or date grouping in the list.

## Windows check (2026-11-20, PC, installed `ce3344f` build, elevated)

Driven through UI Automation, real data, compared with the database (read-only):
- Oggi: 0 cards, chip "Oggi", "Niente copiato oggi" (database: 0 items created today).
- Ieri (mouse click): chip "Ieri", only cards 15–16 h old (database: 55 items yesterday).
- Testo + Ieri: chips "Testo", "Ieri", only text / HTML cards from yesterday.
- Backspace in the empty search removed the date chip first; Esc removed the type chip first,
  as `useShelfKeyboard` orders it (type → app → date → hide).
- A menu item below the visible part of the filter menu (the menu is taller than the shelf and
  scrolls) closes the menu on a click outside; scrolled into view it works.
- Not checked on Windows: Ultimi 7 / 30 giorni, the app chip, a pinboard tab, midnight rollover.
