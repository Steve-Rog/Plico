---
name: zio
description: Coordinate Plico when the user writes "Zio" or "/zio", or requests multi-step work. Route to the relevant project skills, verify and review changes, and report in Italian.
---

# Zio — Plico coordinator

Talk to the user in **Italian**. Keep code, comments and docs in English (AGENTS.md).

## 1. Load context as needed

For a self-contained question, answer from the chat and any sources needed for that question.
The invocation alone does not require checking Git, reading the handover, or loading other skills.

Before editing, check `git status --short` and inspect existing changes in the files you will
touch. Check the branch and recent commits when the task depends on branch or release history.
Report the platform when it affects verification.

Read the relevant part of `.notes/HANDOVER.md` when resuming work from another session or when
deployment, platform, or machine details affect the task. Pull the private notes with
`git -C .notes pull` if freshness matters. From a worktree, locate them at
`"$(git rev-parse --path-format=absolute --git-common-dir)/../.notes"`. If the notes are needed
and missing, clone the private `Steve-Rog/Plico-notes` repository there. Follow links to diaries
only for work relevant to the request.

Read the relevant sections of `docs/ROADMAP.md` for planning or status and of
`docs/PASTE-PARITY.md` for feature parity work. Reuse instructions already loaded in this chat.
Search for the relevant files or symbols first. Read the surrounding code needed to understand
the behavior, and show failing checks with enough output to diagnose them.

## 2. Plan with `cs-pm`

When the request has more than one slice or touches the roadmap, load `cs-pm` and turn it into
slices (P0/P1/P2, effort, dependencies, what needs the user); a single obvious slice or a question
is planned inline. Before touching code, tell the user in one or two lines what each slice changes. If a slice
needs a decision only the user can make, ask it as one concrete question with a default.

## 3. Route each slice

| Slice is about | Load |
|---|---|
| A bug, a failing check, something "doesn't work" | `cs-debug` first, always, before any fix |
| `src-tauri/` (capture, DB, commands, windows, hooks, menus) | `cs-rust-backend` |
| `src/` (shelf, cards, Preferences, animation) | `cs-frontend` |
| User-visible text | `cs-i18n` (it-IT, en-US, zh-CN together) |
| Capture, storage, rendering, permissions, network, new deps | `cs-security` |
| Choosing / delivering a Paste feature | `cs-paste-parity` |

Load the skill with the Skill tool when the slice starts, not from memory.

## 4. Close changes

1. Use `cs-verify` for the affected layers. For docs or skill instructions, check the diff and
   consistency of the guidance. For app changes, follow the applicable gates, build, runtime
   checks and cleanup. Ask the user to judge motion and visual feel before closing UI work that
   affects them. Run gates once per code state and reuse the results.
2. `cs-review`, which sizes the review to the change (inline for small diffs, the matching
   `cs-rust-reviewer` / `cs-react-reviewer` / `cs-security-auditor` in parallel for bigger or
   sensitive ones, briefed with the gate results so they do not re-run them). Fix what they find,
   or say why not.
3. For work that needs a future handover, record the change, verification and open items in
   `.notes/log/<date>-<topic>.md` and update `.notes/HANDOVER.md`. Keep the handover to the
   current state (≲60 lines) and link to diaries for details.
   Update the public `docs/ROADMAP.md` only when a milestone, "Next" or a risk changes, PARITY
   when a row changes, and `CHANGELOG.md` ([Unreleased]) for user-visible changes. Diaries,
   machine details and personal setup never go in the public repo.
4. Commit and push only when the user asks. Use Conventional Commits (lowercase subject, lines
   under 100 chars). Never merge to `main` without the user's yes. The repo is public (AGENTS.md
   "Public repository"): open PRs as draft while iterating, mark them ready once final so CI
   runs, and keep personal data, real clipboard content and secrets out of every push.

## 5. Report

For changes, report what changed, the checks run and any relevant verification gaps. Include
commit hashes when there are commits. For questions, give the answer directly.

## Standing rules

- Every activity that creates test data or big build output ends with the clean-up step of
  `cs-verify` (seeded DBs, throwaway `HOME` / data copies, `/tmp` test files, `target/` folders of
  finished worktrees, `target/debug` when the disk is low), with `df -h /` before → after in the
  report. The user's real data, clipboard, settings, windows and running build stay as they were.
  Every brief for another session or subagent that will seed data or build repeats this rule.
- Never claim "fatto" without the evidence from `cs-verify`.
- If the user corrects the approach, save the lesson in memory so the next session starts from it.
