CREATE TABLE IF NOT EXISTS download_jobs (
    id             TEXT PRIMARY KEY,
    artist         TEXT NOT NULL,
    album          TEXT NOT NULL,
    year           INTEGER,
    cover_url      TEXT NOT NULL DEFAULT '',
    tracks_json    TEXT NOT NULL,
    status         TEXT NOT NULL DEFAULT 'queued',
    progress       REAL NOT NULL DEFAULT 0,
    step           TEXT NOT NULL DEFAULT 'Queued',
    error          TEXT,
    published_path TEXT,
    created_at     TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now')),
    updated_at     TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now'))
);

CREATE INDEX IF NOT EXISTS idx_download_jobs_created ON download_jobs(created_at DESC);
