# Paste Stack: collect, then paste in sequence

## Goal

Paste for macOS's Paste Stack in Plico: the user opens a stack, collects several items (new copies
and items picked from the history), then pastes them one after another into the app they are
working in, the stack emptying as it goes. `docs/PASTE-PARITY.md` row "Paste Stack", P2 (M5).

## Decisions (asked to the user 2026-11-14, one at a time)

| Question | Answer |
|---|---|
| How a stack starts | Both: a global shortcut and a button in the shelf (plus a tray / menu bar item) |
| New copies while the stack is open | Join the stack automatically (they still go to the history) |
| How the next item is pasted | Plico's own global shortcut, editable in Preferences; the system ⌘V / Ctrl+V is never intercepted |
| Order | FIFO (first copied, first pasted), reversible from the panel, single items removable |
| Look | A small floating glass panel that never takes focus |
| Survives a restart | No: in memory only, no new persisted data besides the two shortcut settings |

## Requirements

1. **Start / stop.** A global shortcut (default ⌥⇧C on macOS, Alt+Shift+C on Windows) toggles
   the stack; the shelf top bar has a button that does the same; the tray / menu bar menu has an
   item that does the same. Starting opens the floating panel; stopping empties the stack and
   closes it.
2. **Collect.** While the stack is active, every copy the watcher stores (any app, any kind) is
   appended to the stack. Copies Plico itself writes back (paste / copy from the shelf, the
   stack's own pastes) are not added. Excluded apps and password-manager copies are not stored, so
   they are never added either. From the shelf: the card context menu has "Add to Paste Stack"
   (with a multi-selection: the selected items, in their order), and a card can be dragged onto
   the panel. Adding an item already in the stack leaves it where it is. Adding from the shelf
   while no stack is active starts one.
3. **Paste next.** A second global shortcut (default ⌥⇧N / Alt+Shift+N), registered only while
   the stack is active, pastes the head of the stack into the frontmost app through the existing
   paste path (clipboard write + simulated ⌘V / Ctrl+V, writeback suppressed, `updateOnReuse`
   honoured) and removes it from the stack. Presses are handled in order, never two at once. The
   paste waits until the user has released the shortcut's modifier keys, so the target app gets a
   plain ⌘V / Ctrl+V. When the last item is pasted the stack ends and the panel closes. An item
   deleted from the history in the meantime is skipped.
4. **Panel.** Small floating glass panel at the right edge of the cursor's monitor, always on top,
   never takes focus from the app the user is typing in (macOS non-activating NSPanel that cannot
   become key; Windows non-focusable, `WS_EX_NOACTIVATE`). Shows: title + item count, the items in
   paste order as compact rows (type icon / thumbnail, first line of text, the next one
   highlighted), a remove button per row, and the buttons Reverse, Clear (empties, stack stays
   open) and Close (ends the stack). An empty-state hint names the copy shortcut and the paste-next
   shortcut. Sensitive items are masked as in the shelf. Light and dark follow the app theme.
5. **Shortcuts in Preferences.** Both shortcuts appear in Preferences → Scorciatoie with the
   recorder control and conflict checks against the existing global shortcuts; an empty value
   disables that shortcut. Shown in the shelf shortcuts list too.
6. **Both platforms.** macOS built and checked by hand; Windows written along the same paths
   (global shortcut, `keystroke/`, non-focusable window, Alt menu-activation guard), compiled and
   tested by CI, checks for the PC listed in `docs/ROADMAP.md`.
7. **i18n.** All text in it-IT (default), en-US, zh-CN, Rust-side text (tray, menu) through
   `i18n/`.

## Constraints

- Published data: the settings file gains `shortcuts.pasteStack` and `shortcuts.pasteStackNext`;
  older settings files (without them) load with the defaults, and a test proves it. No schema
  change, no backup format change, the stack itself is never written to disk.
- Privacy: the stack holds item ids only, in memory; logs carry ids and counts, never content.
- The shelf keeps its keyboard model (`lib/shelfKeymap.ts`, `useItemActions`,
  `useShelfSelection`); no new logic in `List`.

## Acceptance Criteria

- [ ] ⌥⇧C opens the panel; ⌥⇧C again (or Close) ends the stack and closes it; the shelf button
      and the tray item do the same.
- [ ] With the stack open, three copies in TextEdit appear in the panel in copy order.
- [ ] ⌥⇧N in TextEdit pastes them one by one in that order; each disappears from the panel; after
      the third the panel closes. TextEdit keeps focus the whole time.
- [ ] Reverse flips the remaining order; removing a row drops just that item; Clear empties it.
- [ ] "Add to Paste Stack" from a card's context menu (and from a multi-selection) and dragging a
      card onto the panel add items; when no stack is active the menu item starts one.
- [ ] Copying a card from the shelf or pasting from the stack does not re-add the item.
- [ ] ⌥⇧N does nothing in other apps when no stack is active (shortcut not registered).
- [ ] Panel looks right in light and dark, masked items stay masked.
- [ ] Old settings file without the new fields loads with the defaults (Rust test).
- [ ] Gates green: biome, tsc, pnpm test, i18n check, cargo fmt, clippy -D warnings, cargo test
      --lib; CI green on macOS and Windows.
- [ ] The user looked at and tried the release build on a throwaway data copy.

## Out of scope

- Intercepting or observing the system ⌘V / Ctrl+V.
- Persisting the stack across restarts.
- "Paste all at once" from the stack (multi-select paste already does it).
- A stack badge on shelf cards.

## Closed 2026-11-17

macOS: gates and the release build tried by the user (ROADMAP "Paste Stack", 2026-11-15).
Windows: checked by the user on 2026-11-16 (row 5: Notepad, Word, a browser, panel clicks, drag
onto the panel, elevated target). CI was green on both at PR #27. Both platforms done; the boxes
above were not ticked one by one.
