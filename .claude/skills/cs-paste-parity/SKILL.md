---
name: cs-paste-parity
description: Plans and delivers the next Paste-parity feature for Plico. Use when the user asks "what's next", "fai i P1/P2", to add a Paste feature (multi-pinboard items, rename/edit, undo delete, app filter, multi-select, paste stack, link preview, OCR, sync), or to update the feature checklist.
---

# Paste parity workflow

Source of truth: `docs/PASTE-PARITY.md` (✅ done · 🟡 partial · ❌ missing; P0/P1/P2).

1. **Pick** the row the user asked for. For a generic "what's next", the feature in progress
   (ROADMAP "Next" item 1, `.notes/HANDOVER.md` "Now") comes first; otherwise the
   highest-priority open row. Then restate the Paste behavior it must match (look/keys/edge cases) in 3–5 bullets. Ask only if the behavior is genuinely ambiguous.
2. **Check what exists**: EcoPaste often has the backend already (preview window, groups, retention, backup, notes, drag-out). Search `src-tauri/src` and `src/` before writing new code; prefer exposing/restyling over rebuilding.
3. **Slice**: backend (`cs-rust-backend`) → frontend (`cs-frontend`) → i18n (`cs-i18n`), each slice building and passing gates.
4. **Verify** in the running app (`cs-verify`), review (`cs-review`), then update the row in `docs/PASTE-PARITY.md` (status + where it lives) and its "Last updated" line.
5. **Commit** one feature per commit (Conventional Commits, lowercase subject ≤100 chars) on a
   branch; push and open a draft PR only when the user asked (`zio` §4).

Data model notes for planned P1 items:
- Item in several pinboards → new N:N table `clipboard_item_groups(item_id, group_id, sort_order, created_at, updated_at)` + migration of existing `group_id`; keep `group_id` readable for old backups.
- Undo delete → soft-delete window (OpenPaste used 10 s) before the hard delete; must also hold image files.
- App filter → `app:` search syntax + app chip, backed by `clipboard_apps`.
