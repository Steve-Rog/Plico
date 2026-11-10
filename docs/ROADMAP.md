# ClipboardSuper roadmap

Paste for macOS, on Windows 11 (and macOS), built on a fork of EcoPaste (Tauri 2 + Rust + React).
Milestones adapted from `../AUDIT-FASE1.md` §7 (Hypothesis C, EcoPaste base). Feature-level status lives in
`docs/PASTE-PARITY.md`; this file tracks milestones and what blocks them. Maintained with the `cs-pm` skill.
Last updated: 2026-11-11.

Legend: ✅ done · 🔄 in progress · ⬜ todo · ⛔ blocked on the user.

## Current position

- Spike "non-activating bottom shelf + type-to-search": ✅ `99c345e`
- Paste-style UI (cards, top bar, acrylic panel): ✅ `dfe751f`
- P0 batch (pinboard colors, Italian locale, Shift+Enter plain paste, password-manager filter, Space preview above the shelf): ✅ `26c3bb7`
- Project skills `cs-*`, review agents, `scripts/qa/`: ✅ `2d81f26`
- P1 batch 1: app filter `a094cd1`, undo delete `1548303`, number badges `da2b72e`, updater off `0be8878`, item in several pinboards `61d06a4` — ✅ committed, gates green (clippy, 185 Rust tests, tsc, biome, i18n), **not yet verified in the running app**.

We are between M4/M5 (UI and Paste features) with M1/M2 partly done; M6 and M7 not started.

## Milestones

| # | Milestone | Status | Done | Left |
|---|---|---|---|---|
| M0 | Baseline | 🔄 | fork, Windows release build, RAM/CPU/latency measurements (AUDIT §9) | compatibility matrix: Chrome, Edge, VS Code, Office, Terminal, WPS (Shift+Insert vs Ctrl+V) |
| M1 | Fork cleanup | 🔄 | it-IT frontend + Rust, default language; CSP set and `asset:` scope limited to the resources dir (checked on the release build: thumbnails and app icons load) | updater off (P1, in progress); rebranding (name, icon, identifier ⛔); key Chinese comments |
| M2 | Backend | 🔄 | password-manager markers (Windows + macOS); pinboard colors (migration 0002) | N:N item ↔ pinboard table (P1, in progress); app filter (P1, in progress); undo delete buffer (P1, in progress); date filter (P2); `(is_pinned, updated_at)` index; read pool separate from write pool; image processing off the watcher thread |
| M3 | Shelf window | ✅ | bottom shelf on the cursor monitor, non-activating, acrylic, rounded corners, slide-up; tested 1920×1200 + 3440×1440 | verify acrylic stays blurred while inactive; mixed-DPI multi-monitor (moved to M6) |
| M4 | Paste-style UI | ✅ | done natively on EcoPaste instead of porting the OpenPaste renderer: horizontal cards, app-color headers, pinboard tabs, type-to-search, Space preview | light-theme colors; type filter chips; IME / dead keys in type-to-search (all P1) |
| M5 | Paste features | 🔄 | Ctrl+1…9, plain paste, drag out, pinboard reorder/recolor | P1: number badges, edit text, rename wording, multi-select, drag onto tab · P2: Paste Stack, rich link preview (opt-in network), OCR |
| M6 | QA and performance | ⬜ | `scripts/qa/` e2e checks | 10k/50k items, 8K images, mixed-DPI monitors, 24–72 h soak, IME, elevated apps, WebView2 RAM (~190 MB private) |
| M7 | Release | ⛔ | — | code signing ⛔, NSIS and/or MSIX, autostart via Task Scheduler, portable build, docs; macOS build verified ⛔ |

## Next (after the P1 batch lands)

1. Close P1 rows still open in PARITY: check Ctrl/Shift+click of multi-select by hand, IME / dead keys, type filter chips, drag onto tab, light theme. (M4/M5)
2. M1: rebranding once the name is decided. (M1)
3. M0 compatibility matrix + start M6 load tests (10k items, images). (M0/M6)
4. M7 prep: installer config and release workflow, ready for when signing and CI are available.

## Needs the user

| Item | Why | Blocks |
|---|---|---|
| Code-signing certificate (OV/EV or Azure Trusted Signing) | Defender false positives on unsigned builds (upstream #1380) | M7 signed installer |
| A Mac or a macOS CI runner | macOS build and NSPanel path never verified | "macOS build verified" (P1), M7 macOS |
| Re-enable GitHub Actions on `Steve-Rog/ClipboardSuper` (currently disabled) + secrets | CI gates and release builds | M6/M7 automation |
| Final product name, icon, bundle identifier | rebranding; changing `com.ayangweb.eco-paste` moves the data dir → needs a migration | M1 rebranding |
| Updater decision: off for good, or own endpoint + signing key | upstream endpoint is an expired domain | M1, M7 |
| Opt-in policy for network features (link previews, sync) | privacy | P2 items |

## Risks

- IME / dead keys not handled by type-to-search (keyboard hook path).
- macOS unverified: code paths kept cross-platform but never built.
- WebView2 memory: ~190 MB private at idle; fewer preloaded webviews / light mode in M6.
- Upstream drift: large diffs in files EcoPaste changes often make merges costly.
- Unsigned builds flagged by Defender until M7.

## Resume here (handover — 2026-11-11)

State: branch `main`, P1 batch 1 committed (see "Current position"). The release build in
`src-tauri/target/release` is **older** than these commits.

1. **Verify P1 batch 1 in the real app** (`cs-verify`): rebuild (`pnpm tauri build --no-bundle`; stop the
   running EcoPaste first — if elevated, ask the user to quit it from the tray), then check by hand or with
   `scripts/qa`:
   - search `app:chrome` (and `app:"two words"`) filters by source app;
   - delete a card → toast "Eliminato · Ctrl+Z per annullare" → Ctrl+Z brings it back (also an image);
   - hold Ctrl → big number badges 1–9; Ctrl+3 pastes the 3rd card;
   - right-click → "Raccolte" with checkmarks: add one item to two pinboards, dots appear on the card,
     both pinboard tabs list it, unchecking removes it;
   - migration 0003 applied on the existing DB (old single-group items still in their pinboard);
   - tray has no "Controlla aggiornamenti"; Preferences has no Updates section.
   Then `cs-review` and push (`git push`; pushes to `origin main` were approved by the user).
2. **P1 left**: edit text item (`cs-rust-backend` + `cs-frontend`), multi-select + paste several,
   type filter chips, drag a card onto a pinboard tab, dead keys / IME in type-to-search,
   light theme tuning, check acrylic stays blurred while inactive, app chip for `app:` filter.
3. Housekeeping done: `.gitattributes` forces LF on `*.sql` (stable sqlx migration checksums across OSes).
4. Needs the user: see table above (signing certificate, Mac/CI, Actions, product name, updater, network policy).

### Verification run 2026-11-11 (release build of `9bebe3e`)
- ✅ gates (biome, tsc, i18n, fmt, clippy, 185 tests); migration 0003 applied on the real DB.
- ✅ `app:pwsh` + Enter pasted the newest pwsh item; ✅ Ctrl+Delete then Ctrl+Z restored the item (DB count 1→0→1).
- ✅ "Query not cleared on hide" was NOT a bug: with logging, Esc and Enter both cleared the typed query on hide,
  and a clean `p1-test.ps1` run passed (app filter paste, undo delete 1→0→1). The earlier failure came from the
  delete-confirm dialog blocking the script: `p1-test.ps1` needs `clipboard.content.deleteConfirm = false`.
- ✅ number badges 1–6 seen in `scripts/qa/run/p1-badges.png` (from an earlier run).
- ⏳ not yet checked: multi-pinboard menu by hand, tray/Preferences without updater entries.

### Review of P1 batch 1 (`104238e..7124d7e`, 2026-11-10)
Gates green; Rust, React and security reviewers: no Blocker, verdict "approve with fixes". Fix before release:
- ✅ fixed 6825078 **High** `clipboard/trash.rs`: quit inside the 10 s undo window left the image file orphaned. `finalize_pending` now runs on `RunEvent::Exit`. Still open: a crash or kill leaves the orphan; a startup sweep of unreferenced image files would cover it.
- ✅ fixed 6825078 **Medium** `List.tsx` Ctrl+Z handler: now returns early inside input / textarea / contenteditable. Not checked: on Windows the keyboard hook may still consume Ctrl+Z before a focused text field sees it.
- ✅ fixed (uncommitted) **Medium** `split_app_filters`: text without an `app:` token is passed through untouched; the prefix is case-insensitive (`App:`).
- ✅ fixed (uncommitted) **Medium** `restore_last`: when the same content was re-copied, pinboards, favorite, pin and note are merged into that copy; dangling source app / pinboard references are cleared up front instead of retrying on any error.
- ✅ fixed (uncommitted) **Medium** `toggle_item_group`: one transaction, errors for a missing item or pinboard (test added). Open: legacy `clipboard_items.group_id` is still not kept in step.
- ✅ fixed (uncommitted) **Medium** `merge_item_groups`: memberships are matched by `content_hash`, so deduplicated items keep their pinboards; skipped rows are logged.
- 🟡 partly fixed (uncommitted) updater leftovers: `download`/`install` are gated by `UPDATES_ENABLED`. Open: the `/update` route and the dead endpoint in `tauri.conf.json` (left alone: plugin config is needed to build).
- ✅ fixed (uncommitted) **Nit** `ShelfCard` dots have `aria-label` and a cap of 4; `Highlight` const moved above its JSDoc and whitespace collapsed only when an `app:` token was removed; unused `updateClipboardItemGroup` removed.

- ℹ️ Dead keys (e.g. US-International layout): the hook returns nothing for a dead key, so it reaches the app behind the shelf and the next key is not composed. The Italian layout has no dead keys, so this only matters for other layouts. Not fixed (needs a layout to test on).

- ℹ️ Multi-select (commit after 5f39756): backend `paste_clipboard_items`, Shift+Arrow checked by `scripts/qa/multi-test.ps1` (3 cards pasted in order, Esc clears). Ctrl+click / Shift+click could not be automated: the app runs elevated and Windows drops injected mouse clicks; the hook now also forwards Shift so those clicks work without focus. Check by hand.
