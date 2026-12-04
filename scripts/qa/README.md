# QA scripts

End-to-end checks used by the `cs-verify` skill. Read this file only when a check needs one of
these scripts.

## Windows (PowerShell 7)

They send real keystrokes and overwrite the clipboard for ~15 s: **tell the user not to type
meanwhile**, save/restore the clipboard (`Get-Clipboard -Raw` / `Set-Clipboard`). The user's own
copies during a run change item order: re-run before concluding. Simulated keys from a sandboxed
shell never reach the desktop (`SendInput` succeeds but there is no foreground window): run them
outside the sandbox, and warn the user before and after.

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
| `tree.ps1` → `Get-TreeStats <pid>` | idle RAM/CPU summed over the process tree, incl. WebView2 |

Paths: DB `%LOCALAPPDATA%\app.plico\prod\db\clipboard.db`; settings `...\prod\config\settings.json`
(edit only while the app is stopped); log `%LOCALAPPDATA%\app.plico\logs\Plico.log` (UTC times).
The old EcoPaste data in `%LOCALAPPDATA%\com.ayangweb.eco-paste` is only read by the first-launch
migration: never write there.

Screenshots: windows are layered/transparent, so capture with `BitBlt` + `CAPTUREBLT`
(`snapcore.cs`), and capture the **monitor the shelf is on** (it follows the cursor). Crop out
unrelated screen content before sharing: it is the user's desktop.

## Seeding (a throwaway data copy only, never the real data folder)

- `seed-history.py` (macOS): a large realistic history for load tests.
- `seed-groups.mjs`: sample colored pinboards.
