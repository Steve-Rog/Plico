# ClipboardSuper roadmap

Paste for macOS, on Windows 11 (and macOS), built on a fork of EcoPaste (Tauri 2 + Rust + React).
Milestones adapted from `../AUDIT-FASE1.md` §7 (Hypothesis C, EcoPaste base). Feature-level status lives in
`docs/PASTE-PARITY.md`; this file tracks milestones and what blocks them. Maintained with the `cs-pm` skill.
Last updated: 2026-11-11.

Legend: ✅ done · 🔄 in progress · ⬜ todo · ⛔ blocked on the user.

> **Next session on the Windows PC: start at [Resume here — Windows day](#resume-here--windows-day-handover-2026-11-11-from-the-mac).**

## Current position

- Spike "non-activating bottom shelf + type-to-search": ✅ `99c345e`
- Paste-style UI (cards, top bar, acrylic panel): ✅ `dfe751f`
- P0 batch (pinboard colors, Italian locale, Shift+Enter plain paste, password-manager filter, Space preview above the shelf): ✅ `26c3bb7`
- Project skills `cs-*`, review agents, `scripts/qa/`: ✅ `2d81f26`
- P1 batch 1: app filter `a094cd1`, undo delete `1548303`, number badges `da2b72e`, updater off `0be8878`, item in several pinboards `61d06a4` — ✅ committed, gates green (clippy, 185 Rust tests, tsc, biome, i18n), **not yet verified in the running app**.

- Review fixes `6825078` `909ad03`, CSP + `asset:` scope `5f39756`, multi-select `5c0b108` — ✅ pushed (multi-select mouse clicks still to check by hand)
- 2026-11-10/11 on the Mac: macOS build + signed local builds, Plico rebrand with data migration, type/app filter chips + quick type icons + starter pinboard, edit text, drag a card onto a pinboard, review cleanups, copied-image previews, reopen → Preferences, Paste-feel defaults (Alt+V, copy sound), link previews, Plico design (tinted glass, type colors, square cards). All checked by hand on macOS; **Windows not built yet** (see "Resume here").

We are between M4/M5 (UI and Paste features) with M1/M2 partly done; M6 and M7 not started.

## Milestones

| # | Milestone | Status | Done | Left |
|---|---|---|---|---|
| M0 | Baseline | 🔄 | fork, Windows release build, RAM/CPU/latency measurements (AUDIT §9) | compatibility matrix: Chrome, Edge, VS Code, Office, Terminal, WPS (Shift+Insert vs Ctrl+V) |
| M1 | Fork cleanup | 🔄 | it-IT frontend + Rust, default language; CSP set and `asset:` scope limited to the resources dir (checked on the release build: thumbnails and app icons load) | rebranding to Plico done on macOS (name, icons, identifier `app.plico`, data migration); Windows build and checks pending; key Chinese comments; backup error texts are Chinese-only |
| M2 | Backend | 🔄 | password-manager markers (Windows + macOS); pinboard colors (migration 0002) | N:N item ↔ pinboard table (P1, in progress); app filter (P1, in progress); undo delete buffer (P1, in progress); date filter (P2); `(is_pinned, updated_at)` index; read pool separate from write pool; image processing off the watcher thread |
| M3 | Shelf window | ✅ | bottom shelf on the cursor monitor, non-activating, acrylic, rounded corners, slide-up; tested 1920×1200 + 3440×1440 | verify acrylic stays blurred while inactive; mixed-DPI multi-monitor (moved to M6) |
| M4 | Paste-style UI | ✅ | done natively on EcoPaste instead of porting the OpenPaste renderer: horizontal cards, app-color headers, pinboard tabs, type-to-search, Space preview | light-theme colors; type filter chips; IME / dead keys in type-to-search (all P1) |
| M5 | Paste features | 🔄 | Ctrl+1…9, plain paste, drag out, pinboard reorder/recolor | P1: number badges, edit text, rename wording, multi-select, drag onto tab · P2: Paste Stack, rich link preview (opt-in network), OCR |
| M6 | QA and performance | ⬜ | `scripts/qa/` e2e checks | 10k/50k items, 8K images, mixed-DPI monitors, 24–72 h soak, IME, elevated apps, WebView2 RAM (~190 MB private) |
| M7 | Release | ⛔ | — | code signing ⛔, NSIS and/or MSIX, autostart via Task Scheduler, portable build, docs; macOS build verified ⛔ |

## Next

0. **Windows day (user, 2026-11-11):** first build on the PC, compile fixes for the Windows-only code
   written on the Mac, then the Plico rebrand, filter chips, edit text and drag-onto-pinboard checks
   (see "Plico rebrand" handover). (M1/M5)
1. **Paste-feel defaults** (S, user request 2026-11-10), for new installs only; existing settings are
   published data and keep their value:
   - shelf shortcut ⌥V / Alt+V instead of ⌥C. Caveats to check first: on macOS ⌥V types "√" (it would
     become impossible to type), on Windows Alt+V opens the View menu in Explorer and other apps;
   - copy sound on by default (the setting `clipboard.feedback.copySound` already exists, off today) with
     a sound of our own (Paste's sound is its asset, not reusable).
2. **Light theme** of the shelf. (P1, M4)
3. **macOS checks by hand:** images and files, Space preview, multi-select, drag out, tray,
   Preferences. (P1 "macOS build verified")
4. **IME / dead keys in type-to-search.** (P1, risk)
5. **P2 features:** Paste Stack, date filter chip, OCR. (M5) Rich link previews done 2026-11-11.
6. **Design polish** of the app (user request 2026-11-11).
7. M0 compatibility matrix + M6 load tests (10k items, images); M7 prep (installer, release workflow).
8. **Shelf shortcuts in Preferences** (user request 2026-11-11, when to do it: to be decided). The
   Shortcuts tab lists only the global ones (open shelf, open Preferences, Win+V). Show the keys that
   work inside the shelf too: Ctrl+E edit text, Ctrl+T pin to the top, Ctrl+D favorite, Ctrl+M title,
   Ctrl+C copy, Ctrl+O open, Ctrl+Backspace/Delete delete, Ctrl+Z undo delete, Ctrl+1…9 quick paste,
   Space preview, Shift+arrows multi-select, Shift/Ctrl+Enter paste as plain text. A read-only
   control already exists (`settingControls/ShortcutTagsControl.tsx`, "shortcuts inside the shelf
   are fixed in code"), so the read-only part is mostly schema + texts. At least read-only;
   better if they can be changed (needs a settings field per action with defaults, the recorder
   control reused, conflict checks against each other and the global ones, and the Windows keyboard
   hook path in `List.tsx` reading them instead of the literals).

## Needs the user

| Item | Why | Blocks |
|---|---|---|
| Code-signing certificate (OV/EV or Azure Trusted Signing) | Defender false positives on unsigned builds (upstream #1380) | M7 signed installer |
| A macOS CI runner (a Mac is now available) | macOS build checked by hand on 2026-11-10; CI still needed for releases | M7 macOS |
| Re-enable GitHub Actions on `Steve-Rog/ClipboardSuper` (currently disabled) + secrets | CI gates and release builds | M6/M7 automation |
| Look at Plico on Windows and on the Mac (icons, tray, texts) | the agent could not see the running app | M1 done |
| Updater decision: off for good, or own endpoint + signing key | upstream endpoint is an expired domain | M1, M7 |
| Network policy for sync (link previews decided 2026-11-10: on by default, never for sensitive items or local addresses) | privacy | sync |

## Risks

- IME / dead keys not handled by type-to-search (keyboard hook path).
- macOS: built and partly checked by hand (2026-11-10); images, preview, multi-select, tray still unchecked.
- WebView2 memory: ~190 MB private at idle; fewer preloaded webviews / light mode in M6.
- Upstream drift: large diffs in files EcoPaste changes often make merges costly.
- Unsigned builds flagged by Defender until M7.

## Plico rebrand (2026-11-10, Trellis task `11-10-plico-rebrand`)

- Name Plico everywhere the user sees it; `Plico.app` / `Plico.exe` (`mainBinaryName`); identifier `app.plico`; icons, tray and in-app logos from `branding/plico/` (`pnpm build:icon` copies the kit's `.ico`/`.icns`).
- First launch copies the EcoPaste data (`com.ayangweb.eco-paste/<env>`) into `app.plico/<env>` (`core/legacy_migration.rs`): staging folder + rename, DB through `VACUUM INTO`, old folder never written (checked on this Mac: file hashes identical, 4/4 items). It also removes the old "EcoPaste" login item and, on Windows, the `EcoPasteAdmin` task. On failure: error dialog, quit, retry next launch.
- Backups: export `.plicobak`, import `.plicobak` and `.ecopastebak` (same format).
- Checked by the user on macOS: icons and texts look right. Not checked: Windows entirely. `.ecopastebak` import covered by a test (plain + encrypted), not clicked through the UI.
- **On Windows:** build, then check: installer and exe named Plico; history, pinboards, settings and images present after first launch; `%LOCALAPPDATA%\com.ayangweb.eco-paste` unchanged; Task Manager → Startup has no "EcoPaste"; `schtasks /Query /TN EcoPasteAdmin` finds nothing; tray icon readable on dark and light taskbar (only the white glyph is wired, light taskbar may need the black one); uninstall the old EcoPaste.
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

## Resume here — Windows day (handover 2026-11-11, from the Mac)

State: `main` = `origin/main` at `eb3545d`, working tree clean. Everything is pushed.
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

**Still open:** "Chiaro" theme offered before the shelf light theme exists; `/update` route; `preferenceSchema.ts` > 1000 lines; previews dir resolved per row; preview rows kept after delete until restart; per-card `backdrop-filter` cost (measure); `paste_clipboard_items` logic in `commands/`; `TextEditModal` copies `target.text` through an effect.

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
