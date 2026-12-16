use std::time::Duration;

use axum::http::StatusCode;
use serde::{Deserialize, Serialize};

use crate::{error::ApiError, navidrome::models::Track, service::library, state::AppState};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PlayerState {
    #[serde(default)]
    pub queue: Vec<Track>,
    #[serde(default)]
    pub index: usize,
    #[serde(default)]
    pub position: f64,
    #[serde(default = "default_volume")]
    pub volume: f64,
    #[serde(default)]
    pub shuffle: bool,
    #[serde(default = "default_repeat")]
    pub repeat: String,
}

fn default_volume() -> f64 {
    0.85
}

fn default_repeat() -> String {
    "off".into()
}

impl Default for PlayerState {
    fn default() -> Self {
        Self {
            queue: Vec::new(),
            index: 0,
            position: 0.0,
            volume: default_volume(),
            shuffle: false,
            repeat: default_repeat(),
        }
    }
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PlaybackEventInput {
    pub event: String,
    pub track: Track,
    #[serde(default)]
    pub position: f64,
}

#[derive(Debug, Clone)]
pub struct StreamResult {
    pub status: StatusCode,
    pub content_type: String,
    pub content_range: Option<String>,
    pub accept_ranges: Option<String>,
    pub bytes: Vec<u8>,
}

pub async fn load_state(state: &AppState) -> Result<PlayerState, ApiError> {
    let row: Option<(String, i64, f64, f64, i64, String)> = sqlx::query_as(
        "SELECT queue_json, current, position, volume, shuffle, repeat_mode
         FROM playback_state WHERE id = 1",
    )
    .fetch_optional(&state.pool)
    .await?;
    let Some((queue_json, current, position, volume, shuffle, repeat_mode)) = row else {
        return Ok(PlayerState::default());
    };
    let mut queue: Vec<Track> = serde_json::from_str(&queue_json).unwrap_or_default();
    if !queue.is_empty() {
        // Refresh persisted artwork so restored queues also show each track's
        // album cover. Keep saved data if Navidrome is slow or offline.
        if let Ok(client) = state.navidrome_client().await {
            let _ = tokio::time::timeout(
                Duration::from_secs(2),
                library::sync_track_artwork(&client, &mut queue, &[]),
            )
            .await;
        }
    }
    let index = if queue.is_empty() {
        0
    } else {
        (current.max(0) as usize).min(queue.len() - 1)
    };
    Ok(PlayerState {
        queue,
        index,
        position: position.max(0.0),
        volume: volume.clamp(0.0, 1.0),
        shuffle: shuffle != 0,
        repeat: match repeat_mode.as_str() {
            "all" | "one" => repeat_mode,
            _ => "off".into(),
        },
    })
}

pub async fn save_state(state: &AppState, input: PlayerState) -> Result<(), ApiError> {
    let repeat = match input.repeat.as_str() {
        "all" | "one" => input.repeat.as_str(),
        _ => "off",
    };
    let queue_json = serde_json::to_string(&input.queue)
        .map_err(|error| ApiError::internal("could not encode queue", error))?;
    let index = if input.queue.is_empty() {
        0
    } else {
        input.index.min(input.queue.len() - 1)
    };
    sqlx::query(
        "INSERT INTO playback_state (id, queue_json, current, position, volume, shuffle, repeat_mode, updated_at)
         VALUES (1, ?, ?, ?, ?, ?, ?, strftime('%Y-%m-%dT%H:%M:%fZ', 'now'))
         ON CONFLICT(id) DO UPDATE SET
           queue_json = excluded.queue_json,
           current = excluded.current,
           position = excluded.position,
           volume = excluded.volume,
           shuffle = excluded.shuffle,
           repeat_mode = excluded.repeat_mode,
           updated_at = excluded.updated_at",
    )
    .bind(queue_json)
    .bind(index as i64)
    .bind(input.position.max(0.0))
    .bind(input.volume.clamp(0.0, 1.0))
    .bind(i64::from(input.shuffle))
    .bind(repeat)
    .execute(&state.pool)
    .await?;
    Ok(())
}

pub async fn record_event(state: &AppState, input: PlaybackEventInput) -> Result<(), ApiError> {
    let event = match input.event.as_str() {
        "play" | "complete" | "skip" => input.event.as_str(),
        _ => return Err(ApiError::validation("Unknown playback event.")),
    };
    let track = &input.track;
    let duration = track.duration.unwrap_or(0) as f64;
    sqlx::query(
        "INSERT INTO playback_events
           (track_id, event, position, duration, title, artist, album, album_id, cover_art)
         VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?)",
    )
    .bind(&track.id)
    .bind(event)
    .bind(input.position.max(0.0))
    .bind(duration)
    .bind(&track.title)
    .bind(track.artist.clone().unwrap_or_default())
    .bind(track.album.clone().unwrap_or_default())
    .bind(track.album_id.clone().unwrap_or_default())
    .bind(track.cover_art.clone().unwrap_or_default())
    .execute(&state.pool)
    .await?;

    // Update Navidrome's own play counts for compatibility with other clients.
    // Failures here must never block local playback.
    if event == "play" || event == "complete" {
        if let Ok(client) = state.navidrome_client().await {
            let _ = client.scrobble(&track.id, event == "complete").await;
        }
    }
    Ok(())
}

pub async fn stream(
    state: &AppState,
    id: &str,
    range: Option<&str>,
) -> Result<StreamResult, ApiError> {
    let id = id.trim();
    if id.is_empty() || id.len() > 256 || id.chars().any(char::is_control) {
        return Err(ApiError::validation("That track identifier is not valid."));
    }
    let client = state.navidrome_client().await?;
    let data = client
        .stream_raw(id, range)
        .await
        .map_err(ApiError::from_nav)?;
    Ok(StreamResult {
        status: StatusCode::from_u16(data.status).unwrap_or(StatusCode::BAD_GATEWAY),
        content_type: data.content_type,
        content_range: data.content_range,
        accept_ranges: data.accept_ranges,
        bytes: data.bytes,
    })
}
