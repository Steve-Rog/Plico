# Review cleanups: orphan images, legacy group_id, updater leftovers

Open items from the P1 review (ROADMAP "Open review items"). No visible change for the user.

## Requirements
1. **Orphan image files after a crash.** Deleting an image keeps its file for the 10 s undo window and
   removes it on exit; a crash or kill in that window leaves the file on disk forever. At startup,
   remove files under `resources/clipboard-images/{origin,thumbnails}` that no image item references.
   Files changed in the last 10 minutes are kept (a capture may have written the file just before its
   database row). Runs in the background, logs how many files and bytes were freed.
2. **Legacy `clipboard_items.group_id`.** Pinboard membership lives in `clipboard_item_groups`; the old
   column is still written by older code paths and read by backups made by older builds. Keep it in
   step: after adding or removing a membership it holds the item's oldest remaining pinboard, or NULL.
3. **Dead updater endpoints** (also the three built-in defaults in `update.rs`; endpoints now only come from `PLICO_UPDATE_*` env vars).
   **Dead updater endpoint.** `tauri.conf.json` still points the updater at `releases.ecopaste.cn`
   (upstream's expired domain). Updates are off in code (`UPDATES_ENABLED = false`) and signed, so it
   is not exploitable today, but nothing should point there. Empty the endpoint list; keep the plugin
   and the `/update` page for the future own update channel (decision still open with the user).

## Acceptance Criteria
- [x] Rust tests: orphan sweep removes unreferenced old files, keeps referenced and recent ones;
      group_id follows toggles (add, remove, remove last → NULL).
- [x] Release build still builds and starts with an empty updater endpoint list.
- [x] Gates green.
