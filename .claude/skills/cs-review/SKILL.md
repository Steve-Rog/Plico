---
name: cs-review
description: Multi-axis code review for Plico (Tauri 2 + Rust + React). Use before every commit or push, after finishing a feature or fix, when reviewing code written by another agent, or when the user asks for a review / "controlla" / "rivedi". Runs the quality gates, then checks correctness, project invariants (non-activating shelf, cross-platform, migrations, i18n), security and performance, and reports findings by severity.
---

# Plico code review

Adapted from addyosmani/agent-skills `code-review-and-quality` and affaan-m/ecc `rust-reviewer` / `react-reviewer` (MIT, see `THIRD_PARTY.md` at the repository root), specialised for this repo.

## 1. Gates and diff

Reuse the gate results from `cs-verify` if the code has not changed since; otherwise run the
gates of `cs-verify` §1 once. Stop and report if any fails. Then read the change: `git diff`
(uncommitted) or `git diff origin/main...HEAD` (branch).

## 2. Who reviews (size the effort to the change)

| Change | Review |
|---|---|
| Docs, config, small single-layer diff (≲150 lines) without capture / storage / network | inline, this skill only |
| Larger change in `src-tauri/` or `src/` | the matching agent: `cs-rust-reviewer` / `cs-react-reviewer` |
| Cross-layer change | both, in parallel |
| Capture, storage, backup, rendering, CSP, updater, file paths, network, new deps | add `cs-security-auditor`, scoped to the files in those areas |
| Follow-up round on the same PR (fixes for an earlier review) | inline, this skill only, on the fix delta |

The agents run on Sonnet (their frontmatter); this skill, on the main model, checks every finding
against the code before reporting it, and drops what does not hold.

Brief each agent with: the diff range, the list of files it owns, the gate results (so it does not
re-run cargo or pnpm), what the change is meant to do, and the quality axis of §3 (long functions,
overloaded names, missing doc comments, `AGENTS.md` style), so one round covers everything.

**Follow-up rounds**: review only what changed since the last reviewed commit
(`git diff <reviewed-sha>..HEAD`) and check that each earlier finding is fixed; note the reviewed
sha in the report so the next round knows where to start. Bring agents back only if the delta
adds a new area (new module, new network or storage path) or exceeds ~300 lines.

`/code-review` and `/simplify` are not part of the default review: they duplicate the agents. Run
them only when the user asks, or once on a whole feature branch before its final merge;
`/code-review` without `--fix`, merged into the report of §4; `/simplify` edits files directly, so
check its diff and keep only what follows `AGENTS.md`. The plugin `engineering:code-review` is not
used: it lacks the project invariants.

## 3. Review axes

Approve when the change clearly improves code health and follows the conventions; don't block on
taste. Conventions are in `AGENTS.md` (already in context): check them, don't restate them.

**Correctness**: does it do what the task says; edge cases (empty clipboard, huge text/images,
missing source app, deleted files); error paths; races between the watcher thread, the async
runtime and the UI.

**Project invariants (blockers if broken)**
- The shelf stays **non-activating** on Windows (`focusable: false` + keyboard hook) and an
  `NSPanel` on macOS. Any `set_focus()` on the shelf, or the paste target losing focus, is a bug.
- Typing in the shelf never leaks keys into the app behind it (hook returns `1` for consumed
  keys, keyup paired).
- **Cross-platform**: Windows code under `#[cfg(target_os = "windows")]` has a macOS path or an
  explicit TODO; frontend platform checks only via `@/utils/is`.
- **Schema**: a new file in `src-tauri/migrations/` (never edit a shipped one); every
  `SELECT`/`INSERT`/`UPDATE`/`bind`/test literal updated; `backup/merge.rs` handles old backups.
- **Settings**: new fields have a `Default` and `#[serde(default)]`, mirrored in
  `src/types/settings.ts`, exposed in `preferenceSchema.ts` when user-facing.
- **i18n**: every key in `it-IT`, `en-US`, `zh-CN`; Rust-side user text via `src-tauri/src/i18n/`.
- **Commands/events**: literals centralised (Rust constant + `src/constants/`); `commands/` thin.

**Rust**: no `unwrap()`/`expect()` on runtime paths; errors carry context; no blocking work on
the async runtime or in the keyboard hook (slow hooks get removed by Windows); `unsafe` has a
reason; mutex poisoning handled.

**React**: hook rules and dependency arrays; no state duplicated between valtio and `useState`;
refs for values read in Tauri listeners; stable Virtuoso keys; no list remount on show.

**Security / privacy** (`cs-security`): clipboard content is untrusted; HTML only through
DOMPurify; no content in logs; no network call without an opt-in setting.

**Performance**: no per-keystroke DB round-trips beyond the debounced query; no sync image work
on the UI thread; shelf open latency.

**Simplicity**: fewer moving parts; dead code, pass-through wrappers, files past ~1000 lines.

UI changes need the real app (`cs-verify`): "types pass" is not "it works".

## 4. Report

Findings as `severity · file:line · problem · concrete fix` (**Blocker / High / Medium / Nit**),
then a one-line verdict (approve / approve with fixes / block) and what was not verified.

## 5. Before the PR (public repository)

Check the diff and the commit identity (`git log -1 --format='%an <%ae>'` must be the GitHub
noreply address); no secret, real clipboard content, real path or log. Check that the status
docs still match the diff (`zio` "Status sources"): a feature row, ROADMAP "Next" item or
CHANGELOG entry this change makes stale is fixed in the same PR. Open the PR as draft while
iterating; `gh pr ready` once final starts CI.
