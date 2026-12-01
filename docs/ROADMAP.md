# Plico roadmap

Paste for macOS, on Windows 11 (and macOS), built on a fork of EcoPaste (Tauri 2 + Rust + React).
Milestones adapted from `../AUDIT-FASE1.md` §7 (Hypothesis C, EcoPaste base). Feature-level status lives in
`docs/PASTE-PARITY.md`; this file tracks milestones and what blocks them. Maintained with the `cs-pm` skill.
Last updated: 2026-12-01 (Mac, `main` at `a720a09`: PRs #47–#51 built and checked on macOS).

Legend: ✅ done · 🔄 in progress · ⬜ todo · ⛔ blocked on the user.

> **Next session on the Mac: start at [Resume here — Mac, 2026-12-01](#resume-here--mac-handover-2026-12-01-from-the-windows-pc).**
> Older handovers below ([Windows 2026-11-16](#resume-here--windows-handover-2026-11-16-from-the-mac),
> [Mac 2026-11-11](#resume-here--mac-handover-2026-11-11-from-the-windows-pc)) are kept for their evidence.
> Since 2026-11-17 Plico is on tauri 2.12 (tao 0.37), checked on both platforms, see
> [Panic at Windows shutdown](#panic-at-windows-shutdown-2026-11-17-pc-branch-claudetao-endsession-panic).

## Resume here — Mac (handover 2026-12-01, from the Windows PC)

State: `main` = `origin/main` at `e8cbc60`, no open PRs, everything pushed. The Mac last built
around PRs #43 / #44 (2026-11-17). Since then the PC landed:

| Commit / PR | What | Touches macOS? |
|---|---|---|
| `3b9ef00` | shelf no longer reappears at the end of its close slide | no (`window/windows.rs`) |
| `733be89` | HEIC / AVIF thumbnails through WIC | shared `file_thumbnail.rs`, `lib.rs`: **compile** |
| #47 `22baf6d` | updater removed end to end + `release-windows.yml` | yes: Rust, settings, tray, Preferences, `tauri.conf.json`, `scripts/build-mac-app.sh` (no `-c` override) |
| #48 `c3368f5` | history cleanup and "clear history" no longer delete items in a pinboard | yes: shared `db/items.rs`, `clipboard/cleanup.rs` |
| #49 `0c8b0c8` | NSIS installer offers Italian first | no (Windows bundle config) |
| #50 `7d4f3cf`, `747d7f3` | CI runs only with the `ci` / `ci-macos` PR label | no (workflows, AGENTS.md, skills) |

**None of #47 / #48 / `733be89` has been compiled on macOS.** Windows: all gates green, installed
and used by the user; the Italian installer was checked by the user on 2026-12-01.

### 1. Build and check on the Mac — ✅ done 2026-12-01 (`a720a09`)
Result, on the Mac:
- Gates: `cargo fmt --check`, clippy `-D warnings` clean, `cargo test --lib` 369 passed (9 ignored),
  `biome check src`, `tsc`, Vitest 111, i18n in sync. No compile fix needed for #47 / #48 /
  `733be89`. `pnpm lint` (whole repo) fails only on `branding/` (manifest / SVG of the identity
  kit, there since PR #1, never checked by CI): not a regression.
- Release build (`scripts/build-mac-app.sh`) run on a throwaway `HOME` copy of the real data:
  - tray menu built without an update item (source); Preferences show Cattura / Cronologia /
    Azioni / Interfaccia / Scorciatoie / Dati, no "Aggiornamenti", no About tab;
  - the real `settings.json` still had the old `update` object: it loaded, and the key was gone
    after the next save, the other sections untouched;
  - retention set to 7 days with 36 old items, 3 of them in a pinboard: startup cleanup removed
    33, kept the 3 and their links; "Svuota cronologia" (with "Elimina anche i preferiti")
    removed 5 new items and kept the 3 pinboard ones; dialog and Preferences texts say pinboard
    items stay;
  - HEIC (system wallpaper, 9 MB), AVIF and `.HEIF` files cards show their ImageIO thumbnails,
    3 PNGs in the cache, no original open in Plico or WebContent; no error or panic in the log.
- The user's Plico was rebuilt from `a720a09` and relaunched on the real data.

Original checklist:
1. Quit Plico, `git pull`, `pnpm install`, `pnpm build:icon` if the icons are missing.
2. In `src-tauri`: `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`,
   `cargo test --lib`; then `scripts/build-mac-app.sh` (now without the updater override).
3. In the running app:
   - tray menu has no "Controlla aggiornamenti";
   - Preferences: no "Aggiornamenti" section, no About tab, everything else as before;
   - an old `settings.json` with an `update` object still loads, and the key is gone after the
     next save (`~/Library/Application Support/app.plico/prod/settings.json`);
   - pinboard items survive the startup history cleanup and "Svuota cronologia" (#48);
   - files cards with HEIC / AVIF still get their ImageIO thumbnails (`733be89` touched the
     shared code).
4. Older macOS checks still open: see [Resume here — Mac 2026-11-11](#resume-here--mac-handover-2026-11-11-from-the-windows-pc)
   and the shelf motion notes; drop what is already done.

### 2. Next: public release with an update notice (decided 2026-12-01 with the user)
Plan recommended to the user and accepted for the Mac. Each step needs the user where marked.

1. **History audit before going public** (S, read-only). Run `cs-security-auditor` over the
   whole git history (`git log -p --all`), not only `HEAD`. Look for:
   - secrets, tokens and keys;
   - personal data: commit emails, names, real paths, logs or screenshots with real clipboard
     content;
   - `.trellis/workspace/` journals and session traces;
   - docs naming work or clients;
   - QA and branding files.

   Report a list. If something is serious: rewrite history, or start a fresh public repo from a
   clean tree. **The user decides and flips the repo to public** (Settings → General); it
   cannot be undone in practice.
2. **Why public:** Actions are free and unlimited on public repos, macOS included, which ends the
   billed-minutes problem and gives a free macOS CI. Releases are downloadable without a token.
   There is a possible free Windows code signing for open source (SignPath Foundation: terms not
   verified yet). If the user keeps the code private instead: a separate public `plico-releases`
   repo for installers + `latest.json` (CI stays billed, signing stays paid).
3. **Release + update notice** (S/M, P1 before giving Plico to anyone else):
   - `release-windows.yml` also publishes a `latest.json` (version, date, notes, download URL).
   - Rust: at startup and then once a day, a single HTTPS `GET` of `latest.json` from GitHub
     Releases. It compares the semver with the app version and emits an event. The frontend
     shows "È disponibile la X — Scarica", which opens the release page.
   - The request sends no clipboard data. A setting "Controlla aggiornamenti" (on by default)
     turns it off. The first run says so (offline-first rule, `cs-security`).
   - Texts in it-IT / en-US / zh-CN. No auto-install yet.
   - **Later, if wanted:** auto-install with `tauri-plugin-updater` and our own minisign key
     (`pnpm tauri signer generate`; private key only in a GitHub secret). The removed code is
     in history at `22baf6d^`.
4. First real release (v1.1.1 or v1.2.0) from the workflow, then the P2 items below.

### 3. Still open after that (P2)
- CF_HTML with `StartHTML:-1`: the header is stored as HTML and a paste makes a duplicate
  (see "M0 paste matrix").
- WebView2 memory while scrolling many images, split of `List.tsx`, 24–72 h soak.

### 4. Needs the user (unchanged)
Code-signing certificate (unless the open-source route works), `EcoPasteAdmin` task removal on
the PC, paste in Teams / Slack / Outlook by hand, dead keys with US-International.

### 5. Rules to remember on the Mac
- CI runs only with the `ci` / `ci-macos` label (AGENTS.md table). On the Mac, local gates replace
  `ci-macos`.
- The PC's Claude memory does not travel. Decisions live in this file and in AGENTS.md.

## Resume here — Windows (handover 2026-11-16, from the Mac)

### New since 2026-11-17 (Mac): check these on the PC first
`main` at `9fa4059` (PRs #37–#41). Pull, `pnpm install` (tauri 2.12 / `@tauri-apps/*` 2.12.5),
`pnpm build:icon` if `src-tauri/icons/` is missing, then the gates and the release build (§1 below).
CI did **not** check #39–#41 on Windows: Actions are blocked by billing (see "Needs the user").

Checked on the PC 2026-11-20 (`main` at `ce3344f`, NSIS build installed, elevated, real data,
driven through UI Automation; evidence in each task's `prd.md`, both tasks archived):

1. ✅ **Compile first.** Windows clippy `-D warnings`, `cargo test --lib` (353 passed), biome,
   tsc, Vitest (111), i18n: clean on the first try, no fixes needed.
2. ✅ **Editable shelf shortcuts (PR #40).** Fissa T → G written to `settings.json`; shelf over
   Notepad: Ctrl+G pinned the card (`updated_at` untouched), Ctrl+T reached Notepad; E on Preferito
   and C refused with the right messages; ↺ back to T, and Ctrl+T then unpinned at once.
   Not checked on Windows: the context-menu accelerator text, ✕, the Ctrl-held badges.
3. ✅ **Date filter (PR #41).** Oggi (0 items today: chip + "Niente copiato oggi"), Ieri, Testo +
   Ieri match the database; Backspace removes the date first, Esc the type first (as coded).
   Not checked on Windows: Ultimi 7 / 30 giorni, the app chip, a pinboard tab.
4. ✅ **Shutdown panic fix (PR #37).** Checked 2026-11-18 on the PC: the Windows shutdown at
   17:18 UTC logged "exiting" and "exit cleanup done" and no "panic" (installed `44c7736` build).
   Tray → Esci on the installed `ce3344f` build (elevated, up ~24 h, OCR used) closed it on
   2026-11-20 07:55:41 UTC: the next launch started 17 s later.
5. ✅ Tasks `11-17-editable-shelf-shortcuts` and `11-17-date-filter` archived (by hand: no Python
   on the PC). On the PC the NSIS bundle failed with os error 4395 ("NSIS.exe is outdated.
   Recreating it."): deleting `%LOCALAPPDATA%\tauri\NSIS` let the CLI download it again.

State: `main` = `origin/main` at `44e4b7b`, no open PRs, no open worktrees. PRs #17–#29 were
written and checked by hand on macOS only. CI (`.github/workflows/ci.yml`) built and tested every
one of them on `windows-latest` (fmt, clippy `-D warnings`, `cargo test --lib`, biome, tsc,
Vitest, i18n): it compiles, but **nobody has run any of it on Windows yet**. Expect bugs that only
show at runtime (focus, WebView2, DWM, the keyboard hook, WinRT OCR).

### 1. Build on the PC
1. Quit Plico from the tray. `git pull`, `pnpm install` (since the last PC build the `windows`
   crate gained the WinRT `Media_Ocr` / `Graphics_Imaging` features, and `rodio` is now a
   Windows-only dependency).
2. In `src-tauri`: `cargo clippy --all-targets -- -D warnings`, `cargo test --lib`.
3. Release build (see `cs-verify`):
   `pnpm tauri build --no-bundle`, launch with
   `--plico-admin-restarted` to skip UAC.
4. First start on the real data applies migration **0006** (OCR columns) and starts the OCR
   backfill 20 s later. Back up `%LOCALAPPDATA%\app.plico\prod` first if in doubt.
5. Claude's sandboxed shell cannot send keys to the desktop: QA scripts (`scripts/qa/`) run outside
   the sandbox; mouse and visual checks need the user.

**Done on the PC, 2026-11-16:** steps 1–4. Data backed up to
`%LOCALAPPDATA%\app.plico\prod-backup-2026-11-16`. A fresh clone has no `src-tauri/icons/`
(gitignored): run `pnpm build:icon` before cargo. All static gates green (318 Rust tests).
- **Fixed: startup panic "migration 1 was previously applied but has been modified".** The PC's
  DB recorded migration 1 when `0001_init.sql` was checked out with CRLF (before `*.sql eol=lf`;
  git does not rewrite files already on disk, so the old checkout kept CRLF), and a fresh LF
  checkout changed sqlx's SHA-384 checksum. `db/migration_repair.rs` now runs before the migrator
  and rewrites a stored checksum only when it equals the checksum of the embedded SQL with CRLF
  line endings; any other mismatch is still refused by sqlx. 4 unit tests. Checked on the real
  data: log "migration 1: stored checksum was for CRLF line endings, fixed", then migrations
  0005 and 0006 applied, OCR started with language it-IT.
- **Row 1 (shelf keys) ✅ 2026-11-16.** Automated (`shelf-test`, `arrow-test`, `multi-test`, release
  build, real data): bottom geometry 3440×349, focus stays on the target on open and while typing,
  no leaked letters, search + Enter pastes the match (45–135 ms, same as plain Enter), → + Enter,
  ⇧→ ×2 + Enter pastes three in order, Esc drops the selection. By the user in Notepad: ⇧Enter,
  Ctrl+1…9 with badges, Space preview, Ctrl+⌫ / Ctrl+Z, Ctrl+C / O / D / T / E / M / Q, Tab /
  ⇧Tab, Esc layer by layer, Ctrl+click / Shift+click, drag onto a pinboard tab and Preferiti.
  Note: `shelf-test.ps1` step 3 assumes a paste moves the item to the top; with
  `updateOnReuse = false` the order stays, so "→ + Enter" pasting `beta` again is correct.
- **Row 2 (shelf glass) ✅ 2026-11-16**, checked by the user (`docs/SHELF-GLASS.md` §6 items 1–4):
  blurred acrylic without a click in light and dark, still blurred after search / pinned paste /
  text editor, readable over busy, white and dark windows, focus kept on the target, no frame
  flash, no accent border with "accent color on title bars" on, corners covered. Log has no
  `keep shelf acrylic active failed`.
- **Row 3 (UI polish) ✅ 2026-11-16**, checked by the user under acrylic: multi-select rings not
  clipped, count pill in the top bar, Ctrl number badges on the icon corner, Tab focus rings with
  no ring on scroll containers, "Ctrl + Backspace" fits the context menu in it-IT, editor text
  measure with a classic scrollbar.
- **Row 4 (text editor window) ✅ 2026-11-16**, checked by the user: Ctrl+E opens it above the
  shelf, typing stays in the editor, Ctrl+S saves to the card, Esc asks to discard and the mask
  fills the rounded corners, focus and shelf keys come back to the target after closing, a click
  in the editor keeps the shelf, opening from a focused search box works.
- **Row 5 (Paste Stack) ✅ 2026-11-16**, checked by the user: Alt+Shift+C toggles the panel, new
  copies join in order, Alt+Shift+N pastes them in order in Notepad, Word and a browser with no
  menu bar or Ctrl+Alt+V side effects and ends the stack after the last, panel clicks (reverse /
  remove / clear) keep the target focused, drag of a card onto the panel adds it, an elevated
  target ignores the paste with nothing else happening.
- **Row 6 (OCR) ✅ 2026-11-16.** First start: engine language it-IT; the backfill finished with 9
  images `done` (all with text) and 2 `files` rows `skipped` (DB read-only count). By the user: a
  screenshot is found by a word in it after a few seconds, "Copia testo" pastes its text, Chinese
  text with only the it-IT engine breaks nothing, an online-only OneDrive / network file is
  skipped. `Plico.exe` tree after an hour of checks (editor, stack, previews opened): 345 MB
  private, 43 s CPU total; re-measure at idle after a restart.
- **Row 7 (copy sound) ✅ 2026-11-16.** The user compared the built-in tick (Preferences preview,
  played through rodio) with the Windows system sounds Navigation Start, Menu Command,
  Information Bar and Feed Discovered, and kept the tick; TODO removed from `clipboard/sound.rs`.
- **Row 8 (quit) ✅ 2026-11-16.** Tray → Esci by the user: the process is gone and `Plico.log` ends
  with "quit chosen from the tray menu", "exit requested (code Some(0))", "exiting: committing
  pending deletions", "exit cleanup done".
- Clean-up: the 12 text items the QA scripts copied were deleted from the real DB while Plico was
  stopped (exact `alpha|beta|gamma|one|two|three|multi-A/B/C-<tag>` matches), then Plico was
  relaunched. Left: row 9 and the "To build on Windows" items below.
- **Row 9, migration-failure exit ✅ 2026-11-16.** Debug `cargo build` (no `custom-protocol`, so
  `cfg(dev)` and the `dev` data dirs) with a throwaway `com.ayangweb.eco-paste\dev\db\clipboard.db`
  that is not SQLite: Italian error dialog with the cause ("file is not a database"), OK / Chiudi,
  exit code 1, no `app.plico\dev` and no staging folder left; a second launch tried the import
  again with the same dialog. The throwaway `dev` folder was deleted after.
- **Fixed (found in row 9): a database that cannot be opened crashed silently.** `db::init`
  failing in setup (as with the CRLF checksum above) logged the error and panicked with no message:
  Plico just did not start. Now setup shows a native error dialog (`core/startup_error.rs`, shared
  with the legacy-migration failure; text `DatabaseOpenFailed` in it-IT / en-US / zh-CN) with the
  database folder and the cause, sets up nothing else and exits with code 1. Checked with a debug
  build on a throwaway `app.plico\dev\db\clipboard.db` that is not SQLite: Italian dialog with the
  folder and "file is not a database", OK → exit code 1, no panic in the log, no
  `state/window-state.json` written (the exit skips saving window geometry when no database was
  opened, so the user's shelf size is kept); folder deleted after. `cs-rust-reviewer`: approved,
  medium + low findings applied.
- **Colored tray icon on Windows (2026-11-16, asked by the user).** The white glyph vanished on a
  light taskbar; the app icon (tile with a 6% margin) and then the full-bleed tile looked small.
  Following Microsoft's guidance ([app icon construction](https://learn.microsoft.com/en-us/windows/apps/design/iconography/app-icon-construction),
  [app icon design](https://learn.microsoft.com/en-us/windows/apps/design/iconography/app-icon-design)):
  transparent background, exact size per scale (16 / 20 / 24 / 32 / 40 / 48 / 64 px for 100–400%),
  at least half the icon at 3:1 contrast on light and dark themes.
  - `src-tauri/assets/tray/{dark,light}-<px>.png`, built by `scripts/assets/build-tray-icons.ps1`
    from `branding/plico/svg/plico-mark.svg`: the glyph without tile and tail fade, cropped to its
    bounds; `light` turns the cream ribbon into the tile's graphite. Compiled in with
    `include_bytes!`; `assets/tray.ico` and its resource entry are gone (macOS keeps
    `tray-mac.ico` through `tauri.macos.conf.json`).
  - `tray/windows_icon.rs`: theme from `SystemUsesLightTheme`, size from `SM_CXSMICON` at the
    primary monitor's DPI (exact frame, else the next larger one); a thread waits on
    `RegNotifyChangeKeyValue` for `Themes\Personalize` and `Control Panel\Desktop` and swaps the
    icon when the theme or the size changed (again 500 ms after a scale change).
  - Checked: clippy, `cargo test --lib` 330 (4 new), previews approved by the user, release
    build on real data. `cs-rust-reviewer`: medium (re-arming, wait result, scale timing) and low
    findings applied. The kit's GUIDELINES still say white / black for the tray (its files are
    hashed in `manifest.json`): update them with the next kit export.
- **Row 9, the rest ✅ 2026-11-16**, checked by the user on the release build: right-click
  "Raccolte" with several pinboards (checkable, dots on the card, unchecking removes the dot), link
  preview for a public link and none for a `?token=` link, a copied `.png` / `.jpg` file shows a
  thumbnail and the Space preview, Ctrl+O on a `file://` text opens nothing, the drag ghost of a
  sensitive item hides the secret, backup export then import of the same file with no error and no
  duplicates. All rows of "Resume here — Windows" §2 are now checked.
- **Fixed 2026-11-16: a still mouse over the shelf chose the card Enter pastes.** Found by the QA
  scripts (first run after a launch failed with the cursor resting at the bottom of the screen).
  Root cause, proven: `handleItemPointerEnter` selected the card under the pointer, and browsers
  send pointer events also when the cards move under a still cursor (the shelf opening or sliding
  up under it, a search changing the list). With the mouse resting over the 4th card the shelf
  opened with that card active, so Enter / arrows started from it (every failed run pasted
  exactly the 4th match). Not tied to the launch nor to the slide. Fix
  (`useClipboardPreviewController`): a pointer event over a card counts only when the pointer's
  screen position changed since the last one seen (`hasPointerMoved`, `lib/pointer.ts`, tests),
  reset on each show; selection, the Space preview retarget and the hover preview all follow
  that rule (`movementX/Y` was not used: Chromium computes it from the last position the page
  saw, which can be from before the shelf was hidden — `cs-react-reviewer`). Checked on the
  release build with `scripts/qa/hover-test.ps1` (cursor parked on the 4th card while the shelf
  is hidden): before the fix Enter pasted a stale card; after it the first card (4/4 runs) and a
  real move onto the 3rd card still selects it; `shelf-test`, `arrow-test`, `multi-test` pass.
  macOS ✅ 2026-11-17 by the user (release build of `main` + tauri 2.12): mouse parked where the
  4th card appears, ⌥⇧V from TextEdit opens with the first card active and Enter pastes the latest
  copy; moving the mouse onto another card selects it.

### 2. Check, in this order (most used first)
Each line points to the section with the details. Fix what breaks with `cs-debug` first.

| # | Area | What to check on Windows |
|---|---|---|
| 1 | Shelf keys (refactor, PR #21) | Through the keyboard hook: ←/→, ⇧←/→, Ctrl+1…9, Enter, ⇧Enter, Enter on a multi-selection, Space, Ctrl+⌫ then Ctrl+Z, Ctrl+C / O / D / T / E / M / Q, Tab / ⇧Tab, Esc layer by layer, type-to-search; Ctrl+click / Shift+click; drag a card onto a pinboard tab and Preferiti. ("Frontend architecture refactor") |
| 2 | Shelf glass (PR #23) | Acrylic stays blurred without a click and after search / paste / text editor, light and dark; readable over busy / white / dark windows; focus never leaves the target app; no frame flash or accent border. (`docs/SHELF-GLASS.md` §6) |
| 3 | UI polish (PRs #22, #24, #25) | Under acrylic: multi-select rings not clipped, Ctrl number badges on the icon corner, count pill in the top bar; Tab focus rings in WebView2 (no ring on scroll containers), context-menu window "Ctrl + Backspace" fits 220 px in it-IT; editor text measure with a classic scrollbar. ("UI polish, Apple-level craft") |
| 4 | Text editor window (PR #20) | Ctrl+E opens it above the shelf, typing, Ctrl+S, Esc with the discard confirm, focus back to the target app and shelf keys after closing, a click on the editor does not hide the shelf, opening while the search box has focus, the confirm mask in the rounded corners. ("Text editor window above the shelf") |
| 5 | Paste Stack (PR #27) | Alt+Shift+C toggles; Alt+Shift+N in Notepad, Word and a browser pastes in order without opening the menu bar and without Ctrl+Alt+V side effects; clicks on the panel keep the target focused; drag a card onto the panel; an elevated target ignores the paste (known `SendInput` limit); panel placement with the taskbar on another edge. ("Paste Stack") |
| 6 | OCR (PR #28) | Copy a screenshot with text, after a few seconds type a word of it → found; right-click → "Copia testo"; Chinese text; a PC without an OCR language for the display language logs "text recognition unavailable" and nothing else breaks; CPU / RAM of `Plico.exe` during the backfill (Task Manager); an OneDrive online-only or network file is skipped. ("OCR: text in copied images") |
| 7 | Copy sound (PR #25) | The soft tick plays through rodio; **pick a Windows sound with the user** (macOS uses the system "Bottle"; TODO in `clipboard/sound.rs`). |
| 8 | Quit (PR #29) | Tray → Esci closes Plico; `Plico.log` ends with "quit chosen from the tray menu", "exit requested", "exiting: committing pending deletions", "exit cleanup done". ("Quit from the tray") |
| 9 | Older, never checked on Windows | the "Raccolte" menu with several pinboards, link previews, copied image files, migration-failure exit, a `file://` link refused, the sensitive drag ghost, backup export / import (now refuses symlinks and invalid image names). |

### 3. To build on Windows (not just check)
- ✅ **Dead keys in type-to-search; IME left to the app** (2026-11-16, see "Next" item 2).
- ✅ **Slide the shelf window** on open / close like macOS (2026-11-16, see "Shelf open / close
  motion").
- **A Windows copy sound** chosen by ear with the user (row 7 above).

### 4. Needs the user on the PC
- Delete the old `EcoPasteAdmin` task in an administrator terminal
  (`schtasks /Delete /TN EcoPasteAdmin /F`), then uninstall the old app.
- Install the new build (`--bundles nsis`) and look at names, Start menu, tray tooltip, taskbar /
  Alt+Tab icons, the tray glyph on a light taskbar.
- If the remote still has the old name: `git remote set-url origin https://github.com/Steve-Rog/Plico.git`.

### 5. Close when both platforms pass
2026-11-17 (Mac): 8 tasks archived with their evidence in each `prd.md` (type filter chips, edit
text, drag onto a pinboard, link preview, Paste-feel defaults, design polish, OCR, Paste Stack);
⌘E from the Space preview checked by the user. Still open: `11-10-plico-rebrand` (needs the user
on the PC: installer names / icons and the old `EcoPasteAdmin` login task) and
`11-11-shelf-shortcuts-preferences` (planning, "Next" item 3).

## Current position

- Spike "non-activating bottom shelf + type-to-search": ✅ `99c345e`
- Paste-style UI (cards, top bar, acrylic panel): ✅ `dfe751f`
- P0 batch (pinboard colors, Italian locale, Shift+Enter plain paste, password-manager filter, Space preview above the shelf): ✅ `26c3bb7`
- Project skills `cs-*`, review agents, `scripts/qa/`: ✅ `2d81f26`
- P1 batch 1 (app filter, undo delete, number badges, updater off, item in several pinboards), review fixes, CSP + `asset:` scope, multi-select: ✅
- 2026-11-10/11 on the Mac: macOS build + signed local builds, Plico rebrand with data migration, type/app filter chips, edit text, drag a card onto a pinboard, copied-image previews, Paste-feel defaults, link previews, Plico design: ✅ checked by hand on macOS.
- 2026-11-11 on the Windows PC (`a5be7f9`..`12efd7a`, 20 commits, all pushed):
  - first Windows build of the Mac work (no compile fix needed), EcoPaste data migration checked on real data;
  - bugs the user reported fixed: type filter, wheel scroll, Alt+Shift+V default, live drag feedback and drag ghost, centered tabs;
  - iOS-style polish: sliding selection ring, soft shadows, spring open, card cascade; pinned cards with a glowing edge and a pin badge on the app icon;
  - multi-axis review of `7124d7e..8f8d8a0` and two fix batches (details below), link previews skip secret / one-time links, EcoPaste custom data folders are copied;
  - repository cleanup: Chinese comments → English, Chinese errors → i18n, crate `plico`, upstream files and other AI tools removed.
  Checked by the user on the Windows release build; **none of it built on the Mac yet**.

- 2026-11-12 on the Mac, code cleanup in two rounds (PRs #3–#7, all merged, details in "Code
  cleanup" below): dead code and duplicates removed, thin commands, smaller files, lazy-loaded
  windows, a CI workflow and Vitest. Checked on macOS by hand; Windows is compiled and tested by
  the `CI` workflow since Actions were enabled on 2026-11-12, not checked by hand on the PC yet.

We are in M5 (Paste features) with M1–M4 done; M6 and M7 not started.

## Milestones

| # | Milestone | Status | Done | Left |
|---|---|---|---|---|
| M0 | Baseline | 🔄 | fork, Windows release build, RAM/CPU/latency measurements (AUDIT §9); paste matrix Notepad, Chrome, Edge, VS Code, Word, Excel, Terminal (2026-11-20) | WPS (not installed), chat apps (Teams, Slack, Outlook) by hand |
| M1 | Fork cleanup | ✅ | it-IT default; CSP + `asset:` scope; Plico rebrand (name, icons, identifier `app.plico`, data migration) on both platforms; English comments; i18n errors; crate `plico`; upstream workflows / docs / AI tool copies removed | old `EcoPasteAdmin` task (needs an admin terminal); tray glyph on a light taskbar done 2026-11-16 (colored tray icon) |
| M2 | Backend | 🔄 | password-manager markers; pinboard colors (0002); item ↔ pinboard N:N (0003); app filter; undo delete; link previews (0004); list order index + narrower FTS trigger (0005); link-preview rows dropped with their item; date filter | read pool separate from write pool; Windows check of the raw DIB capture (see "Raw image capture") |
| M3 | Shelf window | ✅ | bottom shelf on the cursor monitor, non-activating, acrylic, rounded corners, spring open; tested 1920×1200 + 3440×1440 | mixed-DPI multi-monitor (M6); acrylic blurred while inactive checked on the PC 2026-11-16 |
| M4 | Paste-style UI | ✅ | horizontal square cards tinted by type, pinboard tabs, type-to-search (dead keys / ⌥ / IME on macOS), Space preview, filter chips, selection ring, pinned cards | CJK search on the Windows shelf (IME text goes to the app) |
| M5 | Paste features | 🔄 | Ctrl+1…9 + badges, plain paste, drag out, drag onto a pinboard, multi-select, edit text, undo delete, link previews, pin to the top | editable shelf shortcuts and date filter ✅ on both since 2026-11-20 (OCR and Paste Stack since 2026-11-16) · sync (later) |
| M6 | QA and performance | 🔄 | `scripts/qa/` e2e checks; 10k/50k items measured and fixed (2026-11-12, Mac); files cards never load the original (HEIC / AVIF / SVG thumbnails 2026-11-17 Mac, SVG and WIC HEIC / AVIF on Windows 2026-11-20) | WebView memory growth while scrolling images, mixed-DPI monitors, 24–72 h soak, IME, elevated apps, WebView2 RAM (~190 MB private), per-card blur cost |
| M7 | Release | 🔄 | NSIS installer builds (`--bundles nsis`, unsigned); updater removed for good and manual `release-windows.yml` workflow (2026-11-25, see "Release prep") | code signing ⛔, first real run of the workflow, portable build, macOS release + signed build ⛔ |

## Next

1. ✅ **Windows smoke test of the Mac work since 2026-11-11 night.** Done on the PC 2026-11-16
   (every row of "Resume here — Windows" §2) and 2026-11-20 (PRs #37, #40, #41, #44 and the
   shelf close fix `3b9ef00`). The open macOS checks of the shelf motion are still listed in
   "Resume here — Mac".
2. **IME / dead keys in type-to-search on Windows.** (P1) macOS done 2026-11-13, see "Dead keys,
   ⌥ characters and IME in type-to-search". **Windows done 2026-11-16, scope chosen by the user:
   dead keys in the hook, IME left to the app** (the shelf never takes focus).
   - Before: a dead key was not consumed, so its accent reached the app behind (left pending
     there) and the search got only the base letter.
   - `keyboard/dead_keys.rs`: the hook consumes a dead key, keeps its spacing accent (an
     `AtomicU32`) and composes it with the next text like Windows (accent → combining mark → NFC;
     Space → accent alone; no composed form → accent + text; two dead keys → both accents; US-Intl
     `'` + `c` → `ç`; Greek tonos). Backspace cancels a pending accent; navigation keys and hiding
     drop it. 8 unit tests.
   - IME: when the foreground layout is Chinese / Japanese / Korean and its default IME window
     reports open + native mode (`WM_IME_CONTROL`, `SendMessageTimeoutW` 50 ms, `SMTO_BLOCK`),
     printable keys go to the app, and after that Space / Backspace / Enter / Esc / arrows / Tab
     too until Enter or Esc ends the composition. Type-to-search then works only for Latin text.
   - Checked: clippy, `cargo test --lib` 326, release build on real data: `shelf-test`,
     `arrow-test`, `multi-test` all pass with the Italian layout (no regression). `cs-rust-reviewer`:
     high (IME control keys still taken by the shelf) and medium / low findings applied.
   - **Not verified:** dead keys in the running app (needs a dead-key layout such as US-
     International: a system setting the user did not add); any CJK IME (none installed; whether
     the Windows 11 TSF IMEs report open / native correctly via `WM_IME_CONTROL`); hook latency
     with a CJK IME. A focus-taking IME search stays a possible later option.
   - Still open from before: `SearchInput` writes the hook's query with a plain `input.value`,
     which antd's next render can reset (seen on macOS before `replaceInputValue`); not seen in
     today's Windows runs.
3. **Shelf shortcuts in Preferences.** Read-only list done 2026-11-11 (task
   `11-11-shelf-shortcuts-preferences`). **Editable 2026-11-17 (Mac, task
   `11-17-editable-shelf-shortcuts`, branch `claude/editable-shelf-shortcuts`)**, scope chosen by
   the user: only the letter of 8 ⌘ / Ctrl actions (open, edit text, note, favorite, pin, range,
   new pinboard, pin window); Enter, Space, arrows, Esc, Tab, ⌘1…0, ⌘⌫ and the letters A C F K V
   X Z stay fixed; a taken or reserved letter is refused with a message naming the action; ✕
   clears, ↺ restores the default.
   - Rust: `settings.shortcuts.shelf` (defaults = old keys, no migration; old files load untouched),
     validated on update, repaired on load / import; context-menu accelerators follow it; Windows
     hook forwards exactly the chosen Ctrl+letters (`set_shelf_letters`, on startup and every
     settings broadcast). Frontend: keymap, cheat sheet, `KeyHint`s and Preferences key field.
   - Checked on macOS (release build, throwaway data copy, driven by Claude): key fields shown;
     Fissa → G pins with ⌘G, ⌘T does nothing, the context menu shows ⌘G; E and C refused with
     the right messages and the settings file unchanged; clear / reset; 339 Rust tests, 108 Vitest.
     `cs-rust-reviewer` (blocker: 8-argument `build_groups` for Windows clippy) and
     `cs-react-reviewer` (click focus on WebKit, layout letter, range modifier, a11y) fixed.
   - ✅ Windows 2026-11-20 (hook, clippy, Preferences field, refusals, ↺): see "Resume here —
     Windows".
   - **Not verified (then):** the Windows hook and Windows clippy (no Windows target on the Mac, CI
     minutes blocked); the ⌘-held badges by eye; in the Preferences key field ⌘Q / ⌘H / ⌘M still
     go to the macOS app menu (the hint says to press the letter alone).
4. **P2 features: done on the Mac.** Paste Stack 2026-11-15 (see "Paste Stack"), OCR 2026-11-14
   (see "OCR"); PC checks in those sections. **Date filter chip 2026-11-17 (Mac, task
   `11-17-date-filter`, branch `claude/date-filter`)**, scope chosen by the user: Oggi / Ieri /
   Ultimi 7 giorni / Ultimi 30 giorni, no calendar, by copy time (`created_at`). (M5)
   - Rust: `ClipboardItemQuery.date_filter`; `db::items::date_bounds` counts local calendar days
     and resolves each local midnight (DST: 23 / 25-hour days, a skipped or doubled midnight),
     bounds bound as `DateTime<Utc>` so the TEXT compare matches the stored RFC 3339 shape.
     50k items: page + count ≤ 1.8 ms with any period, no index needed.
   - Frontend: "Data" group between Tipo and App (the app list can be long), chip with ✕,
     Backspace removes date → app → type, Esc clears it after the app chip, empty-state texts
     ("Niente copiato ieri", "Nessun elemento con questi filtri" when chips combine). Fixed on the
     way: ⌘⌫ in the empty search removed a chip instead of deleting the item; with three chips the
     typed text had no room left.
   - Checked on macOS (release build, throwaway data copy, driven by Claude): every period shows
     exactly the seeded items (00:00:30 today in Oggi, 23:59 yesterday in Ieri, an item from 20
     days ago pasted again today only in 30 giorni, nothing from 7 days ago in 7 giorni); date +
     type + app + text, date + pinboard; ✕, Backspace order; the chip stays across hide / show
     like the app chip and is gone after a restart; vertical list total 19 = expected. 343 Rust
     tests, 110 Vitest. `cs-rust-reviewer` / `cs-react-reviewer` findings fixed (a blocker: the
     list hook dropped `dateFilter`).
   - ✅ Windows 2026-11-20 (Oggi, Ieri, type + date, Backspace / Esc order).
   - **Not verified (then):** Windows (Backspace / Esc go through the same functions via the
     hook); a shelf left open across midnight keeps the old result until its next reload.
5. **Review leftovers:** closed 2026-11-14 (see "Review leftovers closed"), except the split of
   `List.tsx` (on the PC); the `/update` route and the rest of the updater were removed
   2026-11-25 (see "Release prep").
6. ✅ M0 paste matrix on Windows (2026-11-20, see "M0 paste matrix"). ✅ Windows HEIC / AVIF
   thumbnails through WIC (2026-11-20, see "WIC HEIC and AVIF thumbnails on Windows"). ✅ M7 prep
   without the certificate: updater removed and a manual release workflow (2026-11-25, see
   "Release prep"). Left: code signing, the first real workflow run, a macOS release.

## Needs the user

| Item | Why | Blocks |
|---|---|---|
| Delete the old `EcoPasteAdmin` task: `schtasks /Delete /TN EcoPasteAdmin /F` in an administrator terminal, then uninstall EcoPaste | a normal launch cannot delete an elevated task | M1 done on Windows |
| Code-signing certificate (OV/EV or Azure Trusted Signing) | Defender false positives on unsigned builds (upstream #1380) | M7 signed installer |
| A macOS CI runner | macOS builds are checked by hand | M7 macOS |
| GitHub Actions minutes: payment method or spending limit (Settings → Billing), or wait for the monthly reset | private repo; jobs stopped on 2026-11-17 after ~67 runs (~2100 billed minutes) in November | CI on PRs |
| Network policy for sync (link previews decided 2026-11-11: on by default, never for sensitive items, local addresses or links with tokens / one-time links) | privacy | sync |

## Risks

- **Windows:** the Mac work since 2026-11-11 night compiles and passes tests on Windows in CI, but
  nobody has used it on the PC yet (shelf, paste, keyboard hook, drag).
- Windows type-to-search: dead keys composed in the hook but not tried in the running app yet;
  CJK IME input goes to the app, so searching in Chinese / Japanese / Korean is not possible on
  the Windows shelf (macOS composes in the focused search box).
- WebView2 memory: ~190 MB private at idle; fewer preloaded webviews / light mode in M6.
- Upstream drift: the fork now differs in most files (English comments, crate name), so merging
  EcoPaste changes means cherry-picking by hand.
- Unsigned builds flagged by Defender until M7.
- CI minutes (2026-11-17): the repo is private and runs were billed (Windows 2x, macOS 10x).
  `ci.yml` became `ci-windows.yml` (all gates) and `ci-macos.yml` (Rust only, `src-tauri/`
  changes): only non-draft PRs that touch code, no run on a push to `main`. Since 2026-12-01
  (asked by the user after the minutes reset started two full runs for a one-line config PR,
  #49, cancelled by hand): both run only on PRs labelled `ci` / `ci-macos` (job-level `if` +
  concurrency), labels created on GitHub; when to add them is a table in AGENTS.md.
- Windows log-off / shutdown: `RunEvent::ExitRequested` never fires on `WM_ENDSESSION`, so
  window states saved there are not saved at shutdown; the exit cleanup in `RunEvent::Exit`
  (pending deletions) does run. With tao 0.37 the process exits right after it.

## Release prep (2026-11-25, PC, branch `claude/m7-release-prep`)

Decisions by the user: updater **off for good** (no own endpoint or key for now); release workflow
**Windows only, manual**.

- **Updater removed end to end.** Rust `update.rs`, `commands/update.rs` (`check_for_updates`,
  `download_update`, `install_update`, `skip_update_version`, `open_update_window`),
  `tauri-plugin-updater`, the update window and its lifecycle descriptor, the tray "Controlla
  aggiornamenti" item (`CheckForUpdates` in the three Rust locales), `createUpdaterArtifacts` and
  `plugins.updater` (it held EcoPaste's public key) in `tauri.conf.json`. Frontend: `pages/Update`,
  `commands/update.ts`, the `/update` route, the "Updates" preferences section, the About "check
  updates" action and their strings, constants and types. Builds no longer need `-c` with
  `createUpdaterArtifacts: false` (`cs-verify`, `scripts/build-mac-app.sh`).
- **Settings contract:** `settings.update` is gone. Old `settings.json` files that still hold it
  load fine (`#[serde(default)]`, no `deny_unknown_fields`) and the key disappears on the next
  save; nothing else read it.
- **`.github/workflows/release-windows.yml`**: `workflow_dispatch` only (inputs: `tag`, empty =
  `v` + `package.json` version; `draft`, default true). It checks the tag format and that it matches
  the app version, builds `pnpm tauri build --bundles nsis`, uploads the installer and
  `SHA256SUMS.txt` as an artifact and creates the GitHub Release (draft by default) with a note
  that the installer is unsigned and that there is no auto-update. No macOS job (10x minutes, no
  signing). Needs Actions minutes (see "Needs the user").
- Checked on the PC: fmt, clippy `-D warnings`, `cargo test --lib` (381: the 6 updater tests gone,
  1 new pinning that an old `update` settings section loads and is dropped on save), biome, tsc,
  Vitest (111), i18n; `pnpm tauri build --bundles nsis` with no `-c` file and no signing key gives
  `Plico_1.1.0_x64-setup.exe` (7.8 MiB) and no `.sig`. `cs-rust-reviewer`: approve;
  `cs-react-reviewer`: dead icon entries removed.
- **Not checked:** the built installer was not installed or run, and the tray menu and Preferences
  were not looked at in the running app. The workflow has never run (Actions are blocked by
  billing): only its YAML parse and the tag checks were run locally. macOS not compiled.
- **NSIS installer in Italian (2026-12-01, branch `claude/nsis-italian`).** The language list in
  `tauri.windows.conf.json` was English and Simplified Chinese only. It is now Italian, English,
  Simplified Chinese, so Italian is the fallback, like the app's default locale. The selector
  still picks the system language when it is in the list, and then the language saved under
  `HKCU` by an earlier install. Checked: `pnpm tauri build --bundles nsis` passes, and the
  generated `installer.nsi` has `MUI_LANGUAGE "Italian"` first plus Tauri's `Italian.nsh`
  strings. Checked by the user on 2026-12-01: the installer built from `main` (`e8cbc60`) runs in Italian, with history and pinboards kept.

## WIC HEIC and AVIF thumbnails on Windows (2026-11-20, PC, branch `claude/wic-heic-avif-thumbnails`)

Task `11-17-wic-heic-avif-thumbnails`. On Windows a files card with one HEIC / HEIF / AVIF file
now gets the same 300 px PNG thumbnail as on macOS (`file_thumbnail/wic.rs`, `Decoder::System`),
with the same cache, names, size gate, `.pending` marker and sweeps. The original never reaches the
webview.
- Codecs are probed once per launch on a thread of its own, warmed at startup: Microsoft's HEIF
  decoder ("HEIF Image Extensions", WIC, checked by class id) and a Media Foundation HEVC / AV1
  video decoder (`MFTEnumEx`). `.heic` needs HEIF + HEVC, `.avif` HEIF + AV1, `.heif` only HEIF
  (a generic container may hold any codec). Without them the card stays a file row with its icon;
  the probe result is logged once at info, a per-file codec failure at debug, no toast.
- **Not when elevated:** when Plico runs as administrator nothing is decoded (icon row), so a bug
  in the Store parsers cannot give a copied file a high-integrity process (security audit).
- Bytes from the one open handle (≤ 64 MiB), only still `ftyp` brands (`heic` / `heix` /
  `avif` / generic `mif1` / `mif2`; sequences and layered `heim` / `heis` keep the icon), only
  the HEIF decoder is created, so a JPEG renamed `.heic` never reaches another WIC decoder; ≤ 64 MP
  from `GetSize`; `IWICBitmapScaler` (Fant, never up) + BGRA converter, PNG by the `image` crate.
  COM is joined (MTA) on the blocking thread for each call and left after every object and error
  is released; nothing is kept across calls.
- Orientation: the HEIF decoder already applies `irot` / `imir` and reports `/heifProps` = 1
  (checked with a WIC-written oriented HEIF and `kimono.rotate90.avif`); the EXIF tag is not read,
  as it would turn the image twice.
- Deleting an item and the sweep look at the extension only (`may_have_thumbnail`), so thumbnails
  made before a codec went away or Plico started elevated are still cleaned up.
- New `windows` 0.52 features: `Win32_Graphics_Imaging`, `Win32_Media_MediaFoundation`,
  `Win32_System_Com_StructuredStorage`, `Win32_System_Variant`. No new crates.

Checked on the PC (Windows 11, HEIF / AV1 / HEVC-first-party / WebP / Raw Store extensions;
`MFTEnumEx` finds **no HEVC decoder** here, so real HEIC cannot be decoded on this PC): fmt,
clippy `-D warnings`, `cargo test --lib` (386 passed; the WIC tests write an uncompressed HEIF
with WIC's encoder and skip where it is missing), biome on `src/`, tsc, Vitest (111), i18n.
Debug build on the `dev` data dir (deleted after), 7 files copied as file drops, shelf
screenshots in dark and light: `kimono.avif` and `kimono.rotate90.avif` (link-u samples) show the
same upright thumbnail; a WIC-written `.HEIF` with orientation 6 shows red on top; the CC0 HEVC
`3B_HEIC_SDR.heic` (nokiatech) and a `.heic` fixture keep the icon (no HEVC); a text file and a
JPEG renamed `.heif` show the icon (log: "not a still HEIF or AVIF image", item id only). Three
PNGs in `file-thumbnails`, no file name or path in the log.

Not done / open:
- A real HEVC HEIC on a PC with an HEVC decoder (the 64 MP gate and timing of a big phone photo).
- AC3 (WebView2 memory after ~20 HEIC cards) not measured: only 3 thumbnails here.
- The 64 MP check trusts the decoder's `ispe` size; the codec may allocate more (grid images,
  bigger sequence headers), and there is no time limit (one slow file holds the decode gate).
  Same accepted risk as ImageIO on macOS while Plico is not elevated; a helper process with a job
  object (memory / time limits) is the structural fix.
- `pnpm lint` reports 368 old errors in `branding/` and `scripts/qa/capture.mjs` on this PC (not
  touched here); `src/` is clean.

## M0 paste matrix (2026-11-20, PC, branch `claude/docs-m0-matrix`)

`scripts/qa/m0-matrix.ps1` pastes one rich item (CF_HTML `<b>…</b>` + text) from the shelf into a
fresh window of each app: Enter (rich), then Shift+Enter (plain), checking that the app keeps the
foreground with the shelf open. Run on a debug build with the `dev` data dir (deleted after), so
the test item never enters the user's history; Plico pastes with Ctrl+V (`keystroke/windows.rs`).

| App | Focus kept | Enter (rich) | Shift+Enter (plain) |
|---|---|---|---|
| Notepad (Windows 11) | ✅ | ✅ text | ✅ text |
| Chrome | ✅ | ✅ `<b>` in a contenteditable | ✅ arrives (bold there comes from the caret, not checkable) |
| Edge | ✅ | ✅ `<b>` | ✅ arrives |
| VS Code | ✅ | ✅ text | ✅ text |
| Word (Microsoft 365) | ✅ | ✅ bold paragraph | ✅ not bold |
| Excel (Microsoft 365) | ✅ | ✅ bold cell | ✅ not bold |
| Windows Terminal (pwsh) | ✅ | ✅ text at the prompt | ✅ text at the prompt |

Not run: WPS (not installed); Teams, Slack, Outlook (a stray Enter would send a message: by hand
only). Multi-line text into the Terminal (its paste warning) not tried.

Found on the way:
- **CF_HTML with `StartHTML:-1` / `EndHTML:-1`** (allowed by the HTML Clipboard Format spec when
  there is no context): `clipboard-rs` then returns the raw clipboard text, so the item stores the
  header as HTML, and pasting it back writes a different HTML that is captured as a second item.
  Chrome, Edge, Teams and Office write real offsets (checked in the history), so P2.
- Keyboard delete in the shelf (Ctrl+Delete / Ctrl+Backspace, empty search or with a query) works
  on the debug build. Against the installed, elevated Plico, keys injected by a non-elevated QA
  script reach the hook but Ctrl is not seen (Ctrl+Backspace removed one search character): a
  test-harness limit, not reproduced with the debug build; run QA against a non-elevated build.
- The first matrix run let keys reach another window when a target (an Edge window) lost the
  foreground; the script now sends every key only while its target is in front, skips the app
  otherwise, and closes its windows by handle. A paste + Enter did reach the user's Slack and sent
  a test message.

## Panic at Windows shutdown (2026-11-17, PC, branch `claude/tao-endsession-panic`)

Log: `exit cleanup done`, then `panic on thread main: ... tao-0.35.3\...\runner.rs:371:25:
cannot move state from Destroyed`, with no `exit requested` before it (not the tray).

- Root cause (upstream, not Plico code): tao 0.35 handles `WM_ENDSESSION(TRUE)` on its hidden
  "Tao Thread Event Target" window by calling `loop_destroyed()` (the runner goes to `Destroyed`,
  tauri emits `RunEvent::Exit`, our cleanup runs) and then returns to the message loop. The
  next event of any kind (a proxy / `run_on_main_thread` message, a window message, a redraw)
  calls `move_state_to` from `Destroyed` and panics. Data is safe: the cleanup already ran.
- Repro (scratch crate, not committed): a tao window, `SendMessageW(target, WM_ENDSESSION, 1, 0)`
  from a second thread, then one `EventLoopProxy::send_event`. tao 0.35.3: the exact panic at
  `runner.rs:371:25`; tao 0.37.2: process exits with code 0 right after `LoopDestroyed`.
- Upstream: [tao#1310](https://github.com/tauri-apps/tao/issues/1310),
  fixed by [tao#1157](https://github.com/tauri-apps/tao/pull/1157) (exit the process after
  `WM_ENDSESSION`) in tao 0.37.0; tauri picked tao 0.37 up in 2.12
  ([tauri#15933](https://github.com/tauri-apps/tauri/issues/15933)).
- Fix: tauri 2.11.5 → 2.12.6 (tao 0.37.2, wry 0.57.2, tray-icon 0.25.1) in `Cargo.lock`, and
  `@tauri-apps/api` / `@tauri-apps/cli` 2.11 → 2.12.5 (the CLI wants the same minor). No data,
  config or schema change; plugins unchanged.
- Checked on the PC: fmt, clippy `-D warnings`, `cargo test --lib` (338 passed), tsc, Vitest
  (103), `biome check src`; release build (`--no-bundle`). `pnpm lint` fails only on the tracked
  `branding/plico/preview/*.svg` files, already on `main` (not touched here).
- **Checked on the Mac, 2026-11-17:** `pnpm install`, biome, tsc, Vitest (103), i18n, fmt,
  clippy `-D warnings` (`tauri-nspanel` v2.1 builds against tauri 2.12), `cargo test --lib` (329
  passed, 9 ignored), `scripts/build-mac-app.sh` (signed "Plico Dev"). Release build on the real
  data: starts with no panic; by the user: ⌥⇧V opens the shelf panel with focus kept in TextEdit,
  type-to-search + Enter pastes, the tray menu opens in Italian, tray → Esci quits (log: "quit
  chosen from the tray menu", "exit requested (code Some(0))", "exit cleanup done").
- Not tried for real: a Windows log-off with Plico running (needs the user; expected log ends
  with "exit cleanup done" and no panic).

## Storage panel in Preferences (2026-11-17, Mac, branch `claude/storage-usage-panel`)

- The sidebar showed "1,3 MB / 1,0 GB" and a bar always 20% full below 1 GB: the 1 / 2 GB values
  are only warning thresholds, not a quota, and the user read them as a limit. Now only the size;
  above 1 GB (2 GB) the icon turns yellow (red) with "Oltre 1 GB: puoi liberare spazio in
  Cronologia". The number was right (whole data folder: 1,4 MB measured on disk = 1,4 MB shown).
- Re-measured when the Preferences window regains focus (at most every 30 s), latest
  measurement wins, a failed refresh keeps the last value. Rust `dir_size` skips files deleted
  during the walk and runs off the async runtime.
- Checked: gates (344 Rust, 111 Vitest, biome, tsc, i18n), release build on the real data
  (read-only panel): "1,4 MB", no bar, no target. `cs-react-reviewer`: race, error and cost
  findings fixed. Not seen: the 1 / 2 GB notes in the app (unit test only), Windows.

## Quit from the tray (2026-11-15, Mac, branch `claude/quit-bug-969824`)

User report: tray "Esci" did not close Plico once, Activity Monitor was used. **Not reproduced,
no hang found; the change only adds logging.**

- Root cause search (`cs-debug`): the macOS unified log (`/usr/bin/log show`) shows that every tray
  "Esci" click recorded that day (status-item action → `perform action for menu item`) was followed
  by the process exit handler within 10–40 ms, the user's own build included (pid 64409, 12:26:50,
  voluntary exit, code 0). Before that click the log shows no interaction at all with that
  process's tray menu, so the earlier "Esci" never reached Plico; meanwhile another session's
  `open -n` was handed to it by single-instance and reopened Preferences, whose close button only
  hides the window (by design). The other killed processes that day were ended by sessions' `kill`.
- The same thing happened again during this session (pid 3547, 16:42): the user answered "closed",
  the process was still alive and the log shows no click on its tray menu. Both times the Plico
  still running had been relaunched by an agent session shortly before (after killing a test
  build): the likely story is "I quit Plico, and Plico is back", not a quit that hangs.
- Tried on a release build with a throwaway data copy: tray Esci by hand ×5 (idle, Preferences open,
  Paste Stack open, after a second-instance launch), 24 automatic `app.exit(0)` runs 0.3–7 s after
  launch with and without the shelf shown, one after 90 s idle with the WebContent process
  suspended: all closed.
- Exit path read end to end: tray → `app.exit(0)` → `RunEvent::ExitRequested` (window geometry)
  → `[NSApp stop:]` → `RunEvent::Exit` (`finalize_pending`, single-instance socket removal, tray
  removal) → `process::exit`. ⌘Q / app menu Quit go through AppKit `terminate:` and only get
  `RunEvent::Exit`. Windows shares the same `lib.rs` / tray code.
- What remains possible without evidence: a panic on the main thread inside a nested run loop, or
  a main-thread callback that never returns, leaves tao skipping user events while AppKit still
  draws the tray menu; panics went to stderr, which a Finder / login launch drops.
- Change: `core/panic_log.rs` writes any panic (thread, message, location) to `Plico.log`; the tray
  quit, `exit requested`, `exiting` and `exit cleanup done` are logged. If a quit hangs again, the
  last of these lines says where it stopped; then run `sample <pid> 3` before force-quitting.
- Checked on the release build of this branch (throwaway data copy): the user's own tray → Esci
  closed it in 33 ms with the four lines in the log; Plico → "Esci da Plico" (the ⌘Q item) closed
  it with the two `Exit` lines. Rebased on `a8094c4` (OCR, PR #28) with 125 seeded images: Quit
  from the app menu while the OCR backfill was running (worker waiting between images) and the
  user's tray Esci after it finished both closed at once; Vision runs on the OCR worker thread,
  which `process::exit` does not wait for. Gates: fmt, clippy, `cargo test --lib` (321 passed),
  `biome check src`. Review `cs-rust-reviewer`: approve; accepted low risk: a panic while the log
  file lock is held (a panicking `Display` inside a log message) would block that thread in the
  hook.
- Check on the PC: tray → Esci closes Plico, and `Plico.log` ends with "quit chosen from the tray
  menu", "exit requested", "exiting: committing pending deletions", "exit cleanup done".
- **Seen on the PC 2026-11-18, not reproduced:** the installed build (tauri 2.12, `44c7736`,
  running elevated, up ~2 h, Windows OCR used once) logged all four lines at 10:51:32 UTC, but the
  process and its WebView2 were still alive 1–2 min later and gone before 10:58:27 (the next launch
  started). No event log entry, no crash dump; stacks could not be read (elevated process, gone
  before the elevated stack script ran). So the stall is after our `RunEvent::Exit` callback: in
  tauri's `cleanup_before_exit` (tray icon drop, window hide) or in `ExitProcess` (DLL detach).
  The same release build from `main` (`ce3344f`), not elevated, closed at once twice: fresh
  launch, and right after an OCR run on a test image. Still to try: an elevated run, a long
  uptime. Next time it stalls: `scripts/qa/stacks.ps1 -TargetPid <pid> -Out stacks.txt`
  (elevated when Plico is) before ending the process.

## OCR: text in copied images (2026-11-14, Mac, branch `claude/ocr-264c83`)

Trellis task `11-14-ocr` (prd / design / implement). Text in copied images, and in a files item
that is one local image file, is recognized on the device and found by type-to-search; image
cards get "Copia testo" in the context menu.

- Rust `clipboard/ocr/`: one worker thread `clipboard-ocr` (macOS QoS utility, Windows below
  normal), woken by each new image / files copy and by settings changes, 20 s after launch for
  the backfill; newest waiting row first, so new copies jump the backfill; pause after each image
  at least as long as the recognition. Engines: macOS Vision `VNRecognizeTextRequest` (accurate,
  language correction, auto language detection on macOS 13+, languages = app language, system
  languages, English), Windows `Windows.Media.Ocr` (app language if installed, else the user's
  profile languages), both fed PNG bytes only.
- Migration 0006: `ocr_text`, `ocr_status` (NULL = waiting, claimed as `failed` before the engine
  runs, then `done` / `skipped`) + a partial index on waiting rows. The text also goes into
  `search_text`, so the 0001 / 0005 FTS triggers index it; `updated_at` untouched. The list
  SELECT no longer sends `search_text` at all.
- Privacy: never for sensitive items; a concealed copy recorded with "ignore concealed" off is now
  sensitive (also on a dedup hit, which drops its OCR text); text with a key / token dropped; user
  files only when local (no `\\server` path, no iCloud / OneDrive placeholder) and decoded by
  the `image` crate, not the OS decoders (no HEIC); ≤ 40 MP, ≤ 40 MB; paths never logged.
- Setting "Testo nelle immagini" (Preferenze → Copia, on); off stops new recognition, text found
  stays searchable.
- Backup merge, EcoPaste import: rows come in waiting and are recognized again; undo delete keeps
  the text (`insert_item` writes the OCR columns).

Checked on the Mac: gates (biome, tsc, 99 Vitest, i18n, fmt, clippy, 297 Rust tests incl.
migration, queue, search by FTS and LIKE, concealed dedup, undo); Vision on 60 seeded
screenshot-like images (1024–3840 px, ~1 000 characters each): all read, 315 ms average, 523 ms
max, ~145 MB peak footprint in the test process; the first request on a Mac waits for macOS to
prepare its models (minutes, once) and the next requests fail meanwhile, hence the retries.
Release build on a throwaway data copy (60 seeded images): the backfill read all 60 in ~80 s
after the 20 s start delay; `Plico` CPU 20–35 % while working (one 113 % sample), 0 % after; RSS
144 MB idle → 243 MB peak → 228 MB after (Vision keeps its models, ~85 MB). Tried by the user
(2026-11-15): a copied screenshot is found by a word of it, "Copia testo" pastes its text, the
seeded images are found by their words. The sensitive / concealed skip is covered by unit tests
only (no password-manager copy tried by hand).
The Windows engine was clippy-checked alone for `x86_64-pc-windows-msvc` on the Mac; CI builds
the whole app.

Left / PC checks (Windows):
- copy a screenshot with text → after a few seconds type a word of it → the card is found;
  right-click → "Copia testo" pastes the text; Chinese text without spaces between characters;
- a PC without an OCR language for the display language: the log says "text recognition
  unavailable", nothing else breaks;
- CPU / RAM of `Plico.exe` while the backfill runs over existing images (Task Manager);
- a file on OneDrive "online only" or on a network share is skipped, not downloaded.
- Not done: Space preview does not show the text; no shortcut for "Copia testo".

## Paste Stack (2026-11-15, Mac, branch `claude/paste-stack-826436`)

Paste's Paste Stack as "Coda di incolla" (Trellis task `11-14-paste-stack`: prd / design /
implement). Decisions asked to the user one at a time: start by shortcut + shelf button (+ tray),
new copies join automatically, Plico's own paste-next shortcut (no ⌘V / Ctrl+V hijack: a slow or
hung hook would break every paste, macOS disables slow taps, secure input and elevated Windows
apps hide keys), FIFO reversible, floating panel, not persisted.

- Rust `paste_stack/`: ids in memory (cap 500, no duplicates), toggle / add / remove / reverse /
  clear, `paste_next` serialized by an async lock, waits for the shortcut's modifiers to go up,
  skips items deleted meanwhile, pastes through `clipboard::paste::paste_item` (writeback guard,
  shelf release, `updateOnReuse`), ends the stack after its last item. Watcher → `on_captured`.
  `paste-stack://updated` event. Shortcuts `shortcuts.pasteStack` (Alt+Shift+C) and
  `shortcuts.pasteStackNext` (Alt+Shift+N, registered only while a stack runs); settings files
  without them load the defaults, and a saved shortcut already on those keys turns the stack one
  off (tests). Menu action `addToPasteStack`, tray item, drop of a card on the panel
  (`drag_out::tracker`).
- Panel `window/paste_stack.rs` + `pages/PasteStack`: right edge, above the shelf area; macOS
  NSPanel that cannot become key (`accept_first_mouse`, `.hudWindow` material); Windows
  `focusable(false)` + `HWND_TOPMOST` / `SWP_NOACTIVATE`, opaque floor.
- Checked: gates (biome, tsc, Vitest, i18n, fmt, clippy, cargo test); the user tried the macOS
  release build on a throwaway data copy (start, 3 copies from TextEdit, ⌥⇧N ×3 in order with
  focus kept, reverse / remove / clear / close, menu + multi-selection add, drag onto the panel,
  shelf button, light / dark). Reviews: `cs-rust-reviewer`, `cs-react-reviewer`,
  `cs-security-auditor`.
- Checks on the PC: Alt+Shift+C toggles; Alt+Shift+N in Notepad, Word and a browser pastes in
  order without opening the menu bar (menu-mask key `0xE8`) and without Ctrl+Alt+V side effects;
  clicks on the panel keep the target app focused; drag a card onto the panel; an elevated target
  app ignores the paste (known `SendInput` limit); panel placement with the taskbar on another
  edge.

## Review leftovers closed (2026-11-14, Mac, branch `claude/review-leftovers-10756f`)

The open items of "Review of `7124d7e..8f8d8a0`", "Code cleanup round 2" and "Image file names and
backup import hardened", each checked against the code first.

- Already done before this round: link-preview rows are dropped when their item's delete is
  committed (`link_preview::forget` in `trash::finalize`, `4504f65`) and after bulk deletes
  (`prune`); an image orphaned by a crash or kill inside the 10 s undo window is removed by the
  launch sweep (`sweep_orphan_images` → `ImageStore::sweep_orphans`, files no row names and older
  than 10 min; a newer one goes at the next launch), test `orphan_sweep_removes_only_old_unreferenced_files`.
- File names from the database: app-icon and file-icon names must be `<hex>.png`
  (`blob::is_hash_png_name`, the same rule as image files; `icon_path` returns `Option`), link
  preview names `<hex>[-icon].<png|jpg|gif|webp|ico>` before they are joined to the folder (list
  asset paths, deletion, the drag preview's `fs::read`). All names in the user's real data fit
  (checked read-only: 8 app icons, 3 file icons, 4 preview files).
- Backup merge: an image row whose `content` is not `<hex>.png`, or a row of unknown kind, is not
  imported (logged, not counted in "duplicati saltati": the toast gives no reason, accepted since
  only a crafted backup has such rows), an invalid app icon name becomes empty, an invalid
  file-type icon row is skipped. Overwrite import still relies on the checks at use time.
- The link-previews folder is resolved once per list, not per row.
- `window://lifecycle` is no longer emitted (no listener; the diagnostics read
  `get_window_lifecycle_snapshot`).
- `formatBytes` picks the unit after rounding: `10 KB` instead of `10.0 KB`, `1.0 MB` instead of
  `1024 KB`.
- Updater: the unused `get_update_status` / `getUpdateStatus` removed. The rest (Rust `update.rs`,
  `/update` page, tray / Preferences entries) stays behind `UPDATES_ENABLED = false`: removing the
  page alone would break the flag, removing all of it is the M7 updater decision.
- Checked: biome, tsc, Vitest 100, i18n, rustfmt, clippy `-D warnings`, `cargo test --lib` 282
  (new: name shapes, icon stores, preview names, backup merge with hostile rows, `formatBytes`
  edges); `cs-rust-reviewer`, `cs-react-reviewer`, `cs-security-auditor`: approve, nits fixed.
  No visible change intended, so no release build; Windows by CI only.
- Left (security, low, older than this round): a merged Files item may name any image file, which
  the list adds to the asset scope for its thumbnail (`clipboard/view.rs` `allow_file`).

## Shelf glass: native material (2026-11-14, Mac, branch `claude/shelf-glass-dcee88`)

Problem (user): the shelf "si impasta con quello che c'è sotto", what lies behind the shelf
bleeds into cards and text. Cause: on macOS no native material, the window was only transparent,
and CSS `backdrop-filter` never blurs the desktop, so the desktop showed through sharp under a
42–50 % veil. Research, options and the lab in `docs/SHELF-GLASS.md`; the user picked variant B by
eye on a release build with a variant lab (removed again).

- macOS: `.hudWindow` `NSVisualEffectView`, state active, radius 16, behind the WebView
  (`apply_clipboard_panel_material`, once in `setup_clipboard_panel`).
- Windows: acrylic kept active with `WM_NCACTIVATE(TRUE)` via `DefWindowProcW` after each show
  (`keep_shelf_backdrop_active`) and after each real deactivation (window subclass
  `backdrop_subclass_proc`): DWM draws a never-active `WS_EX_NOACTIVATE` window's backdrop as a
  flat color. Written on the Mac, compiled only by CI.
- CSS: cards keep the type-tinted glass over an opaque floor (white 72 % / slate 68 %), no CSS blur
  on cards any more (closes the per-card `backdrop-filter` cost item), dark panel 0.46.
- Checked: `cs-verify` gates green (biome, tsc, 93 Vitest, i18n, fmt, clippy, 276 Rust tests),
  `cs-rust-reviewer` + `cs-react-reviewer` findings fixed (subclass instead of guessing the
  activation order, floor as `--ant-color-bg-elevated`); the user approved B by eye on the macOS
  release build (busy / white / dark pages). Not checked: the Windows code (CI compiles it).
- Checks on the PC (`docs/SHELF-GLASS.md` §6): acrylic blurred without a click and after search /
  paste / text editor, light and dark; readable over busy / white / dark; focus unchanged; no frame
  flash or accent border.

## UI polish, Apple-level craft (2026-11-13, Mac, branch `claude/ui-polish-bd36de`)

Audit: `docs/UI-POLISH.md` (shelf, Space preview, text editor, context menu, Preferences,
onboarding; ~45 defects ranked P0/P1/P2 and 8 slices), made against a mocked Tauri in the browser
(`scripts/qa/mock-tauri/`, vite dev only). Trellis task `11-11-design-polish`.

- Slice 1 (S1): `uno.config.ts` scans every `.ts` under `src/`. A class used only in a `.ts`
  file was dropped from the build: in the release CSS that was the last onboarding step's icon
  (`i-lucide:badge-check`, blank) and the storage meter's warning color / width in Preferences.
  The 20 px top-bar pills seen in the mocked preview were a dev-server effect (lazy routes), not a
  release bug: the release CSS had those classes from other `.tsx` files. Checked by grepping
  `dist/assets/*.css` before / after.

- Slice 2, one meaning for coral (S2, S6, S12): pinned cards keep only the pin badge (no coral
  rim or glow); each multi-selected card gets a ring with the sliding ring's size and gap
  (outline 2 px, offset 3 px); the multi-selection count moved from over the card footers to the
  top bar (glass pill, `role="status"`, new store `stores/shelfSelection.ts`), the vertical list
  keeps its own pill; ⌘/Ctrl number badges are 20 px round badges on the app icon's corner
  (`KeyHint placement="corner"`) instead of a tile covering it. Shorter count text in 3 locales.

- Slice 3, card geometry and contrast (S3, S4, S9, S10, S13): the first card is as wide as the
  others (first slot `w-80`); footer and search placeholder in `text-secondary` (AA); app icon
  with the same 12 px inset as the title, badges inside the card; url / email cards without a
  preview show the host small on top and the address in body text (no coral); `…` in en-US /
  zh-CN. Copy sound: a 45 ms soft tick, peak -16 dBFS (was a two-note pop at -5.6); the water
  drop tried first was rejected by the user, the tick picked by ear out of three. Generated by
  `scripts/assets/generate-copy-sound.py`; "Suono di copia" in Preferences still turns it off.

- Slice 4, empty and loading states (S5, S8, V1): the empty shelf shows a glyph for the reason
  (search, type or app filter, pinboard, favorites, nothing yet), the existing text, and on a
  plain empty history "Copia qualcosa con ⌘C: comparirà qui"; an app filter alone says
  "Nessun elemento da {{app}}". First load shows placeholder cards (breathing, still with reduced
  motion) instead of a spinner. The Space preview shows skeleton bars while loading instead of
  "Caricamento" with the empty state. `scripts/qa/mock-tauri` gains `slow=1`.

- Slice 5, Space preview (V2–V6, V8), branch `claude/ui-polish-preview`: panel with the shelf's
  radius and soft shadow (nearly opaque: the preview window has no native blur); title says the
  type (link, email, color…) or the first file's name ("… e altri N"); total size only when exact;
  folders say "Cartella"; `×` and locale decimals (`formatBytes(bytes, locale)`, also the storage
  meter); text wraps at words, monospace only for real code (`pages/Preview/text.ts`, tested);
  row estimate counts CJK as wide; reduced motion makes the springs jump.

- Slice 6, calmer Preferences (P1–P4, P6), branch `claude/ui-polish-preview`: every control is
  named by its row title (`aria-labelledby`, also the language select and shortcut recorders);
  no setting counters, no section card header (the tab bar names it), no row icons, no coral
  bar in the sidebar; 34 captions that repeated their title removed in 3 locales (title-only rows
  44 px); search also matches option labels ("scuro" finds Tema).

- Slice 7, editor / onboarding / menu (E1, E2, O1, M1), branch `claude/ui-polish-preview`: the
  editor's Save is enabled only when the text changed; text keeps a ~72ch measure in a wide
  window; onboarding feature cards stack the icon over the title (equal heights) and name their
  controls; Backspace shows as "Backspace" on Windows (context menu "Ctrl + Backspace").
- Slice 8, focus rings and hairlines (S16–S18), branch `claude/ui-polish-focus`: coral
  `:focus-visible` ring for keyboard focus only, at zero specificity (`:where`) so the multi-select
  ring and antd focus styles win; no ring on text fields or the list scroller; card quick actions
  show keyboard focus as a fill (their wrapper clips outlines); shelf panel and cards keep one
  hairline edge. Copy sound: macOS plays the system sound "Bottle" through `NSSound` (user's pick
  by ear); `rodio` is now a Windows-only dependency. Checked: gates, 99 + 276 tests, release build
  looked at by the user (sound, Tab rings, edges); the review fixes after that change no look.

Windows checks for the PC: the copy tick through rodio (and pick a Windows sound with the user);
Tab focus rings in WebView2 (scroll containers, context-menu window); slice 2 under acrylic (multi-select
rings not clipped, Ctrl number badges on the icon corner, count pill in the top bar); slice 7:
"Ctrl + Backspace" fits the 220 px context-menu window in it-IT, the editor measure with a
classic scrollbar.

## Frontend architecture refactor (2026-11-13, Mac, branch `claude/frontend-architecture-7850d1`)

Plan and audit: `docs/ARCHITECTURE-REVIEW.md` (slices A–H done, I/J and R1–R3 left). Behaviour
unchanged; one commit per slice:
- `List.tsx` 1955 lines → `components/List/index.tsx` 416 + hooks `useShelfSelection`,
  `useItemActions` (one verb per action for context menu, quick actions, keys and mouse),
  `useShelfKeyboard`, `useListRefresh`, `useCardDrop`, `useSelectionRing`, `useItemMouse`, and
  `ListEmpty` / `ListPlaceholder`.
- Keys: `lib/shelfKeymap.ts` turns a key press into a `CLIPBOARD_SHORTCUTS` id
  (`resolveListKey` / `resolveGroupKey`); the macOS DOM path and the Windows `keyboard://nav`
  path already met in `useKeyboardEvent`, so the Windows hook is untouched. A test checks every
  bound id has a row in the shortcut table (the base for editable shortcuts).
- `Group.tsx` 1189 → `components/Group/index.tsx` 624 + `menus.tsx`, `FilterButton`,
  `PinboardTab`, hooks `usePinboardDropTargets`, `usePinboardOverflow`.
- Shared: `utils/editableTarget.ts` (five copies of the text-field check), `useClipboardGroups`
  (pinboard loading in List and Group). Pure logic in `pages/Clipboard/lib/` with Vitest
  (25 → 93 tests).

Checked: biome, tsc, i18n, Vitest 93/93; Rust untouched. `cs-react-reviewer`: no Blocker / High,
the doc / comment nits fixed. Signed release build on a throwaway data copy, tried by the user on
macOS: ←/→, ⇧←/→, ⌘1…9, Enter, ⇧Enter, multi-selection paste, Space, ⌘⌫ / ⌘Z (also in the search
box), ⌘C, ⌘O, ⌘D, ⌘T, ⌘E, ⌘M, ⌘Q, Tab / ⇧Tab, Esc layers, type-to-search with a dead key,
⌘click / ⇧click, the context menu, drag onto a pinboard and onto Preferiti: all as before.

Windows checks for the PC (pure moves, compiled by CI, never run): through the keyboard hook ←/→,
⇧←/→, Ctrl+1…9, Enter, ⇧Enter, Enter on a multi-selection, Space, Ctrl+⌫ then Ctrl+Z, Ctrl+C,
Ctrl+O, Ctrl+D, Ctrl+T, Ctrl+E, Ctrl+M, Ctrl+Q, Tab / ⇧Tab, Esc layer by layer, type-to-search;
Ctrl+click / Shift+click multi-select (modifiers from the hook); drag a card onto a pinboard tab
and onto Preferiti (DOM drag handlers on the tabs).

## Text editor window above the shelf (2026-11-13, Mac, branch `claude/text-edit-modal-9691b7`)

The user found editing a text item unusable, above all with long texts: the antd modal (560 px,
textarea 5–14 rows) lived inside the 340 pt shelf, so it was clipped and a long text sat in a slit.
The user picked a separate editor window (Paste edits in its large preview above the shelf).

- Rust `window/text_editor.rs`: window `text-editor`, built on demand, `DestroyWhenIdle`. Placed in
  the free space above a bottom shelf (≤ 960 × 900 pt, 24 pt margin, 12 pt gap), centered when the
  shelf is elsewhere or the room is too small (pure `editor_rect`, unit tests). macOS: non-activating
  NSPanel that becomes key (the paste target stays frontmost), Status level. Windows: topmost
  window with focus; the shelf's navigation keys are paused and the app the user was in is restored
  on close (reuses the pre-edit foreground helpers, which now skip any Plico window). While open the
  shelf does not auto-hide, and the shelf cannot drop the edit: paste, Esc, hide after copy, the
  global shortcut and ⌘E on another card only bring the editor back to the front. A hide Rust
  forces (quit, tray) still closes it and drops unsaved text.
- Commands `open_text_editor` (same checks as `get_clipboard_item_text`: text item, masked
  sensitive refused, the refusal shows in the shelf), `close_text_editor`, `get_text_editor_session`;
  event `text-editor://session` to the page; `update_clipboard_item_text` emits
  `clipboard://text-edited` with the refreshed card, the shelf patches it and shows "Testo
  aggiornato".
- Page `/text-editor`: uncontrolled textarea (no per-keystroke React copy of a 1 MB string, no
  spellcheck), line / character count 150 ms after typing, ⌘S / ⌘Enter (Ctrl on Windows) save,
  unchanged text closes without a write, Esc / ✕ / Annulla ask "Scartare le modifiche?" when the
  text changed, monospace toggle, rich-text banner. `TextEditModal.tsx` removed (closes the review
  leftover "copies `target.text` through an effect"). New text in it-IT / en-US / zh-CN.
- Checked: biome, tsc, vitest, check-i18n, clippy `-D warnings`, `cargo test --lib` (276); release
  build on a throwaway data copy: 1 MB / 12,000-line item opens at once with the cursor at the top,
  typing stays smooth, count follows, Esc with changes asks, ⌘S saves (card and toast in the shelf),
  arrows move the shelf selection again after closing, HTML item shows the banner, Esc without
  changes closes, a second Esc hides the shelf; the frontmost app never changed. The user looked at
  it and approved.
- **Not verified:** the Windows code (written on the Mac, CI compiles it); on the PC check Ctrl+E,
  typing, Ctrl+S, Esc confirm, focus back to the target app and the shelf keys after closing, a click
  on the editor not hiding the shelf, opening while the shelf search box has focus, and the
  discard-confirm mask in the rounded corners of the transparent window.
- Review (`cs-rust-reviewer`, `cs-react-reviewer`), fixed: Windows editor shown through tao
  (`show()` before the z-order call; a raw `SWP_SHOWWINDOW` left tao thinking it was hidden, so it
  never took focus and never hid); the shelf input's blur no longer turns the keyboard hook back on
  or forgets the target app while the editor is open; open / focus / close share one lock, a failed
  open rolls back; editor joins all Spaces, also over full-screen apps; discard confirm focuses
  "Continua a modificare"; IME key 229 ignored; a late save cannot close a newer session.
- Known limits: both windows stay on screen while editing, also when the user switches app (by
  design: the edit is not lost); the monospace choice is not remembered; no line-number gutter
  (kept out for 1 MB texts).

## Dead keys, ⌥ characters and IME in type-to-search (2026-11-13, Mac, branch `claude/ime-dead-keys-b8c726`)

Root cause (reproduced on the user's release build): on the macOS shelf no text field had focus
while typing, and `Header.tsx` copied `event.key` into the query by hand. Without a focused field
WebKit gives keys no text input context, so macOS never composes: ⌥E then E searched "e", and IME
input (Pinyin, Japanese) arrived as Latin letters. ⌥ characters (⌥8 → •, the ⌥ keys of the
Italian layout) were dropped outright because the handler skipped `altKey`. With the search box
focused (⌘F) all of them already worked.

Fix (macOS shelf only, `isShelf && !isWinClipboardWindow()`):
- the search box is focused "quietly" when the shelf shows (unless "focus search on open" is on):
  no antd focus outline, no caret while empty (`.shelf-search-quiet`); a click or ⌘F gives the
  normal focused look. `useQuietSearchRefocus` puts focus back after a click on a card (on
  `pointerup` / `dragend`, only when focus fell to the page body or a card and no text is
  selected);
- on the mac shelf the query applies on every change (no 200 ms debounce), so Enter right after
  typing pastes from the filtered list, as with the old manual path;
- the old manual path stays as a fallback (now with ⌥ characters) and focuses the box again; it
  writes the box through a real `input` event (`replaceInputValue`), because antd keeps its own
  value and its next render wiped a plain `input.value` write (box empty while the list was
  filtered — found in the release build after a click on a card);
- `List.tsx` ignores composition keys (`isCompositionKey`: `isComposing`, WebKit's `keyCode` 229
  on the Enter that commits, `Process`, `Dead`), so Enter / arrows / Esc inside an IME do not
  paste, move or close; Space previews only with an empty box; ⌘Z in an empty box still undoes a
  delete; ⌘C copies the card unless text in the box is selected. `useKeyboardEvent` does not hand
  composition keys over from a field (Windows, when the box was clicked).
- Helpers and tests: `src/utils/typeToSearch.ts` (+ `typeToSearch.test.ts`).

Checked: biome, tsc, `pnpm test` 34 passed, i18n check; Rust only gained a TODO comment
(`cargo fmt --check`). Release build on a throwaway data copy, real keystrokes sent by the agent:
idle search box looks as before (no focus outline, no caret), "é" from ⌥E E (U.S. layout) as the
first key after opening and after a click on a card, "•" from ⌥8, the Italian-Pro ⌥ character;
box and list filter stay in step (the "no item found for …" text matches the box). The user
checked letters, ←/→, Enter pasting into TextEdit, Esc and Space preview on the release build (one
build before the card-click fix, which only touched the typing fallback).
Known edge: ⌘Z in an empty search box restores a deleted card instead of undoing text the user
just erased. Not verified: Windows (the composition hand-off change only runs there, CI builds
it); IME needs an input source the Mac does not have installed.

## Image file names and backup import hardened (2026-11-13, Mac, branch `claude/backup-hardening`)

Threat: a crafted `.plicobak` (or a tampered DB) stores an image item whose `content` is an
absolute path or `../…`, so delete / thumbnail / write back / drag / save / preview would read,
write or delete files outside `resources/clipboard-images/`.

- `ImageStore::origin_path` / `thumbnail_path` return `Result` and accept only `<hex>.png` (stem
  1..=128 hex chars, the only shape `store` writes; the old app already used `<blake3>.png`, so
  migrated data fits). `remove` skips a bad name with a warning. Callers updated (drag, save image,
  write back, list thumbnail, preview). The error toast reuses the "image file no longer exists"
  text (it-IT / en-US / zh-CN).
- Backup import refuses a payload with a symbolic-link entry before extracting: zip 4.6 creates
  links with any target and `copy_dir_all` followed them (a link named like an image could pull
  `~/.ssh/id_rsa` into the store). `copy_dir_all` also copies regular files only.
- Import of the old app's v1 history: an image name with a path component is skipped.
- Checked: fmt, clippy `-D warnings`, `cargo test --lib` 264 passed (new: bad names incl. `\\?\`,
  `:` and `.PNG`, remove with an outside absolute path keeps the file, symlink payload refused,
  `copy_dir_all` skips links); release build on a throwaway data copy: the seeded valid image got
  its thumbnail, the hostile row was listed with a warning and no crash.
- **Not verified:** deleting the hostile card in the running app (no input reached the test
  instance: its DB never changed during the manual check; covered by the unit test only);
  Windows build (CI will).
- Follow-ups (review, low), done 2026-11-14 (see "Review leftovers closed"): app-icon / file-icon /
  link-preview names are checked the same way; merge drops image rows with invalid names.

## Large history performance (2026-11-12, Mac, branch `claude/large-history-perf`)

Measured on a copy of the data in a throwaway `HOME` (`/tmp/plico-perf/home`, so the app used
`/tmp/plico-perf/home/Library/Application Support/app.plico`; the copy's `storage.json` was
pointed at the copy), seeded with `scripts/qa/seed-history.py` (62% text incl. long documents,
8% HTML, 15% links on `.internal` hosts so no preview is fetched, 3% colors, 7% images with a few
4K / 8K ones, 5% files; spread over a year). Release build, same machine, link previews off.
SQL timings: the app's own queries (`LIST_SELECT_ITEM`, page of 30, count) run with Python
`sqlite3`, median of 7; app timings and memory from the running app.

| At 50,000 items | Before | After |
|---|---|---|
| Shelf open: first page + count | 56.6 + 0.4 ms (full scan + sort) | 0.07 + 0.4 ms (index) |
| Page at offset 3,000 (scrolling far) | 77.9 ms | 4.4 ms |
| Images chip, first page | 15.6 ms | 0.2 ms |
| Search, common word ("fattura", 11.9k hits): page + count | 61.4 + 24.1 ms | 11.7 + 14.2 ms |
| Search, rare word: page | 0.03 ms | 2.1 ms |
| Search, 1–2 characters (LIKE): page + count | 61.0 + 57.8 ms | 0.2 + 60.4 ms |
| Use count / pin / star of a long text (FTS trigger) | 6.8 ms | 0.09 ms |
| Startup (launch → watcher started) | ~240 ms (26, 10k and 50k alike) | ~250 ms; the first launch after the update runs migration 0005 once: 1.8 s at 50k |
| Idle memory (Plico + its WebKit processes, RSS) | 250 MB (26 items), 258 (10k), 261 (50k) | 254 MB (50k) |

At 10,000 items the first page took 12.4 ms before (scales linearly). In the app at 50k: cards
were on screen 150 ms after ⌘⇧V before and after; typing "fattura" showed a spinner for more than
half a second before, the results were already there at the first capture after.

Fixes:
- Migration `0005_list_order_index.sql`: index `(is_pinned DESC, updated_at DESC, created_at DESC)`
  for the default order; the FTS update trigger fires only on `search_text` / `note`.
- FTS filter: with the default order `+clipboard_items.rowid IN (…)`, so SQLite walks the index in
  list order and stops at the page size instead of sorting every match (other orders keep the
  rowid lookup; they have no index).
- Link previews: a deleted link item drops its preview row and files when its undo window ends,
  unless another item has the same link; history cleanup and "Svuota cronologia" prune all
  unused previews at once instead of waiting for the next launch; a fetch that finishes after its
  link was deleted drops its own result. "Svuota cronologia" moved out of the command into
  `clipboard::cleanup::clear` (checked on the 50k copy: 50,032 → 517 items, favorites and pinned
  kept, shelf refreshed).

Measured, not fixed (follow-ups):
- **WebView memory grows while scrolling through image cards**: WebContent 103 MB idle → 276–357
  MB after ~500 cards → 422 MB after ~1,300 cards (total 518–667 MB). Not DB related. Root cause
  found 2026-11-13, see "WebView memory while scrolling" below: mostly garbage the JS engine
  collects lazily, plus decoded originals for images without a thumbnail yet; no leak found.
- **8K TIFF capture blocks the watcher thread**: a 7680×4320 TIFF (no PNG on the clipboard) is
  decoded and re-encoded to PNG on the watcher thread for ~5 s, then dropped because the PNG
  (119 MB) is over the 100 MB limit; nothing else is captured meanwhile. The same image as PNG is
  stored in 126 ms. **Done 2026-11-13**, see "Raw image capture off the watcher thread".
- After copying 8K images Plico keeps 250–310 MB footprint (113–190 MB "Malloc Large") instead
  of ~130 MB; it does not grow with repeated copies, so retained buffers rather than a leak.
- 1–2 character searches still count with a full scan (60 ms at 50k); acceptable for now.

Test data: the throwaway folder, seeded DBs and test files were deleted afterwards; the real data
folder was never opened by the test runs (checked with `lsof`).

## WebView memory while scrolling (2026-11-13, Mac, findings only)

Same 50k seeded copy in a throwaway `HOME` (`/tmp/plico-mem`, `dataDir` rewritten, checked with
`lsof`), release build of `main` (2a4d452). The shelf was opened and driven by a local QA-only
patch (never committed): a thread in `setup` reads `toggle` / `cmd.js` files and calls
`toggle_window` / `WebviewWindow::eval`, the JS dispatches `ArrowRight` on `window` every 60 ms.
Memory is `footprint -p` (what Activity Monitor shows) by category, plus RSS. App relaunched before
each run. `notifyutil -p org.WebKit.lowMemory` makes WebKit run its memory-pressure handler (full
GC + cache purge), which tells garbage from memory that is really held.

| WebContent footprint (RSS) | Before | After 500 cards | Growth by category |
|---|---|---|---|
| All items | 79 MB (55) | 259 MB (325) | WebKit Malloc +150 MB, graphics +20 MB |
| Images chip, thumbnails missing | 83 MB (117) | 327 MB (284) | WebKit Malloc +157 MB, Untagged (graphics) +77 MB |
| Text chip | 83 MB (119) | 212 MB (303) | WebKit Malloc +124 MB |

- **Not a leak.** On the text chip the footprint goes *down* while scrolling on: 212 → 185 → 170 MB
  after 500 / 1,000 / 1,500 cards; after the low-memory signal 124 MB. The JS engine (WebKit
  Malloc) lets garbage pile up to a high-water mark and collects it lazily; each arrow press makes
  ~250 KB of short-lived garbage (re-render of the visible cards, smooth scroll, range fetches).
  The list's item cache is bounded (`trimCache`, 180 rows) and a page is ~27 KB of JSON (text
  `content` is already cut in SQL), so neither is the cause.
- **The earlier numbers were RSS.** RSS also counts pages WebKit already gave back as reclaimable
  (up to 227 MB here), which the kernel takes back under pressure: RSS stayed ~330 MB while the
  footprint fell to 124 MB.
- **Closing the shelf frees nothing by itself**: 60 s after closing, 220 MB; the low-memory signal
  then brought it to 126 MB (WebKit Malloc 139 → 71 MB). An idle hidden page allocates nothing, so
  no GC runs until the system asks.
- **Images add decoded bitmaps on top.** A card whose thumbnail does not exist yet gets the
  *original* path (`attach_image_thumbnail_path` falls back to `origin/` and makes the thumbnail in
  the background), and the cached row keeps that path until the page is fetched again. In the
  run above ~350 originals (800×600 to 1440×900) were loaded: Untagged (graphics) +77 MB. In real
  use every newly copied image is first listed this way; an 8K original decodes to ~130 MB.
- Not measured: the same Images run with the thumbnails already made (the screen locked during the
  run, and a hidden shelf neither paints nor runs its timers). Expected: the graphics growth goes
  away, the WebKit Malloc growth stays.

Possible fixes (each needs its own change and a check by eye):
- **Done 2026-11-13**, see "Image cards never load the original": a missing thumbnail is listed as
  pending and the card is patched when it is ready, instead of serving the original.
- Fewer allocations per arrow press (render only the cards whose selection changed, no smooth
  scroll for repeated keys); measure with Web Inspector on a debug build first.
- Releasing memory when the shelf hides needs a WebKit API Tauri does not expose (only the memory
  cache can be cleared, through `WKWebsiteDataStore`); destroying the shelf after a long idle, like
  Preferences, costs the fast first open.

## File cards get thumbnails too (2026-11-13, Mac, branch `claude/file-card-thumbnails-52a148`)

A files card with one image file (`filesPreviewKind = imagePreview`) used to load the user's
original through a per-file asset-scope grant, so a 24 MP photo was decoded in the webview. Now:
- `clipboard/file_thumbnail.rs`: a 300 px PNG made on the blocking pool, one decode at a time, from
  the path in the item's DB row only (`ensure_image_thumbnail(id)` handles files items too). The
  source must be a regular file ≤ 256 MiB and ≤ 64 MP; it is stat'ed, then opened once and read
  from that handle; EXIF orientation applied after scaling. Cached as
  `resources/clipboard-images/file-thumbnails/<p[..2]>/<p>-<v>.png`: `p` hashes the stored path, so
  delete / sweeps never touch the user's files; `v` hashes the resolved path, mtime and size, so an
  edited file gets a new thumbnail and the old one is removed. Atomic write (`blob.rs`, which now
  also accepts a rename that loses to an identical file, for Windows).
- Formats without a decoder (HEIC, AVIF, SVG) keep the old behaviour (original + `allow_file`);
  `image` gains the `jpeg`, `gif`, `webp`, `ico` features. Errors and logs carry the item id only.
- `ImagePreview` now needs exactly one path in the content, not one entry after the
  `fileMaxCount` cut (a 1-entry limit used to turn a multi-file card into one image).
- Cleanup: an undo-window delete removes the item's thumbnails; history cleanup, "Svuota
  cronologia" and "Pulisci cache" sweep the unreferenced ones at once; launch sweeps orphans older
  than 10 min. Backups leave the folder out (a cache of files outside the history).
- Frontend: shelf and list use `imageThumbnailPath` for files cards too, with the file icon while
  it is made or when it cannot be (too big, broken, gone); the thumbnail queue takes them.
  `ImageCard` (vertical list) reserves its box before the thumbnail exists or loads: stored
  width / height scaled like Rust (`THUMBNAIL_MAX_SIDE`) and capped at `imageMaxHeight`, never
  0 px; files cards (no stored size) reserve the max height. Checkerboard behind it, as in the shelf.

Measured on a throwaway `HOME` (`/tmp/plico-ft`, fresh data dir, the real data never opened;
2,000 seeded items + 22 one-file cards on top: 12 × 24 MP JPEG, 4000 × 3000 PNGs, an 8000 × 1000
panorama, a HEIC, a fake `.png`, a 300 MB file, a moved and a deleted file). Shelf open, then
`ArrowRight` through every file card; WebContent and Plico `footprint -p`:

| | Before (user's `main` bundle) | Branch |
|---|---|---|
| WebContent after the walk | 90 → 286 MB (peak 440) | 118 MB (peak 167) |
| WebContent after `lowMemory` | 206 MB | 87 MB |
| Plico process | 338 MB | 130 MB |

19 thumbnails, 636 KB in all (the 300 MB file, the fake `.png` and the HEIC have none; the logs
name the item id and the reason only). Checked by eye in the signed build: shelf cards show the
thumbnails, the too-big file its icon, a moved / deleted file the struck-out name; the vertical
list rows kept their height while thumbnails arrived (user looked too).

Not done / open:
- ~~HEIC / AVIF / SVG still load the original~~: done 2026-11-17 on macOS, see "HEIC, AVIF and
  SVG file thumbnails"; Windows HEIC / AVIF through WIC done 2026-11-20.
- `canonicalize` fallback, rename-over-open-file and verbatim paths: Windows code path not built
  or run on the PC (CI only).
- Launch / clean-cache sweeps never stat user files any more; the list still stats each listed
  one-image file (now on the blocking pool), as it already did for the file icon.

## HEIC, AVIF and SVG file thumbnails (2026-11-17, Mac, branch `claude/heic-avif-svg-thumbnails`)

Task `11-17-heic-avif-svg-thumbnails`. A files card with one HEIC / HEIF / AVIF / SVG file used to
grant that file to the asset protocol (`allow_file`) and decode the original in the webview. Now
no card is ever given the original:
- `file_thumbnail.rs` picks a `Decoder` by extension: the `image` crate as before; **SVG** through
  `resvg` 0.50 on both platforms (`file_thumbnail/svg.rs`); **HEIC / HEIF / AVIF** through ImageIO
  on macOS (`file_thumbnail/image_io.rs`). Same cache, names, gate and sweeps as JPEG / PNG.
- SVG: ≤ 4 MiB, UTF-8 only (no svgz), every `<image>` href refused (files, URLs, data URLs),
  `resvg` without text / fonts / raster decoders, nesting ≤ 128, usvg's 1M-element limit (a `<use>`
  bomb is refused in ~0.1 s). Scaled so the longest side is 300 px (small icons scale up). The
  `usvg` / `resvg` / `simplecss` / `tiny_skia` log targets are off and parse errors keep only their
  kind: they echo SVG content.
- SVG limits added after `cs-security-auditor` (an allocation failure aborts the process, which
  `spawn_blocking` cannot catch): internal entities may expand the text to 8 MiB at most (only
  plain `<!ENTITY n "v">`, as Illustrator writes; external / parameter entities refuse the file);
  before rendering, the usvg tree is checked: ≤ 100k drawn nodes (pattern content and marker
  copies counted each time), pattern tiles ≤ 1200 px a side, ≤ 200k dashes, ≤ 64 filter
  primitives, turbulence ≤ 10 octaves, morphology radius ≤ 32 px, convolve order ≤ 9.
- Every decode writes `<p>-<v>.pending` next to the thumbnail and removes it after; a marker left
  by a crash makes that file version keep its icon instead of crashing Plico at each launch (the
  newest card asks for its thumbnail every time). A new version of the file is tried again.
- ImageIO: bytes from the one open handle (≤ 64 MiB), only `public.heic` / `heif` / `avif` (a JPEG
  renamed `.heic` is refused; sequences `heics` / `avis` keep the icon), ≤ 64 MP read from the
  header, thumbnail with the EXIF transform, PNG through `CGImageDestination`, inside an
  autorelease pool. Accepted risk: the HEIF / AVIF parsers now run in Plico's process instead of
  the sandboxed WebContent one; `QLThumbnailGenerator` (Quick Look, out of process) would move them
  out again.
- `view.rs`: the `allow_file` fallback is gone. An image file this platform cannot thumbnail
  (HEIC / AVIF on Windows: `TODO(windows)`, task `11-17-wic-heic-avif-thumbnails`) is a plain file
  row with its icon; a broken one shows the icon on the image card, like JPEG.
- OCR keeps its scope (`is_decoded_by_image_crate`): feeding it HEIC through ImageIO would be a new
  OCR source, not free. `.heif` joins `isImage` / `is_image_path`.
- New crates: `resvg` / `usvg` / `tiny-skia` / `roxmltree` / `simplecss` / `svgtypes` / `kurbo` and
  small helpers (linebender, MIT / Apache-2.0, pure Rust), `objc2-image-io` (same objc2 family as
  the other macOS bindings). `cargo audit` is not installed here.

Checked on macOS (release build, throwaway `HOME` copy of the data, the real data never opened):
8 system-wallpaper HEICs (6016 × 6016, 9–26 MB), 2 AVIFs and a `.HEIF` made with `sips`, 10 SVGs,
and hostile files (`<script>` / `onload` / external http and `file://` `<image>` / CSS `@import`
and `url()` fill, a 10⁸-unit viewBox, a random-bytes `.svg`, a broken `.heic`). Shelf (light) and
list window (dark): every card shows its thumbnail; the fake `.svg` and broken `.heic` show the
file icon; 24 PNGs (1.5 MB) in the cache. A local HTTP listener got no request; `lsof` shows no
original open in Plico or WebContent; the log names item ids only. WebContent `footprint` after
walking the 26 cards: 150 MB peak, 121 MB a few seconds later (JPEG run: 118 MB). 25 new Rust
tests, 2 changed (HEIC / AVIF fixtures made with `sips` at test time; they skip when `sips`
cannot write the format, e.g. on a CI runner without an HEVC encoder).

Checked on Windows 2026-11-20 (PC, debug build on the `dev` data dir, deleted after): fmt,
clippy `-D warnings`, `cargo test --lib` (374 passed), biome, tsc, Vitest (111), i18n. Five files
copied as file drops: `ok.svg` and a PNG show their thumbnails; `hostile.svg` (http and `file://`
`<image>`) renders only its own shapes and a local HTTP listener got no request; a text file
named `.svg` keeps its icon (log: "invalid SVG", item id only); a random-bytes `.heic` keeps its
icon (no WIC decoder yet). Three PNGs in `file-thumbnails`, no `.pending` marker left. Not checked
on Windows: a real HEIC / AVIF (none on the PC), big or hostile-size SVGs, the list window.

Not done / open:
- ~~Windows: HEIC / AVIF through WIC~~: done 2026-11-20, see "WIC HEIC and AVIF thumbnails on
  Windows".
- SVG text is not drawn (no fonts loaded), by design.
- No time limit: a slow but allowed SVG still holds the one decode gate. Rendering out of process
  with a timeout (also for ImageIO, or Quick Look) is the structural fix if this ever shows up.
- Checked in the app before the review fixes; after them, the same 26 files went through `ensure`
  headless (release build) with the same result, not through the app again.

## Image cards never load the original (2026-11-13, Mac, branch `claude/pending-image-thumbnails`)

An image card whose thumbnail did not exist yet was listed with the original's path, and the list
cache kept it until the page was fetched again; a new copy sits at the top, where nothing refetches,
so its full bitmap stayed decoded in the webview. Now:
- `clipboard/view.rs`: `attach_image_thumbnail_path` gives no path while the thumbnail is missing,
  never `origin/`. `ensure_image_thumbnail(id)` reads the file name from the DB row (no
  caller-supplied name reaches the filesystem), scales on the blocking pool and returns the path
  once the file is written; a gone / non-image item or a failed thumbnail gives `None`, logged.
- `clipboard/blob.rs`: content-addressed files (originals, thumbnails, icons) are written to a
  temp file and renamed into place, so `exists()` never sees a half-written thumbnail.
- `useClipboardItems.ts`: after each fetched page, image cards without a thumbnail go into one
  queue, filled one request at a time (newest page first); a card the cache dropped is skipped,
  a slower fetch that wiped a patch asks again, failures are only logged. The shelf card shows its
  checkerboard while pending; the preview window keeps the original.

Measured on a 50k seeded copy in a throwaway `HOME` (`/tmp/plico-thumb`, `dataDir` rewritten; each
image row given its own file, an APFS clone, so every card needs its own thumbnail; real data never
opened, checked with `lsof` and mtimes), release builds of `main` (`245235e`) and of the branch with
the local QA harness (never committed), WebContent `footprint -p`:

| Scenario | `main` | Branch |
|---|---|---|
| Two 8K images land on top of the open Images chip (`clipboard://updated`) | 85 → 178 MB, 172 MB after `lowMemory` (decoded original held) | 110 → 109 MB, 79 MB after `lowMemory` |
| Images chip, 500 × `ArrowRight` every 60 ms, no thumbnails yet | 85 → 256 MB (102 after `lowMemory`); 11 originals loaded | 111 → 205 MB (103 after `lowMemory`); 0 originals |
| Rust process after those runs | 381 / 243 MB | 226 / 110 MB |

- Scrolling loads few originals even on `main`: every new range refetches the pages around it, so
  an `origin/` path lives only until the next page. The cost was the top of the list after a copy
  (one 8K original ≈ 93 MB held in the webview) and big images in general.
- The Rust process is lower too: `main` spawned a thumbnail for every listed card on every fetch,
  so the same big image could be decoded several times at once; the queue makes one at a time.
- Checked by eye on the branch build: an 8K row added on top with the shelf open shows its
  thumbnail ("Adesso", 7680 × 4320), no `origin/` in the DOM.

Not done / open:
- **Done 2026-11-13**, see "File cards get thumbnails too": files cards with an image preview and
  the reserved height in the vertical list.
- Windows: same code path, not built or run on the PC.

## Raw image capture off the watcher thread (2026-11-13, Mac, branch `claude/raw-image-worker`)

When the clipboard holds only TIFF (macOS) / DIB (Windows), the watcher thread used to decode it
and encode PNG itself (`clipboard_rs` `get_image` + `to_png`), so nothing else was captured until
it finished. Now:
- `clipboard/read.rs`: the watcher only copies the raw bytes (`public.tiff`; Windows `CF_DIBV5`,
  else `CF_DIB` through `clipboard-win`, the calls `clipboard_rs` made; PNG bytes whose header
  cannot be read) into `ClipboardPayload::RawImage`. Raw bytes over 512 MiB are dropped there,
  they could never decode. PNG on the clipboard keeps the pass-through path on the watcher.
- `clipboard/image_convert.rs`: each format is read only by its own decoder, within a 512 MiB
  allocation limit (a crafted `CF_DIBV5` header claiming 65535×65535 is refused before allocating;
  `clipboard_rs` had no limit there). PNG encoded like `clipboard_rs` (RGBA8, default encoder), so
  the same image keeps its file name and deduplicates with items stored before.
- `clipboard/watcher.rs`: a `clipboard-image` worker thread (queue of 1, the watcher waits when it
  is full; a decoder panic loses only that image) converts, applies the size limit, checks the
  writeback guard, stores and persists. The copy time is taken at read time and becomes
  `created_at` / `updated_at`; a dedup hit sets `updated_at = MAX(updated_at, copy time)`, so an
  image converted late sorts where it was copied and never moves an item back.
- The size limit is checked right after the encode: png 0.18 compresses the whole image before it
  writes anything, so there is no earlier point that keeps the PNG bytes identical.

Measured on a copy of the data in a throwaway `HOME` (`/tmp/plico-raw/home`, the copy's
`storage.json` rewritten; the real folder was never opened, checked with `lsof`), release
builds of `main` (`2a4d452`) and of the branch, same machine, image limit 100 MB. Test images:
7680×4320 TIFFs (133 MB) put on the pasteboard alone, with a text copied after them.

| 8K TIFF, no PNG on the clipboard | `main` | Branch |
|---|---|---|
| Text copied 50–77 ms after the TIFF: stored after | 392 ms (watcher busy with the TIFF) | 121 ms (next 120 ms poll) |
| Text copied 0.5 s after the TIFF: stored after | 62 ms | 89 ms (poll phase) |
| Photo-like TIFF, PNG 115.6 MB (over the limit) | converted on the watcher, dropped | worker: 228–235 ms (decode 19–22 ms), dropped |
| Photo-like TIFF, PNG 68.2 MB (stored) | stored 328 ms after the copy, on the watcher | worker: 204 ms; same file hash as `main` (dedup hit, item kept below the later text) |
| RGB TIFF without alpha (100 MB) | dropped, PNG 115,585,873 bytes | worker 297 ms, same PNG size |

The ~5 s measured on 2026-11-12 did not reproduce: the same kind of 8K image (gradient + noise)
converts in 0.2–0.6 s with the `main` build on this machine (that run was on a seeded 50k
history, the TIFF source may have differed). What changed for sure: the watcher thread no
longer does the conversion, so a slow one can no longer delay or swallow the next copy.

Checked: fmt, clippy `-D warnings`, `cargo test --lib` (256) and the 8 ignored real-clipboard
tests, biome, tsc, vitest; `cs-rust-reviewer` and `cs-security-auditor` findings applied
(decoder limits, panic guard, queue of 1, `MAX(updated_at)`). Not checked: **the Windows DIB
path (compiled only by CI)**, TIFFs copied from real apps (Preview, Keynote, Photoshop: the raw
TIFF instead of NSImage's re-encoded one could give other pixels for 16-bit / CMYK sources, so
a new row instead of a dedup). Known and accepted: an image still converting when image capture
is turned off is stored with the settings of its copy time.

Test data: the throwaway folder and test TIFFs were deleted; the user's Plico was quit for the
run and relaunched on its real data (26 items, settings unchanged), clipboard left empty as it
was.

## Shelf open / close motion (2026-11-11, night, Mac, branch `claude/nice-tesla-xn339j`)

- macOS build of the branch: clippy failed on `GhostSource` fields read only by the Windows drag
  image (dead code on macOS); fixed with a `cfg_attr`. Then clippy, 241 Rust tests (8 ignored), signed build ok.
- **Open (final, approved by the user):** AppKit moves the NSPanel itself
  (`window/macos_slide.rs`): parked below the screen's bottom edge, ordered in, then
  `NSAnimationContext` + the window `animator` slide it up in 320 ms on `cubic-bezier(0.2, 0.8,
  0.2, 1)`; the page stays still. The first open after launch waits 150 ms below the screen while
  WebKit draws the page for the first time. Another screen below or Reduce motion: alpha fade.
  The card cascade is off on macOS (the rising window shows its last frame first; cards vanishing
  to enter again would flicker).
- **Why not the page:** two page-slide versions jerked for the user. WKWebView delivers its first
  frames late and unevenly right after the window appears (40–90 ms, then catch-up jumps of up to
  161 px in one frame), and the page slide was clipped at the window edge 8 px above the Dock.
  Measuring the page with rAF samples looked smooth while the screen did not: judge motion on
  screen, not from page timings.
- **Close:** `window://visibility` false is emitted at once; the panel resigns key at once (a
  paste's ⌘V 50 ms later reaches the target app: checked with Enter into TextEdit), slides below
  the screen in 180 ms (ease-in), orders out at 200 ms and is put back on its resting frame,
  hidden. A show in the meantime cancels the order-out and the window goes back up from where it
  is. A second hide while sliding is ignored; the shortcut reopens a sliding shelf. Non-bottom
  positions hide at once as before.
- Show / hide bookkeeping lives in `window/slide.rs` (`SlideState`, 6 unit tests): one generation
  counter plus the pending hide's generation, so "hiding" can never stick when a show and a hide
  race on two threads; the delayed show checks its generation too. A paste resigns key again if
  the shelf was already sliding (`hide_window_for_paste`). Review fixes after `cs-rust-reviewer` / `cs-react-reviewer`: also the vertical list
  no longer reuses the hidden panel node after a position switch (separate React keys).
- Cards cascade (Windows only now): 240 ms, 18 ms per card for the first 8, 6 px.
- Search `clearOnHide` waits until the shelf has slid away.
- Checked on macOS: open, Esc, click outside, Enter paste into TextEdit, reopen after close,
  first open after launch; the user approved the native slide by eye. Not checked by hand: two
  shortcut presses within 200 ms (automation cannot send the global shortcut while the shelf holds
  focus), Reduce motion fade, a monitor below the shelf.
- **Windows: done 2026-11-16 on the PC** (`window/windows_slide.rs`). The acrylic belongs to the
  window (DWM), so the window itself moves, as planned on the Mac and as desktop apps do it
  (`AnimateWindow` does not suit a transparent WebView2 window): parked at the monitor's bottom
  edge before the show, then `SetWindowPos(SWP_NOSIZE | NOZORDER | NOACTIVATE | ASYNCWINDOWPOS)`
  from a slide thread once per `DwmFlush` (8 ms sleep if it returns at once, e.g. monitor
  asleep), position from the elapsed time on the macOS curve `cubic-bezier(0.2, 0.8, 0.2, 1)`,
  260 ms. Close: keyboard / mouse hooks and the context menu are released at once (a paste goes
  straight to the app behind), the window slides down in 180 ms (ease-in), then hides on the main
  thread and goes back to its resting top. `SlideState` generations as on macOS: a reopen while it
  slides away goes back up from where it is, a second hide meanwhile is ignored
  (`is_clipboard_window_hiding` in `window/mod.rs`, shared by both platforms). No slide when
  Windows "Animation effects" are off (`SPI_GETCLIENTAREAANIMATION`), a monitor lies below, the
  shelf is not at the bottom, or it holds the keyboard (editing). Curve solver in `window/slide.rs`
  with 4 tests. The cards still cascade on Windows; the user judged it with the slide.
  Checked: clippy, `cargo test --lib` 334, release build on real data, the user by eye ("tutto
  fluido": open, Esc / click outside / Enter paste, reopen while closing, cascade), `shelf-test`,
  `arrow-test`, `multi-test` pass; `cargo test --lib` 338 after the review (monitor-below
  geometry tests). `cs-rust-reviewer`: medium (a turn-back without slide left the shelf half
  closed, unlogged park / rest moves, docs and tests) and several low findings applied. Left as
  known: window state saved on a hide or exit during a slide can hold a slide position (harmless
  for the bottom shelf, laid out on every show); a click during the 180 ms close can still reach
  the shelf (same on macOS). Not tried: "Animation effects" off, a monitor below the shelf.
- **Fix 2026-11-20 (PC, branch `claude/shelf-no-dwm-transitions`):** the user saw the closing
  shelf slide down, show again at its resting place and fade out. A 2 ms trace of the window
  (rect, visible, cloaked) over three closes showed the real window never visible at rest: it
  slid to ~1170, then hid and moved back to 803 in one step. The fade was DWM's own hide
  transition (the shelf has `WS_CAPTION`), drawn where the hidden window had just been moved.
  `apply_shelf_backdrop` now sets `DWMWA_TRANSITIONS_FORCEDISABLED`; the slide is ours anyway.
  Checked: clippy, `cargo test --lib` 374, release build on real data, the user by eye ("risolto").
  Same tao / tauri window styles as the build approved on 2026-11-16, so why it was not seen
  then is unknown.
- "Resume here — Mac" checks, all done on 2026-11-12 (release build of `ae3b7ed`, light and dark
  theme, `cs-verify` gates green): #1 old data kept; #2 drag onto a pinboard (source dims, tab lights
  up, "Aggiunto a Appunti utili", dot on the card; removed again from the context menu); #3 ring
  follows arrows and ⌘T; #4 ⌘T pin badge + toast in light and dark; #5 Shift+→ multi-select + pill,
  Esc drops it; #6 horizontal and vertical wheel scroll the shelf sideways (simulated wheel, not a
  real trackpad gesture); #7 list-only options greyed with a note; #8 public link gets image +
  title, a `?token=` link gets no preview row; #9 non-backup import error in Italian; #10 image card
  (256 × 256, checkerboard), file card, Space preview above the card, tray menu in Italian,
  onboarding 6 steps in Italian. Not testable by automation: ⌘+click / Shift+click (modifier clicks
  are refused while the shelf holds focus), a real trackpad swipe. Test items were deleted after.
- **Found on macOS (2026-11-12), not fixed yet:**
  - P1 ✅ fixed 2026-11-12: the card context menu (muda NSMenu, positioning item nil) opened at
    the cursor near the screen bottom and was cut, with scroll arrows. `menu/macos_placement.rs`
    measures the menu with a throwaway NSMenu of the same shape and opens it upwards (bottom edge
    on the cursor) when it does not fit. Checked: full menu above the cursor, no scroll arrows.
  - P1 ✅ fixed 2026-11-12: native UI in English. The menu bar is now Plico's own (`menu/app_menu.rs`:
    Plico / Modifica / Finestra, texts in `i18n/<lang>/app_menu.rs`, rebuilt on a language change;
    Finestra is AppKit's Windows menu, so its tiling items and window list appear), and
    `src-tauri/Info.plist` declares `CFBundleLocalizations` (it, en, zh-Hans). Checked: menu bar,
    AppKit's own items ("Riempi", "Al centro", "Strumenti di scrittura") and the open panel
    ("Recenti", "Annulla", "Apri") in Italian.
  - ✅ 2026-11-12: one language everywhere. Plico writes its language into its own
    `AppleLanguages` default (`i18n/system_language.rs`, at startup and on every change); AppKit
    reads it at launch. After a language change in Preferences, macOS shows "Riavviare Plico?"
    (Riavvia ora / Più tardi) when the system text is still in the old language. Checked: en →
    after one restart menu bar and AppKit items all in English; back to it → all Italian. "Riavvia
    ora" reopens Preferences in the new instance (marker file `state/reopen-preferences`). A
    settings reset and the first launch read the Mac's language from the global domain
    (`i18n::system_locale`), since Plico's own `AppleLanguages` would echo its old choice. The
    modal itself was not clicked through (the automation could not open the language picker).
  - ✅ 2026-11-12: app menu has "Informazioni su Plico", "Impostazioni… ⌘," (opens Preferences)
    and "Servizi". Checked.
  - P1 ✅ fixed 2026-11-12: the delete toast shows the platform key ("⌘Z" on macOS, "Ctrl+Z" on
    Windows). Checked on macOS.
  - P2 ✅ fixed 2026-11-12 (branch `claude/mac-p2-polish`): delete confirmation. New installs
    already got "no confirmation" from the Rust default (`delete_confirm: false`, `serde(default)`
    keeps a saved value, so existing users who saved `true` keep the dialog); the frontend
    fallback now matches (`?? false`). The dialog says the item can be restored for a few
    seconds with ⌘Z / Ctrl+Z (undo window 10 s) instead of "non potrà essere recuperato".
  - P2 ✅ fixed 2026-11-12: file cards. A single file shows a large file icon and its name in
    the card footer (image files: the picture + the name); several files keep the list and
    "N file". A missing file is dimmed.
  - P2 ✅ fixed 2026-11-12: onboarding follows the app theme (it was forced dark), steps
    cross-fade (both stacked in one grid cell, 280 ms) instead of going blank, and it has a
    close button (×, same as finishing: marks it done, opens the shelf; Preferences → Sistema
    → "Riapri la configurazione iniziale" brings it back). The step that fades out can no
    longer change the shared action bar.
  - P2 ✅ fixed 2026-11-12: Preferences section tabs are antd `Tabs` (sections that do not fit
    go into its "…" menu) and two long titles are shorter ("Sistema", "Permessi"; en "System",
    "Permissions"), so Interfaccia fits in the 960 px window.
  - ✅ 2026-11-12, security: Full Disk Access is no longer asked in onboarding. Nothing in Plico
    needs it (own data dir, file icons through NSWorkspace; an image file copied from Desktop /
    Documents / Downloads triggers macOS's normal one-time folder prompt for its preview). It also
    opens Mail, Messages and Safari data to an app that stores every copy, so it stays only as an
    optional switch in Preferences, with that explained.
  - Not reproduced (2026-11-12): two Preferences windows listed once. After the 60 s idle release
    no Plico window is left and only one WebContent process runs; the second one was most likely
    the hidden window not yet released.
  - Check by hand: typing fast in the Preferences search kept only "conf" of "configurazione
    iniziale" (may be the automation).
  - i18n ✅ fixed 2026-11-12: the Italian error toast is "<azione>: operazione non riuscita.
    <motivo>" (the old "{{label}} non riuscito" never agreed with labels such as "Copia" or
    "Analizza backup"); the pinboard drop toast is "Aggiunto alla raccolta <nome>", right for
    any name ("ad" only fits names starting with a vowel).
- Seen, not changed: the last visible card is cut flat by the panel's right edge. An edge fade
  mask would make the list a backdrop root and switch off the cards' glass blur; Paste cuts cards
  at the edge too.

## Resume here — Mac (handover 2026-11-11, from the Windows PC)

State: `main` = `origin/main` at `12efd7a`, working tree clean, everything pushed. The Mac last built
at about `eb3545d`; since then 20 commits landed on the Windows PC. Gates there: biome, tsc, i18n,
fmt, clippy, 238 Rust tests (8 ignored). **Nothing below has been built on macOS.**

### 1. Build on the Mac
1. Quit Plico. `git pull`, then `pnpm install` (release-it and its plugins were removed, the
   lockfile changed) and `pnpm build:icon` if the icons are missing.
2. In `src-tauri`: `cargo clippy --all-targets -- -D warnings`, `cargo test --lib`, then
   `scripts/build-mac-app.sh` (signed with "Plico Dev", so the accessibility permission survives).
3. Expect possible compile fixes only in code under `cfg(target_os = "macos")` that changed since:
   - `commands/drag.rs`, macOS branch of `start_drag_clipboard_item`: a `fallback_tracker` now
     finishes the tracker when `run_on_main_thread` fails;
   - `drag_out/macos.rs`: the ObjC drag source class is now `PlicoDragSource` (was
     `EcoPasteDragSource`); only the name and comments changed;
   - the crate is now `plico` / `plico_lib` (`main.rs`); log lines start with `plico_lib::`.
   Everything else in the 20 commits is shared code or Windows-only.

### 2. Check on macOS, in this order
| # | What | How / expected |
|---|---|---|
| 1 | Starts, data kept | Plico opens with the history, pinboards and settings of the last Mac session (no migration this time: `~/Library/Application Support/app.plico/prod` already exists). |
| 2 | Drag onto a pinboard | Fixed for macOS after the review (`ShelfCard.tsx`): while dragging a card the tabs light up and the source card dims, cleared on `drag-out://ended`. Drop adds it once ("Aggiunto a …"). Drag out to TextEdit still works. |
| 3 | Selection ring and cascade | Arrows: one ring slides between cards; it follows after ⌘T (pin) and a window resize; reopening scrolled, cards still enter one after another. |
| 4 | Pinned cards | ⌘T: thin glowing edge in the accent color + round pin badge on the app icon corner, light and dark theme. |
| 5 | Multi-select | Shift+arrows, ⌘+click, Shift+click; a plain click / plain arrow / typing a search drops the selection; Enter pastes all. |
| 6 | Wheel / trackpad | Vertical wheel scrolls the shelf sideways smoothly and stops; a click interrupts it. Check that trackpad two-finger horizontal swipes still work as before. |
| 7 | Preferences | With "Barra in basso" text lines, image height, "show original" and visible quick actions are greyed with a note; no Info tab; no "Ciclo di vita delle finestre"; texts in Italian. |
| 8 | Link previews | A public link gets image + title; a link with `?token=` / a password-reset or unsubscribe link gets none. |
| 9 | Errors in Italian | e.g. Preferences → Backup → import a non-backup file: the error is in Italian (was Chinese). |
| 10 | Never checked on macOS | images and files cards, Space preview, tray menu, onboarding flow. |

### 3. Where things are on the Mac
- Data `~/Library/Application Support/app.plico/prod`, log `~/Library/Logs/app.plico/Plico.log` (UTC).
- Shortcut: the saved value is kept; new installs get ⌥⇧V (Alt+Shift+V).
- Test builds: `scripts/build-mac-app.sh`; ad-hoc `pnpm tauri build` needs the accessibility
  permission again after each build.

### 4. Still open on Windows (for the next PC session)
- User: delete the `EcoPasteAdmin` task (admin terminal) and uninstall EcoPaste; install the new
  build (`pnpm tauri build --bundles nsis -c <no-updater.json>`, see `cs-verify`) and check names,
  Start menu, tray tooltip, taskbar / Alt+Tab icons, tray glyph on a light taskbar.
- Not checked by hand on Windows yet: edit text (Ctrl+E, now a window above the shelf: see "Text
  editor window above the shelf"), the "Raccolte" menu with several
  pinboards, link previews, copied image files, copy sound, migration-failure exit, a `file://` link
  refused, the sensitive drag ghost.
- Claude's sandboxed shell cannot send keys to the desktop (`SendInput` has no foreground window);
  QA scripts must run outside the sandbox. Test builds: `--plico-admin-restarted` skips UAC.
- Trellis tasks still open (close each once its checks above pass on both platforms):
  `11-10-plico-rebrand`, `11-10-type-filter-chips`, `11-10-edit-text-item`,
  `11-10-drag-card-to-pinboard`, `11-10-link-preview`, `11-10-paste-feel-defaults`,
  `11-11-design-polish`.

## Plico rebrand (2026-11-10, Trellis task `11-10-plico-rebrand`)

- Name Plico everywhere the user sees it; `Plico.app` / `Plico.exe` (`mainBinaryName`); identifier `app.plico`; icons, tray and in-app logos from `branding/plico/` (`pnpm build:icon` copies the kit's `.ico`/`.icns`).
- First launch copies the EcoPaste data (`com.ayangweb.eco-paste/<env>`) into `app.plico/<env>` (`core/legacy_migration.rs`): staging folder + rename, DB through `VACUUM INTO`, old folder never written (checked on this Mac: file hashes identical, 4/4 items). It also removes the old "EcoPaste" login item and, on Windows, the `EcoPasteAdmin` task. On failure: error dialog, quit, retry next launch.
- Backups: export `.plicobak`, import `.plicobak` and `.ecopastebak` (same format).
- Checked by the user on macOS: icons and texts look right. Not checked: Windows entirely. `.ecopastebak` import covered by a test (plain + encrypted), not clicked through the UI.
- **On Windows:** build, then check: installer and exe named Plico; history, pinboards, settings and images present after first launch; `%LOCALAPPDATA%\com.ayangweb.eco-paste` unchanged; Task Manager → Startup has no "EcoPaste"; `schtasks /Query /TN EcoPasteAdmin` finds nothing; tray icon readable on dark and light taskbar (colored glyph per taskbar theme since 2026-11-16, see "Colored tray icon on Windows"); uninstall the old EcoPaste.
- macOS: Plico needs the accessibility permission again (new identifier).
- **Windows code never compiled since the Mac session:** `admin.rs` (legacy task removal, `PlicoAdmin`), `autostart` legacy entry removal, Ctrl+E in the keyboard hook, `drag_out::tracker` (GetCursorPos) and the `on_end` calls in `drag_out/mod.rs`. `cargo check --target x86_64-pc-windows-msvc` on the Mac fails in `ring` (needs the Windows SDK headers). First build on the PC: expect possible compile fixes there; then check that the tab highlight appears while dragging (DoDragDrop blocks the main thread; the drop works even if the highlight does not).
- macOS local builds: `scripts/build-mac-app.sh` signs with the self-signed "Plico Dev" code-signing certificate (created once with Certificate Assistant on this Mac). The permission is then tied to "identifier app.plico + that certificate", so it survives rebuilds (checked: two builds with different cdhash both satisfy the stored requirement). Ad-hoc builds (`pnpm tauri build` without the script) still need the permission again each time.

## macOS build (2026-11-10, evening, on a Mac)

- First macOS build of the fork: release `.app` (`pnpm tauri build --bundles app -c '{"bundle":{"createUpdaterArtifacts":false}}'`) on macOS 27.0.1 arm64, Rust 1.96. Gates green (tsc, biome, i18n, fmt, clippy, 183 Rust tests + 7 ignored).
- Fix needed: rustc's own strip (`strip = "debuginfo"`, release default) can leave the Mach-O string table misaligned; dyld on macOS 27 then refuses the file ("mis-aligned LINKEDIT string pool"), so `sqlx_macros` failed to load. `src-tauri/.cargo/config.toml` sets `-Cstrip=none` on macOS only (+1.1 MB binary). Windows unchanged.
- Icons are not in git: run `pnpm build:icon` once before `cargo check` / build (`pnpm dev` does it).
- Checked in the running app: capture (text, URL `sub_kind`, source app), ⌥C opens the shelf at the bottom while TextEdit stays frontmost, arrows, type-to-search, Enter pastes into TextEdit, click on a card + Enter pastes into TextEdit.
- Fixed: clicking a card made EcoPaste the active app, so the ⌘V went to EcoPaste. `to_panel` sets `NonactivatingPanel` after the window exists, which AppKit ignores for activation; `window::macos::prevent_activation` calls `_setPreventsActivation:`.
- Permission: on macOS 27 it is Privacy e sicurezza → "Controllo del dispositivo e accesso ai dati". Ad-hoc builds are matched by cdhash, which changes on every rebuild: remove the entry with − and add the `.app` again (toggling keeps the old cdhash). Without it the ⌘V is dropped; the log now says `paste keystroke will be dropped` (`keystroke/macos.rs`). A stable signing identity would avoid this. Data dir `~/Library/Application Support/com.ayangweb.eco-paste/prod`, log `~/Library/Logs/com.ayangweb.eco-paste/EcoPaste.log`.
- Not checked on macOS: images and files, Space preview, multi-select, drag out, tray, Preferences, onboarding flow.

## Windows day (2026-11-11): handover from the Mac, done

History: what the Mac session handed over. Build, migration and most checks were done that day
(see "Windows day progress" below); what is still open is in "Resume here — Mac", part 4.

State then: `main` = `origin/main` at `eb3545d`.
Since the last Windows session (`5c0b108`) about 40 commits landed, all written and checked on the
Mac. **None of the Windows-only code has been compiled yet.**

### 1. Build on the PC
1. Quit the running EcoPaste from the tray (it runs elevated). Do not uninstall it yet: Plico copies
   its data on first launch.
2. `git pull`, `pnpm install` (new direct deps: `reqwest`, `rustls`; tokio gained `net`, `sync`).
3. `cargo clippy --all-targets -- -D warnings` in `src-tauri`, then `pnpm tauri build`.
   Expect small compile fixes in code never built on Windows:
   - `admin.rs` — `remove_legacy_scheduled_task`, `PlicoAdmin`, `APP_IDENTIFIER` in the early path;
   - `autostart/mod.rs` — `remove_entry_named`;
   - `keyboard/windows.rs` — Ctrl+E (0x45) in `ctrl_shortcut_key`;
   - `drag_out/tracker.rs` — `GetCursorPos` (`windows::Win32::UI::WindowsAndMessaging`), and the
     `on_end` calls in `drag_out/mod.rs` / `commands/drag.rs`;
   - `clipboard/link_preview/fetch.rs` — reqwest + rustls/ring on Windows (the updater already builds
     the same stack there).
   Fix, `cargo test --lib`, commit as `fix: …` before checking features.

### 2. Check, in this order
| # | What | How / expected |
|---|---|---|
| 1 | Data migration | First launch of Plico: history, favorites, pinboards, settings and images from EcoPaste are there. `%LOCALAPPDATA%\com.ayangweb.eco-paste` unchanged; new data in `%LOCALAPPDATA%\app.plico\prod`. |
| 2 | Old launchers gone | Task Manager → Startup: no "EcoPaste". `schtasks /Query /TN EcoPasteAdmin` → not found. Then uninstall EcoPaste. |
| 3 | Names and icons | Installer, `Plico.exe`, Start menu, tray tooltip "Plico", taskbar and Alt+Tab icons. Tray glyph is white: check it on a light taskbar too. |
| 4 | Shortcut | Your migrated settings keep Alt+C; new installs get Alt+Shift+V (V as in paste). |
| 5 | Design | Tinted glass cards and pills over the Windows acrylic, square cards, light and dark theme. Acrylic may look different from macOS vibrancy. |
| 6 | Filter chips | Filter button: type and app chips; quick type icons; Backspace removes chips (keys come through the hook). |
| 7 | Edit text | Ctrl+E on a text card, menu "Modifica testo", Ctrl+Enter saves; Enter in the editor must not paste. |
| 8 | Drag onto pinboard | Drag a card onto "Appunti utili": outline while hovering, "Aggiunto a …" on drop. If no outline (DoDragDrop blocks the main thread), the drop must still work. Drag out to Notepad still works. |
| 9 | Link previews | Copy a public link: image, title, icon within seconds. `http://192.168.1.1` gets none. |
| 10 | Copied image files | Copy an image file in Explorer: its card shows the picture. |
| 11 | Copy sound | Preferences → Azioni → Dopo la copia → Suono di copia (off in migrated settings). |
| 12 | Still open from before | Ctrl/Shift+click multi-select; right-click "Raccolte" menu; delete an image and quit within 10 s. |

### Windows day progress (2026-11-11, morning, Claude on the PC)
- ✅ Build: `clippy -D warnings`, 227 tests, `pnpm tauri build --no-bundle` all passed with no compile fix for the Mac-written Windows code. Output `src-tauri/target/release/Plico.exe`.
- ✅ Check 1 (data migration): first launch created `%LOCALAPPDATA%\app.plico\prod`; 96 items, 3 pinboards, 8 apps identical to the old DB; old folder content unchanged (only SQLite's `clipboard.db-shm` index was touched). Settings differ from the old file only by fields added with the new defaults.
- ✅ Fixed: autostart cleanup wrote under `HKLM\...\Run` even when no entry existed, so a non-elevated launch logged `Accesso negato`; now it only touches HKLM when the entry exists. The legacy `EcoPasteAdmin` task delete now logs why it did not delete.
- ⛔ Check 2 partly: the old `EcoPasteAdmin` scheduled task (run level Highest) is still there. A normal launch cannot delete an elevated task: run `schtasks /Delete /TN EcoPasteAdmin /F` from an administrator terminal, or uninstall the old EcoPaste.
- ⏳ Checks 3–12 (names/icons, shortcut, design, chips, edit, drag, previews, sound, multi-select) need eyes and a mouse: see the table above.

### 3. Where things are on Windows
- Data `%LOCALAPPDATA%\app.plico\prod`; log `%LOCALAPPDATA%\app.plico\logs\Plico.log` (UTC).
- `scripts/qa/*.ps1`: the process is `Plico` (`Get-Process Plico`) and the scripts open the shelf
  with Alt+Shift+V. Simulated keys from Claude's sandboxed shell do not reach the desktop; run them
  outside the sandbox. Launch a test build with `--plico-admin-restarted` to skip the UAC prompt
  ("run as administrator" on), so injected mouse input works too.
- Gates: `pnpm exec biome check src`, `pnpm tsc`, `node scripts/qa/check-i18n.mjs`; in `src-tauri`:
  `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test --lib` (222 tests, 8
  ignored; one ignored test needs the network: `cargo test --lib link_preview_network -- --ignored`).

### 4. Open Trellis tasks (close each after its Windows check)
`11-10-plico-rebrand`, `11-10-type-filter-chips`, `11-10-edit-text-item`,
`11-10-drag-card-to-pinboard`, `11-10-link-preview`, `11-10-paste-feel-defaults`,
`11-11-design-polish`. `11-10-review-cleanups` is done and archived.

### 5. On the Mac (for later sessions)
Build with `scripts/build-mac-app.sh` (signed with the local "Plico Dev" certificate, so the
accessibility permission survives rebuilds). Data `~/Library/Application Support/app.plico/prod`,
log `~/Library/Logs/app.plico/Plico.log`.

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
- ✅ fixed 6825078 **High** `clipboard/trash.rs`: quit inside the 10 s undo window left the image file orphaned. `finalize_pending` now runs on `RunEvent::Exit`. A crash or kill leaves the orphan until the next launch, whose orphan sweep removes it.
- ✅ fixed 6825078 **Medium** `List.tsx` Ctrl+Z handler: now returns early inside input / textarea / contenteditable. Not checked: on Windows the keyboard hook may still consume Ctrl+Z before a focused text field sees it.
- ✅ fixed (uncommitted) **Medium** `split_app_filters`: text without an `app:` token is passed through untouched; the prefix is case-insensitive (`App:`).
- ✅ fixed (uncommitted) **Medium** `restore_last`: when the same content was re-copied, pinboards, favorite, pin and note are merged into that copy; dangling source app / pinboard references are cleared up front instead of retrying on any error.
- ✅ fixed (uncommitted) **Medium** `toggle_item_group`: one transaction, errors for a missing item or pinboard (test added). Open: legacy `clipboard_items.group_id` is still not kept in step.
- ✅ fixed (uncommitted) **Medium** `merge_item_groups`: memberships are matched by `content_hash`, so deduplicated items keep their pinboards; skipped rows are logged.
- 🟡 partly fixed (uncommitted) updater leftovers: `download`/`install` are gated by `UPDATES_ENABLED`; unused `get_update_status` removed 2026-11-14. Kept with the gated updater until the M7 decision: the `/update` route and the endpoint config in `tauri.conf.json` (plugin config is needed to build).
- ✅ fixed (uncommitted) **Nit** `ShelfCard` dots have `aria-label` and a cap of 4; `Highlight` const moved above its JSDoc and whitespace collapsed only when an `app:` token was removed; unused `updateClipboardItemGroup` removed.

- ℹ️ Dead keys (e.g. US-International layout): the hook returns nothing for a dead key, so it reaches the app behind the shelf and the next key is not composed. The Italian layout has no dead keys, so this only matters for other layouts. Not fixed (needs a layout to test on).

- ℹ️ Multi-select (commit after 5f39756): backend `paste_clipboard_items`, Shift+Arrow checked by `scripts/qa/multi-test.ps1` (3 cards pasted in order, Esc clears). Ctrl+click / Shift+click could not be automated: the app runs elevated and Windows drops injected mouse clicks; the hook now also forwards Shift so those clicks work without focus. Check by hand.

### Windows day: bugs reported by the user (2026-11-11) and fixes
- **Filters did not filter:** `useClipboardItems` dropped `typeFilter` from its query and reload deps. Fixed; checked on the running app: the "Immagine" chip shows only images.
- **Wheel:** scrolling the shelf needed Shift+wheel; now a plain wheel scrolls it sideways (`VirtuosoScroller` `wheelToHorizontal`, 2.5 px per px). Checked: 4 notches move about 4 cards.
- **Shortcut:** default is now Alt+Shift+V (user's saved value changed too). Checked: opens the shelf.
- **Drag onto a pinboard:** while a card is dragged the source card dims, pinboard tabs and Preferiti show a dashed "drop zone" outline, the one under the pointer fills with its own color, and it bounces when the card lands. The highlight is an inset outline (it was an outline clipped by the bar), a late move event can no longer relight a tab after the drop, and the image drag ghost is scaled to 120 px so it does not hide the tab. Checked with a synthetic drag (screenshots) on a non-elevated Plico; the elevated app drops injected mouse input, so mouse tests need `runAsAdmin` off temporarily.
- **Drag, second round (user, 2026-11-11):** on Windows the card was not visible and the cursor showed "not allowed". Causes: a text drag had no drag image at all; the OS drag loop blocks the main thread, so events sent from Rust reach the page only after the drop (no live highlight); the shelf's drop target accepted only file drops. Fixes: the shelf window now uses WebView2's native drop target (`dragDropEnabled: false`) and the tabs listen to the browser's own drag events (live highlight, "copy" cursor, drop); a small layered window drawn by `drag_out/windows_overlay.rs` follows the pointer while it is over the shelf (the shell's own drag image works outside it); text drags get a shell drag image from `windows_dragimage.rs`. Removed `windows_ghost.rs`: wrapping WebView2's drop target crashed the app (access violation) once that target became the native one. Checked with synthetic drags and screenshots (card visible, tab lit, copy cursor, no crash); not checked: dragging out to other apps after the change, macOS.
- **Drag polish (2026-11-11):** the drag ghost is drawn like a shelf card (rounded, gradient in the type color, type name, start of the text or a thumbnail, light border; `windows_dragimage.rs`), the pinboard tab drop states animate in smoothly, the clip around the tabs now has side padding so the highlight and glow are no longer cut off, and a drop shows one confirmation only (`quiet` option on the pinboard and favorite commands). Checked with a synthetic drag on a non-elevated Plico.
- **Shelf layout (2026-11-11, user feedback):** the shelf window is centered (measured 7 px gaps on both screens); what looked off was the top bar: the tab group is now truly centered (the right-hand buttons take the same width as the search field). On Windows the inner panel matches the window's 8 px DWM corners and has no border of its own (it used to draw a second frame inside the window). The wheel scroll eases toward its target instead of jumping. Windows 11 caps DWM corner rounding at 8 px, so iOS-sized corners would need a different (non-DWM) backdrop.
- **iOS-style polish (2026-11-11, user picked 7 ideas):** the highlighted card is marked by one detached ring (2 px, 3 px gap) that slides between cards (`.shelf-ring`, positioned from the card's box in `List.tsx`; follows scrolling frame by frame, multi-select keeps its per-card outline); cards have a thin tinted edge, a light line on top and short soft shadows (kept short because the list clips past the card padding, now 12 px); pinboard tabs have more room (taller, wider, bigger dot); the shelf rises on a light spring (`utils/spring.ts`, CSS `linear()`) and the first cards enter one after another (`.shelf-entering`, 32 ms apart); with the system setting "animation effects" off (`prefers-reduced-motion`) the spring, the cascade and the ring slide are skipped. Checked with screenshots (cascade, ring at rest, mid-slide, after arrows). Not checked: light theme, mac.

### Review of `7124d7e..8f8d8a0` (54 commits, 2026-11-11, Windows PC)
Gates green before and after. Rust, React and security reviewers plus a Preferences pass: no Blocker, "approve with fixes".

**Fixed (batch 1):** checked by the user on the release build (non-elevated): Alt+Shift+V opens the shelf; plain arrow / search / plain click drop the multi-selection; after Ctrl+digit the number hints are off and a click selects one card; the wheel scroll stops cleanly and a click interrupts it. Not checked: migration-failure exit, drag failure path, sensitive drag ghost, `file://` link refused, macOS. Simulated keys from Claude's sandboxed shell do not reach the desktop (`SendInput` with no foreground window); outside the sandbox they arrive.
- Failed data migration no longer crashes on exit: `save_window_state` and `finalize_pending` use `try_state` (setup stops before those states are managed).
- Drag: if the main-thread dispatch fails the tracker is finished (poller and overlay no longer stay up); the ghost text is cut to 160 chars and masked for a sensitive item when redaction is on (test added); `moved` is no longer sent after `ended`; poisoned mutexes in the tracker and the link-preview queue are recovered instead of `expect`.
- Link previews: the HTTP client ignores system proxies (`.no_proxy()`), so the public-address check cannot be bypassed.
- "Open link" only opens `http(s)://` and `mailto:` (a `file://` item could launch a file or reach a share); test added.
- Multi-select: cleared on filter/search/pinboard change, on a plain click and on a plain arrow (as in Paste); a deleted card leaves it; Ctrl is reset when the shelf hides (Ctrl+digit paste could leave it "held").
- Wheel scroll: steps of at least 1 px, stops when nothing moves, re-clamps to the list end, stops on pointer down, instant with reduced motion.
- macOS drag: the dragged-card state is only cleared on `drag-out://ended` (the command returns at once there), errors are logged.

**Decisions (user, 2026-11-11), done:**
- Link previews stay on by default (Paste-like), but links that look like a secret or a one-time link are never fetched (`policy::carries_secret`): query/fragment names such as `token`, `code`, `key`, `sig`, `auth`, `otp`, `session`, `oobCode`, anything containing `token`/`secret`/`password`/`signature`, signed S3/GCS URLs (`X-Amz-*`, `X-Goog-*`), JWT values, and path words `reset`, `verify`, `confirm`, `activate`, `invite`, `magic`, `unsubscribe`, `otp`. Such a card keeps domain + URL. Also applied to redirects. Ordinary links with parameters (YouTube `?v=`, search `?q=`, shop `?ref=`) keep their preview. Tests added. Preferences text updated in it/en/zh.
- An EcoPaste custom data dir (`<parent>/EcoPasteData/<env>`) is now copied to `<parent>/PlicoData/<env>` (staging + `VACUUM INTO`, identity written) and Plico's manifest points there; EcoPaste's folder is only read. Missing custom dir → default dir; target not writable or a foreign folder in the way → copied into the default dir instead; a finished copy from an earlier attempt is reused. 4 tests added. Not checked on a real custom-dir install.

**Batch 2 (done, checked by the user on the release build):**
- Preferences: with "Barra in basso" the list-only options (text lines, image height, show original on hover, visible quick actions) are disabled and say why; GitHub link (private repo) and the window-lifecycle diagnostics (dev builds only) hidden; empty sections/tabs dropped, so the About tab is gone for now; upstream sponsor QR removed (file, control, texts).
- Defaults for new installs only (saved values kept): delete without confirmation (Ctrl+Z undoes), `updateOnReuse` on so a pasted item moves to the front (Paste behaviour from memory, not re-checked).
- Rust: an edited text with a secret marks the item sensitive (never downgraded); link previews also refuse IPv4-compatible, NAT64 (incl. local-use), 6to4 with a private IPv4, site-local and Teredo addresses; only the first `<title>` is read, without lowercasing the page; the migration retries a refused rename for ~1 s; drag image calls `GdiFlush`, the overlay frees its DC/bitmap in the right order.
- Frontend: the selection ring follows cards after pin/unpin and resize (ResizeObserver + MutationObserver, once a frame); the open cascade counts from the first visible card; `TextEditModal` keeps the editor open on a failed save; `.shelf-panel-flush` without `!important` (dark variant kept); the active pill uses the theme accent.

**Still open:** "Chiaro" theme offered before the shelf light theme exists; `/update` route (kept with the gated updater, M7). Done since: `preferenceSchema.ts` split, `paste_clipboard_items` moved (2026-11-12), `TextEditModal` effect gone (2026-11-13), per-card `backdrop-filter` gone ("Shelf glass"), previews dir resolved once and preview rows dropped with their item (2026-11-14).

### Code cleanup (2026-11-12, Mac, branch `claude/code-cleanup-27dfff`)
Audit and findings: `docs/CLEANUP-2026-11.md`. Behavior-preserving, one commit per slice, gates green
after each (biome, tsc, i18n check, rustfmt, clippy `-D warnings`, 245 Rust tests).
- EcoPaste names: 70 of 72 matches are data contracts or user text that names the app being imported
  from (kept); two "OpenPaste" comments dropped. History comments rewritten.
- Dead code: 9 Tauri commands never invoked by the frontend plus `get_autostart`, and what only they
  used (`list_apps_by_ids`, `update_item_group`, `delete_items`, `StoredImage::content_digest`, an
  i18n key, re-exports); `find_app_by_id` is test-only. Frontend: the unused `windowLifecycle` store
  and hook, `getAutostart`, two unused types, one URL, ~25 unused locale keys in the three locales.
- Duplicates: one blob helper for the three content-addressed stores, `AppError::clipboard`,
  `Platform::current`, `settings::emit_updated`, one constant each for `settings://updated` /
  `clipboard://updated`; `formatBytes`, `clamp`, `isCustomSvgIcon` shared; drag ghost type names in
  `i18n/drag_ghost.rs`; macOS item menu recovers a poisoned lock.
- Splits: pinboard commands → `commands/groups.rs`; paste flow → `clipboard/paste.rs` (commands only
  forward); `preferenceSchema.ts` → `config/tabs/*.ts`.
- Review: `cs-rust-reviewer` "approve with fixes" and `cs-react-reviewer` "approve", no Blocker /
  High / Medium; the stale doc comments they found are fixed (`36935eb`).
- Checked on the signed release build (`scripts/build-mac-app.sh`): ⌘⇧V opens the shelf with TextEdit
  still the active app and a fresh copy as the first card; Esc hides it; Enter pastes the card into
  TextEdit (new `clipboard/paste.rs` path); Plico → Impostazioni… opens Preferences with the same six
  tabs (Interfaccia and Scorciatoie checked, storage panel shows `1.1 MB / 1.0 GB`). Test card,
  document and clipboard removed afterwards. Not checked: multi-select paste, pinned shelf, drag
  ghost labels, Windows.
- Not compiled here: Windows-only code paths (`cfg(target_os = "windows")`) touched by shared helpers
  (`clipboard/paste.rs` `release_shelf` / `restore_pinned_shelf`, `menu/clipboard_item.rs`
  `cfg_attr`); build on the PC first.
- Follow-ups: done in round 2 except `List.tsx` and `/update`; `window://lifecycle` dropped
  2026-11-14.

### Bundle split (2026-11-12, Mac, branch `claude/bundle-split`)
- Pages other than the shelf load on demand (`lazy` routes): entry chunk 1.82 MB → 1.33 MB, shelf
  WebContent ~95 MB instead of ~99–105 MB and a little less CPU at launch (numbers in
  `docs/CLEANUP-2026-11.md` §5). A pathless root route sends `notify_window_ready` once the page chunk
  has rendered (it used to fire from `App` before the page), renders nothing while a chunk loads and
  logs render / chunk errors instead of the router's default error screen (review fix).
- Checked on the signed release build: shelf (⌘⇧V, Esc), Space preview, Preferences (Interfaccia →
  Integrazione con il sistema), onboarding reopened and walked 1→6 and back with Avanti / Salta /
  Indietro, closed with Inizia (restores `completed: true`, `lastStep: 0`). Nothing changed in the
  settings; the saved Preferences window size was put back. Not checked: Windows context-menu
  webviews (`/context-menu`, `/context-submenu`), `/update`.

### Code cleanup round 2 (2026-11-12, Mac, PRs #4–#7, merged into `main` at `a284ceb`)
Done (behavior unchanged except where said; each PR: gates, `cs-rust-reviewer` /
`cs-react-reviewer` findings fixed, Mac smoke test on the signed release build, test data removed):
- **#4 bundle split:** see "Bundle split" above.
- **#5 CI:** `.github/workflows/ci.yml`, `macos-latest` + `windows-latest`: pnpm install, icons,
  biome, tsc, i18n, Vitest, rustfmt, clippy `-D warnings`, `cargo test --lib`, with pnpm and Rust
  caches. **Never run: GitHub Actions are disabled on the repository; the user must enable them**
  (see "Needs the user").
- **#6 thin commands, smaller files:** list / preview view building → `clipboard/view.rs`
  (`commands/clipboard.rs` 1493 → 757 lines); EcoPaste import → `core/legacy_import.rs`
  (`commands/onboarding.rs` 1163 → 112); `backup/` split into `container.rs` (file format,
  `ECOPASTEBAK1` unchanged) and `merge.rs`; `src/commands/index.ts` split by domain behind
  `@/commands`; broken doc comments reflowed, docs on backup / import helpers, specs and skills
  point to the new paths.
- **#7 Vitest:** dev dependency `vitest` 5.1, `pnpm test` (in CI, AGENTS.md and the `cs-verify` /
  `cs-review` gates), 25 tests for shortcuts, the Preferences settings patch, `formatBytes` and
  pinboard ids.
- Merged main checked by the coordinating session: biome, tsc, i18n, Vitest 25/25, rustfmt,
  clippy, 245 Rust tests.

Not checked: **nothing of PRs #2–#7 compiled on Windows**; on macOS not exercised in the app: the
EcoPaste import, backup export / import, multi-select paste, pinned shelf, drag ghost labels.

Follow-ups left: split `List.tsx` (on the PC); `/update` with the updater decision. Done
2026-11-14: `window://lifecycle` no longer emitted, `getUpdateStatus` removed, `formatBytes`
rounding edges.

### Repository cleanup (2026-11-11, user request)
- AI tools: kept Claude Code (`.claude`) and Codex (`.codex`, `.agents`) with Trellis; removed the
  Cursor, Kiro, OpenCode, Gemini and Copilot copies (~220 files) and their Trellis template hashes.
- Upstream files removed: EcoPaste's GitHub workflows (nightly / release / PR check: M7 needs new
  ones), release-it and its dependencies, CHANGELOG and every zh-CN doc copy, the upstream Trellis
  task archive (2026-06 / 2026-07) and upstream's AI journal. README / CONTRIBUTING / package.json
  rewritten for Plico, crediting EcoPaste (Apache-2.0).
- Names: Rust crate `EcoPaste` → `plico` (lib `plico_lib`); npm package `plico`; non-contract
  EcoPaste names in code and tests renamed. Kept on purpose (data contracts): the
  `com.ayangweb.eco-paste` migration, `.ecopastebak` / `ECOPASTEBAK1`, `.ecopaste-storage.json`,
  `EcoPasteData`, `EcoPasteAdmin`, EcoPaste v1 import paths.
- ~30 user-facing errors that were hard-coded in Chinese (backup, pinboards, SVG icons, data
  folder, EcoPaste import) are Rust i18n keys in it / en / zh (`i18n::text(key)`).
- All ~2,100 Chinese comment lines (Rust + frontend) translated to English, comments only, checked
  line by line; AGENTS.md rewritten in English for Plico (Trellis block untouched); Trellis specs
  updated where they described EcoPaste names, admin task / argument and updater endpoints.
- QA scripts and the `cs-verify` / `cs-debug` / `cs-pm` skills point at Plico paths, Alt+Shift+V
  and `--plico-admin-restarted`.
- Left as is: `.trellis/workflow.md` and the Trellis skill references (managed by Trellis; their
  Chinese words are examples of user replies); zh-CN locale files and the zh text in Rust i18n.
