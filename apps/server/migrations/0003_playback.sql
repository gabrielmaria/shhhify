CREATE TABLE IF NOT EXISTS playback_state (
    id          INTEGER PRIMARY KEY CHECK (id = 1),
    queue_json  TEXT NOT NULL,
    current     INTEGER NOT NULL DEFAULT 0,
    position    REAL NOT NULL DEFAULT 0,
    volume      REAL NOT NULL DEFAULT 0.85,
    shuffle     INTEGER NOT NULL DEFAULT 0,
    repeat_mode TEXT NOT NULL DEFAULT 'off',
    updated_at  TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now'))
);

CREATE TABLE IF NOT EXISTS playback_events (
    id         INTEGER PRIMARY KEY AUTOINCREMENT,
    track_id   TEXT NOT NULL,
    event      TEXT NOT NULL,
    position   REAL NOT NULL DEFAULT 0,
    duration   REAL NOT NULL DEFAULT 0,
    title      TEXT NOT NULL,
    artist     TEXT NOT NULL DEFAULT '',
    album      TEXT NOT NULL DEFAULT '',
    album_id   TEXT NOT NULL DEFAULT '',
    cover_art  TEXT NOT NULL DEFAULT '',
    created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now'))
);

CREATE INDEX IF NOT EXISTS idx_playback_events_created ON playback_events(created_at);
CREATE INDEX IF NOT EXISTS idx_playback_events_track ON playback_events(track_id);
