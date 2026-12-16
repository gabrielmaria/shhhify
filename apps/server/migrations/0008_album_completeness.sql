ALTER TABLE download_jobs ADD COLUMN collection_id TEXT;
ALTER TABLE download_jobs ADD COLUMN replaces_album_id TEXT;

CREATE TABLE IF NOT EXISTS album_completeness (
    album_id     TEXT PRIMARY KEY,
    artist       TEXT NOT NULL DEFAULT '',
    album        TEXT NOT NULL DEFAULT '',
    result_json  TEXT NOT NULL,
    checked_at   TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now'))
);

CREATE INDEX IF NOT EXISTS idx_album_completeness_identity
    ON album_completeness(artist COLLATE NOCASE, album COLLATE NOCASE);
