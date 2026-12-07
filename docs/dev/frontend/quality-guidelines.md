# Quality Guidelines

## Commands

Use these checks for frontend work:

```bash
pnpm check
```

`pnpm check` runs Biome (`pnpm lint`), TypeScript without emitting
(`pnpm typecheck`, also over the config files and the mock-tauri fixtures), the
i18n key check (`pnpm i18n`) and Vitest (`pnpm test`). Vitest covers pure logic
only, so UI changes also need a manual app run through the affected path.

For full cross-layer changes, also run the Rust checks:

```bash
pnpm check:rust
```

## Biome Rules That Matter

`biome.json` enforces sorted imports/keys/properties, no unused imports or
variables, no `console.*`, no `any`, no `forwardRef`, arrow functions with a
block body and explicit `return`, no `invoke` outside `src/commands/`, no
`getCurrentWindow()`, self-closing JSX, and strict unused template literal
cleanup. Class order is not sorted by Biome. `noDangerouslySetInnerHtml` is disabled for narrow, sanitizer-owned
escape hatches; page components should still avoid direct raw HTML injection.

Use `@/utils/log` instead of console logging. Keep imports organized by Biome
rather than hand-sorting in a different style.

## Required Frontend Patterns

- Call Tauri only through wrappers in `src/commands/index.ts`.
- Use `async`/`await` and `try`/`catch`; avoid `.then()` chains in new code.
- Use `void 0` for intentionally absent optional fields when matching local
  style, as in `Clipboard/components/List/index.tsx`.
- Keep i18n in `src/locales/it-IT/` (default), `src/locales/en-US/` and
  `src/locales/zh-CN/`.
- Use `getCurrentWebviewWindow()` for the current window.
- Use `cn` for conditional classes.
- Sanitize user-provided HTML/SVG with DOMPurify at the rendering boundary.

## UI Verification

For UI changes, manually verify the main path and at least one boundary case:

- Clipboard list: empty state, search, scroll pagination, pinned/favorite item,
  hidden-window update behavior if events changed.
- Preview: text, HTML/RTF, image, files, missing files, sensitive redaction.
- Preferences: setting commit, reset, search, both language files, relevant side
  effects such as shortcut/tray/autostart.
- Window changes: main, preference, and preview windows on the affected platform.

If a change affects macOS NSPanel timing or Windows non-focusable keyboard
navigation, manual desktop validation is required. Type checks cannot cover
those paths.

## Review Checklist

- Does the layer ownership match the Rust-first boundary?
- Are command/event names centralized and mirrored?
- Are new user-visible strings present in all three locales?
- Does the UI render backend-prepared fields instead of recomputing business
  rules?
- Does a hidden or dormant window need deferred work instead of immediate IPC?
- Are Ant Design token colors used instead of hard-coded colors?
- Did the change avoid global `.ant-*` overrides unless no semantic slot exists?

## Release Versioning

- `package.json` `version` is the version source: `src-tauri/tauri.conf.json`
  reads `"../package.json"`.
- A release bumps `package.json`, `src-tauri/Cargo.toml` and the root `plico`
  entry of `src-tauri/Cargo.lock` together, and moves `CHANGELOG.md`
  `[Unreleased]` under the new version.
- `.github/workflows/release.yml` builds and publishes by hand; its `meta` job
  fails a tag that does not match `package.json`. Signing: `docs/dev/code-signing.md`.
