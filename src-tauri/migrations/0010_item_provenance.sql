-- History attribution survives peer rename and removal, independently of local LAN trust.
ALTER TABLE clipboard_items ADD COLUMN source_device_id TEXT;
ALTER TABLE clipboard_items ADD COLUMN source_device_name TEXT;
