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
- The app is offline-first. Any new network call must be opt-in, documented, and must never send clipboard content to the Internet. The only exception is LAN sharing (below). Self-update (`update_notice/`, `tauri-plugin-updater`): daily `GET` of `updater.json`, download only on the user's click, packages only from this repository's release assets, minisign signature bound to the version (`requireSignedVersion`) against `plugins.updater.pubkey`. The private key lives only in the `release` environment and is used only by the `sign` job of `release.yml`, which runs no dependency code; never give it to a job that runs `pnpm install` scripts or `build.rs`.
- **LAN sharing** (approved exception, M5, two steps: manual send, then automatic sharing). Clipboard text may leave the device only under all of these rules:
  - direct connection on the local link: no server, relay, account, Internet lookup or port forwarding;
  - only to a device the user paired on both machines; mutual TLS 1.3 that checks the peer key saved at pairing; discovery records, names and addresses confer no trust;
  - LAN sharing off by default; turning it off stops discovery, listening and transfers; removing a device ends its trust;
  - LAN works on every network, Public ones too, so a stranger on the same network can reach the port: nothing of the user's may be readable or changeable before the paired-key check, and what runs before it stays small and bounded. `lan/admission.rs` limits handshakes per source and keeps places for paired devices; `lan/pairing/inbound.rs` keeps strangers from holding or closing the pairing window. Being admitted is never a form of trust;
  - Windows: nothing listens without Plico's own firewall rule (inbound TCP, this program, `LocalSubnet`). The rule changes only from an explicit user action, through UAC; only Windows' firewall object is elevated (`lan/firewall/windows.rs`), never Plico, and no frontend value reaches it;
  - V1 sends UTF-8 plain text only (no images, files, HTML/RTF, notes, app IDs or pinboards), size-capped on both sides;
  - never cards from excluded apps, nor copies with a password-manager marker (one that is also a recognized secret cannot be told apart and follows the next rule: accepted 2026-12-16). Recognized secrets and credential-bearing URLs only when the user turned on "Allow sensitive content", off by default, on both devices; the receiver saves them as sensitive. Secret detection runs before sending and again on receive;
  - received text is validated and stored by Rust without writing the OS clipboard, fetching link previews or resolving paths; limits apply before parsing;
  - automatic sharing is a per-device opt-in, off by default; it sends only new local OS captures (never received items, backup imports or Plico's own writebacks) and keeps no offline backlog;
  - with automatic sharing on, each new eligible text copy can go to that device; a password-manager marker blocks automatic sharing even when sensitive content is allowed;
  - logs carry peer IDs, kinds, sizes and outcomes, never text; `PRIVACY.md` describes each step when it ships.

**Logs**: never log clipboard content, only ids/kinds/sizes.

**Dependencies**: major-version ranges per AGENTS.md; check new crates/npm packages for maintenance and licence; run `cargo audit` if available. Known and accepted: `bincode` 1 (RUSTSEC-2025-0141, unmaintained) via syntect, which only decodes the grammar dump compiled into the app; drop it when syntect moves off it.

**Windows specifics**: running as administrator is opt-in only (needed to paste into elevated apps); the keyboard hook must only consume keys while the shelf is visible.

Report findings as `severity · location · risk · fix`.
