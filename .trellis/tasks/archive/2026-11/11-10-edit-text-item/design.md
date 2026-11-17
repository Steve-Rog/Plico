# Design — edit text item

## Rust
- `clipboard::ingest::draft_plain_text` (already builds kind/sub_kind/content/search_text/summary/size
  for captured plain text) becomes `pub(crate)` and is reused, so edited and captured text agree.
- `db::items::update_item_text(pool, id, &Draft-like fields)`: single `UPDATE clipboard_items SET
  content, content_hash, search_text, summary, size, sub_kind WHERE id = ? AND kind = 'text'`;
  `updated_at` untouched (project rule: only re-use refreshes it). FTS follows through the existing
  `clipboard_items_au` trigger. Error if no row (missing or not text).
- Command `update_clipboard_item_text(id, text)` in `commands/clipboard.rs`: validates non-empty,
  calls the above, returns the refreshed `ClipboardItem` view (same shape as other item commands) and
  emits `clipboard://updated` so other views reload.
- `ClipboardAction::EditText` offered for `kind = text` (menu ordering next to EditNote); macOS native
  menu and Windows webview menu labels via i18n.
- Windows keyboard hook: allow Ctrl+E in `ctrl_shortcut_key` so it reaches the shelf.
- Duplicate content after edit is allowed (capture dedup keeps working on hash lookup).

## Frontend
- `TextEditModal` modelled on `NoteModal` (textarea, focus handling via the editable-focus hook), shows
  an antd `Alert` when `subKind` is `html` / `rtf`.
- `List.tsx`: menu action `editText`, ⌘E/Ctrl+E on the selected card; when the preview is open,
  close it first, then open the editor. Card patched with the returned item.
- Preview footer hint "⌘E Modifica" for text items.
- Command name constant in Rust + `src/constants/commands.ts`.
