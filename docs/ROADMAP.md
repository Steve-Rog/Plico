# Plico roadmap

Paste for macOS, on Windows 11 (and macOS), built on a fork of EcoPaste (Tauri 2 + Rust + React).
Feature-level status: [PASTE-PARITY.md](./PASTE-PARITY.md). Released changes:
[CHANGELOG.md](../CHANGELOG.md). Layer guidelines: [dev/](./dev/README.md).
Last updated: 2026-12-02.

Legend: ✅ done · 🔄 in progress · ⬜ todo · ⛔ blocked on the maintainer.

## Current position

- M1–M4 done: fork cleaned up and rebranded, backend and data migration, the bottom shelf that
  never steals focus, the Paste-style UI. Checked on both platforms.
- M5 (Paste features) is nearly complete: pinboards, multi-select, Paste Stack, OCR, filters by
  type / app / date, editable shelf shortcuts, link previews. Sync is not planned yet.
- M7 (release): Plico 1.2.0 is out for Windows (unsigned NSIS installer + `latest.json` for the
  in-app update notice). The release workflow now also builds a macOS `.dmg` (not notarized).
- The repository is public since 2026-12-01; CI runs on every ready pull request that touches
  code (Windows: all gates, macOS: Rust).

## Milestones

| # | Milestone | Status | Done | Left |
|---|---|---|---|---|
| M0 | Baseline | 🔄 | fork, Windows release build, RAM / CPU / latency baseline; paste matrix: Notepad, Chrome, Edge, VS Code, Word, Excel, Terminal | WPS, chat apps (Teams, Slack, Outlook) by hand |
| M1 | Fork cleanup | ✅ | it-IT default, CSP + `asset:` scope, Plico rebrand with data migration, English comments, i18n errors | — |
| M2 | Backend | 🔄 | password-manager markers, pinboards N:N, app / date filters, undo delete, link previews, list order index, OCR | read pool separate from the write pool |
| M3 | Shelf window | ✅ | bottom shelf on the cursor monitor, non-activating, native material, spring open, tested at 1920×1200 and 3440×1440 | mixed-DPI multi-monitor (M6) |
| M4 | Paste-style UI | ✅ | square cards tinted by type, pinboard tabs, type-to-search (dead keys / IME on macOS), Space preview, filter chips | CJK search on the Windows shelf |
| M5 | Paste features | 🔄 | Ctrl/⌘+1…9, plain paste, drag out, drag onto a pinboard, multi-select, edit text, pin to the top, Paste Stack, OCR, date filter, editable shortcuts | sync (later) |
| M6 | QA and performance | 🔄 | `scripts/qa/` e2e checks, 10k / 50k items measured, thumbnails for every image card (HEIC / AVIF / SVG on both platforms) | WebView memory while scrolling images, mixed-DPI, 24–72 h soak, elevated apps, WebView2 RAM |
| M7 | Release | 🔄 | unsigned NSIS installer, Italian first; updater removed; manual `release.yml` (Windows installer + macOS `.dmg` signed with a stable self-signed certificate) with `latest.json`; in-app update notice; v1.2.0 published | upgrade over an older install checked on Windows, first macOS release, code signing / notarization ⛔, portable build |

## Next

1. **Check the upgrade path (Windows).** v1.2.0 is published. Install it over an older Plico
   (backup first) and check that history, pinboards, favorites and settings survive; a build
   older than 1.2.0 that has the update notice shows "Scarica Plico 1.2.0".
2. **Code signing.** Try the open-source route (SignPath Foundation) before a paid certificate;
   unsigned installers trigger SmartScreen / Defender warnings.
3. **macOS release.** `release.yml` builds a universal `.dmg` signed with a stable self-signed
   certificate (no Apple Developer account): Gatekeeper asks for "Open Anyway" once per downloaded
   version, Accessibility stays granted across updates. Notarization only with an account.
   Later: in-app updates (`tauri-plugin-updater` with our own key) would skip the Gatekeeper
   prompt after the first install, on both platforms.
4. **P2 fixes.**
   - CF_HTML with `StartHTML:-1`: the header is stored as HTML and a paste makes a duplicate.
   - WebView2 memory while scrolling many images; split `List.tsx`; a 24–72 h soak test.
5. **Windows input.** Dead keys work in the hook but were not tried with a dead-key layout in the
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
- Windows log-off / shutdown: `RunEvent::ExitRequested` does not fire on `WM_ENDSESSION`, so
  window states are not saved at shutdown; the exit cleanup in `RunEvent::Exit` does run.
