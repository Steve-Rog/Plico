CREATE TABLE automatic_pinboard_rules (
    id TEXT PRIMARY KEY NOT NULL,
    platform TEXT NOT NULL CHECK (platform IN ('macos', 'windows')),
    app_key TEXT NOT NULL CHECK (length(app_key) > 0),
    item_type TEXT NOT NULL CHECK (item_type IN ('any', 'text', 'link', 'image', 'files', 'color')),
    group_id TEXT NOT NULL REFERENCES clipboard_groups(id) ON DELETE CASCADE,
    enabled INTEGER NOT NULL CHECK (enabled IN (0, 1)),
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL
);

CREATE UNIQUE INDEX idx_automatic_pinboard_rules_unique
    ON automatic_pinboard_rules (platform,
        CASE WHEN platform = 'windows' THEN lower(app_key) ELSE app_key END, item_type, group_id);
CREATE INDEX idx_automatic_pinboard_rules_enabled_source
    ON automatic_pinboard_rules (platform,
        CASE WHEN platform = 'windows' THEN lower(app_key) ELSE app_key END) WHERE enabled = 1;
CREATE INDEX idx_automatic_pinboard_rules_group ON automatic_pinboard_rules (group_id);
