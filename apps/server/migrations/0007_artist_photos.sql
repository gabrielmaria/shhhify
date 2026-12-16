ALTER TABLE app_preferences ADD COLUMN artist_photo_revision INTEGER NOT NULL DEFAULT 0;

CREATE TABLE IF NOT EXISTS artist_photo_overrides (
    artist_id   TEXT PRIMARY KEY,
    image_url   TEXT NOT NULL,
    source      TEXT NOT NULL,
    updated_at  TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now'))
);
