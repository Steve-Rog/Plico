---
name: cs-review
description: Multi-axis code review for Plico (Tauri 2 + Rust + React). Use before every commit or push, after finishing a feature or fix, when reviewing code written by another agent, or when the user asks for a review / "controlla" / "rivedi". Runs the quality gates, then checks correctness, project invariants (non-activating shelf, cross-platform, migrations, i18n), security and performance, and reports findings by severity.
---

# Plico code review

Adapted from addyosmani/agent-skills `code-review-and-quality` and affaan-m/ecc `rust-reviewer` / `react-reviewer` (MIT, see `../THIRD_PARTY.md`), specialised for this repo.

## 1. Gates first (stop and report if any fails)

Run from the repo root (`app/`):

```bash
pnpm exec biome check src
pnpm tsc
pnpm test
cd src-tauri && cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test --lib
```

Then look at the change: `git diff` (uncommitted) or `git diff origin/main...HEAD` (branch).

## 2. Review axes

Approve when the change clearly improves code health and follows the conventions; don't block on taste.

**Correctness** — does it do what the task says, edge cases (empty clipboard, huge text/images, missing source app, deleted files), error paths, races between the watcher thread, the async runtime and the UI.

**Project invariants (blockers if broken)**
- The clipboard window stays **non-activating** on Windows (`focusable: false` + keyboard hook) and an `NSPanel` on macOS. Anything that calls `set_focus()` on the shelf, or makes the paste target lose focus, is a bug.
- Typing in the shelf must never leak keys into the app behind it (hook returns `1` for consumed keys, keyup paired).
- **Cross-platform**: new Windows code under `#[cfg(target_os = "windows")]` has a macOS path or an explicit TODO; frontend platform checks only via `@/utils/is`.
- **Schema**: every schema change is a new file in `src-tauri/migrations/` (never edit a shipped one); all `SELECT`/`INSERT`/`UPDATE`/`bind`/test literals updated; backup import (`backup/merge.rs`) handles old backups without the new column.
- **Settings**: new fields have a `Default` and `#[serde(default)]`, are mirrored in `src/types/settings.ts`, and exposed in `preferenceSchema.ts` when user-facing.
- **i18n**: every new key exists in `it-IT`, `en-US`, `zh-CN` (run the `cs-i18n` check); Rust-side user text goes through `src-tauri/src/i18n/`.
- **Commands/events**: literals centralised (Rust constant + `src/constants/`); `commands/` stays a thin validation layer.

**Conventions (AGENTS.md)** — `FC<Props>` with props destructured in the body; arrow functions with `{}` + explicit `return`; `void 0` not `undefined`; no `.then()` chains; logging via `@/utils/log`; colors only antd token classes; no arbitrary `px` classes; Rust deps by major version; `sqlx::query` / `query_as` without macros; no dynamic SQL strings.

**Rust specifics** — no `unwrap()`/`expect()` on runtime paths (tests ok); errors carry context; no blocking work on the async runtime or inside the keyboard hook (it must return fast or Windows unhooks it); `unsafe` blocks have a reason; mutex poisoning handled.

**React specifics** — hooks rules and dependency arrays; no state duplicated between valtio and `useState`; refs for values read inside Tauri event listeners (stale closures); virtualized lists keep stable keys; no remount of the list on show (it reloads data).

**Security / privacy** — see `cs-security`. Clipboard content is untrusted: HTML only through DOMPurify; no new network calls without an opt-in setting.

**Performance** — no per-keystroke DB round-trips beyond the existing debounced query; no sync image work on the UI thread; watch shelf open latency (~10 ms today).

**Simplicity** — could it be fewer moving parts? Dead code, pass-through wrappers, feature logic leaking into shared modules, files growing past ~1000 lines.

## 3. Verify, don't trust

UI changes need the real app: use `cs-verify` (build + `scripts/qa` checks). "Types pass" is not "it works".

## 4. Report

List findings as `severity · file:line · problem · concrete fix`, severities **Blocker / High / Medium / Nit**, then a one-line verdict (approve / approve with fixes / block). Say explicitly what was not verified.

## 5. CI label (before the PR is opened or marked ready)

GitHub Actions minutes are billed (Windows 2x, macOS 10x). The checks run only with a label;
decide it from the table in AGENTS.md ("CI minutes cost money"), never by default:

- no label: docs, skills, bundle config, i18n text, small fixes whose local gates passed;
- `ci` once before merge: non-trivial code spanning several areas;
- `ci-macos` once before merge: Rust behind `cfg(macos)`, dependencies or the Tauri version,
  while the Mac is not at hand.

Add the label only when the branch is final (`gh pr edit <n> --add-label ci`), never re-run a
job without a reason, and write the choice and its reason in the PR body and the report.
