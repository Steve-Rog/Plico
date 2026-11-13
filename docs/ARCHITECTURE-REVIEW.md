# Architecture review (2026-11-13, Mac, read-only audit)

Goal: make the frontend cheap to change before the Apple-level UI polish round. The two cleanup
rounds of 2026-11-12 (`docs/ROADMAP.md`, "Code cleanup" and "Code cleanup round 2") left Rust in
acceptable shape; this review is about `src/`, with a short Rust section at the end.

Rules for every slice below: no behaviour change, no new abstraction beyond what removes real
duplication, pure logic moves out of components and gets Vitest tests, AGENTS.md conventions.
Every slice ends with `cs-verify` (gates + signed macOS release build + the keyboard / mouse paths
it touches, tried by hand) and `cs-review` with `cs-react-reviewer` (+ `cs-rust-reviewer` when Rust
changes).

## 1. Current structure

```text
src/
  commands/      typed wrappers over Tauri commands, one file per domain (clipboard.ts 536 lines)
  hooks/         useClipboardItems (paged cache, 518), useKeyboardEvent, useTauriListen, ...
  stores/        valtio: clipboardView (filters), settings mirror, dragState, stats, sourceApps
  constants/     events, commands, clipboardShortcuts (text table), itemActions, typeFilters
  pages/
    Clipboard/   the shelf / list window
      components/List.tsx         1939  list + every item interaction
      components/Group.tsx        1189  range / type / pinboard bar
      components/Header.tsx        376  search, pin, more menu, type-to-search
      components/cards/*                ShelfCard (shelf), ClipboardCard (vertical list), bodies
      hooks/useClipboardPreviewController.ts  593  Space / hover preview
      dropTarget.ts                     drop target hit-testing + CARD_DROPPED event
    Preview/     the preview window (layout / geometry / motion already split)
    Preference/  settings (schema split per tab in round 1; ActionControl.tsx 662)
    ContextMenu/, Onboarding/, Update/
```

How keys reach the shelf (important for the split):

- **macOS**: the shelf is a focused `NSPanel`; ordinary `keydown` / `keyup` DOM events.
- **Windows**: the shelf never takes focus; `keyboard/windows.rs` (low-level hook) forwards a fixed
  set of keys as `keyboard://nav` events. `useKeyboardEvent` turns each payload into a synthetic
  `KeyboardEvent` (`key`, `code`, `ctrlKey`, `shiftKey`, no `target`) and calls **the same
  handler** the DOM path calls.

So there are not two copies of the shortcut logic to merge: both platforms already share one
handler per component. The problem is what the handlers look like and how many there are.

Keyboard handlers on the shelf today (each a separate `useKeyboardEvent` subscription, each also a
separate `keyboard://nav` listener on Windows):

| Where | Keys |
|---|---|
| `List.tsx` `handleKeyDown` / `handleKeyUp` | Shift / modifier state, Esc layers, ⌘Z, Enter / ⇧Enter (single and multi), Space, ⌘⌫, ⌘C, ⌘O, ⌘D, ⌘T, ⌘E, ⌘M, arrows, ⇧arrows |
| `Group.tsx` `handleKeyDown` | ⌘Q, Tab / ⇧Tab, ←/→ categories (vertical list only) |
| `Header.tsx` | type-to-search (own `keyboard://nav` listener for typed text on Windows) |
| `KeyHint` (one per instance) | ⌘F, ⌘P, ⌘N, ⌘K, ⌘, and **⌘1…9 / 0: one instance per visible card** |
| `useClipboardPreviewController` | Space keyup |

## 2. Problems, ranked by cost to future UI work

### P1. `List.tsx` does everything (1939 lines, ~1500 inside one component)

One function component holds: 8 `useState`, 13 `useRef`, 9 Tauri / DOM event subscriptions,
the 200-line `handleKeyDown`, multi-select, delete / undo, pin, favorite, note and text-edit modals,
drop handling, the window-open reset, the deferred reload, the selection ring (DOM measuring +
observers) and the item renderer with its own mouse handlers. Any UI change (a new card state, a
new key, a polish of the ring) means reading most of it, and every edit re-renders the whole list.
Two in-flight branches (IME, text-edit modal) both had to touch it.

### P1. The same item action is written three or four times

`handleMenuActionRef` (context menu, `ClipboardAction`), `handleQuickAction` (hover buttons,
`ItemAction`), the `⌘` branches of `handleKeyDown`, and `handleMouseDown` / `handleDoubleClick`
(middle click, `autoPaste`) each repeat "close the preview if it shows this item, then call the
command": paste ×9, copy ×7, open link / email / reveal ×3 each. A change to how paste behaves (the
UI round will want feedback, animation, a sound) has to be made in every copy.

### P1. Shortcut bindings live apart from the shortcut table

`src/constants/clipboardShortcuts.ts` is text only: it feeds the cheat sheet and Preferences, while
the real bindings are literals in `List.tsx`, `Group.tsx`, `Header.tsx` and `KeyHint`s, plus the
forwarded key set in `keyboard/windows.rs`. Nothing checks they agree. The ROADMAP's "editable
shelf shortcuts" item needs exactly one place that maps an event to a shortcut id.

Small inconsistencies found while reading (keep as they are; list for a later decision):
- `List` uses `isMac ? metaKey : ctrlKey`; `Group` uses `metaKey || ctrlKey` for ⌘Q, so Ctrl+Q
  also works on macOS.
- `⌘O` calls `preventDefault` only when the item has an open action; the other `⌘` keys always do.
- Modifier shortcuts match with Shift held too (⌘⇧D = ⌘D).

### P2. Four copies of "is the event target a text field"

`List` (⌘Z inline check, `shouldUseNativeCopy`), `Group` (`shouldUseNativeHorizontalNavigation`
and its own input / textarea test with the `data-allow-global-keyboard` exception),
`useKeyboardEvent` (`findEditableElement`). PR #19 adds `getSearchField` helpers in
`src/utils/typeToSearch.ts`. The cores are equivalent (an ancestor walk and a target-only test
give the same answer, since `isContentEditable` is inherited and inputs have no children); the
extra conditions around them differ and stay with their callers.

### P2. `Group.tsx` mixes four concerns (1189 lines)

Pinboard loading, drop-target state (macOS via `drag-out://*` Tauri events, Windows via DOM drag
events), overflow measuring (ResizeObserver + width arithmetic), menus and modals, keyboard. The
inline-pinboard button has two near-identical `cn(...)` branches (shelf tab vs icon button).

### P2. Pinboards fetched in two places

`List` and `Group` each keep their own `customGroups` state, `loadGroups`, mount fetch and
`clipboard-groups://updated` listener (List only needs names / colors for the empty state, drop
toasts and card dots). Same pattern a third time in `ClipboardGroupSelectControl`.

### P3. One `keyboard://nav` listener per `KeyHint`

Each card that shows a ⌘digit hint mounts a `KeyHint`, i.e. a DOM listener and a Tauri `listen`
(async IPC to register / unregister). Scrolling the shelf mounts and unmounts them. Cost not
measured; correctness is fine. Measure before changing.

### P3. Smaller files that are long but not tangled

- `useClipboardPreviewController.ts` 593: one concern (preview session, hover timers, keyboard
  preview frame loop). Acceptable; its pure rect helpers could get tests.
- `useClipboardItems.ts` 518: one concern (paged cache). Pure helpers at the bottom
  (`normalizeFetchRange`, `isRangeLoaded`, `trimCache`, ...) are untested and easy to test.
- `src/commands/clipboard.ts` 536: thin wrappers, three domains (apps, pinboards, items). Split by
  domain behind `@/commands` like round 2 did for `index.ts`. Cheap, low value.
- `ActionControl.tsx` 662: a switch over Preferences setting ids plus the window-lifecycle
  diagnostics table. Preferences only, not on the shelf path; move the diagnostics table out when
  the Preferences polish starts.
- `ShelfCard` / `ClipboardCard`: identical `handleContextMenu`. (Note: only `ShelfCard` sets
  `dragState` on drag start, so the vertical list does not light drop targets; keep, list for the
  UI round.)

Conventions: no `.then()` chains, no bare `console.*`, no `getCurrentWindow()` found in `src/`.

## 3. Target structure

Folder components keep their import paths (`./List` → `List/index.tsx`).

```text
src/pages/Clipboard/
  lib/                          pure, tested, no React
    selection.ts                toggle / extend / range / next index / selection after delete
    shelfKeymap.ts              resolveListKey / resolveGroupKey: KeyboardEvent → shortcut id
    listQuery.ts                composeSearchKeyword, shouldRefreshCurrentGroup, countLeadingPinned
    itemActions.ts              getOpenClipboardAction, allowed actions by protection rules
    emptyDescription.ts         getEmptyDescription (+ searching variant)
    groupMenus.ts               menu builders / parsers, selectAdjacentCustomGroup / Category
  hooks/
    useClipboardGroups.ts       pinboard list + groups-updated listener (List, Group)
    useShelfSelection.ts        selectedId, multiIds, firstVisibleIndex, getActiveItem, ops
    useItemActions.ts           one verb per action, preview-closing rules inside
    useListRefresh.ts           clipboard://updated, window-open reset, deferred reload at top
    useCardDrop.ts              drag-out ended (macOS) + CARD_DROPPED (Windows) → apply drop
    useShelfKeyboard.ts         keydown / keyup → shortcut id → useItemActions / selection
    usePinboardDropTargets.ts   hover / landed state, Tauri drag events, Windows DOM handlers
    useOverflowCount.ts         how many pinboards fit (ResizeObserver)
    useClipboardPreviewController.ts   (unchanged)
  components/
    List/index.tsx              ~300 lines: wires the hooks, Virtuoso, modals
    List/ListItem.tsx           shelf / vertical item wrapper + mouse handlers
    List/SelectionRing.tsx      the sliding ring and its observers
    List/EmptyState.tsx, List/Placeholder.tsx
    Group/index.tsx             ~350 lines
    Group/PinboardTab.tsx, Group/FilterButton.tsx
src/utils/editableTarget.ts     findEditableElement / isEditableTarget (one copy)
```

### The keyboard map

```ts
// lib/shelfKeymap.ts (sketch)
export type ListKeyAction =
  | "closePreviewFilterWindow" | "undoDelete" | "pasteSelected" | "pasteSelectedPlain"
  | "previewSelected" | "deleteSelected" | "copySelected" | "openSelected"
  | "favoriteSelected" | "pinSelected" | "editSelected" | "noteSelected"
  | "navigatePrev" | "navigateNext";

export function resolveListKey(event: KeyboardEvent, context: ListKeyContext): ListKeyAction | null;
```

- Returns ids already used by `CLIPBOARD_SHORTCUTS` where one exists, so a Vitest test can assert
  every resolvable id has a row in the table (and the cheat sheet cannot drift).
- Context carries what the order of checks depends on today: `isMac`, `isShelf`, `keywordEmpty`,
  `editorOpen`, `hasItems`, `isTextTarget`, `nativeCopy`. The function keeps the exact order of
  `handleKeyDown` (Shift → editor guard → Esc → ⌘Z before the empty-list return → Enter → Space →
  ⌘⌫ → ⌘C → ⌘O → ⌘D → ⌘T → ⌘E → ⌘M → arrows, shelf ←/→ mapped to ↑/↓).
- `preventDefault` stays in the dispatcher, per action, as today (⌘O only with an open action).
- Same synthetic-event path on Windows: nothing in `useKeyboardEvent` or `keyboard/windows.rs`
  changes. It is not a pattern parser: making shortcuts editable later swaps the literal matches
  for settings lookups inside this one function.
- `Group`'s keys (⌘Q, Tab, list-mode ←/→) get `resolveGroupKey` in the same file; `Group` keeps its
  own subscription (merging subscriptions would change the listener order: not worth it).
- `KeyHint` stays as is (P3 above).

### Item actions

`useItemActions({ closePreview, previewSession, selection, items, ... })` returns verbs:
`paste(item, plain, reason)`, `pasteMany(ids, plain)`, `copy(item, plain, reason)`,
`open(item, action)`, `saveImage`, `toggleFavorite`, `togglePinned`, `remove`, `moveToGroup`,
`openNote`, `openTextEdit`, `canDelete`. The context-menu switch, the quick-action switch, the
keyboard dispatcher and the mouse handlers become one-line mappings onto them. Preview rules stay
exactly as today: paste always closes the preview; copy / open / reveal / save close it only when it
shows that item. Reason strings are only used in error logs, but are kept unchanged anyway.

## 4. Slices

Order from `cs-pm`: unblock first, cheap and safe before risky, keyboard last among the `List`
slices because it depends on selection and actions. Each slice is one PR (or one commit in a short
series), shippable alone.

**Start condition:** PR #19 (IME / dead keys: `Header.tsx`, `SearchInput.tsx`, 4 spots in
`List.tsx` `handleKeyDown`) and the text-edit modal rework (`claude/text-edit-modal-*`:
`TextEditModal.tsx` and how `List.tsx` opens it) merged into `main`. Rebase this plan's line
references on that `main` before slice A.

| # | Slice | Prio | Effort | Risk | Depends on | How it is verified |
|---|---|---|---|---|---|---|
| A | Pure helpers out of `List.tsx` / `Group.tsx` into `lib/` (selection math, empty text, query helpers, action filters, menu builders, adjacent pinboard / category) + Vitest | P1 | S | low (moved code, same calls) | start condition | gates, new tests, smoke: shelf opens, arrows, Enter, empty state of a pinboard and of a search |
| B | `utils/editableTarget.ts`, one helper for the four copies (callers keep their extra conditions) + tests | P2 | S | low | A | gates, tests; by hand: ⌘Z in search vs outside, ⌘C with text selected in search, ←/→ in search (list layout) |
| C | `useClipboardGroups` for `List` + `Group` | P2 | S | low | A | gates; by hand: create / rename / hide / delete a pinboard, empty-state name, card dots, drop toast name |
| D | `useItemActions`: one verb per action, the three switches + mouse handlers map onto it | P1 | M | medium (many entry points) | A | gates; by hand: every context-menu entry, hover quick actions (vertical list), middle click and single / double click with each `autoPaste` / `middleClick` setting, ⌘C ⌘O ⌘D ⌘T ⌘E ⌘M ⌘⌫ ⌘Z, delete of a protected item refused |
| E | `useShelfSelection` (single + multi, anchor rules, selection after delete) | P1 | M | medium | A, D | gates, tests from A; by hand: click, ⌘click, ⇧click, ⇧←/→ grow and shrink, Enter / ⇧Enter on a multi-selection, Esc clears it, delete keeps the next card selected |
| F | Keyboard: `lib/shelfKeymap.ts` + `useShelfKeyboard`; `Group` keys through `resolveGroupKey` | P1 | M | **high** (Windows untestable here) | D, E | gates + table-driven keymap tests (both platforms, both layouts, editor open, empty list, text target); by hand the full shelf key list (below); Windows: pure move, CI compiles, PC checks added to ROADMAP |
| G | `List` presentational split: `useListRefresh`, `useCardDrop`, `SelectionRing`, `ListItem`, `EmptyState`, `Placeholder` | P1 | M | medium (refresh / visibility timing) | F | gates; by hand: copy while shelf open at start / scrolled / hidden then reopen, backup import refresh, undo restores and selects, window-open reset settings, ring follows scroll / pin / resize, drop onto pinboard and Preferiti |
| H | `Group` split: `usePinboardDropTargets`, `useOverflowCount`, `PinboardTab`, `FilterButton` | P2 | M | medium (Windows drag path untestable here) | A, C | gates; by hand: drag a card over each tab (hover fill, landed bounce), overflow menu with many pinboards at a narrow width, context menus, ⌘Q, Tab / ⇧Tab; Windows DOM drag: pure move, PC check |
| I | Leftovers: `commands/clipboard.ts` by domain; shared card context-menu handler; tests for `useClipboardItems` helpers | P3 | S | low | none | gates |
| J | Measure, then maybe: one ⌘digit handler instead of a `KeyHint` subscription per card | P3 | S | medium | F | Instruments / log count of `listen` calls while scrolling; only if it shows a cost |

Shelf key list to try by hand after D, E, F, G (macOS, signed release build, on a throwaway data
copy): ←/→, ⇧←/→ (grow, shrink), ⌘1…9, Enter, ⇧Enter, Enter on a multi-selection, Space (and Space
while searching types a space), ⌘⌫ then ⌘Z, ⌘Z inside the search box (text undo), ⌘C, ⌘O on a link,
⌘D, ⌘T, ⌘E (editor opens, Enter / Esc inside it do not paste / hide), ⌘M, ⌘Q, Tab / ⇧Tab, Esc
layer by layer (preview → multi-selection → pinboard → type → app filter → hide), type-to-search
with a dead key (`´` + `e`) and an IME, drag a card onto a pinboard tab and onto Preferiti.

Windows checks to add to `docs/ROADMAP.md` after F, G, H (cannot be run on the Mac): the same key
list through the hook (`keyboard://nav`), Ctrl+click / Shift+click multi-select (modifiers come
from the hook), drag a card onto a tab (DOM drag path), type-to-search.

Expected result: `List/index.tsx` ~300 lines, `Group/index.tsx` ~350, no component file over ~450,
every key decision covered by a table test.

## 5. Rust (not blocking the UI round)

| # | Slice | Prio | Effort | Risk | Note |
|---|---|---|---|---|---|
| R1 | `window/preview.rs` (1060): pure geometry (`build_preview_layout` … `PreviewRect`, ~300 lines with its tests) → `window/preview/layout.rs` | P3 | S | low | macOS panel / Windows raise code stays; the frontend `Preview/layout.ts` duplicates only constants (`PANEL_GAP`, `PANEL_MARGIN`), fine as is |
| R2 | `db/items.rs` (1794, of which ~1040 are tests): search filters (`split_app_filters`, FTS, `push_filter_clauses`, ~300 lines) → `db/items/search.rs`, tests next to them | P3 | S | low | pure move; `cargo test --lib` covers it |
| R3 | Round-2 follow-ups still open: `window://lifecycle` emitted with no listener (`TAURI_EVENT.WINDOW_LIFECYCLE` is declared, nothing subscribes); `/update` with the updater decision; `formatBytes` rounding edge | P3 | S | low | lifecycle: decide keep-for-diagnostics or drop the emit |

## 6. Out of scope here

Behaviour fixes and UI changes found while reading (modifier inconsistencies in §2, vertical-list
drag not lighting drop targets) are listed for the UI round, not fixed inside a refactor.

## 7. Status (2026-11-13)

Slices A–H done on `claude/frontend-architecture-7850d1`, one commit each; I, J and R1–R3 open.
Differences from the plan above:
- E (selection) landed before D (item actions): actions need `selectAfterDelete` and
  `forgetMultiId` from the selection hook.
- No `ListItem` component: with `useItemMouse` the item renderer is short enough, and a
  component would only forward ~20 props to the two cards.
- Names as built: `Group/menus.tsx` (menus render JSX, so not in `lib/`), `useSelectionRing`
  (a hook, the ring stays one `div` in the list), `usePinboardOverflow` (was `useOverflowCount`),
  `ListEmpty` / `ListPlaceholder`, plus `useItemMouse` and `Group/classes.ts`.
- `Group/index.tsx` is 624 lines, not ~350: the pinboard menus, modal and delete confirmation
  stay there. A `usePinboardMenus` hook is the next cut if it grows.
- B found a fifth copy of the text-field check in `useClipboardWindowEditableFocus.ts`; the
  checks in `Header.tsx` (input / textarea only, no contenteditable) are different and stay.
- Removed while moving: the write-only `keywordRef` in `List.tsx`, the redundant
  `handleMenuActionRef` (`useTauriListen` already calls the latest handler), and the duplicated
  `deduplicated` branch of the clipboard-update handler (same code as the default branch).
