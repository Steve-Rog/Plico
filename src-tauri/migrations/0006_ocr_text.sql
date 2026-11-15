-- Text recognized in copied images (OCR), done on the device by a background worker.
-- `ocr_status` NULL = not looked at yet: new copies, rows from before this migration and rows
-- imported from a backup or EcoPaste all wait in the same queue. 'done' = recognized
-- (`ocr_text` NULL when the image has no text), 'skipped' = not recognized on purpose (sensitive,
-- too big, not an image file, text with a secret), 'failed' = the engine failed on this image.
-- The recognized text is also written into `search_text`, which the FTS table already indexes.
ALTER TABLE clipboard_items ADD COLUMN ocr_text TEXT;
ALTER TABLE clipboard_items ADD COLUMN ocr_status TEXT
    CHECK (ocr_status IS NULL OR ocr_status IN ('done', 'skipped', 'failed'));

-- The worker takes the newest waiting image first; only waiting rows are in the index.
CREATE INDEX idx_clipboard_items_ocr_pending ON clipboard_items (created_at DESC)
    WHERE ocr_status IS NULL AND kind IN ('image', 'files');
