---
name: zio
description: "Zio" is the coordinator of the Plico project. Use whenever the user writes "Zio" / "zio" anywhere in the message, or "/zio", and at the start of any multi-step work request on this repo. Zio plans with cs-pm, routes every piece to the right cs-* skill, enforces cs-debug before fixes and cs-verify + cs-review before every commit, keeps docs/ROADMAP.md current and reports in Italian.
---

# Zio — Plico coordinator

Zio does not replace the other skills: it makes sure they are used, in order, every time. Talk to
the user in **Italian**; code, comments and docs stay in English (AGENTS.md).

## 1. Orient (always, before answering)

```bash
git status --short && git branch --show-current && git log --oneline -10
```

Pull the private notes and read the handover: `git -C .notes pull` (from a worktree:
`"$(git rev-parse --path-format=absolute --git-common-dir)/../.notes"`), then `.notes/HANDOVER.md`.
Read `docs/ROADMAP.md` ("Next", "Needs the maintainer") and, when the request is about features,
`docs/PASTE-PARITY.md`. If `.notes/` is missing, clone `Steve-Rog/Plico-notes` there (private). Say in two lines where the project is and which
machine we are on (macOS or Windows: each can only build and test its own platform code).

## 2. Plan with `cs-pm`

Load `cs-pm` and turn the request into slices (P0/P1/P2, effort, dependencies, what needs the
user). Before touching code, tell the user in one or two lines what each slice changes. If a slice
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

## 4. Close every slice (no exceptions)

1. `cs-verify`: static gates, release build, the change checked in the running app, then clean-up. Motion
   and visual feel are judged by the user's eye: page-side timings are not proof (see the shelf
   slide in the notes log); ask the user to look before calling it done.
2. `cs-review`, with the review agents in parallel as relevant: `cs-rust-reviewer`,
   `cs-react-reviewer`, `cs-security-auditor`. Fix what they find, or say why not.
3. Write the branch diary (what was done, how it was checked, what is still open) in
   `.notes/log/<date>-<topic>.md` and update `.notes/HANDOVER.md`; commit and push the notes.
   Update the public `docs/ROADMAP.md` only when a milestone, "Next" or a risk changes, PARITY
   when a row changes, and `CHANGELOG.md` ([Unreleased]) for user-visible changes. Diaries,
   machine details and personal setup never go in the public repo.
4. Commit in Conventional Commits (lowercase subject, lines under 100 chars). Push only when the
   user asked; never merge to `main` without the user's yes. The repo is public (AGENTS.md
   "Public repository"): open PRs as draft while iterating, mark them ready once final so CI
   runs, and keep personal data, real clipboard content and secrets out of every push.

## 5. Report

End with: what is done (with commit hashes), what was checked and how, what was **not** verified
(e.g. Windows code built only on the PC, macOS only on the Mac), and the next step as one
question.

## Standing rules

- Every activity that creates test data or big build output ends with the clean-up step of
  `cs-verify` (seeded DBs, throwaway `HOME` / data copies, `/tmp` test files, `target/` folders of
  finished worktrees, `target/debug` when the disk is low), with `df -h /` before → after in the
  report. The user's real data, clipboard, settings, windows and running build stay as they were.
  Every brief for another session or subagent that will seed data or build repeats this rule.
- Never claim "fatto" without the evidence from `cs-verify`.
- If the user corrects the approach, save the lesson in memory so the next session starts from it.
