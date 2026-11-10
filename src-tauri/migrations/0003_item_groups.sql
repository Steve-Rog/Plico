-- Paste-style pinboards: an item can belong to several pinboards (N:N).
-- `clipboard_items.group_id` stays as a legacy column (read by old backups / imports only).
CREATE TABLE clipboard_item_groups (
    item_id     TEXT NOT NULL REFERENCES clipboard_items(id)  ON DELETE CASCADE,
    group_id    TEXT NOT NULL REFERENCES clipboard_groups(id) ON DELETE CASCADE,
    created_at  TEXT NOT NULL,
    updated_at  TEXT NOT NULL,
    PRIMARY KEY (item_id, group_id)
);

CREATE INDEX idx_clipboard_item_groups_group_id ON clipboard_item_groups (group_id);

INSERT INTO clipboard_item_groups (item_id, group_id, created_at, updated_at)
SELECT id, group_id, updated_at, updated_at FROM clipboard_items WHERE group_id IS NOT NULL;
