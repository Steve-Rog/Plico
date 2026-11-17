# Design: editable shelf shortcuts

## Data contract (settings, published data)

New nested struct in `settings::model::Shortcuts`, `#[serde(default)]`, camelCase:

```jsonc
"shortcuts": {
  "openClipboard": "Alt+Shift+V", ...,
  "shelf": {
    "openSelected": "O", "editSelected": "E", "noteSelected": "M", "favoriteSelected": "D",
    "pinSelected": "T", "toggleRange": "Q", "createGroup": "N", "pinWindow": "P"
  }
}
```

- Value: one uppercase ASCII letter, or `""` for no key.
- Old files have no `shelf` → defaults (today's keys): no migration needed, nothing rewritten.
- Load: an invalid value (not one letter, a fixed letter, a duplicate) in a hand-edited file is
  replaced by that action's default when the store loads (log a warning), so the shelf never
  starts with a broken map. `update_settings` refuses invalid values instead (below).
- Field names are the `CLIPBOARD_SHORTCUTS` ids, shared across layers: the id list lives in one
  Rust constant and in `src/constants/clipboardShortcuts.ts`, updated together (AGENTS.md
  cross-layer rule).

## Validation (Rust, `settings::store::validate_settings`)

- Each value is `""` or one letter A–Z (case-normalized to upper).
- Not in the fixed set `C Z F K A V X` (",", digits and Backspace are not letters, so they cannot
  be chosen at all).
- No two actions share a letter.
- Error: `AppError` with an i18n message (`i18n::commands::Key::ShelfShortcutTaken` /
  `ShelfShortcutReserved`, it-IT / en-US / zh-CN). The frontend recorder checks the same rules
  first to show the specific message naming the other action (it has the action labels); Rust is
  the gate that keeps a bad value off disk.

## Frontend

- `shelfKeymap.ts`: `COMMAND_LETTER_ACTIONS` becomes a function of the settings mirror
  (`buildCommandLetterActions(shelf)` → `Map<letter, id>`), passed in `ListKeyContext`; `q` in
  `resolveGroupKey` and the N / P handlers read the same map. Fixed keys keep their branches
  before the map lookup, so a remap can never shadow C / Z / Backspace.
- `clipboardShortcuts.ts`: `keys` for the 8 editable ids come from the settings mirror
  (`getClipboardShortcuts(layout, shelf)`); `KeyHint` and context-menu hints read it too.
- Preferences → Scorciatoie, "Nella barra in basso": the 8 rows get a single-key recorder (a
  variant of `ShortcutRecorderControl`: shows ⌘ / Ctrl fixed, records one letter, ✕ clears,
  ↺ resets), the others stay read-only badges. Writes go through the existing `update_settings`
  command; toast on error with the recorder's message.

## Windows hook (`keyboard/windows.rs`)

- Replace the fixed letters in `ctrl_shortcut_key` with: fixed set (c z f k "," 0–9 Enter
  Backspace Delete) + the letters of the current shelf map. A / V / X stay unforwarded as today
  (they reach the app behind).
- The map lives in an `AtomicU32` bitmask (bit n = letter 'A'+n), set at startup from the settings
  and on every settings change (`settings::emit_updated` path / store update hook), read in the
  hook without locks. Unmapped letters are not consumed and reach the app behind.

## macOS

- The shelf panel is key-capable for its own keys (nspanel); no native mapping. Only the
  frontend map changes.

## Trade-offs

- Letter-only keeps one modifier per platform and no Alt / AltGr handling in the hook.
- Refuse instead of swap: two-step for the user, but nothing changes behind their back.
- Load-time fallback for bad hand edits vs refusing to start: the shelf must always work.

## Rollback

- Revert the commits. `Shortcuts` has no `deny_unknown_fields` (checked 2026-11-17), so an
  older build loads a file with `shelf` and ignores it; its next save drops the custom keys
  (back to today's fixed keys), which is the expected downgrade.
