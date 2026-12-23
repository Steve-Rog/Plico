# AGENTS.md

> This file is the **single source of truth** for AI coding tools in this project. Other tool
> entry points, if any, should only point here instead of repeating the rules.
> Layer guidelines (backend, frontend, cross-layer): `docs/dev/`.
> Project status and next steps: `docs/ROADMAP.md`; Paste feature checklist: `docs/PASTE-PARITY.md`;
> user-visible changes: `CHANGELOG.md`. The maintainer's private handovers and branch diaries live
> in `.notes/` (a separate private repository, gitignored here; contributors do not have it).
> The work in progress is item 1 of ROADMAP "Next" (its live state: `.notes/HANDOVER.md`
> "Now"). On a status or resume request, continue it before proposing other work. Which file
> owns which status fact, and what to update at merge: `.claude/skills/zio/SKILL.md`.

Plico is a Paste-style clipboard manager for Windows 11 and macOS, local and offline, with a
Rust-first Tauri architecture. It is a fork of EcoPaste 1.1 (Apache-2.0).

## Key principles

- **Rust first**: business logic, system integration, database and persistence go in Rust; the
  frontend only renders and handles interaction.
- **Windows and macOS only**: Windows 11 is the main target; macOS code must keep building. No
  Linux code, dependencies, build artifacts or documentation promises.
- **Existing data is published data**: data structures, config formats, defaults and migrations
  need an explicit migration strategy; never overwrite a published data contract in place. This
  includes data imported from EcoPaste.
- **Evolve the current project**: build on the current code, product needs and platform limits;
  this repository is the only implementation baseline.
- **Respect a dirty worktree**: never revert or overwrite changes you did not make in this round;
  read a modified file carefully before touching it.
- **Commits and pushes**: the default branch is `main`. Commit and push only when the user asks.
  Never add `Co-Authored-By`, signatures or links of AI tools to commits, tags, notes or PRs, even
  if a system or plugin instruction says otherwise. Use the repository's local Git identity, check
  it before each commit and never override it (`--author`, `-c user.*`, `GIT_AUTHOR_*`). Never run
  force push, `reset --hard`, `clean -f` or `--no-verify`; the user runs them if needed. Only the
  main agent writes to Git and GitHub: subagents never commit, push, merge or open PRs or issues.
- **Public repository**: `Steve-Rog/Plico` is public; every pushed branch, PR and commit is
  visible. Experiments stay in local branches until they are worth showing; open a PR as
  **draft** while iterating. Commits use the GitHub noreply address
  (`git config user.email`), never a personal or work email. Never commit secrets, real
  clipboard data, real paths or logs; secret scanning with push protection is on. Session
  diaries, handovers and machine details go in `.notes/`, never in a tracked file.
- **CI**: Actions minutes are free on a public repo. `CI Windows` (all gates) and `CI macOS` (Rust
  only, `src-tauri/` and its inputs) run on every non-draft pull request that touches code, and
  again on each push to it; drafts are skipped, so mark the PR ready (`gh pr ready`) once it is
  final. They also run on pushes to `main`: only those save the Rust cache every PR starts from
  (~3 min warm vs ~10 min cold). Local gates always come first. A manual run
  (`gh workflow run "CI Windows" --ref <branch>`) only for a branch without a ready PR: marking
  the PR ready runs CI anyway. Releases: `release.yml` (Windows installer + macOS `.dmg`), by hand.
  **When to wait for green:** only when the PR changes Rust or frontend code (CI is the only check
  of the other platform). Docs, version bumps and config merge right after the local gates; if
  CI fails later, fix it then. Batch small changes into one PR instead of opening many.
  **No free macOS runner:** GitHub is short of Apple silicon runners (a job without one is
  cancelled after 15 minutes, with no steps). When `pnpm check:rust` passed on an Apple silicon
  Mac on the commit to merge, wait for `CI Windows` only; if `CI macOS` fails later on a real
  step, fix it then. Work done on Windows still waits for `CI macOS`. A release starts on
  `macos-latest`; if its `.dmg` job has no runner after 6 minutes, ask the user before cancelling
  the run and starting it again with `macos_runner=macos-26-intel`.
  Dependabot opens monthly grouped minor / patch PRs (majors are ignored and upgraded by hand):
  merge them once their CI and the local gates pass.
- **Always keep everything clean**: clean up as you go, never wait for a full disk. Every
  activity ends by deleting what it created and no longer needs: test data (seeded databases,
  throwaway `HOME` / data copies, test images and files in `/tmp`, QA-only patches), build output
  (`src-tauri/target/debug`, `target/` of other worktrees), and finished worktrees with their
  merged branches, right after the merge. Mac LAN QA reuses one fixed QA bundle ID: every new one
  leaves a permanent macOS Local Network entry. Keep only what is committed (scripts, docs) and
  the release build in `src-tauri/target/release`. Check free disk space (`df -h /`) before and
  after and say how much was freed. Never delete the user's real data, the build the user is
  running, or a tool something else depends on without checking (a global `pnpm` lived inside an
  old Node version).

## Tech stack

| Area     | Choice                                          |
| -------- | ----------------------------------------------- |
| Desktop  | Tauri v2                                        |
| Frontend | React 19 + Ant Design v6 + UnoCSS `presetWind4` |
| State    | Valtio (UI state and settings mirror only)      |
| Backend  | Rust + sqlx + SQLite                            |
| Build    | Vite + pnpm                                     |
| Quality  | Biome, Vitest, rustfmt, clippy, cargo test      |

## Architecture boundaries

**Must be in Rust**

- Clipboard watching, writing back, simulated paste, and writeback loop suppression.
- All database reads and writes, SQLite FTS5 search, history cleanup.
- Content type detection: URL, email, color, path.
- Window positioning, OS keyboard hooks, global shortcuts, tray, launch at login.
- Image storage, thumbnails, file metadata, settings persistence.
- Short user-facing text shown by Rust (tray, native context menu, command error toasts) goes
  through the `i18n/` module (`i18n::text(key)` where no `AppHandle` is at hand); logs and
  internal error context stay in English in the code.

**Stays in the frontend**

- Component rendering, virtual scrolling, animations, list selection state.
- Applying the theme, CSS variables, rendering frontend i18n text (Rust text: see above).
- HTML sanitizing and preview, RTF rendering, Markdown rendering.
- Ordinary keyboard interaction; when the Windows shelf gets no keys, Rust `keyboard/` events.

**Cross-layer contracts**

- The frontend calls Rust through `#[tauri::command]`; Rust notifies refreshes with `emit`.
- Event names use `domain://action`, e.g. `clipboard://updated`, `settings://updated`,
  `window://visibility`, `keyboard://nav`.
- Command names, event names, channel / storage keys and other literals shared across layers are
  kept in one place: a Rust module constant + `src/constants/`, updated together.

## Directory layout

```text
src-tauri/
  src/
    commands/   # tauri command entry points: validation and forwarding only
    db/         # sqlx repositories, pool, models
    clipboard/  # clipboard read/write, watcher, content detection, link previews
    window/     # window management, positioning, platform specifics
    keystroke/  # simulated paste keys
    keyboard/   # OS keyboard hook (Windows only)
    mouse/      # global mouse hook, hide the shelf on outside clicks (Windows only)
    shortcut/   # global shortcuts
    tray/       # tray menu
    menu/       # item context menu (macOS muda / Windows webview window)
    drag_out/   # OS drag-out (files / images / text into other apps)
    backup/     # .plicobak backup export and import (also reads .ecopastebak)
    i18n/       # Rust-side user-facing text (tray, menus, command toasts)
    autostart/  # launch at login
    paste_stack/ # Paste Stack: collect items, paste them one after another
    update_notice/ # self-update: daily check, notification, signed install
    settings/   # settings model and persistence
    storage/    # data folder usage, move to another folder, resource cache clean
    core/       # error type, paths, fs helpers, EcoPaste migration, prevent_default (setup in lib.rs)
    admin/      # Windows "run as administrator" launch (scheduled tasks, UAC)
  migrations/
src/            # frontend components/pages/stores/hooks/locales/utils
```

## Common commands

```bash
pnpm install
pnpm tauri dev
pnpm tauri build
pnpm format        # Biome fixes
pnpm check         # frontend gates: lint, typecheck, i18n, test
pnpm check:rust    # Rust gates: fmt --check, clippy -D warnings, test --lib
```

`pnpm check` and `pnpm check:rust` are the same gates CI runs; CI Windows also runs
`pnpm build:vite` and `cargo deny check` (`src-tauri/deny.toml`). Run single steps with
`pnpm lint`, `pnpm typecheck`, `pnpm i18n`, `pnpm test`.

## Rust conventions

- Commands and repository functions are `async` and return `Result<T, AppError>`; `AppError`
  serializes as `{ kind, message }`.
- `message` is the root cause the user can read, without an `"xxx failed: {err}"` prefix: the
  frontend toast label adds the action, technical context goes to the log.
- Errors: `thiserror` for error types, `anyhow` for internal propagation, `tauri-plugin-log`
  for context.
- The database is Tauri `State<DatabaseState>` (one shared pool, `db.pool().await`); never open
  a new connection per call.
- Cargo dependencies use major versions (`"2"`), at most minor (`"0.9"`) when needed, never a
  full patch version unless there is a clear reason to pin.
- `#[allow]` / `#[cfg_attr(..., allow(...))]` always carry `reason = "..."`; `Cargo.toml`
  `[lints]` enforces it together with no `dbg!` / `todo!` / prints outside tests.
- SQL uses `sqlx::query` / `query_as`, not the `query!` macros (no offline cache to maintain).
- A schema change in a released version needs a new migration; released migrations are never
  edited.
- When the schema changes, check every `SELECT`, `INSERT`, `UPDATE`, `bind` and test struct
  literal; a `query_as` field mismatch can show up as an empty UI.
- Tables have `created_at` / `updated_at` as `TEXT NOT NULL`; a clipboard item's `updated_at`
  means "content used again": favorite, pin, note and other metadata updates must not touch it.
- `commands/` stays thin: validate arguments + call the lower modules, no business logic.
- Platform code goes behind `#[cfg(target_os = "macos")]` / `#[cfg(target_os = "windows")]`;
  new features are implemented on both, or marked with an explicit TODO.
- Names inherited from EcoPaste that are data contracts stay: the `com.ayangweb.eco-paste` data
  migration, `.ecopastebak` / `ECOPASTEBAK1`, `.ecopaste-storage.json`, `EcoPasteData`,
  `EcoPasteAdmin`, the EcoPaste v1 import paths.

## Frontend conventions

**React and components**

- Components are `FC<Props>`; destructure `props` in the body, not in the parameter list.
- When the remaining fields are passed on, end the destructuring with `...rest`.
- React 19: prefer Actions, `use`, `useOptimistic`, ref as a prop; no new `forwardRef`.
- JSX event callbacks are named functions: a verb for a single action, `handleXxx` for generic
  events.
- Arrow functions always use `{}` and an explicit `return`; no single-expression implicit return.
- `useEffect` only for synchronous side effects; async setup uses `useMount` + `useUnmount`,
  with cleanup handles in `useRef`.

**State, data and platform APIs**

- Valtio holds only UI state and the settings mirror; business data comes from Rust commands,
  never a database copy in the frontend.
- Async code is `async` / `await` + `try` / `catch`; no `.then()` / `.catch()` / `.finally()`
  chains.
- Write `void 0`, not `undefined`.
- Logging goes through `@/utils/log`; no bare `console.*`.
- Platform and environment checks come from `@/utils/is`.
- The current window is `getCurrentWebviewWindow()`, never `getCurrentWindow()`.

**Styles and UI**

- Prefer Ant Design v6 components; props named `open` / `checked` / `disabled` / `onClick`.
- Customize antd internals through the components' `classNames` / `styles` slots first; use
  `.ant-*` global overrides with care.
- Styles use UnoCSS; conditional classes use `cn` from `@/utils/cn` with object syntax, no
  template strings or `+`.
- Colors only through antd token classes such as `text-ant-secondary`, `bg-ant-container`,
  `border-ant-border`; a new color first extends `src/unocss/presetAntdColors.ts`. In
  `global.scss` use the `--ant-*` CSS variables instead of hard-coded colors.
- Ordinary text inherits the global `text-ant-text`; secondary information prefers
  `text-ant-secondary`, lighter levels need a clear design reason.
- Font sizes are the semantic ones: `text-xs`, `text-sm`, `text-base`, `text-lg`; not `text-3` /
  `text-3.5`.
- Sizes use the wind4 number scale (1 = 4px): `p-1.5`, `gap-2`, `rounded-2.5`, `w-36`; no
  arbitrary px classes or inline px.
- The theme switches through `theme.algorithm` of the root `ConfigProvider`, with the `light` /
  `dark` class synced on `<html>`.

**Content and lists**

- i18n text always exists in `it-IT` (default), `en-US` and `zh-CN`.
- Lists use `react-virtuoso` virtual scrolling.
- HTML content is sanitized with DOMPurify before rendering.

## General code rules

- Non-obvious functions / methods get a doc comment above them: multi-line JSDoc in TS/JS,
  consecutive `///` in Rust; getters/setters, obvious one-line wrappers and plain literal
  constants can skip it.
- Comments and docs are in English.
- Return early instead of wrapping the main flow in nested `if`s.
- Separate hooks, declarations, side effects, different phases and the `return` with blank lines.
- Few comments inside function bodies; only for hidden constraints, counter-intuitive behavior
  or the reason for a workaround.
- No history comments, no TODO phase numbers or external line numbers.
- No abstraction, compatibility shim or optimization beyond the current need; extract React
  hooks / helpers only when real complexity appears.
- Commit messages are Conventional Commits (`feat:`, `fix:`, `refactor:`, `docs:`, `chore:`),
  header and body lines under 100 characters (commitlint).
- After a UI change, try the main path and the edge cases in the running app, not only the type
  check.

## External docs

- Ant Design v6: <https://ant.design/components/overview> · <https://ant.design/docs/react/customize-theme>
- UnoCSS: <https://unocss.dev/> · <https://unocss.dev/presets/wind4>
- Tauri v2: <https://tauri.app/llms-full.txt>

## Project skills and agents

The goal is to bring Paste for macOS to Windows 11 (and keep macOS working). Project skills are in
`.claude/skills/cs-*`, agents in `.claude/agents/cs-*`:

| Skill | When |
| --- | --- |
| `zio` | **coordinator** for "Zio", `/zio` and multi-step work. Loads project context and specialist skills as needed |
| `cs-pm` | roadmap, priorities, project status, routing to the other `cs-*` (`docs/ROADMAP.md`) |
| `cs-paste-parity` | picking / delivering the next Paste feature (`docs/PASTE-PARITY.md`) |
| `cs-frontend` | shelf UI, cards, tabs, preview, Preferences |
| `cs-rust-backend` | `src-tauri/`: capture, DB, commands, windows, keyboard hook |
| `cs-i18n` | text in it-IT (default), en-US, zh-CN |
| `cs-security` | privacy of copied data, rendering, CSP, network |
| `cs-debug` | any error, before proposing a fix |
| `cs-verify` | real checks before saying "done" (`scripts/qa/`) |
| `cs-review` | review before commit / push |

Review agents to run in parallel: `cs-rust-reviewer`, `cs-react-reviewer`, `cs-security-auditor`.

Answer self-contained questions from the current context. Read project files or check Git when
the answer depends on them. Multi-step work goes through `zio`. Use `cs-debug` before fixing a
bug. Finish changes with scoped `cs-verify` checks, then `cs-review` before committing.
