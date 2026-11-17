# Design — type filter chips

## Today
- Top bar (`Group.tsx`): range buttons (all, favorite), category buttons (text, image, files), pinboards.
- `clipboardViewState.category: ClipboardKind | null` → `List.tsx` sends `kind` → Rust
  `ClipboardItemQuery.kind` → `kind = ?`.
- App filter: `app:` tokens parsed out of `keyword` in Rust (`db/items.rs::split_app_filters`).
- `sub_kind` (url, email, color, path, html, rtf) is stored but not filterable.

## Contract change (Rust ↔ TS)
- New enum `ClipboardTypeFilter { Text, Link, Image, Files, Color }` (serde lowercase), field
  `type_filter: Option<ClipboardTypeFilter>` on `ClipboardItemQuery`; mirrored in `src/types/clipboard.ts`.
- SQL (`db/items.rs`, bound values only):
  - text  → `kind = 'text' AND (sub_kind IS NULL OR sub_kind NOT IN ('url','color'))`
  - link  → `kind = 'text' AND sub_kind = 'url'`
  - color → `kind = 'text' AND sub_kind = 'color'`
  - image → `kind = 'image'`; files → `kind = 'files'`
- `kind` stays for tests/back-compat; `type_filter` wins when set.

## Frontend
- `clipboardViewState.category` → `typeFilter: ClipboardTypeFilter | null`, plus `appFilter: string | null`
  (app display name). The query keyword sent to Rust is `app:"<name>" <typed text>` when an app chip is
  set, so Rust needs no new app field.
- New `FilterChips` in the search bar prefix (antd `Tag` closable, icon + label) and a filter button
  with antd `Dropdown` (sections Tipo / App; apps from `list_clipboard_apps`).
- Backspace on empty input removes the app chip first, then the type chip.
- Windows: the shelf window is non-focusable; the dropdown click path already works for other menus
  (`useClipboardWindowEditableFocus` handles inputs). Keyboard hook forwards Backspace to the search
  path — check that the empty-input branch sees it.
- `Group.tsx`: drop the category buttons; open-selection setting writes `typeFilter`.
- Icons from the lets-icons set already used for categories (+ link, color).

## Compatibility
- Settings values unchanged; `WindowOpenCategorySelection` maps to the type chip.
- No schema change (sub_kind already stored); an index on `sub_kind` is not needed at current sizes
  (revisit in M6 load tests).
