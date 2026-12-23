# Paste parity checklist

Goal: on Windows 11, the closest possible equivalent of Paste for macOS, in looks and behavior.
Sources: Paste features as publicly documented; OpenPaste (`openwarelabs/open-paste` @ `164115e`) and
EcoPaste (`upstream` @ `5139d30`) verified in code. Last updated: 2026-12-23 (turning
cards, QR codes, dust, tickets, fan of selected cards, overview). This file is the only place for per-feature status: ROADMAP points here.

Legend: ✅ done in the shelf · 🟡 exists in the backend but not yet in the shelf / partial · ❌ missing.
Priority: **P0** first iteration · **P1** next · **P2** later.

## Shelf and look

| Paste feature | Status | Where it comes from / what is left | Prio |
|---|---|---|---|
| Bottom shelf on the cursor monitor, never steals focus | ✅ | this fork: `window/position.rs` (`dock_shelf`) + non-activating window | — |
| Horizontal cards, header tinted by content type, source or custom title | ✅ | `ShelfCard.tsx`, `TYPE_HEADER_COLORS` (`constants/brand.ts`); copy time in the preview | — |
| Large previews: text, image, color swatch, link, files | ✅ | `ShelfCard.tsx`, text sized by length and lines, emoji / numeric code / IBAN / phone layouts (`lib/cardShape.ts`), email as a contact, color filling the card with its name, path with the name first, link without an image, one file; date, amount, calculation and table cards; time labels above the cards with a sticky current label (`lib/timeline.ts`) and a pill while scrolling fast; pasted cards lift, received cards glow once, a trackpad tick on macOS (links with image + title when the link preview is fetched); a card with one image file shows a 300 px thumbnail made by Plico, never the original: `image` crate formats, SVG (`resvg`), HEIC / HEIF / AVIF through ImageIO on macOS and WIC on Windows (needs the Store HEIF + HEVC / AV1 codecs, not when Plico runs elevated; checked on the PC 2026-11-20) | — |
| Translucent panel (native material) + rounded corners + slide-up entrance | ✅ | macOS `.hudWindow` material (`apply_clipboard_panel_material`), Windows acrylic kept active (`keep_shelf_backdrop_active`), `.shelf-panel`, glass cards on an opaque floor (docs/SHELF-GLASS.md, 2026-11-14); acrylic while inactive still to check on the PC | P1 |
| Pinboards as named tabs with color dots in the top bar | ✅ | `Group/PinboardTab.tsx` shelf tabs + `clipboard_groups.color` (migration 0002); empty starter pinboard "Appunti utili" created once | — |
| Light / dark theme | ✅ | Plico identity: coral / deep-coral accent on ink / paper, tinted glass cards per type, glass pills; checked on macOS and on the Windows acrylic 2026-11-11; shelf light theme checked by the user on macOS 2026-11-13 (colorful wallpaper, pinned card, drag onto a pinboard) | — |
| Card hover actions hidden, context menu on right click | ✅ | native menu from EcoPaste | — |
| Number badges 1–9 while holding Ctrl | ✅ | large badge over the app icon (`ShelfCard.tsx`); checked on Windows 2026-11-11 | — |

## Keyboard and paste

| Paste feature | Status | Notes | Prio |
|---|---|---|---|
| Type to search without focusing | ✅ | keyboard hook → search box | — |
| ←/→ navigate, Enter paste, Esc close | ✅ | | — |
| Ctrl+1…9 quick paste | ✅ | EcoPaste | — |
| Switch pinboard with ⌘/Ctrl+←/→ | 🟡 | One view at a time: History, Favorites or one pinboard, for clicks and keys; the type filter still combines. ⌘←/→ on macOS, Ctrl+←/→ on Windows, Tab / Shift+Tab too, in tab-bar order and around, hidden pinboards skipped, a held key steps once; ⌘←/→ still move the caret in a search with text on macOS. macOS checked in the mocked shelf 2026-12-17; Windows hook payload (`ctrlKey`, `repeat`) compiled by CI, not tried on the PC | — |
| Select all, Home / End, page keys, menu key | 🟡 | ⌘/Ctrl+A selects the view's first 500 cards (`list_clipboard_item_ids`); Home / End, PgUp / PgDn; Shift+F10 / Menu key open the card menu at the card; plain Delete removes the card on Windows. macOS checked 2026-12-03; Windows hook keys compiled by CI, not tried on the PC | — |
| Paste as plain text (Shift+Enter) | ✅ | hook forwards Shift with Enter; Ctrl+Enter still works | — |
| Paste as Markdown / code block / link (Plico extra) | ✅ | Not in Paste (closest: Pastebot filters, PowerToys Advanced Paste). Item menu "Incolla come" submenu, ⌥/Alt+Enter or ⌥/Alt+←/→ turns the card to show each format's result (←/→ change it, Enter pastes; a masked card shows dust until Space uncovers it, and stays readable if it was held while turning; a multi-selection opens the formats as a menu; the last side of a link is its QR code, made locally, which Enter pastes as a PNG); HTML → GFM with `htmd` (scripts / styles / `data:` images dropped, links only to web / mail, ≤ 2 MB, nesting ≤ 128), code block with a light language guess, inline code, link from the stored preview title, formatted text from Markdown (`pulldown-cmark`, raw HTML as text, links only to web / mail, images as links), indented / compact JSON (re-spaced token by token), colored code (syntect + two-face grammars, inline GitHub-light colors, ≤ 128 KB, not PowerShell), formatted SQL (`sqlformat`), indented XML (`quick-xml`), code without prompts (tidying ≤ 64 KB) / line numbers; for text that is not code: single line, clean spacing, UPPERCASE / lowercase / sentence case (`text.rs`); link without tracking parameters (`link.rs`, fixed list, signed links untouched, no network); text recognized in an image (same rule as "Copy Text"); one fixed menu order, code forms last; a multi-selection is joined then converted; result not stored, counts as a use (`clipboard/transform/`). Code cards: "Code · <language>" header and colored text in card and preview (language from VS Code's `vscode-editor-data` or the guess, column `code_language`, migration 0007). macOS submenu and paste checked 2026-12-04; Windows menu rows, Alt+Enter (one card and a multi-selection) and formatted text / colored code into Word / Outlook checked by the maintainer 2026-12-04. Next: Paste Stack | P2 |
| Overview of the whole view (Plico extra) | ✅ | ⌘/Ctrl+↑, trackpad pinch or the grid button: mini cards in columns by time group (`Overview.tsx`, `usePinch.ts`); Enter / click goes to the card, nothing is pasted from it. Pinch still to be tried on real trackpads | — |
| Open a copied ticket in Jira / Linear (Plico extra) | ✅ | Card menu and ⌘/Ctrl+O when an address is set in Preferences → Capture (`clipboard/ticket.rs`): Jira site, Linear workspace or a template with `{ticket}`; web pages only | — |
| Space = full preview (Quick Look) | ✅ | hold Space; panel placed above the shelf, centered on the card (`window/preview.rs`) | — |
| Multi-select (Shift/Ctrl) and paste several items together | ✅ | The selected cards gather in a fan in paste order (`SelectionDeck.tsx`). Shift+Arrow, Ctrl+click toggle, Shift+click range; Enter pastes all (text joined by newlines, other kinds one after another), Esc cancels; a plain click / plain arrow / filter change drops the selection, as in Paste. Checked by the user on Windows 2026-11-11; macOS pending | — |
| Paste Stack (collect, then paste in sequence) | ✅ | "Coda di incolla": ⌥⇧C / Alt+Shift+C, shelf button or tray starts it; copies made while it runs join it, cards join from the menu (multi-selection too) or by drag onto the panel; ⌥⇧N / Alt+Shift+N (Plico's own shortcut, registered only while a stack runs, ⌘V / Ctrl+V never intercepted) pastes the next item; FIFO, reversible, rows removable; floating non-activating panel; in memory only (`paste_stack/`, `window/paste_stack.rs`, `pages/PasteStack`). Checked by the user on macOS 2026-11-15; Windows checked by the maintainer 2026-12-04 | P2 |
| Dead keys / IME in type-to-search | 🟡 | macOS ✅ 2026-11-13: the shelf keeps the search box quietly focused so macOS composes dead keys, ⌥ characters and IME; list keys skip compositions. Windows 🟡 2026-11-16: the hook composes dead keys (`keyboard/dead_keys.rs`, 8 tests) and leaves an open CJK IME to the app, so type-to-search is Latin only; not tried in the running app with a dead-key layout (US-International) | P1 |
| Global shortcut configurable, Win+V takeover | ✅ | EcoPaste | — |
| Paste-feel defaults for new installs | ✅ | ⌥⇧V / Alt+Shift+V to open (⌥V types "√" on macOS, Alt+V opens menus on Windows), own copy sound on, delete without confirmation (Ctrl+Z undoes), a pasted item moves to the front (`updateOnReuse`); saved settings keep their values | — |

## Items and pinboards

| Paste feature | Status | Notes | Prio |
|---|---|---|---|
| Create / rename / recolor / reorder / delete pinboards | ✅ | group modal has a Paste-style color picker | — |
| Add item to pinboard (menu, drag & drop) | ✅ | menu ✅; drag a card onto a pinboard tab or Preferiti, with an outline on the tab while dragging (`drag_out::tracker` polls the cursor during the native drag). Checked on macOS, and on Windows with synthetic drags 2026-11-11 (live highlight, card-like ghost, one notification); the macOS drag-state fix after the review is not built on the Mac yet | — |
| Item in several pinboards | ✅ | `clipboard_item_groups` N:N (migration 0003), checkable "Raccolte" menu, colored dots on cards — not yet checked in the running app | — |
| Automatic pinboard rules | 🟡 | Local opt-in by source app and type, with scoped refresh of the affected shelf tab. Windows desktop verification pending. | P1 |
| Rename item (custom title) | ✅ | EcoPaste note shown as card title, labelled "Rinomina"; Enter saves, Shift+Enter new line, Esc cancels | — |
| Edit text item | ✅ | "Modifica testo" in the menu, ⌘E / Ctrl+E (also from the Space preview) opens an editor window above the shelf (2026-11-13: replaces the cramped modal; 1 MB texts stay responsive, line / character count, monospace toggle, ⌘S / ⌘Enter save, Esc asks before dropping changes); full text loaded from Rust, type re-detected, place and metadata kept; rich text saved as plain with a warning; masked sensitive items refused. Checked on macOS; Windows pending | — |
| Edit image item | 🟡 | Card menu and edit shortcut open a copy in the system editor. Saving sends the result to History. macOS menu, shortcut and save verified. Windows desktop verification pending. | P1 |
| Undo delete | ✅ | Ctrl+Z within 10 s (`clipboard/trash.rs`), image file kept until expiry; checked on Windows 2026-11-11 (DB count 1→0→1) | — |
| Pin an item to the top | ✅ | pinned items come first; glowing accent edge + round pin badge on the app icon (Ctrl+T / ⌘T). Checked on Windows 2026-11-11 | — |
| Drag item out into another app | ✅ | EcoPaste `drag_out` | — |
| Rich link preview (title, image) | ✅ | image, title, favicon, site name; fetched in Rust with a public-address policy (also after DNS and redirects), size/time limits, no cookies; never for sensitive items, local addresses or links that look like a secret / one-time link (token, code, signature parameters, reset / verify / unsubscribe paths); setting "Anteprima dei link" (on). Checked on macOS, and on Windows 2026-12-04 | — |
| Text recognition (OCR) in images, searchable | ✅ | on the device: macOS Vision, Windows `Windows.Media.Ocr`; background worker at low priority, new copies first, then a resumable newest-first backfill (migration 0006 `ocr_text` / `ocr_status`); text also in `search_text`, so type-to-search finds it; "Copia testo" in the menu of image / one-image-file cards (local files only, decoded by Plico, no HEIC); never for sensitive items (concealed copies recorded anyway are now sensitive), text with a key / token dropped, images over 40 MP / 40 MB skipped; setting "Testo nelle immagini" (on). Checked on macOS, and on Windows 2026-12-04 | — |

## Search

| Paste feature | Status | Notes | Prio |
|---|---|---|---|
| Instant full-text search | ✅ | SQLite FTS5 trigram | — |
| Filter by type | ✅ | Testo / Link / Immagine / File / Colore: chip in the search bar (filter menu) and five quick icons in the top bar, same state; Rust `ClipboardTypeFilter` (text excludes links and colors). Icons checked on macOS; Windows pending | — |
| Filter by app | ✅ | app chip from the filter menu (apps with history items, `list_history_apps`); `app:name` / `app:"two words"` still typed by hand | — |
| Filter by date | ✅ | "Data" group in the filter menu: Oggi / Ieri / Ultimi 7 giorni / Ultimi 30 giorni, by copy time in local calendar days (DST-safe), chip with ✕, transient; Rust `ClipboardDateFilter`. Checked on macOS 2026-11-17 and Windows 2026-11-20 | — |
| Show in History | 🟡 | Single-card menu from search, filters, Favorites or a pinboard. Selects the card in a temporary copy-time view. Windows interaction still to verify. | P1 |

## History, privacy, storage

| Paste feature | Status | Notes | Prio |
|---|---|---|---|
| Retention (day/week/month/year/forever) | ✅ | `history.retention` + `max_count` + periodic cleanup; favorite, pinned and pinboard items are kept | — |
| Pause capture | ✅ | tray panel: 15 minutes, 1 hour, until tomorrow at 8, or until resumed | — |
| Exclude apps | ✅ | `filters.excluded_app_ids` | — |
| Ignore password managers (clipboard markers) | ✅ | Windows + macOS markers, switch in Preferences → Privacy (`sensitive.ignoreConcealed`, on by default) | — |
| Secret detection / redaction | ✅ | EcoPaste `secrets.rs` (beyond Paste); masked cards are covered by the same dust whatever their length, Space or the eye button held shows the text on the card (`useSecretReveal.ts`) | — |
| Clear history (keep pinboards) | ✅ | | — |
| Backup / restore | ✅ | encrypted backups (beyond Paste) | — |
| Sync between devices | 🟡 🔄 | Manual send since 1.4.0, per-device automatic sending since 1.5.1 (ROADMAP "Next" 1). Plico uses local network sharing. The Devices tab turns LAN sharing on (on Windows with the firewall rule it needs), pairs devices and manages saved trust. "Send to" in the card menu sends a text card. "Send automatically" shares new text copies with the selected device and is off by default. Received cards show their device. Keys, tokens and sign-in links travel only with "Allow sensitive content" on at both ends. Left: deferred edge cases. | P2 |

## Settings and platform

| Item | Status | Notes | Prio |
|---|---|---|---|
| Italian localization | ✅ | it-IT frontend + Rust (tray, menus, errors); default language, system locale `it*` detected | — |
| macOS build verified | ✅ | every release since 1.2.1 ships a universal `.dmg` from `release.yml`, signed with a stable self-signed certificate, not notarized; local builds with `scripts/build-mac-app.sh` use the same identity, so Accessibility is granted once. macOS checks per feature are in the rows above | — |
| Launch at login, tray | ✅ | tray panel (macOS click, Windows right click): pause, quick switches, update | — |
| Updater pointing to our own releases (or off) | ✅ | own releases since 1.2.2: daily check (setting "Controlla aggiornamenti") and on demand from Preferences or the tray, signed with Plico's own minisign key (`updater.json`); "Update and restart" in the notification, tray and Preferences installs it (`update_notice/`) | — |
| Signed installer | ❌ | Defender false positives upstream (#1380) | P1 |
