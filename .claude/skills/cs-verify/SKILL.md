---
name: cs-verify
description: Proves a Plico change works before claiming it is done — runs lint/type/test gates, builds the release app, launches it and drives real end-to-end checks on Windows (capture latency, shelf open, focus kept on the target app, type-to-search, paste, plain paste, preview, concealed content, RAM/CPU). Use before saying "done/fixed/works", before commit/push, after UI changes, and when the user asks to test or measure.
---

# Plico verification loop

Adapted from obra/superpowers' "verification before completion" idea and affaan-m/ecc `verification-loop` / `windows-desktop-e2e` (MIT, see `THIRD_PARTY.md` at the repository root).

**Rule: evidence before claims.** Never say something works without the command output or
screenshot that shows it. Say plainly what you could not verify (the other OS, a visual feel).

## 1. Static gates (once per code state)

```bash
pnpm lint && pnpm exec tsc --noEmit && pnpm test && node scripts/qa/check-i18n.mjs
cd src-tauri && cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test --lib
```

Run only the half the change touches (frontend line for `src/`, Rust line for `src-tauri/`);
both for cross-layer changes. Keep the pass/fail summary: `cs-review` and the reviewer agents
reuse it instead of running the gates again. Re-run only after the code changes.

## 2. Build and launch

- **macOS**: `scripts/build-mac-app.sh` (signed "Plico Release", so the Accessibility permission
  stays). Launch with `open -n <path>/Plico.app` (add `--env HOME=…` for a throwaway data copy),
  never `Contents/MacOS/Plico` from the shell: paste would not get Accessibility.
- **Windows**: `pnpm tauri build --no-bundle` (`--bundles nsis` for the installer), then
  `Start-Process src-tauri\target\release\Plico.exe -ArgumentList '--plico-admin-restarted'`.
  A running `Plico.exe` locks the file: stop it first after checking its path is the test build.
  An installed Plico running elevated can only be quit by the user (tray → Esci): ask.

The single-instance plugin forwards new launches to an already running Plico: check
`ps -axo pid,command | grep -i "[p]lico"` (Windows: `Get-Process Plico`) and never quit a
build that another session or the user is using.

## 3. End-to-end checks

Exercise the changed path and its edge cases in the running app. Windows scripts, paths and
screenshot rules: `scripts/qa/README.md` (read it when you need a script). Destructive or load
tests run on a throwaway data copy only. Motion and visual feel are judged by the user's eye.

## 4. Clean up (always, before the report)

Delete everything the checks created that is not committed: seeded / copied databases, the
throwaway `HOME` or data dir, test images and files in `/tmp`, QA-only patches, and build output
you no longer need (`target/` of a finished worktree; `src-tauri/target/debug` if the disk is
low). Never touch the user's real data dir or the build they are running. Run `df -h /` before
and after; restore the user's clipboard, settings and windows; relaunch their Plico if you quit it.

## 5. Report

Table of check → result → evidence; list anything skipped and why; one line on the clean-up
(what was deleted, disk free before → after).
