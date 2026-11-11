# Paste parity checklist

Goal: on Windows 11, the closest possible equivalent of Paste for macOS, in looks and behavior.
Sources: Paste features as publicly documented; OpenPaste (`openwarelabs/open-paste` @ `164115e`) and
EcoPaste (`upstream` @ `5139d30`) verified in code. Last updated: 2026-11-11 (Mac session: rebrand, chips, edit text, drag to pinboard, link previews, design).

Legend: ✅ done in the shelf · 🟡 exists (backend or old vertical UI) but not yet in the shelf / partial · ❌ missing.
Priority: **P0** first iteration · **P1** next · **P2** later.

## Shelf and look

| Paste feature | Status | Where it comes from / what is left | Prio |
|---|---|---|---|
| Bottom shelf on the cursor monitor, never steals focus | ✅ | this fork: `WindowPosition::Bottom` + non-activating window | — |
| Horizontal cards, header tinted with the app color, type + relative time | ✅ | `ShelfCard.tsx`, `useAppColor.ts` | — |
| Large previews: text, image, color swatch, link, files | ✅ | `ShelfCard.tsx` (link = domain + URL, no web preview yet) | — |
| Translucent panel (acrylic) + rounded corners + slide-up entrance | ✅ | `apply_shelf_backdrop`, `.shelf-panel`; verify acrylic stays blurred while the window is inactive | P1 |
| Pinboards as named tabs with color dots in the top bar | ✅ | `Group.tsx` shelf tabs + `clipboard_groups.color` (migration 0002); empty starter pinboard "Appunti utili" created once | — |
| Light / dark theme | ✅ | Plico identity: coral / deep-coral accent on ink / paper, tinted glass cards per type, glass pills; both themes checked on macOS 2026-11-11; Windows acrylic pending | — |
| Card hover actions hidden, context menu on right click | ✅ | native menu from EcoPaste | — |
| Number badges 1–9 while holding Ctrl | ✅ | large badge over the app icon (`ShelfCard.tsx`) — not yet checked in the running app | — |

## Keyboard and paste

| Paste feature | Status | Notes | Prio |
|---|---|---|---|
| Type to search without focusing | ✅ | keyboard hook → search box | — |
| ←/→ navigate, Enter paste, Esc close | ✅ | | — |
| Ctrl+1…9 quick paste | ✅ | EcoPaste | — |
| Paste as plain text (Shift+Enter) | ✅ | hook forwards Shift with Enter; Ctrl+Enter still works | — |
| Space = full preview (Quick Look) | ✅ | hold Space; panel placed above the shelf, centered on the card (`window/preview.rs`) | — |
| Multi-select (Shift/Ctrl) and paste several items together | 🟡 | Shift+Arrow (checked with `scripts/qa/multi-test.ps1`), Ctrl+click toggle, Shift+click range; Enter pastes all (text joined by newlines, other kinds one after another), Esc cancels. Mouse part not checked in the running app (elevated app drops injected clicks) | P1 |
| Paste Stack (collect, then paste in sequence) | ❌ | new | P2 |
| Dead keys / IME in type-to-search | ❌ | forward composition or switch to focusable input | P1 |
| Global shortcut configurable, Win+V takeover | ✅ | EcoPaste | — |
| Paste-feel defaults: ⌥V / Alt+V to open, copy sound on | 🟡 | both exist as settings (shortcut configurable, `clipboard.feedback.copySound` off by default); change the defaults for new installs, own sound asset, check ⌥V "√" and Windows Alt+V menu conflicts | P1 |

## Items and pinboards

| Paste feature | Status | Notes | Prio |
|---|---|---|---|
| Create / rename / recolor / reorder / delete pinboards | ✅ | group modal has a Paste-style color picker | — |
| Add item to pinboard (menu, drag & drop) | ✅ | menu ✅; drag a card onto a pinboard tab or Preferiti, with an outline on the tab while dragging (`drag_out::tracker` polls the cursor during the native drag). Checked on macOS; Windows pending (not compiled on the Mac) | — |
| Item in several pinboards | ✅ | `clipboard_item_groups` N:N (migration 0003), checkable "Raccolte" menu, colored dots on cards — not yet checked in the running app | — |
| Rename item (custom title) | ✅ | EcoPaste note shown as card title, labelled "Rinomina" | — |
| Edit text item | ✅ | "Modifica testo" in the menu, ⌘E / Ctrl+E (also from the Space preview); full text loaded from Rust, type re-detected, place and metadata kept; rich text saved as plain with a warning; masked sensitive items refused. Checked on macOS; Windows pending | — |
| Undo delete | ✅ | Ctrl+Z within 10 s (`clipboard/trash.rs`), image file kept until expiry — not yet checked in the running app | — |
| Drag item out into another app | ✅ | EcoPaste `drag_out` | — |
| Rich link preview (title, image) | ✅ | image, title, favicon, site name; fetched in Rust with a public-address policy (also after DNS and redirects), size/time limits, no cookies; never for sensitive items or local addresses; setting "Anteprima dei link" (on). Checked on macOS; Windows pending | — |
| Text recognition (OCR) in images, searchable | ❌ | Windows.Media.Ocr, local | P2 |

## Search

| Paste feature | Status | Notes | Prio |
|---|---|---|---|
| Instant full-text search | ✅ | SQLite FTS5 trigram | — |
| Filter by type | ✅ | Testo / Link / Immagine / File / Colore: chip in the search bar (filter menu) and five quick icons in the top bar, same state; Rust `ClipboardTypeFilter` (text excludes links and colors). Icons checked on macOS; Windows pending | — |
| Filter by app | ✅ | app chip from the filter menu (apps with history items, `list_history_apps`); `app:name` / `app:"two words"` still typed by hand | — |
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
| macOS build verified | 🟡 | 2026-11-10 on macOS 27.0.1 arm64: release `.app` builds (needs `src-tauri/.cargo/config.toml`, see ROADMAP), gates green; checked capture (text, URL, source app), ⌥C shelf at the bottom without taking focus, type-to-search, Enter and click + Enter paste into TextEdit (needs the accessibility permission, re-granted after each ad-hoc rebuild). Not checked: images/files, Space preview, multi-select, drag out, tray, Preferences; signed build | P1 |
| Launch at login, tray | ✅ | | — |
| Updater pointing to our own releases (or off) | ✅ | off (`UPDATES_ENABLED = false`), UI entries hidden; own channel later (M7) | — |
| Signed installer | ❌ | Defender false positives upstream (#1380) | P1 |
