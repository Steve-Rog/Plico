# Plico roadmap

Paste for macOS, on Windows 11 (and macOS), built on a fork of EcoPaste (Tauri 2 + Rust + React).
Feature-level status: [PASTE-PARITY.md](./PASTE-PARITY.md). Released changes:
[CHANGELOG.md](../CHANGELOG.md). Layer guidelines: [dev/](./dev/README.md).
Last updated: 2026-12-18.

Legend: ✅ done · 🔄 in progress · ⬜ todo · ⛔ blocked on the maintainer.

## Current position

- M1–M4 done: fork cleaned up and rebranded, backend and data migration, the bottom shelf that
  never steals focus, the Paste-style UI. Checked on both platforms.
- M5 (Paste features) is nearly complete (feature rows in PASTE-PARITY). Sending a text card to
  a paired computer on the local network shipped in 1.4.0, automatic sharing per paired
  device in 1.5.1.
- M7 (release): Plico ships for Windows (unsigned NSIS installer) and macOS (universal
  `.dmg`, self-signed, not notarized). Installs from 1.2.2 on update themselves in the app; a
  check can also be started by hand from Preferences or the tray, and the update notification
  installs with one click.
- The repository is public since 2026-12-01; CI runs on every ready pull request that touches
  code and on pushes to `main`, which keep the build cache warm (Windows: all gates, macOS: Rust).

## Milestones

| # | Milestone | Status | Done | Left |
|---|---|---|---|---|
| M0 | Baseline | 🔄 | fork, Windows release build, RAM / CPU / latency baseline; paste matrix: Notepad, Chrome, Edge, VS Code, Word, Excel, Terminal | WPS, chat apps (Teams, Slack, Outlook) by hand |
| M1 | Fork cleanup | ✅ | it-IT default, CSP + `asset:` scope, Plico rebrand with data migration, English comments, i18n errors | — |
| M2 | Backend | 🔄 | password-manager markers, pinboards N:N, app / date filters, undo delete, link previews, list order index, OCR, code language, copy order, automatic pinboard rules (schema in `src-tauri/migrations/`) | read pool separate from the write pool |
| M3 | Shelf window | ✅ | bottom shelf on the cursor monitor, non-activating, native material, spring open, tested at 1920×1200 and 3440×1440 | mixed-DPI multi-monitor (M6) |
| M4 | Paste-style UI | ✅ | square cards tinted by type, pinboard tabs, type-to-search (dead keys / IME on macOS), Space preview, filter chips, keyboard control of shelf dialogs and menus | CJK search on the Windows shelf |
| M5 | Paste features | 🔄 | every ✅ row in PASTE-PARITY (Paste Stack, OCR, multi-select, "Paste As", link previews, …) | LAN sharing 🔄 (manual send in 1.4.0, automatic sharing in 1.5.1; edge-case checks left) |
| M6 | QA and performance | 🔄 | `scripts/qa/` e2e checks, 10k / 50k items measured, thumbnails for every image card (HEIC / AVIF / SVG on both platforms) | WebView memory while scrolling images, mixed-DPI, 24–72 h soak, elevated apps, WebView2 RAM |
| M7 | Release | 🔄 | unsigned NSIS installer, Italian first; manual `release.yml` (Windows installer + universal `.dmg` signed with a stable self-signed certificate); in-app updates since 1.2.2 (`updater.json`, own minisign key), in-app update to 1.2.6 confirmed; upgrade over 1.1.0 on Windows kept the data; check for updates on demand; elevated launch at login without UAC (1.2.7); installer language, license page, tray update to 1.2.7 checked on Windows; privacy policy, clean uninstall, update from the notification (1.2.8, not yet tried on Windows) | code signing / notarization ⛔, portable build |

## Next

Item 1 is the work in progress; it stays first until it ships. Items blocked on the maintainer
are not listed here but in "Needs the maintainer".

1. 🔄 **LAN sharing** (P2). Since 1.4.0: send a text card to a paired Windows PC or Mac on the
   local network, no account or server. The network
   exception is approved (rules in `.claude/skills/cs-security/SKILL.md`). The feasibility check
   of discovery, Windows Firewall and macOS Local Network permission is done on both systems. The
   listener, discovery, manual text delivery, pairing, the Windows firewall rule and the limits
   for hostile networks (connections and pairing attempts from strangers) are in place. The
   Devices tab turns sharing on, pairs devices and, on Windows, adds or removes the firewall
   rule; "Send to" in the card menu sends a text card, and received cards name their
   device; sharing stays off by default, and so does the choice to send and receive keys, tokens
   and sign-in links. The manual send live checks on Mac and PC are complete, with edge cases
   deferred. Since 1.5.1, automatic sending is an off-by-default choice for each paired device,
   checked live between Mac and PC. Left: the deferred edge cases and a check that updates keep
   pairing and sharing working.
2. **Cards that adapt to their content** (P2, beyond Paste; design approved 2026-12-18). Short
   text set large, a lone emoji filling the card, codes / IBAN / phone numbers in grouped digits,
   email as a mini contact, color as a full swatch with its name, path with the file name first,
   link with a large favicon; the header names the source app or device, a title you give a card
   stays the strongest text; the footer only when it adds something (no length for sensitive
   cards); a timeline above the cards ("Adesso · Stamattina · Ieri") with a label that sticks
   while scrolling. Six slices, one PR each; confirming gestures (card lift on paste, glow for a
   received card, macOS trackpad tick) come last. Merged: headers and footers (#130), text scale
   and emoji / code / IBAN / phone layouts (#131), email / color / path / link / file layouts
   (#133), the timeline (#134), date / amount / calculation / table cards (#139), the fast-scroll
   pill (#137), paste lift, received glow and the macOS trackpad tick (#138). Left: the
   maintainer's eye and finger check on the Mac build.
3. **P2 fixes.**
   - WebView2 memory while scrolling many images; a 24–72 h soak test.
   - A read pool separate from the write pool.
4. **Windows input.** Dead keys work in the hook but were not tried with a dead-key layout in the
   running app; CJK IME text goes to the app behind the shelf (macOS composes in the search box).

## Needs the maintainer

| Item | Why | Blocks |
|---|---|---|
| Code-signing certificate or an accepted open-source signing application (SignPath Foundation declined for now, not enough public visibility: reapply later, or Certum) | SmartScreen / Defender warnings on unsigned builds; the release job is ready (`docs/dev/code-signing.md`) | signed installer |
| Apple Developer account (optional) | notarization: no "Open Anyway" on macOS | smoother macOS install |

## Risks

- Windows CJK input: searching in Chinese / Japanese / Korean is not possible on the Windows
  shelf, which never takes focus.
- WebView2 memory: about 190 MB private at idle; fewer preloaded webviews in M6.
- Upstream drift: the fork differs in most files, so EcoPaste changes have to be ported by hand.
- Unsigned builds are flagged by Defender, and macOS builds are not notarized, until code signing.
- LAN sharing on Windows needs an administrator once, to add the firewall rule: without it LAN
  stays off. A company policy can ignore the rule, and some hotel and café networks keep devices
  apart; Plico cannot change either. Uninstalling removes the rule, unless the user declines the
  administrator prompt or the uninstall is silent and not elevated.
- Updater key: losing the minisign key means every installed Plico must be updated by hand once.
- Windows log-off / shutdown: `RunEvent::ExitRequested` does not fire on `WM_ENDSESSION`, so
  window states are not saved at shutdown; the exit cleanup in `RunEvent::Exit` does run.
