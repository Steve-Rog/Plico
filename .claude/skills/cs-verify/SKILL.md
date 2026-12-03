---
name: cs-verify
description: Proves a Plico change works before claiming it is done — runs lint/type/test gates, builds the release app, launches it and drives real end-to-end checks on Windows (capture latency, shelf open, focus kept on the target app, type-to-search, paste, plain paste, preview, concealed content, RAM/CPU). Use before saying "done/fixed/works", before commit/push, after UI changes, and when the user asks to test or measure.
---

# Plico verification loop

Adapted from obra/superpowers' "verification before completion" idea and affaan-m/ecc `verification-loop` / `windows-desktop-e2e` (MIT, see `THIRD_PARTY.md` at the repository root).

**Rule: evidence before claims.** Never say something works without the command output or screenshot that shows it. Say plainly what you could not verify (e.g. macOS).

## 1. Static gates (always)

```bash
pnpm exec biome check src
pnpm tsc
pnpm test
node scripts/qa/check-i18n.mjs
cd src-tauri && cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test --lib
```

## 2. Build (Windows)

```powershell
pnpm tauri build --no-bundle   # --bundles nsis for the installer
# then launch the test build without the UAC prompt (when "run as administrator" is on):
Start-Process src-tauri\target\release\Plico.exe -ArgumentList '--plico-admin-restarted'
```

A running `target\release\Plico.exe` locks the file: stop it first (`Get-Process Plico`, check the path is the test build). An installed Plico running elevated ("run as administrator" setting) can only be quit by the user (tray → Esci): ask them. The single-instance plugin forwards new launches to the old process.

Simulated keys and clicks from a sandboxed shell never reach the desktop (`SendInput` succeeds but there is no foreground window): run the QA scripts outside the sandbox, and warn the user before and after.

## 3. End-to-end checks (`scripts/qa/`, Windows, PowerShell 7)

They send real keystrokes and overwrite the clipboard for ~15 s: **tell the user not to type meanwhile**, save/restore the clipboard (`Get-Clipboard -Raw` / `Set-Clipboard`). The user's own copies during a run change item order — re-run before concluding.

| Script | Checks |
|---|---|
| `capture.mjs db <clipboard.db> 10` | copy → stored latency (expect ~15 ms) |
| `overlay-paste.ps1 -AppPid <pid> -Hotkey alt+shift+v` | shelf open time, Esc, Enter paste into a test window |
| `shelf-test.ps1` | bottom geometry, focus stays on target, typed letters don't leak, search + Enter |
| `arrow-test.ps1` | → + Enter pastes the 2nd item, saves a screenshot |
| `p0-test.ps1` | concealed marker not stored, Shift+Enter leaves only text on the clipboard, tabs + Space preview screenshots |
| `p1-test.ps1` | `app:` filter, undo delete (Ctrl+Delete, Ctrl+Z), number badge screenshots (needs `deleteConfirm = false`) |
| `multi-test.ps1` | Shift+→ multi-select + Enter pastes the selected items in order |
| `hover-test.ps1` | a parked cursor does not move the selection; a real mouse move does |
| `m0-matrix.ps1 -Apps notepad,chrome,...` | rich and plain paste into fresh windows of common apps, target keeps focus |
| `showcase.ps1` | seeds varied items and screenshots the shelf |
| `snap.ps1` | opens the shelf over a target window (optionally typing a word) and saves a screenshot |
| `stacks.ps1 -TargetPid <pid> -Out <file>` | native stacks of every thread, e.g. a Plico that does not finish quitting |

Seeding a **throwaway data copy** (never the real data folder): `seed-history.py` (macOS, a large
realistic history for load tests) and `seed-groups.mjs` (sample colored pinboards).

DB path: `%LOCALAPPDATA%\app.plico\prod\db\clipboard.db`; settings: `...\prod\config\settings.json` (edit only while the app is stopped); log: `%LOCALAPPDATA%\app.plico\logs\Plico.log` (UTC times). The old EcoPaste data in `%LOCALAPPDATA%\com.ayangweb.eco-paste` is only read by the first-launch migration: never write there.

Screenshots: windows are layered/transparent, so capture with `BitBlt` + `CAPTUREBLT` (`snapcore.cs`), and capture the **monitor the shelf is on** (it follows the cursor). Crop out unrelated screen content before sharing — it is the user's desktop.

Idle RAM/CPU: `tree.ps1` → `Get-TreeStats <pid>` (sum over the process tree, incl. WebView2).

## 4. Clean up (always, before the report)

Delete everything the checks created that is not committed: seeded / copied databases, the
throwaway `HOME` or data dir, test images and files in `/tmp`, QA-only patches, and build output
you no longer need (`target/` of a finished worktree; `src-tauri/target/debug` if the disk is
low). Never touch the user's real data dir or the build they are running (check with
`ps -axo command | grep -i plico`). Run `df -h /` before and after; restore the user's clipboard,
settings and windows; relaunch their Plico if you quit it.

## 5. Report

Table of check → result → evidence; list anything skipped and why; one line on the clean-up
(what was deleted, disk free before → after).
