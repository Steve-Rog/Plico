---
name: cs-debug
description: Systematic root-cause debugging for Plico. Use when something fails — a test, a build, clippy, a crash, a blank/frozen shelf, paste going to the wrong app, keys leaking, items not captured, wrong order, slow open — before proposing any fix.
---

# Systematic debugging

Adapted from addyosmani/agent-skills `debugging-and-error-recovery` and obra/superpowers "systematic debugging" (MIT, see `THIRD_PARTY.md` at the repository root).

**No fix without a root cause.** Random fixes waste hours and hide the real bug.

1. **Reproduce** reliably. Write down the exact steps and the observed vs expected result. If it is UI, get a screenshot (`cs-verify`).
2. **Gather evidence**, don't guess:
   - app log: `%LOCALAPPDATA%\app.plico\logs\Plico.log` on Windows, `~/Library/Logs/app.plico/Plico.log` on macOS (times in UTC; also Preferences → Data → log folder);
   - DB state via `node:sqlite` (read-only) — e.g. last items ordered by `updated_at`;
   - window state: enumerate the process windows (title, rect, visible, cloaked) — the shelf may simply be on another monitor;
   - frontend errors: a crashed React tree shows "Unexpected Application Error" in the shelf — read the stack.
3. **Isolate**: smallest input that fails; bisect with `git stash` / `git bisect`; separate test-harness artifacts (foreground lock, file write races, the user copying during a run) from product bugs.
4. **Hypothesise one cause**, predict what you'd see if true, check it. Only then change code.
5. **Fix at the source**, add a regression test when the logic is testable (pure Rust functions, placement math, parsers), re-run the failing check and the full gates.

Known traps in this repo:
- Windows foreground lock: `SetForegroundWindow` from a background process can silently fail — test harness issue, not always a product bug.
- Transparent windows don't appear in plain `CopyFromScreen` captures (need `CAPTUREBLT`).
- sqlx 0.9 refuses dynamic SQL strings at compile time.
- `lint-staged` runs `cargo clippy --all-targets -D warnings` on commit; commitlint wants a lowercase subject ≤ 100 chars.
- Settings are cached by the running app: edit `settings.json` only while it is stopped.
