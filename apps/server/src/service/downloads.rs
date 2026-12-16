use std::{
    env,
    path::{Path, PathBuf},
    process::Stdio,
    time::Duration,
};

use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};
use sqlx::{Row, SqlitePool};
use tokio::process::Command;
use uuid::Uuid;

use crate::{
    db,
    error::ApiError,
    sftp::{PublishFile, publish_album, remove_album},
    state::{AppState, SFTP_PRIVATE_KEY_ACCOUNT},
};

const ACTIVE_STATUSES: &[&str] = &[
    "queued",
    "downloading",
    "processing",
    "transferring",
    "verifying",
    "waiting_navidrome",
];

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DownloadAlbumResult {
    pub collection_id: String,
    pub name: String,
    pub artist: String,
    #[serde(default)]
    pub artwork_url: String,
    #[serde(default)]
    pub year: Option<u32>,
    #[serde(default)]
    pub track_count: Option<u32>,
    #[serde(default)]
    pub genre: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct DownloadSearchResults {
    pub albums: Vec<DownloadAlbumResult>,
    pub artists: Vec<DownloadArtistResult>,
    pub tracks: Vec<DownloadTrackResult>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DownloadArtistResult {
    pub artist_id: String,
    pub name: String,
    #[serde(default)]
    pub genre: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DownloadTrackResult {
    pub track_id: String,
    pub title: String,
    pub artist: String,
    pub album: String,
    pub collection_id: String,
    #[serde(default)]
    pub artwork_url: String,
    #[serde(default)]
    pub year: Option<u32>,
    #[serde(default)]
    pub duration: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DownloadAlbumDetail {
    #[serde(flatten)]
    pub album: DownloadAlbumResult,
    pub tracks: Vec<DownloadTrack>,
    pub total_duration: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DownloadTrack {
    pub title: String,
    pub artist: String,
    pub track_number: u32,
    pub disc_number: u32,
    pub duration: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DownloadJob {
    pub id: String,
    pub artist: String,
    pub album: String,
    pub year: Option<u32>,
    pub cover_url: String,
    pub tracks: Vec<DownloadTrack>,
    #[serde(default)]
    pub collection_id: Option<String>,
    #[serde(default)]
    pub replaces_album_id: Option<String>,
    pub status: String,
    pub progress: f64,
    pub step: String,
    pub error: Option<String>,
    pub published_path: Option<String>,
    pub created_at: String,
    pub updated_at: String,
}

fn download_error(message: impl Into<String>) -> ApiError {
    ApiError::new(
        axum::http::StatusCode::BAD_GATEWAY,
        "download_error",
        message,
    )
}

fn row_to_job(row: &sqlx::sqlite::SqliteRow) -> Option<DownloadJob> {
    let tracks_json: String = row.try_get("tracks_json").ok()?;
    let tracks: Vec<DownloadTrack> = serde_json::from_str(&tracks_json).unwrap_or_default();
    let year: Option<i64> = row.try_get("year").ok().flatten();
    Some(DownloadJob {
        id: row.try_get("id").ok()?,
        artist: row.try_get("artist").ok()?,
        album: row.try_get("album").ok()?,
        year: year.and_then(|value| u32::try_from(value).ok()),
        cover_url: row.try_get("cover_url").ok()?,
        tracks,
        collection_id: row.try_get("collection_id").ok().flatten(),
        replaces_album_id: row.try_get("replaces_album_id").ok().flatten(),
        status: row.try_get("status").ok()?,
        progress: row.try_get("progress").ok()?,
        step: row.try_get("step").ok()?,
        error: row.try_get("error").ok().flatten(),
        published_path: row.try_get("published_path").ok().flatten(),
        created_at: row.try_get("created_at").ok()?,
        updated_at: row.try_get("updated_at").ok()?,
    })
}

pub async fn list_jobs(pool: &SqlitePool) -> Result<Vec<DownloadJob>, ApiError> {
    let rows = sqlx::query(
        "SELECT id, artist, album, year, cover_url, tracks_json, collection_id, replaces_album_id,
                status, progress, step, error, published_path, created_at, updated_at
         FROM download_jobs ORDER BY created_at DESC LIMIT 60",
    )
    .fetch_all(pool)
    .await?;
    Ok(rows.iter().filter_map(row_to_job).collect())
}

async fn get_job(pool: &SqlitePool, id: &str) -> Result<Option<DownloadJob>, ApiError> {
    let row = sqlx::query(
        "SELECT id, artist, album, year, cover_url, tracks_json, collection_id, replaces_album_id,
                status, progress, step, error, published_path, created_at, updated_at
         FROM download_jobs WHERE id = ?",
    )
    .bind(id)
    .fetch_optional(pool)
    .await?;
    Ok(row.as_ref().and_then(row_to_job))
}

async fn update_job(
    pool: &SqlitePool,
    id: &str,
    status: &str,
    progress: f64,
    step: &str,
    error: Option<&str>,
    published_path: Option<&str>,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "UPDATE download_jobs SET status = ?, progress = ?, step = ?, error = ?,
                published_path = COALESCE(?, published_path),
                updated_at = strftime('%Y-%m-%dT%H:%M:%fZ', 'now')
         WHERE id = ?",
    )
    .bind(status)
    .bind(progress.clamp(0.0, 100.0))
    .bind(step)
    .bind(error)
    .bind(published_path)
    .bind(id)
    .execute(pool)
    .await?;
    Ok(())
}

async fn set_progress(state: &AppState, id: &str, status: &str, progress: f64, step: &str) {
    let _ = update_job(&state.pool, id, status, progress, step, None, None).await;
}

async fn fail_job(state: &AppState, id: &str, progress: f64, message: &str) {
    let _ = update_job(
        &state.pool,
        id,
        "failed",
        progress,
        "Failed",
        Some(message),
        None,
    )
    .await;
}

fn artwork_url(value: &Value) -> String {
    value
        .get("artworkUrl100")
        .and_then(Value::as_str)
        .unwrap_or("")
        .replace("100x100bb", "600x600bb")
        .replace("100x100", "600x600")
}

fn year_of(item: &Value) -> Option<u32> {
    item.get("releaseDate")
        .and_then(Value::as_str)
        .and_then(|date| date.get(..4))
        .and_then(|year| year.parse::<u32>().ok())
}

fn parse_album_result(item: &Value) -> Option<DownloadAlbumResult> {
    let collection_id = item.get("collectionId").and_then(Value::as_u64)?;
    let name = item.get("collectionName").and_then(Value::as_str)?;
    let artist = item
        .get("artistName")
        .and_then(Value::as_str)
        .unwrap_or("Unknown artist");
    Some(DownloadAlbumResult {
        collection_id: collection_id.to_string(),
        name: name.to_string(),
        artist: artist.to_string(),
        artwork_url: artwork_url(item),
        year: year_of(item),
        track_count: item
            .get("trackCount")
            .and_then(Value::as_u64)
            .map(|count| count as u32),
        genre: item
            .get("primaryGenreName")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string(),
    })
}

fn parse_artist_result(item: &Value) -> Option<DownloadArtistResult> {
    let artist_id = item.get("artistId").and_then(Value::as_u64)?;
    let name = item.get("artistName").and_then(Value::as_str)?;
    Some(DownloadArtistResult {
        artist_id: artist_id.to_string(),
        name: name.to_string(),
        genre: item
            .get("primaryGenreName")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string(),
    })
}

fn parse_track_result(item: &Value) -> Option<DownloadTrackResult> {
    if item.get("wrapperType").and_then(Value::as_str) != Some("track") {
        return None;
    }
    let track_id = item.get("trackId").and_then(Value::as_u64)?;
    let title = item.get("trackName").and_then(Value::as_str)?;
    let collection_id = item.get("collectionId").and_then(Value::as_u64)?;
    Some(DownloadTrackResult {
        track_id: track_id.to_string(),
        title: title.to_string(),
        artist: item
            .get("artistName")
            .and_then(Value::as_str)
            .unwrap_or("Unknown artist")
            .to_string(),
        album: item
            .get("collectionName")
            .and_then(Value::as_str)
            .unwrap_or("Unknown album")
            .to_string(),
        collection_id: collection_id.to_string(),
        artwork_url: artwork_url(item),
        year: year_of(item),
        duration: item
            .get("trackTimeMillis")
            .and_then(Value::as_u64)
            .unwrap_or(0)
            / 1000,
    })
}

async fn itunes_request(
    state: &AppState,
    endpoint: &str,
    params: &[(&str, &str)],
) -> Result<Value, ApiError> {
    let mut url = url::Url::parse(&format!("https://itunes.apple.com/{endpoint}"))
        .map_err(|error| ApiError::internal("iTunes URL", error))?;
    {
        let mut query = url.query_pairs_mut();
        for (key, value) in params {
            query.append_pair(key, value);
        }
    }
    let response = state
        .http
        .get(url)
        .header(reqwest::header::USER_AGENT, "Shhhhify/0.1")
        .send()
        .await
        .map_err(|_| {
            download_error("Could not reach the album catalogue. Check your connection.")
        })?;
    if !response.status().is_success() {
        return Err(download_error("The album catalogue returned an error."));
    }
    response
        .json()
        .await
        .map_err(|_| download_error("The album catalogue returned an unexpected response."))
}

pub async fn search(
    state: &AppState,
    query: &str,
    kind: &str,
) -> Result<DownloadSearchResults, ApiError> {
    let term = query.trim();
    if term.is_empty() {
        return Ok(DownloadSearchResults::default());
    }
    if term.chars().count() > 150 {
        return Err(ApiError::validation("Search terms are too long."));
    }
    let (entity, limit) = match kind {
        "artists" => ("musicArtist", "18"),
        "tracks" => ("song", "24"),
        _ => ("album", "18"),
    };
    let value = itunes_request(
        state,
        "search",
        &[
            ("term", term),
            ("media", "music"),
            ("entity", entity),
            ("country", "US"),
            ("limit", limit),
        ],
    )
    .await?;
    let results = value
        .get("results")
        .and_then(Value::as_array)
        .into_iter()
        .flatten();
    let mut output = DownloadSearchResults::default();
    match kind {
        "artists" => {
            for item in results {
                if let Some(artist) = parse_artist_result(item) {
                    output.artists.push(artist);
                }
            }
        }
        "tracks" => {
            for item in results {
                if let Some(track) = parse_track_result(item) {
                    output.tracks.push(track);
                }
            }
        }
        _ => {
            for item in results {
                if let Some(album) = parse_album_result(item) {
                    output.albums.push(album);
                }
            }
        }
    }
    Ok(output)
}

pub async fn artist_albums(
    state: &AppState,
    artist_id: &str,
) -> Result<Vec<DownloadAlbumResult>, ApiError> {
    if artist_id.is_empty()
        || !artist_id
            .chars()
            .all(|character| character.is_ascii_digit())
    {
        return Err(ApiError::validation("That artist identifier is not valid."));
    }
    let value = itunes_request(
        state,
        "lookup",
        &[
            ("id", artist_id),
            ("entity", "album"),
            ("country", "US"),
            ("limit", "50"),
        ],
    )
    .await?;
    let mut seen = std::collections::HashSet::new();
    let mut albums: Vec<DownloadAlbumResult> = value
        .get("results")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(parse_album_result)
        .filter(|album| seen.insert(album.collection_id.clone()))
        .collect();
    albums.sort_by(|left, right| {
        right
            .year
            .unwrap_or(0)
            .cmp(&left.year.unwrap_or(0))
            .then_with(|| left.name.cmp(&right.name))
    });
    Ok(albums)
}

async fn fetch_album_detail(
    state: &AppState,
    collection_id: &str,
) -> Result<DownloadAlbumDetail, ApiError> {
    if collection_id.is_empty()
        || !collection_id
            .chars()
            .all(|character| character.is_ascii_digit())
    {
        return Err(ApiError::validation("That album identifier is not valid."));
    }
    let value = itunes_request(
        state,
        "lookup",
        &[
            ("id", collection_id),
            ("entity", "song"),
            ("country", "US"),
            ("limit", "200"),
        ],
    )
    .await?;
    let items: Vec<&Value> = value
        .get("results")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .collect();
    let mut album = items
        .iter()
        .filter(|item| item.get("wrapperType").and_then(Value::as_str) == Some("collection"))
        .find_map(|item| parse_album_result(item));
    let mut tracks: Vec<DownloadTrack> = Vec::new();
    for item in &items {
        if item.get("wrapperType").and_then(Value::as_str) != Some("track") {
            continue;
        }
        let Some(title) = item.get("trackName").and_then(Value::as_str) else {
            continue;
        };
        let artist = item
            .get("artistName")
            .and_then(Value::as_str)
            .unwrap_or("Unknown artist");
        let track_number = item
            .get("trackNumber")
            .and_then(Value::as_u64)
            .unwrap_or(tracks.len() as u64 + 1) as u32;
        let disc_number = item.get("discNumber").and_then(Value::as_u64).unwrap_or(1) as u32;
        let duration = item
            .get("trackTimeMillis")
            .and_then(Value::as_u64)
            .unwrap_or(0)
            / 1000;
        tracks.push(DownloadTrack {
            title: title.to_string(),
            artist: artist.to_string(),
            track_number,
            disc_number,
            duration,
        });
    }
    tracks.sort_by_key(|track| (track.disc_number, track.track_number));
    if tracks.is_empty() {
        return Err(ApiError::validation(
            "The album catalogue did not list any tracks for this release.",
        ));
    }
    if album.is_none() {
        let first = items
            .iter()
            .find(|item| item.get("wrapperType").and_then(Value::as_str) == Some("track"));
        album = first.and_then(|item| {
            let collection_id = item.get("collectionId").and_then(Value::as_u64)?;
            Some(DownloadAlbumResult {
                collection_id: collection_id.to_string(),
                name: item
                    .get("collectionName")
                    .and_then(Value::as_str)
                    .unwrap_or("Untitled album")
                    .to_string(),
                artist: item
                    .get("artistName")
                    .and_then(Value::as_str)
                    .unwrap_or("Unknown artist")
                    .to_string(),
                artwork_url: artwork_url(item),
                year: year_of(item),
                track_count: Some(tracks.len() as u32),
                genre: item
                    .get("primaryGenreName")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string(),
            })
        });
    }
    let mut album = album.ok_or_else(|| {
        ApiError::validation("The album catalogue did not return details for this release.")
    })?;
    if album.track_count.is_none() {
        album.track_count = Some(tracks.len() as u32);
    }
    let total_duration = tracks.iter().map(|track| track.duration).sum();
    Ok(DownloadAlbumDetail {
        album,
        tracks,
        total_duration,
    })
}

pub async fn album_detail(
    state: &AppState,
    collection_id: &str,
) -> Result<DownloadAlbumDetail, ApiError> {
    fetch_album_detail(state, collection_id).await
}

async fn find_active_job_by_collection(
    pool: &SqlitePool,
    collection_id: &str,
) -> Result<Option<DownloadJob>, ApiError> {
    let row = sqlx::query(
        "SELECT id, artist, album, year, cover_url, tracks_json, collection_id, replaces_album_id,
                status, progress, step, error, published_path, created_at, updated_at
         FROM download_jobs
         WHERE collection_id = ?
           AND status IN ('queued','downloading','processing','transferring','verifying','waiting_navidrome')
         ORDER BY created_at DESC LIMIT 1",
    )
    .bind(collection_id)
    .fetch_optional(pool)
    .await?;
    Ok(row.as_ref().and_then(row_to_job))
}

async fn find_duplicate_job(
    pool: &SqlitePool,
    artist: &str,
    album: &str,
) -> Result<Option<DownloadJob>, ApiError> {
    let row = sqlx::query(
        "SELECT id, artist, album, year, cover_url, tracks_json, collection_id, replaces_album_id,
                status, progress, step, error, published_path, created_at, updated_at
         FROM download_jobs
         WHERE artist = ? COLLATE NOCASE AND album = ? COLLATE NOCASE
           AND status IN ('queued','downloading','processing','transferring','verifying','waiting_navidrome')
         ORDER BY created_at DESC LIMIT 1",
    )
    .bind(artist)
    .bind(album)
    .fetch_optional(pool)
    .await?;
    Ok(row.as_ref().and_then(row_to_job))
}

fn album_cover_url(catalogue_url: &str, fallback_url: &str) -> String {
    if catalogue_url.trim().is_empty() {
        fallback_url.to_string()
    } else {
        catalogue_url.to_string()
    }
}

pub async fn enqueue_album(
    state: &AppState,
    input: DownloadAlbumResult,
) -> Result<DownloadJob, ApiError> {
    let name = input.name.trim();
    let artist = input.artist.trim();
    if name.is_empty() || artist.is_empty() || input.collection_id.trim().is_empty() {
        return Err(ApiError::validation("That album result is incomplete."));
    }
    if let Some(existing) = find_active_job_by_collection(&state.pool, &input.collection_id).await? {
        return Ok(existing);
    }
    if let Some(existing) = find_duplicate_job(&state.pool, artist, name).await? {
        return Ok(existing);
    }

    // The album is the unit of ownership. A complete album is never downloaded
    // again; an incomplete one is replaced as a whole by the exact edition that
    // was checked. Unverified albums are left untouched.
    let mut replacement: Option<crate::navidrome::models::AlbumSummary> = None;
    let mut owned_unverified: Option<String> = None;
    if let Ok(client) = state.navidrome_client().await {
        if let Ok(found) = client.search(name).await {
            let wanted_artist = super::completeness::normalize_identity(artist);
            let wanted_album = super::completeness::normalize_identity(name);
            for owned in found.albums.iter().filter(|album| {
                super::completeness::normalize_identity(album.artist.as_deref().unwrap_or(""))
                    == wanted_artist
                    && super::completeness::normalize_identity(&album.name) == wanted_album
            }) {
                let Ok(detail) = client.get_album(&owned.id).await else {
                    continue;
                };
                let status = super::completeness::check_album_with_tracks(
                    state,
                    &detail.album,
                    &detail.tracks,
                    false,
                )
                .await;
                match status.status.as_str() {
                    super::completeness::COMPLETE => {
                        return Err(ApiError::validation(
                            "That album is already complete in your Navidrome library.",
                        ));
                    }
                    super::completeness::INCOMPLETE => {
                        if status.canonical_collection_id.as_deref()
                            == Some(input.collection_id.as_str())
                        {
                            replacement = Some(detail.album);
                            break;
                        }
                        return Err(ApiError::validation(
                            "This album is already in Navidrome as another edition. Only the checked edition can replace it.",
                        ));
                    }
                    _ => {
                        owned_unverified = Some(
                            status.reason.clone(),
                        );
                    }
                }
            }
        }
    }
    if replacement.is_none() {
        if let Some(reason) = owned_unverified {
            return Err(ApiError::validation(format!(
                "This album is already in Navidrome but was not replaced automatically: {reason}"
            )));
        }
    }

    let detail = fetch_album_detail(state, &input.collection_id).await?;
    let tracks = detail.tracks;
    if tracks.is_empty() {
        return Err(ApiError::validation(
            "No downloadable tracks were listed for that album.",
        ));
    }
    // Always embed the album's catalogue cover, never artwork supplied by the
    // client (a track search result can carry a different single cover).
    let cover_url = album_cover_url(&detail.album.artwork_url, &input.artwork_url);
    let id = Uuid::new_v4().to_string();
    let tracks_json = serde_json::to_string(&tracks)
        .map_err(|error| ApiError::internal("could not encode download tracks", error))?;
    // For a replacement, keep the library's own artist/album folder names so
    // the atomic swap targets the existing directory on the server.
    let job_artist = replacement
        .as_ref()
        .and_then(|album| album.artist.clone())
        .unwrap_or_else(|| artist.to_string());
    let job_album = replacement
        .as_ref()
        .map(|album| album.name.clone())
        .unwrap_or_else(|| name.to_string());
    let replaces_album_id = replacement.as_ref().map(|album| album.id.clone());
    if replacement.is_some() {
        // Older completed jobs for the same album must no longer offer to
        // remove or define the completeness reference for the new copy.
        sqlx::query(
            "UPDATE download_jobs
             SET status = 'removed', step = 'Superseded by a complete album replacement',
                 error = NULL, published_path = NULL,
                 updated_at = strftime('%Y-%m-%dT%H:%M:%fZ', 'now')
             WHERE artist = ? COLLATE NOCASE AND album = ? COLLATE NOCASE
               AND status = 'completed'",
        )
        .bind(&job_artist)
        .bind(&job_album)
        .execute(&state.pool)
        .await?;
    }
    sqlx::query(
        "INSERT INTO download_jobs
           (id, artist, album, year, cover_url, tracks_json, collection_id, replaces_album_id,
            status, progress, step)
         VALUES (?, ?, ?, ?, ?, ?, ?, ?, 'queued', 0, 'Queued')",
    )
    .bind(&id)
    .bind(&job_artist)
    .bind(&job_album)
    .bind(input.year.map(i64::from))
    .bind(cover_url)
    .bind(tracks_json)
    .bind(&input.collection_id)
    .bind(&replaces_album_id)
    .execute(&state.pool)
    .await?;
    spawn_job(state.clone(), id.clone());
    let job = get_job(&state.pool, &id)
        .await?
        .ok_or_else(|| ApiError::internal("download job missing after insert", "no row"))?;
    Ok(job)
}

pub async fn retry_job(state: &AppState, id: &str) -> Result<DownloadJob, ApiError> {
    let Some(job) = get_job(&state.pool, id).await? else {
        return Err(ApiError::new(
            axum::http::StatusCode::NOT_FOUND,
            "not_found",
            "Download job not found.",
        ));
    };
    if ACTIVE_STATUSES.contains(&job.status.as_str()) {
        return Err(ApiError::validation(
            "That download is already in progress.",
        ));
    }
    state.downloads.clear_cancel(id);
    update_job(&state.pool, id, "queued", 0.0, "Queued", None, None).await?;
    spawn_job(state.clone(), id.to_string());
    get_job(&state.pool, id).await?.ok_or_else(|| {
        ApiError::new(
            axum::http::StatusCode::NOT_FOUND,
            "not_found",
            "Download job not found.",
        )
    })
}

pub async fn cancel_job(state: &AppState, id: &str) -> Result<DownloadJob, ApiError> {
    let Some(job) = get_job(&state.pool, id).await? else {
        return Err(ApiError::new(
            axum::http::StatusCode::NOT_FOUND,
            "not_found",
            "Download job not found.",
        ));
    };
    if !ACTIVE_STATUSES.contains(&job.status.as_str()) {
        return Ok(job);
    }
    state.downloads.mark_cancelled(id);
    let step = if job.status == "queued" {
        "Cancelled"
    } else {
        "Cancelling after the current step"
    };
    update_job(&state.pool, id, "cancelled", job.progress, step, None, None).await?;
    get_job(&state.pool, id).await?.ok_or_else(|| {
        ApiError::new(
            axum::http::StatusCode::NOT_FOUND,
            "not_found",
            "Download job not found.",
        )
    })
}

pub async fn remove_job_album(state: &AppState, id: &str) -> Result<DownloadJob, ApiError> {
    let Some(job) = get_job(&state.pool, id).await? else {
        return Err(ApiError::new(
            axum::http::StatusCode::NOT_FOUND,
            "not_found",
            "Download job not found.",
        ));
    };
    if job.status != "completed" {
        return Err(ApiError::validation(
            "Only albums from completed downloads can be removed.",
        ));
    }
    let sftp_config = db::load_sftp_settings(&state.pool)
        .await?
        .ok_or_else(|| ApiError::validation("SFTP is not configured in Settings."))?;
    let public_key = db::load_sftp_key_meta(&state.pool)
        .await?
        .ok_or_else(|| ApiError::validation("The SFTP publisher key is missing."))?;
    let private_key = state
        .secrets
        .get(SFTP_PRIVATE_KEY_ACCOUNT)
        .await?
        .ok_or_else(|| ApiError::validation("The SFTP private key is missing from Keychain."))?;
    let pinned_host_key =
        db::load_sftp_host_key(&state.pool, &sftp_config.host, sftp_config.port).await?;
    let artist = job.artist.clone();
    let album = job.album.clone();
    let public_key_value = public_key.public_key.clone();
    let result = tokio::task::spawn_blocking(move || {
        remove_album(
            &sftp_config,
            &private_key,
            &public_key_value,
            pinned_host_key.as_deref(),
            &artist,
            &album,
        )
    })
    .await
    .map_err(|error| ApiError::internal("SFTP removal worker failed", error))?;
    result.map_err(|error| {
        ApiError::new(
            axum::http::StatusCode::BAD_GATEWAY,
            "remove_failed",
            error.user_message(),
        )
    })?;

    // Ask Navidrome to rescan so the removed album disappears promptly.
    if let Ok(client) = state.navidrome_client().await {
        let _ = client.start_scan().await;
        for _ in 0..10 {
            tokio::time::sleep(Duration::from_millis(800)).await;
            match client.scan_status().await {
                Ok(false) => break,
                Ok(true) => continue,
                Err(_) => break,
            }
        }
    }

    sqlx::query(
        "UPDATE download_jobs SET status = 'removed', step = 'Removed from Navidrome library',
                error = NULL, published_path = NULL,
                updated_at = strftime('%Y-%m-%dT%H:%M:%fZ', 'now')
         WHERE id = ?",
    )
    .bind(id)
    .execute(&state.pool)
    .await?;
    let _ = super::completeness::invalidate_identity(&state.pool, &job.artist, &job.album).await;
    get_job(&state.pool, id).await?.ok_or_else(|| {
        ApiError::new(
            axum::http::StatusCode::NOT_FOUND,
            "not_found",
            "Download job not found.",
        )
    })
}

fn find_tool(name: &str) -> Option<PathBuf> {
    if let Ok(configured) = env::var(format!("SHHHHIFY_{}", name.to_uppercase())) {
        let path = PathBuf::from(configured);
        if path.is_file() {
            return Some(path);
        }
    }
    let mut directories: Vec<PathBuf> = env::var_os("PATH")
        .map(|paths| env::split_paths(&paths).collect())
        .unwrap_or_default();
    for directory in [
        "/opt/homebrew/bin",
        "/usr/local/bin",
        "/opt/local/bin",
        "/usr/bin",
    ] {
        directories.push(PathBuf::from(directory));
    }
    directories
        .into_iter()
        .map(|directory| directory.join(name))
        .find(|candidate| candidate.is_file())
}

fn safe_filename(value: &str) -> String {
    let mut cleaned = String::new();
    for character in value.chars() {
        let mapped = if character.is_control()
            || matches!(
                character,
                '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|'
            ) {
            '-'
        } else {
            character
        };
        cleaned.push(mapped);
        if cleaned.chars().count() >= 90 {
            break;
        }
    }
    let cleaned = cleaned.trim().trim_matches('.').trim().to_string();
    if cleaned.is_empty() {
        "Untitled".into()
    } else {
        cleaned
    }
}

fn sha256_hex(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}

fn tool_failure(stderr: &[u8]) -> String {
    let text = String::from_utf8_lossy(stderr);
    let last = text
        .lines()
        .rev()
        .find(|line| !line.trim().is_empty())
        .unwrap_or("unknown error");
    last.chars().take(280).collect()
}

async fn download_cover(state: &AppState, job: &DownloadJob, workspace: &Path) -> Option<PathBuf> {
    if job.cover_url.is_empty() {
        return None;
    }
    let response = state
        .http
        .get(&job.cover_url)
        .header(reqwest::header::USER_AGENT, "Shhhhify/0.1")
        .send()
        .await
        .ok()?;
    if !response.status().is_success() {
        return None;
    }
    let bytes = response.bytes().await.ok()?;
    if bytes.len() > 8 * 1024 * 1024 {
        return None;
    }
    let path = workspace.join("cover.jpg");
    tokio::fs::write(&path, bytes).await.ok()?;
    Some(path)
}

async fn clear_raw_prefix(raw_dir: &Path, prefix: &str) {
    let prefix = format!("{prefix}.");
    if let Ok(mut entries) = tokio::fs::read_dir(raw_dir).await {
        while let Ok(Some(entry)) = entries.next_entry().await {
            if entry.file_name().to_string_lossy().starts_with(&prefix) {
                let _ = tokio::fs::remove_file(entry.path()).await;
            }
        }
    }
}

async fn find_raw_file(raw_dir: &Path, prefix: &str) -> Option<PathBuf> {
    let prefix = format!("{prefix}.");
    let mut entries = tokio::fs::read_dir(raw_dir).await.ok()?;
    let mut found = None;
    while let Ok(Some(entry)) = entries.next_entry().await {
        let name = entry.file_name().to_string_lossy().to_string();
        if name.starts_with(&prefix) && !name.ends_with(".part") && !name.ends_with(".ytdl") {
            found = Some(entry.path());
        }
    }
    found
}

fn friendly_youtube_error(title: &str, stderr: &str, has_auth: bool, phase: &str) -> String {
    let lower = stderr.to_lowercase();
    let last_line = tool_failure(stderr.as_bytes());
    let age_issue = lower.contains("confirm your age")
        || lower.contains("age-restricted")
        || lower.contains("age restricted")
        || lower.contains("age_limit");
    let bot_issue = lower.contains("not a bot")
        || lower.contains("sign in to confirm")
        || lower.contains("cookies are no longer valid");
    let filter_issue = lower.contains("does not pass")
        || lower.contains("match filter")
        || lower.contains("does not pass any filter")
        || lower.contains("no video formats");
    let cookie_read_issue = lower.contains("could not find")
        || lower.contains("failed to decrypt")
        || lower.contains("keyring")
        || lower.contains("permission denied");

    if age_issue && !bot_issue {
        if has_auth {
            format!(
                "“{title}” is age-restricted on YouTube and the configured session could not access it. Use cookies from an age-verified YouTube account (or try another release)."
            )
        } else {
            format!(
                "“{title}” only returned age-restricted YouTube results. Open YouTube access in Downloads, add browser cookies or a cookies.txt file from an age-verified account, then retry. Another release of the track may also work."
            )
        }
    } else if bot_issue {
        if has_auth {
            format!(
                "YouTube asked for a signed-in session for “{title}”, and the current cookies were not accepted. Refresh the cookies from a signed-in browser and retry."
            )
        } else {
            format!(
                "YouTube asked for a signed-in session for “{title}”. Open YouTube access in Downloads and add browser cookies or a cookies.txt file, then retry."
            )
        }
    } else if filter_issue {
        format!(
            "No unrestricted YouTube result matched “{title}” (age limit, live stream or duration filter). Add authenticated cookies in Downloads or try another release."
        )
    } else if has_auth && cookie_read_issue {
        format!(
            "Could not read YouTube cookies for “{title}”. Refresh the cookies or choose another browser. Details: {last_line}"
        )
    } else if phase == "download" {
        format!("Could not download “{title}”: {last_line}")
    } else {
        format!("Could not find a YouTube result for “{title}”: {last_line}")
    }
}

pub fn spawn_job(state: AppState, job_id: String) {
    tokio::spawn(async move {
        let permit = state.downloads.semaphore.clone().acquire_owned().await;
        let Ok(_permit) = permit else {
            return;
        };
        if state.downloads.is_cancelled(&job_id) {
            state.downloads.clear_cancel(&job_id);
            let _ = update_job(
                &state.pool,
                &job_id,
                "cancelled",
                0.0,
                "Cancelled",
                None,
                None,
            )
            .await;
            return;
        }
        run_job(&state, &job_id).await;
        state.downloads.clear_cancel(&job_id);
    });
}

enum PostPublishVerification {
    Complete,
    Incomplete(Vec<DownloadTrack>),
    Unverified(String),
}

/// After Navidrome has scanned the published album, confirm that it exposes
/// every catalogue track. Byte-identical uploads are not enough: only a
/// complete album in the library is marked as a completed download.
async fn verify_published_album(state: &AppState, job: &DownloadJob) -> PostPublishVerification {
    let Ok(client) = state.navidrome_client().await else {
        return PostPublishVerification::Unverified(
            "Navidrome is not connected, so the published album could not be verified.".into(),
        );
    };
    let wanted_artist = super::completeness::normalize_identity(&job.artist);
    let wanted_album = super::completeness::normalize_identity(&job.album);
    for attempt in 0..8 {
        if attempt > 0 {
            tokio::time::sleep(Duration::from_millis(1500)).await;
        }
        let Ok(found) = client.search(&job.album).await else {
            continue;
        };
        for candidate in found.albums.iter().filter(|album| {
            super::completeness::normalize_identity(album.artist.as_deref().unwrap_or(""))
                == wanted_artist
                && super::completeness::normalize_identity(&album.name) == wanted_album
        }) {
            let Ok(detail) = client.get_album(&candidate.id).await else {
                continue;
            };
            let missing =
                super::completeness::missing_expected_tracks(&job.tracks, &detail.tracks);
            if missing.is_empty() {
                return PostPublishVerification::Complete;
            }
            return PostPublishVerification::Incomplete(missing);
        }
    }
    PostPublishVerification::Unverified(
        "The album was published, but Navidrome did not show all its tracks after the scan.".into(),
    )
}

async fn run_job(state: &AppState, job_id: &str) {
    let Some(job) = get_job(&state.pool, job_id).await.ok().flatten() else {
        return;
    };
    let mut progress = 1.0_f64;
    let outcome: Result<String, String> = run_job_inner(state, &job, &mut progress).await;
    match outcome {
        Ok(published_path) => {
            let _ = super::completeness::invalidate_identity(&state.pool, &job.artist, &job.album)
                .await;
            match verify_published_album(state, &job).await {
                PostPublishVerification::Complete => {
                    let _ = update_job(
                        &state.pool,
                        &job.id,
                        "completed",
                        100.0,
                        "Complete album available in Navidrome",
                        None,
                        Some(&published_path),
                    )
                    .await;
                }
                PostPublishVerification::Incomplete(missing) => {
                    let names: Vec<&str> = missing
                        .iter()
                        .take(3)
                        .map(|track| track.title.as_str())
                        .collect();
                    let message = format!(
                        "{} catalogue track(s) are missing in Navidrome after the scan: {}{}",
                        missing.len(),
                        names.join(", "),
                        if missing.len() > names.len() { "…" } else { "" }
                    );
                    let _ = update_job(
                        &state.pool,
                        &job.id,
                        "incomplete",
                        99.0,
                        "Incomplete in Navidrome",
                        Some(&message),
                        Some(&published_path),
                    )
                    .await;
                }
                PostPublishVerification::Unverified(message) => {
                    let _ = update_job(
                        &state.pool,
                        &job.id,
                        "unverified",
                        99.0,
                        "Could not verify in Navidrome",
                        Some(&message),
                        Some(&published_path),
                    )
                    .await;
                }
            }
        }
        Err(_message) if state.downloads.is_cancelled(job_id) => {
            let _ = update_job(
                &state.pool,
                &job.id,
                "cancelled",
                progress,
                "Cancelled",
                None,
                None,
            )
            .await;
        }
        Err(message) => fail_job(state, &job.id, progress, &message).await,
    }
}

async fn run_job_inner(
    state: &AppState,
    job: &DownloadJob,
    progress: &mut f64,
) -> Result<String, String> {
    let yt_dlp = find_tool("yt-dlp").ok_or_else(|| {
        "yt-dlp is not installed. Install it with: brew install yt-dlp".to_string()
    })?;
    let ffmpeg = find_tool("ffmpeg").ok_or_else(|| {
        "FFmpeg is not installed. Install it with: brew install ffmpeg".to_string()
    })?;
    let yt_auth = crate::service::youtube_auth::ytdlp_auth(state).await?;
    let has_auth = !yt_auth.args.is_empty();
    let workspace = state.downloads_dir().join(&job.id);
    let raw_dir = workspace.join("raw");
    let processed_dir = workspace.join("processed");
    let _ = tokio::fs::remove_dir_all(&workspace).await;
    tokio::fs::create_dir_all(&raw_dir)
        .await
        .map_err(|error| format!("Could not create local workspace: {error}"))?;
    tokio::fs::create_dir_all(&processed_dir)
        .await
        .map_err(|error| format!("Could not create local workspace: {error}"))?;

    let cover_path = download_cover(state, job, &workspace).await;
    let total = job.tracks.len().max(1);
    let mut processed: Vec<PublishFile> = Vec::new();

    for (track_index, track) in job.tracks.iter().enumerate() {
        if state.downloads.is_cancelled(&job.id) {
            return Err("Cancelled".into());
        }
        let entry_number = track_index + 1;
        let download_progress = 5.0 + (entry_number as f64 / total as f64) * 55.0;
        *progress = download_progress;
        set_progress(
            state,
            &job.id,
            "downloading",
            download_progress,
            &format!("Downloading {entry_number}/{total}: {}", track.title),
        )
        .await;

        let raw_prefix = format!("track-{entry_number}");
        let raw_template = raw_dir.join(format!("{raw_prefix}.%(ext)s"));
        let queries = [
            format!("{} {} audio", track.artist, track.title),
            format!("{} {} topic", track.artist, track.title),
            format!("{} {}", track.artist, track.title),
        ];
        let match_filter = if has_auth {
            "!is_live & duration < 1800"
        } else {
            "!is_live & duration < 1800 & age_limit < 18"
        };
        let mut all_stderr = String::new();
        let mut raw_file: Option<PathBuf> = None;

        for (attempt, query) in queries.iter().enumerate() {
            if state.downloads.is_cancelled(&job.id) {
                return Err("Cancelled".into());
            }
            clear_raw_prefix(&raw_dir, &raw_prefix).await;
            let output = Command::new(&yt_dlp)
                .args(&yt_auth.args)
                .arg("--ignore-errors")
                .arg("--no-progress")
                .arg("--no-color")
                .arg("--retries")
                .arg("2")
                .arg("--socket-timeout")
                .arg("20")
                .arg("--max-downloads")
                .arg("1")
                .arg("--match-filter")
                .arg(match_filter)
                .arg("-f")
                .arg("bestaudio/best")
                .arg("-o")
                .arg(&raw_template)
                .arg(format!("ytsearch5:{query}"))
                .stdin(Stdio::null())
                .output()
                .await
                .map_err(|error| format!("Could not start yt-dlp: {error}"))?;
            all_stderr.push_str(&String::from_utf8_lossy(&output.stderr));
            all_stderr.push('\n');
            raw_file = find_raw_file(&raw_dir, &raw_prefix).await;
            if output.status.success() && raw_file.is_some() {
                break;
            }
            if attempt + 1 < queries.len() {
                set_progress(
                    state,
                    &job.id,
                    "downloading",
                    download_progress,
                    &format!(
                        "Trying another YouTube result for {entry_number}/{total}: {}",
                        track.title
                    ),
                )
                .await;
            }
        }
        let raw_file = raw_file.ok_or_else(|| {
            friendly_youtube_error(&track.title, &all_stderr, has_auth, "download")
        })?;

        *progress = download_progress + 2.0;
        set_progress(
            state,
            &job.id,
            "processing",
            *progress,
            &format!("Processing {entry_number}/{total}: {}", track.title),
        )
        .await;
        let filename = format!("{:02} - {}.mp3", entry_number, safe_filename(&track.title));
        let output_path = processed_dir.join(&filename);
        let mut command = Command::new(&ffmpeg);
        command
            .arg("-hide_banner")
            .arg("-loglevel")
            .arg("error")
            .arg("-y");
        command.arg("-i").arg(&raw_file);
        if let Some(cover) = &cover_path {
            command.arg("-i").arg(cover);
        }
        command.arg("-map").arg("0:a:0");
        if cover_path.is_some() {
            command
                .arg("-map")
                .arg("1:v:0")
                .arg("-c:v")
                .arg("copy")
                .arg("-disposition:v")
                .arg("attached_pic")
                .arg("-metadata:s:v")
                .arg("title=Album cover")
                .arg("-metadata:s:v")
                .arg("comment=Cover (front)");
        }
        command
            .arg("-map_metadata")
            .arg("-1")
            .arg("-c:a")
            .arg("libmp3lame")
            .arg("-b:a")
            .arg("320k")
            .arg("-id3v2_version")
            .arg("3")
            .arg("-metadata")
            .arg(format!("title={}", track.title))
            .arg("-metadata")
            .arg(format!("artist={}", job.artist))
            .arg("-metadata")
            .arg(format!("album_artist={}", job.artist))
            .arg("-metadata")
            .arg(format!("album={}", job.album))
            .arg("-metadata")
            .arg(format!("track={}/{}", track.track_number, total))
            .arg("-metadata")
            .arg(format!("disc={}", track.disc_number));
        if let Some(year) = job.year {
            command.arg("-metadata").arg(format!("date={year}"));
        }
        command.arg(&output_path);
        let output = command
            .stdin(Stdio::null())
            .output()
            .await
            .map_err(|error| format!("Could not start FFmpeg: {error}"))?;
        let _ = tokio::fs::remove_file(&raw_file).await;
        if !output.status.success() {
            return Err(format!(
                "FFmpeg could not process “{}”: {}",
                track.title,
                tool_failure(&output.stderr)
            ));
        }
        let bytes = tokio::fs::read(&output_path)
            .await
            .map_err(|error| format!("Could not read processed track: {error}"))?;
        let sha256 = sha256_hex(&bytes);
        processed.push(PublishFile {
            local_path: output_path,
            remote_name: filename,
            sha256,
        });
        *progress = 5.0 + (entry_number as f64 / total as f64) * 65.0;
    }

    if state.downloads.is_cancelled(&job.id) {
        return Err("Cancelled".into());
    }

    *progress = 72.0;
    set_progress(
        state,
        &job.id,
        "transferring",
        *progress,
        "Uploading and verifying on the server",
    )
    .await;
    let sftp_config = db::load_sftp_settings(&state.pool)
        .await
        .map_err(|error| format!("Could not read SFTP settings: {error}"))?
        .ok_or_else(|| "SFTP is not configured in Settings.".to_string())?;
    let public_key = db::load_sftp_key_meta(&state.pool)
        .await
        .map_err(|error| format!("Could not read SFTP key metadata: {error}"))?
        .ok_or_else(|| "The SFTP publisher key is missing.".to_string())?;
    let private_key = state
        .secrets
        .get(SFTP_PRIVATE_KEY_ACCOUNT)
        .await
        .map_err(|_| "macOS Keychain could not be accessed.".to_string())?
        .ok_or_else(|| "The SFTP private key is missing from Keychain.".to_string())?;
    let pinned_host_key = db::load_sftp_host_key(&state.pool, &sftp_config.host, sftp_config.port)
        .await
        .map_err(|error| format!("Could not read trusted host key: {error}"))?;

    *progress = 82.0;
    set_progress(
        state,
        &job.id,
        "verifying",
        *progress,
        "Checking uploaded checksums",
    )
    .await;
    let job_id = job.id.clone();
    let artist = job.artist.clone();
    let album = job.album.clone();
    let files = processed.clone();
    let replaces_existing = job.replaces_album_id.is_some();
    let public_key_value = public_key.public_key.clone();
    let publish_result = tokio::task::spawn_blocking(move || {
        publish_album(
            &sftp_config,
            &private_key,
            &public_key_value,
            pinned_host_key.as_deref(),
            &job_id,
            &artist,
            &album,
            &files,
            replaces_existing,
        )
    })
    .await
    .map_err(|error| format!("SFTP worker failed: {error}"))?;

    let published = publish_result.map_err(|error| error.user_message())?;
    let published_path = published.album_path.clone();
    *progress = 94.0;
    set_progress(
        state,
        &job.id,
        "waiting_navidrome",
        *progress,
        "Waiting for Navidrome to index the album",
    )
    .await;

    if let Ok(client) = state.navidrome_client().await {
        let _ = client.start_scan().await;
        let mut visible = false;
        for attempt in 0..20 {
            tokio::time::sleep(Duration::from_millis(if attempt == 0 { 800 } else { 1500 })).await;
            match client.scan_status().await {
                Ok(true) => continue,
                Ok(false) => {
                    if let Ok(found) = client.search(&job.album).await {
                        visible = found.albums.iter().any(|candidate| {
                            candidate.name.eq_ignore_ascii_case(&job.album)
                                && candidate
                                    .artist
                                    .as_deref()
                                    .is_some_and(|name| name.eq_ignore_ascii_case(&job.artist))
                        });
                    }
                    if visible {
                        break;
                    }
                }
                Err(_) => break,
            }
        }
        if visible {
            set_progress(
                state,
                &job.id,
                "waiting_navidrome",
                99.0,
                "Indexed by Navidrome",
            )
            .await;
        }
    }
    let _ = tokio::fs::remove_dir_all(&workspace).await;
    Ok(published_path)
}

#[cfg(test)]
mod tests {
    use super::album_cover_url;

    #[test]
    fn album_downloads_prefer_the_catalogue_cover() {
        assert_eq!(
            album_cover_url(
                "https://catalogue/album-cover.jpg",
                "https://single/cover.jpg"
            ),
            "https://catalogue/album-cover.jpg"
        );
        assert_eq!(
            album_cover_url("", "https://fallback/cover.jpg"),
            "https://fallback/cover.jpg"
        );
    }
}
