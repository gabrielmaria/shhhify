CREATE TABLE IF NOT EXISTS app_preferences (
    id                      INTEGER PRIMARY KEY CHECK (id = 1),
    external_artist_images  INTEGER NOT NULL DEFAULT 1,
    updated_at              TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now'))
);

INSERT OR IGNORE INTO app_preferences (id, external_artist_images) VALUES (1, 1);
