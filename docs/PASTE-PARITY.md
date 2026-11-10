# Paste parity checklist

Goal: on Windows 11, the closest possible equivalent of Paste for macOS, in looks and behavior.
Sources: Paste features as publicly documented; OpenPaste (`openwarelabs/open-paste` @ `164115e`) and
EcoPaste (`upstream` @ `5139d30`) verified in code. Last updated: 2026-11-11 (P0 done).

Legend: ✅ done in the shelf · 🟡 exists (backend or old vertical UI) but not yet in the shelf / partial · ❌ missing.
Priority: **P0** first iteration · **P1** next · **P2** later.

## Shelf and look

| Paste feature | Status | Where it comes from / what is left | Prio |
|---|---|---|---|
| Bottom shelf on the cursor monitor, never steals focus | ✅ | this fork: `WindowPosition::Bottom` + non-activating window | — |
| Horizontal cards, header tinted with the app color, type + relative time | ✅ | `ShelfCard.tsx`, `useAppColor.ts` | — |
| Large previews: text, image, color swatch, link, files | ✅ | `ShelfCard.tsx` (link = domain + URL, no web preview yet) | — |
| Translucent panel (acrylic) + rounded corners + slide-up entrance | ✅ | `apply_shelf_backdrop`, `.shelf-panel`; verify acrylic stays blurred while the window is inactive | P1 |
| Pinboards as named tabs with color dots in the top bar | ✅ | `Group.tsx` shelf tabs + `clipboard_groups.color` (migration 0002) | — |
| Light / dark theme | 🟡 | theme exists; shelf light-mode colors to tune | P1 |
| Card hover actions hidden, context menu on right click | ✅ | native menu from EcoPaste | — |
| Number badges 1–9 while holding Ctrl | 🟡 | `KeyHint` on the app icon; restyle as Paste badges | P1 |

## Keyboard and paste

| Paste feature | Status | Notes | Prio |
|---|---|---|---|
| Type to search without focusing | ✅ | keyboard hook → search box | — |
| ←/→ navigate, Enter paste, Esc close | ✅ | | — |
| Ctrl+1…9 quick paste | ✅ | EcoPaste | — |
| Paste as plain text (Shift+Enter) | ✅ | hook forwards Shift with Enter; Ctrl+Enter still works | — |
| Space = full preview (Quick Look) | ✅ | hold Space; panel placed above the shelf, centered on the card (`window/preview.rs`) | — |
| Multi-select (Shift/Ctrl) and paste several items together | ❌ | new | P1 |
| Paste Stack (collect, then paste in sequence) | ❌ | new | P2 |
| Dead keys / IME in type-to-search | ❌ | forward composition or switch to focusable input | P1 |
| Global shortcut configurable, Win+V takeover | ✅ | EcoPaste | — |

## Items and pinboards

| Paste feature | Status | Notes | Prio |
|---|---|---|---|
| Create / rename / recolor / reorder / delete pinboards | ✅ | group modal has a Paste-style color picker | — |
| Add item to pinboard (menu, drag & drop) | 🟡 | "move to group" in menu ✅; drag onto tab ❌ | P1 |
| Item in several pinboards | ❌ | EcoPaste: one `group_id` per item → `item_groups` N:N table (OpenPaste model) | P1 |
| Rename item (custom title) | 🟡 | EcoPaste `note` shown as card title in the shelf; dedicated "Rename" wording | P1 |
| Edit text item | ❌ | OpenPaste inspector has it; EcoPaste does not | P1 |
| Undo delete | ❌ | OpenPaste had a 10 s undo buffer | P1 |
| Drag item out into another app | ✅ | EcoPaste `drag_out` | — |
| Rich link preview (title, image) | ❌ | needs network; opt-in, cached, privacy note | P2 |
| Text recognition (OCR) in images, searchable | ❌ | Windows.Media.Ocr, local | P2 |

## Search

| Paste feature | Status | Notes | Prio |
|---|---|---|---|
| Instant full-text search | ✅ | SQLite FTS5 trigram | — |
| Filter by type | 🟡 | categories exist (text/image/files); Paste-style chips in the search bar | P1 |
| Filter by app | ❌ | OpenPaste had `app:`; add `app:` syntax + app chip | P1 |
| Filter by date | ❌ | new | P2 |

## History, privacy, storage

| Paste feature | Status | Notes | Prio |
|---|---|---|---|
| Retention (day/week/month/year/forever) | ✅ | `history.retention` + `max_count` + periodic cleanup | — |
| Pause capture | ✅ | tray | — |
| Exclude apps | ✅ | `filters.excluded_app_ids` | — |
| Ignore password managers (clipboard markers) | ✅ | Windows + macOS markers, switch in Preferences → Privacy (`sensitive.ignoreConcealed`, on by default) | — |
| Secret detection / redaction | ✅ | EcoPaste `secrets.rs` (beyond Paste) | — |
| Clear history (keep pinboards) | ✅ | | — |
| Backup / restore | ✅ | encrypted backups (beyond Paste) | — |
| Sync between devices | ❌ | Paste uses iCloud; out of scope (offline), maybe LAN later | P2 |

## Settings and platform

| Item | Status | Notes | Prio |
|---|---|---|---|
| Italian localization | ✅ | it-IT frontend + Rust (tray, menus, errors); default language, system locale `it*` detected | — |
| macOS build verified | ❌ | code paths kept cross-platform (type-to-search has a macOS browser-key path); needs a Mac or a macOS CI runner | P1 |
| Launch at login, tray | ✅ | | — |
| Updater pointing to our own releases (or off) | ❌ | upstream endpoint is an expired domain | P1 |
| Signed installer | ❌ | Defender false positives upstream (#1380) | P1 |
