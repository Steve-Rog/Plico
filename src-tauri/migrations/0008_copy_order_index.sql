CREATE INDEX idx_clipboard_items_copy_order
    ON clipboard_items (created_at DESC, id DESC);
