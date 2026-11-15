# Design — Paste Stack

## Overview

```text
⌥⇧C / shelf button / tray ──► paste_stack::toggle ──► state.active = true
                                                    ├─ shortcut::apply (registers ⌥⇧N)
                                                    └─ window::paste_stack::show (panel)
watcher stores a copy ─────► paste_stack::on_captured(id)  (only when active)
menu "Add" / drag onto panel ► paste_stack::add(ids)
⌥⇧N ──► paste_stack::paste_next (serialized) ─► wait modifiers up ─► pop head
                                              └► clipboard::paste::paste_item(id) (existing path)
every change ──► emit `paste-stack://updated` ──► panel + shelf button re-read `get_paste_stack`
```

Everything lives in Rust; the panel and the shelf button only render and call commands.

## Rust

### `paste_stack/` (new top-level module)

- `state.rs` — pure, unit-tested: `PasteStack { active: bool, ids: VecDeque<String> }`
  with `start`, `stop` (clears), `push_back(id)` (ignores an id already present), `extend`,
  `remove(id)`, `reverse` (reverses in place: the deque order is always the paste order),
  `clear`, `pop_front`, `snapshot() -> PasteStackSnapshot { active, ids }`. No content, ids only.
- `mod.rs` — `PasteStackState(Mutex<PasteStack>)` managed in setup, plus a
  `tokio::sync::Mutex<()>` paste lock. Functions taking `&AppHandle`:
  - `toggle(app)`, `start(app)`, `stop(app)`: change the state, re-run `shortcut::apply` so the
    paste-next shortcut is registered only while active, show / close the panel, emit, rebuild the
    tray menu label.
  - `add(app, ids)`: starts the stack if needed, appends, emits.
  - `on_captured(app, id)`: called by the watcher after a stored copy; no-op when inactive.
  - `remove / reverse / clear`: from panel commands.
  - `paste_next(app)`: takes the paste lock (presses queue up in order), waits for modifiers to
    be released (`keystroke::wait_modifiers_released`, max 10 s, so holding ⌥⇧ while tapping N queues pastes), pops the head; a missing item
    (deleted from history) is dropped and the next one tried; calls the existing
    `clipboard::paste::paste_item(app, pool, store, guard, id, false)`, so text editor guard,
    shelf release, pinned shelf, writeback suppression and `updateOnReuse` are shared with Enter.
    After a paste it waits `MULTI_PASTE_GAP` (180 ms) so a queued press does not overwrite the
    clipboard before the target app read it. The item just pasted cannot re-join the stack for
    5 s (a writeback the guard misses). When the deque is empty after the paste, `stop(app)`. On a paste error the id is put back at
    the front and the error logged (no toast: nothing of Plico is on screen except the panel).
  - `view(app)`: ids → `ClipboardItem`s via one `find_items_for_list_by_ids` query (list read: no
    full text content reaches the panel) + `ListView::decorate`
    (masking, thumbnails, app icon), dropping ids that no longer exist (pruned from the state).
- Event `paste-stack://updated` (`PASTE_STACK_UPDATED_EVENT`), payload `{ active, count }`.

### Watcher hook

`clipboard/watcher.rs`, the watcher callback after `persist_and_notify` succeeds: call
`paste_stack::on_captured(&app, &result.id)`. Not in `persist_and_notify` itself (the legacy import
also uses it). Writebacks are skipped by `WritebackGuard` before this point, so the stack's own
pastes and shelf copies never re-enter.

### Keystroke

- `keystroke::wait_modifiers_released(timeout)`:
  - macOS: poll `CGEventSourceFlagsState(kCGEventSourceStateCombinedSessionState)` for
    ⌘ ⌥ ⇧ ⌃ every 10 ms. The simulated ⌘V already sets explicit flags, but apps that read the
    live modifier state (`NSEvent.modifierFlags`) would see ⌥⇧ held.
  - Windows: `GetAsyncKeyState` for Shift / Ctrl / Alt / LWin / RWin. Before waiting, if Alt is
    down, inject one unassigned virtual key (`0xE8`, down + up) — the AutoHotkey "menu mask":
    `RegisterHotKey` eats the N, so the target app would see a lone Alt press / release and open
    its menu bar, and the injected Ctrl+V would then go to the menu.
- No change to `simulate_paste`.

### Shortcuts and settings (published contract)

`settings::Shortcuts` gains `paste_stack: String` (default `"Alt+Shift+C"`) and
`paste_stack_next: String` (default `"Alt+Shift+N"`), camelCase `pasteStack` /
`pasteStackNext`. The struct is `#[serde(default)]`, so a settings file without them loads with
the defaults and keeps every other value; a test deserializes a pre-stack settings JSON and checks
both. An empty string disables the shortcut (same as the existing ones). The system cut / copy /
paste keys (⌘/Ctrl+C/V/X, Shift+Insert, …) are refused for both, and a loaded or merge-imported
settings file with a clash turns the Paste Stack shortcut off instead of failing. No other settings change,
no DB migration, no backup change (settings in backups go through the same serde).

`shortcut::apply` registers `paste_stack` always and `paste_stack_next` only when
`paste_stack::is_active(app)`; `handle_event` maps them to `paste_stack::toggle` and
`paste_stack::paste_next` (spawned on the async runtime). Registration failures emit the existing
`shortcut://conflict`.

### Panel window (`window/paste_stack.rs`)

- Label `paste-stack`, route `index.html/#/paste-stack`, built on demand
  (`RetainPolicy::DestroyWhenIdle` descriptor), logical size 300 × 420, placed at the right edge of
  the cursor monitor's work area, its bottom just above the shelf's area, 16 px margin.
- Builder: `always_on_top`, no decorations, transparent, `skip_taskbar`, `focused(false)`,
  `focusable(false)`, `accept_first_mouse(true)` (a click on a non-key panel must hit the button,
  not just wake the window), `disable_drag_drop_handler`, `visible(false)`.
- macOS: converted to an NSPanel (`tauri_panel!` with `can_become_key_window: false`,
  `nonactivating_panel` style, `prevent_activation`), level `Floating` (below the shelf, which never covers it thanks to the placement), collection behaviour
  `can_join_all_spaces + full_screen_auxiliary + stationary`, `.hudWindow` material with radius 14
  like the shelf. It never becomes key, so ⌘V / the paste-next keys always reach the frontmost app.
- Windows: `focusable(false)` + `WS_EX_NOACTIVATE` and `SetWindowPos(HWND_TOPMOST, SWP_NOACTIVATE)`
  on show, like the preview window; opaque CSS floor (acrylic on a never-active window is flat).
- Shown by `start`, hidden by `stop`. Not hidden by the shelf hiding or by pastes.

### Drag a card onto the panel

`drag_out::tracker::DragTracker::start` also reads the panel's outer frame when the panel is
visible; `finish` checks the last cursor point against it and calls `paste_stack::add` with the
dragged item id (the shelf gets its normal `drag-out://ended` with `inside: false`, so nothing
else happens). The OS drop itself lands on a window that accepts nothing, so no data is written
anywhere.

### Context menu

`ClipboardMenuAction::AddToPasteStack` (label via `i18n::clipboard_menu`, no accelerator), offered
for every kind (`compute_available_actions`), placed after Copy. The frontend handles it.

### Commands (`commands/paste_stack.rs`, thin)

`get_paste_stack() -> PasteStackView { active, items: Vec<ClipboardItem> }`,
`toggle_paste_stack()`, `add_to_paste_stack(ids: Vec<String>)` (≤ 500 ids, non-empty),
`remove_from_paste_stack(id)`, `reverse_paste_stack()`, `clear_paste_stack()`,
`close_paste_stack()`. Names in `commands/mod.rs` constants + `src/constants/commands.ts`.

### Tray

One item "Paste Stack" / "Chiudi Paste Stack" (label follows the state) above Preferences,
toggling. Rebuilt on state change.

## Frontend

- `src/pages/PasteStack/index.tsx` (lazy route `/paste-stack`): reads `get_paste_stack` on mount
  and on `paste-stack://updated` / `clipboard://updated`; renders header (title, count,
  close ×), a `Virtuoso` list of `StackRow`s (type icon or thumbnail via `AssetImage`, one-line
  text preview from the decorated item, the first row marked "Next" with the accent ring, remove ×
  on hover), an empty state with both shortcuts (`formatShortcutDisplay`), footer buttons Reverse /
  Clear. antd `Button`s, token colors only, UnoCSS, `cn`.
- Shelf: `Header` gets a "Paste Stack" icon button (lucide `layers`) next to the pin, active
  state + count badge while a stack runs; click → `toggle_paste_stack`. Small hook
  `usePasteStackStatus` (event + initial fetch) shared by the button.
- `useItemActions`: case `addToPasteStack` → `add_to_paste_stack` with the multi-selection ids
  when the target is part of it (`shelfSelectionState`), else the target id.
- Preferences → Scorciatoie: two `ShortcutRecorderControl` rows (`shortcuts.pasteStack`,
  `shortcuts.pasteStackNext`) with conflict lists including the existing global shortcuts, and
  icons in `settingVisual.ts`. `types/settings.ts` `Shortcuts` gets the two fields.
- Theme: the page uses the same `ConfigProvider` / `useAppTheme` as the other windows.

## i18n

Name: "Paste Stack" in en-US; it-IT "Pila di incolla"? → decided with `cs-i18n`: it-IT keeps the
feature name short and Italian ("Coda di incolla" reads as FIFO, which it is by default);
zh-CN "粘贴队列". Tray and menu text in Rust `i18n/`, the rest in the locale JSON files.

## Security / privacy (`cs-security`)

- Stack = ids in memory; nothing new on disk; logs carry counts / ids only.
- Only items the watcher stored can join: excluded apps, concealed copies, disabled kinds never do.
- Masked (sensitive) items stay masked in the panel (`ListView::decorate`), and paste exactly as a
  history paste would.
- Paste goes to the frontmost app, same as Enter in the shelf; the panel never takes focus.
- `add_to_paste_stack` validates the ids exist and caps the count.

## Compatibility / rollback

Additive: two settings fields with defaults, new module, new window, new menu item. Rolling back
the commit leaves settings files with two unknown fields, which older builds ignore (serde
default, no `deny_unknown_fields`).

## Platform risks

- macOS: a panel that cannot become key must still receive clicks (`accept_first_mouse`); check
  by hand. Global shortcuts with ⌥ don't type characters (the hotkey consumes them).
- Windows: Alt menu activation after an Alt hotkey (menu mask key above); elevated target apps
  ignore `SendInput` (already true for every paste); `WS_EX_NOACTIVATE` clicks; written on the
  Mac, compiled by CI, PC checks in ROADMAP.
