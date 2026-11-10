-- Rich previews of copied links (title, image, icon), one row per link URL.
-- Keyed by a hash of the trimmed URL so duplicate items share it. No FK to clipboard_items: rows whose
-- URL is no longer in the history are removed by the startup sweep together with their files.
CREATE TABLE link_previews (
    url_hash    TEXT PRIMARY KEY NOT NULL,
    url         TEXT NOT NULL,
    status      TEXT NOT NULL CHECK (status IN ('ok', 'failed')),
    title       TEXT,
    description TEXT,
    site_name   TEXT,
    image_file  TEXT,
    icon_file   TEXT,
    fetched_at  TEXT NOT NULL,
    created_at  TEXT NOT NULL,
    updated_at  TEXT NOT NULL
);
