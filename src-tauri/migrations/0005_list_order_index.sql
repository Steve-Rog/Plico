-- Large histories (10k-50k items): the shelf list is ordered by pin, then last use. Without an
-- index every page scanned and sorted the whole table (~57 ms per page at 50k items).
CREATE INDEX idx_clipboard_items_pinned_updated
    ON clipboard_items (is_pinned DESC, updated_at DESC, created_at DESC);

-- Re-index the FTS row only when an indexed column changes; bumping the use count, pinning or
-- starring a long text no longer rewrites its whole FTS entry.
DROP TRIGGER clipboard_items_au;

CREATE TRIGGER clipboard_items_au AFTER UPDATE OF search_text, note ON clipboard_items BEGIN
    INSERT INTO clipboard_items_fts(clipboard_items_fts, rowid, search_text, note)
    VALUES ('delete', old.rowid, old.search_text, old.note);
    INSERT INTO clipboard_items_fts(rowid, search_text, note)
    VALUES (new.rowid, new.search_text, new.note);
END;
