# Plico roadmap

Paste for macOS, on Windows 11 (and macOS), built on a fork of EcoPaste (Tauri 2 + Rust + React).
Feature-level status: [PASTE-PARITY.md](./PASTE-PARITY.md). Released changes:
[CHANGELOG.md](../CHANGELOG.md). Layer guidelines: [dev/](./dev/README.md).
Last updated: 2026-12-04.

Legend: ✅ done · 🔄 in progress · ⬜ todo · ⛔ blocked on the maintainer.

## Current position

- M1–M4 done: fork cleaned up and rebranded, backend and data migration, the bottom shelf that
  never steals focus, the Paste-style UI. Checked on both platforms.
- M5 (Paste features) is nearly complete: pinboards, multi-select, Paste Stack, OCR, filters by
  type / app / date, editable shelf shortcuts, link previews, "Paste As" and colored code
  cards. Sync is not planned yet.
- M7 (release): Plico 1.2.7 is out for Windows (unsigned NSIS installer) and macOS (universal
  `.dmg`, self-signed, not notarized). Installs from 1.2.2 on update themselves in the app; a
  check can also be started by hand from Preferences or the tray.
- The repository is public since 2026-12-01; CI runs on every ready pull request that touches
  code (Windows: all gates, macOS: Rust).

## Milestones

| # | Milestone | Status | Done | Left |
|---|---|---|---|---|
| M0 | Baseline | 🔄 | fork, Windows release build, RAM / CPU / latency baseline; paste matrix: Notepad, Chrome, Edge, VS Code, Word, Excel, Terminal | WPS, chat apps (Teams, Slack, Outlook) by hand |
| M1 | Fork cleanup | ✅ | it-IT default, CSP + `asset:` scope, Plico rebrand with data migration, English comments, i18n errors | — |
| M2 | Backend | 🔄 | password-manager markers, pinboards N:N, app / date filters, undo delete, link previews, list order index, OCR, code language (migration 0007) | read pool separate from the write pool |
| M3 | Shelf window | ✅ | bottom shelf on the cursor monitor, non-activating, native material, spring open, tested at 1920×1200 and 3440×1440 | mixed-DPI multi-monitor (M6) |
| M4 | Paste-style UI | ✅ | square cards tinted by type, pinboard tabs, type-to-search (dead keys / IME on macOS), Space preview, filter chips, keyboard control of shelf dialogs and menus | CJK search on the Windows shelf |
| M5 | Paste features | 🔄 | Ctrl/⌘+1…9, plain paste, drag out, drag onto a pinboard, multi-select, edit text, pin to the top, Paste Stack, OCR, date filter, editable shortcuts, "Paste As" (Markdown, code, JSON, SQL, XML, colored code), colored code cards | sync (later), "Paste As" shortcuts per form |
| M6 | QA and performance | 🔄 | `scripts/qa/` e2e checks, 10k / 50k items measured, thumbnails for every image card (HEIC / AVIF / SVG on both platforms) | WebView memory while scrolling images, mixed-DPI, 24–72 h soak, elevated apps, WebView2 RAM |
| M7 | Release | 🔄 | unsigned NSIS installer, Italian first; manual `release.yml` (Windows installer + universal `.dmg` signed with a stable self-signed certificate); in-app updates since 1.2.2 (`updater.json`, own minisign key), in-app update to 1.2.6 confirmed; upgrade over 1.1.0 on Windows kept the data; check for updates on demand; elevated launch at login without UAC (1.2.7) | Windows checks by hand (see Next), code signing / notarization ⛔, portable build |

## Next

1. **Windows checks by hand.** Built and released, compiled by CI, not yet tried on a Windows
   machine: "Paste As" (menu rows, Alt+Enter on one card and on a multi-selection, formatted
   text and colored code into Word / Outlook), Paste Stack, OCR, link previews, elevated launch
   at login without a UAC prompt (on battery too), the tray "Check for Updates…" item and its
   notifications, the installer language and license page.
2. **Code signing.** Try the open-source route (SignPath Foundation) before a paid certificate;
   unsigned installers trigger SmartScreen / Defender warnings.
3. **P2 fixes.**
   - WebView2 memory while scrolling many images; split `List/index.tsx`; a 24–72 h soak test.
   - A read pool separate from the write pool.
   - "Paste As" shortcuts per form.
4. **Windows input.** Dead keys work in the hook but were not tried with a dead-key layout in the
   running app; CJK IME text goes to the app behind the shelf (macOS composes in the search box).

## Needs the maintainer

| Item | Why | Blocks |
|---|---|---|
| Code-signing certificate or an accepted open-source signing application | Defender false positives on unsigned builds | signed installer |
| Apple Developer account (optional) | notarization: no "Open Anyway" on macOS | smoother macOS install |
| Sync network policy | privacy (link previews: on by default, never for sensitive items, local addresses or links with tokens) | sync |

## Risks

- Windows CJK input: searching in Chinese / Japanese / Korean is not possible on the Windows
  shelf, which never takes focus.
- WebView2 memory: about 190 MB private at idle; fewer preloaded webviews in M6.
- Upstream drift: the fork differs in most files, so EcoPaste changes have to be ported by hand.
- Unsigned builds are flagged by Defender, and macOS builds are not notarized, until code signing.
- Updater key: losing the minisign key means every installed Plico must be updated by hand once.
- Windows log-off / shutdown: `RunEvent::ExitRequested` does not fire on `WM_ENDSESSION`, so
  window states are not saved at shutdown; the exit cleanup in `RunEvent::Exit` does run.
