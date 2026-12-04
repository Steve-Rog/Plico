---
name: cs-security
description: Security and privacy hardening for Plico, a local clipboard manager that stores everything the user copies. Use when touching capture, storage, backup, HTML/RTF rendering, the asset protocol, CSP, updater, file paths, external links, new dependencies, or anything that could leak clipboard data; also for a security audit before a release.
---

# Security and privacy

Adapted from addyosmani/agent-skills `security-and-hardening` and affaan-m/ecc `security-reviewer` (MIT, see `THIRD_PARTY.md` at the repository root).

The database is a log of passwords, tokens, private messages and documents the user copied. Treat every byte of clipboard content as **untrusted** and **sensitive**.

## Checklist

**Capture**
- Honour `sensitive.ignoreConcealed` (Windows `ExcludeClipboardContentFromMonitorProcessing`, `Clipboard Viewer Ignore`, `CanIncludeInClipboardHistory = 0`; macOS `org.nspasteboard.ConcealedType` / `TransientType`). Check before reading the payload.
- Excluded apps and pause are respected before any read.
- Secret detection (`clipboard/secrets.rs`) stays on the capture path; redaction applies everywhere content is shown (list, preview, tooltips, logs).

**Rendering**
- HTML only after DOMPurify; no `dangerouslySetInnerHTML` with raw content; links validated (`http`/`https`/`mailto` only) before opening.
- Keep the strict `csp` in `tauri.conf.json` (no remote origins, no `unsafe-eval`) and the empty
  static `assetProtocol` scope: the only grant is the resources dir at runtime
  (`core/paths.rs` `allow_asset_scope`). Widening either needs a security reason.

**Storage / backup**
- Parameterised SQL only. Backups: encrypted by default (argon2 + chacha20poly1305); never log passwords or content.
- File operations on user paths: canonicalise, check existence, no shell commands built from content.

**Network**
- The app is offline-first. Any new network call (link previews, sync) must be opt-in, documented, and must never send clipboard content. Self-update (`update_notice/`, `tauri-plugin-updater`): daily `GET` of `updater.json`, download only on the user's click, packages only from this repository's release assets, minisign signature bound to the version (`requireSignedVersion`) against `plugins.updater.pubkey`. The private key lives only in the `release` environment and is used only by the `sign` job of `release.yml`, which runs no dependency code; never give it to a job that runs `pnpm install` scripts or `build.rs`.

**Logs**: never log clipboard content, only ids/kinds/sizes.

**Dependencies**: major-version ranges per AGENTS.md; check new crates/npm packages for maintenance and licence; run `cargo audit` if available. Known and accepted: `bincode` 1 (RUSTSEC-2025-0141, unmaintained) via syntect, which only decodes the grammar dump compiled into the app; drop it when syntect moves off it.

**Windows specifics**: running as administrator is opt-in only (needed to paste into elevated apps); the keyboard hook must only consume keys while the shelf is visible.

Report findings as `severity · location · risk · fix`.
