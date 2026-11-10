---
name: cs-paste-parity
description: Plans and delivers the next Paste-parity feature for ClipboardSuper. Use when the user asks "what's next", "fai i P1/P2", to add a Paste feature (multi-pinboard items, rename/edit, undo delete, app filter, multi-select, paste stack, link preview, OCR, sync), or to update the feature checklist.
---

# Paste parity workflow

Source of truth: `docs/PASTE-PARITY.md` (✅ done · 🟡 partial · ❌ missing; P0/P1/P2).

1. **Pick** the highest-priority open row the user asked for; restate the Paste behavior it must match (look/keys/edge cases) in 3–5 bullets. Ask only if the behavior is genuinely ambiguous.
2. **Check what exists**: EcoPaste often has the backend already (preview window, groups, retention, backup, notes, drag-out). Search `src-tauri/src` and `src/` before writing new code; prefer exposing/restyling over rebuilding.
3. **Slice**: backend (`cs-rust-backend`) → frontend (`cs-frontend`) → i18n (`cs-i18n`), each slice building and passing gates.
4. **Verify** in the running app (`cs-verify`), review (`cs-review`), then update the row in `docs/PASTE-PARITY.md` (status + where it lives).
5. **Commit** one feature per commit, conventional single-line lowercase subject (≤100 chars), `Co-Authored-By` trailer; push to `origin main` only when the user has asked for pushes in this session.

Data model notes for planned P1 items:
- Item in several pinboards → new N:N table `clipboard_item_groups(item_id, group_id, sort_order, created_at, updated_at)` + migration of existing `group_id`; keep `group_id` readable for old backups.
- Undo delete → soft-delete window (OpenPaste used 10 s) before the hard delete; must also hold image files.
- App filter → `app:` search syntax + app chip, backed by `clipboard_apps`.
