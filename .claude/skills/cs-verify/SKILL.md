---
name: cs-verify
description: Proves a ClipboardSuper change works before claiming it is done — runs lint/type/test gates, builds the release app, launches it and drives real end-to-end checks on Windows (capture latency, shelf open, focus kept on the target app, type-to-search, paste, plain paste, preview, concealed content, RAM/CPU). Use before saying "done/fixed/works", before commit/push, after UI changes, and when the user asks to test or measure.
---

# ClipboardSuper verification loop

Adapted from obra/superpowers' "verification before completion" idea and affaan-m/ecc `verification-loop` / `windows-desktop-e2e` (MIT, see `../THIRD_PARTY.md`).

**Rule: evidence before claims.** Never say something works without the command output or screenshot that shows it. Say plainly what you could not verify (e.g. macOS).

## 1. Static gates (always)

```bash
pnpm exec biome check src
pnpm tsc
node scripts/qa/check-i18n.mjs
cd src-tauri && cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test --lib
```

## 2. Build (Windows)

```powershell
# a running EcoPaste.exe locks the file; renaming a running exe is allowed
$exe = 'src-tauri\target\release\EcoPaste.exe'
if (Test-Path $exe) { Remove-Item 'src-tauri\target\release\EcoPaste.prev.exe' -ea 0; Rename-Item $exe 'EcoPaste.prev.exe' }
pnpm tauri build --no-bundle
```

Stop the old instance first (`Stop-Process -Name EcoPaste`). If it runs elevated ("run as administrator" setting) only the user can quit it (tray → Esci): ask them. The single-instance plugin forwards new launches to the old process.

## 3. End-to-end checks (`scripts/qa/`, Windows, PowerShell 7)

They send real keystrokes and overwrite the clipboard for ~15 s: **tell the user not to type meanwhile**, save/restore the clipboard (`Get-Clipboard -Raw` / `Set-Clipboard`). The user's own copies during a run change item order — re-run before concluding.

| Script | Checks |
|---|---|
| `capture.mjs eco <clipboard.db> 10` | copy → stored latency (expect ~15 ms) |
| `overlay-paste.ps1 -AppPid <pid> -Hotkey alt+c` | shelf open time, Esc, Enter paste into a test window |
| `shelf-test.ps1` | bottom geometry, focus stays on target, typed letters don't leak, search + Enter |
| `arrow-test.ps1` | → + Enter pastes the 2nd item, saves a screenshot |
| `p0-test.ps1` | concealed marker not stored, Shift+Enter leaves only text on the clipboard, tabs + Space preview screenshots |
| `showcase.ps1` | seeds varied items and screenshots the shelf |

DB path: `%LOCALAPPDATA%\com.ayangweb.eco-paste\prod\db\clipboard.db`; settings: `...\prod\config\settings.json` (edit only while the app is stopped).

Screenshots: windows are layered/transparent, so capture with `BitBlt` + `CAPTUREBLT` (`snapcore.cs`), and capture the **monitor the shelf is on** (it follows the cursor). Crop out unrelated screen content before sharing — it is the user's desktop.

Idle RAM/CPU: `tree.ps1` → `Get-TreeStats <pid>` (sum over the process tree, incl. WebView2).

## 4. Report

Table of check → result → evidence; list anything skipped and why.
