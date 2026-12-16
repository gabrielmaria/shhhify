use serde::{Deserialize, Serialize};
use sqlx::Row;
use tokio::{sync::Semaphore, task::JoinSet};

use crate::{
    error::ApiError,
    navidrome::models::{AlbumSummary, Track},
    state::AppState,
};

use super::downloads::{self, DownloadAlbumResult, DownloadTrack};

pub const COMPLETE: &str = "complete";
pub const INCOMPLETE: &str = "incomplete";
pub const UNVERIFIED: &str = "unverified";

const CHECK_CONCURRENCY: usize = 4;
const CACHE_HOURS: i64 = 24;

/// Result of comparing an album in Navidrome with one exact release edition
/// from the album catalogue. The catalogue edition is the reference for
/// deciding whether every track of the album is present.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AlbumCompleteness {
    /// One of `complete`, `incomplete` or `unverified`.
    pub status: String,
    pub reason: String,
    pub canonical_collection_id: Option<String>,
    /// Present only when an incomplete album can be completed with one click.
    pub catalog_album: Option<DownloadAlbumResult>,
    pub owned_track_count: u32,
    pub expected_track_count: u32,
    #[serde(default)]
    pub missing_tracks: Vec<DownloadTrack>,
    pub checked_at: Option<String>,
}

impl AlbumCompleteness {
    fn unverified(reason: impl Into<String>, owned: u32, expected: u32) -> Self {
        Self {
            status: UNVERIFIED.into(),
            reason: reason.into(),
            canonical_collection_id: None,
            catalog_album: None,
            owned_track_count: owned,
            expected_track_count: expected,
            missing_tracks: Vec::new(),
            checked_at: None,
        }
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct IntegrityAlbum {
    #[serde(flatten)]
    pub album: AlbumSummary,
    pub completeness: AlbumCompleteness,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LibraryIntegrity {
    pub total: u32,
    pub complete: u32,
    pub incomplete: u32,
    pub unverified: u32,
    pub albums: Vec<IntegrityAlbum>,
}

/// Lowercase, drop punctuation and collapse whitespace. Used for artist and
/// album identities where "AC/DC" and "ACDC" should describe the same act.
pub fn normalize_identity(value: &str) -> String {
    let mut cleaned = String::with_capacity(value.len());
    let mut last_space = false;
    for character in value.trim().to_lowercase().chars() {
        if character.is_alphanumeric() {
            cleaned.push(character);
            last_space = false;
        } else if !last_space && !cleaned.is_empty() {
            cleaned.push(' ');
            last_space = true;
        }
    }
    let cleaned = cleaned.trim();
    let without_article = cleaned.strip_prefix("the ").unwrap_or(cleaned);
    without_article.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn bracket_is_ignorable(segment: &str) -> bool {
    let lower = segment.to_lowercase();
    lower.contains("remaster")
        || lower.contains("remastered")
        || lower.contains("album version")
        || lower.contains("single version")
        || lower.contains("explicit")
        || lower.contains("clean")
}

/// Normalise a track title while ignoring common edition suffixes such as
/// "(Remastered 2011)" and featured-artist credits. Different songs keep
/// different normalised titles.
pub fn normalize_title(value: &str) -> String {
    let lower = value.trim().to_lowercase();
    let mut without_brackets = String::with_capacity(lower.len());
    let mut depth = 0usize;
    let mut segment = String::new();
    for character in lower.chars() {
        match character {
            '(' | '[' => {
                if depth == 0 {
                    segment.clear();
                } else {
                    segment.push(character);
                }
                depth += 1;
            }
            ')' | ']' => {
                if depth > 0 {
                    depth -= 1;
                    if depth == 0 {
                        if !bracket_is_ignorable(&segment) && !segment.trim_start().starts_with("feat") {
                            without_brackets.push(' ');
                            without_brackets.push_str(&segment);
                            without_brackets.push(' ');
                        }
                        segment.clear();
                    } else {
                        segment.push(character);
                    }
                }
            }
            _ if depth > 0 => segment.push(character),
            _ => without_brackets.push(character),
        }
    }
    if depth > 0 {
        without_brackets.push_str(&segment);
    }

    let without_suffix = without_brackets
        .split(" - ")
        .enumerate()
        .filter(|(index, part)| {
            *index == 0
                || !(part.to_lowercase().contains("remaster")
                    || part.to_lowercase().contains("remastered"))
        })
        .map(|(_, part)| part)
        .collect::<Vec<_>>()
        .join(" ");

    let without_feat = without_suffix
        .split(" feat. ")
        .next()
        .unwrap_or(&without_suffix)
        .to_string();

    let mut cleaned = String::with_capacity(without_feat.len());
    let mut last_space = false;
    for character in without_feat.chars() {
        if character.is_alphanumeric() {
            cleaned.push(character);
            last_space = false;
        } else if !last_space && !cleaned.is_empty() {
            cleaned.push(' ');
            last_space = true;
        }
    }
    cleaned.trim().to_string()
}

fn durations_close(left: u64, right: u64) -> bool {
    if left == 0 || right == 0 {
        return true;
    }
    left.abs_diff(right) <= 12
}

fn owned_matches_expected(expected: &DownloadTrack, owned: &Track) -> bool {
    if normalize_title(&expected.title) == normalize_title(&owned.title) {
        return true;
    }
    let expected_title = normalize_title(&expected.title);
    let owned_title = normalize_title(&owned.title);
    let similar_title = !expected_title.is_empty()
        && !owned_title.is_empty()
        && (expected_title.contains(&owned_title) || owned_title.contains(&expected_title));
    let same_position = owned
        .disc_number
        .unwrap_or(1)
        .eq(&expected.disc_number)
        && owned.track.eq(&Some(expected.track_number));
    same_position
        && similar_title
        && durations_close(expected.duration, owned.duration.unwrap_or(0))
}

/// Expected catalogue tracks that are not present in Navidrome.
pub fn missing_expected_tracks(expected: &[DownloadTrack], owned: &[Track]) -> Vec<DownloadTrack> {
    expected
        .iter()
        .filter(|candidate| {
            !owned
                .iter()
                .any(|track| owned_matches_expected(candidate, track))
        })
        .cloned()
        .collect()
}

fn extra_owned_tracks<'a>(expected: &[DownloadTrack], owned: &'a [Track]) -> Vec<&'a Track> {
    owned
        .iter()
        .filter(|track| {
            !expected
                .iter()
                .any(|candidate| owned_matches_expected(candidate, track))
        })
        .collect()
}

/// Compare expected catalogue tracks with the tracks Navidrome shows.
/// Missing tracks without extra tracks mean an incomplete album. Missing and
/// extra tracks together usually mean a different edition, which is never
/// reported as incomplete automatically.
pub fn classify_tracks(expected: &[DownloadTrack], owned: &[Track]) -> AlbumCompleteness {
    let missing = missing_expected_tracks(expected, owned);
    if missing.is_empty() {
        return AlbumCompleteness {
            status: COMPLETE.into(),
            reason: String::new(),
            canonical_collection_id: None,
            catalog_album: None,
            owned_track_count: owned.len() as u32,
            expected_track_count: expected.len() as u32,
            missing_tracks: Vec::new(),
            checked_at: None,
        };
    }
    let extras = extra_owned_tracks(expected, owned);
    if !extras.is_empty() {
        return AlbumCompleteness::unverified(
            "The tracks in the library look like a different edition of this album.",
            owned.len() as u32,
            expected.len() as u32,
        );
    }
    AlbumCompleteness {
        status: INCOMPLETE.into(),
        reason: format!(
            "{} of {} catalogue tracks are missing from this album.",
            missing.len(),
            expected.len()
        ),
        canonical_collection_id: None,
        catalog_album: None,
        owned_track_count: owned.len() as u32,
        expected_track_count: expected.len() as u32,
        missing_tracks: missing,
        checked_at: None,
    }
}

async fn load_cached(
    state: &AppState,
    album_id: &str,
    force: bool,
) -> Option<AlbumCompleteness> {
    if force {
        return None;
    }
    let row = sqlx::query(
        "SELECT result_json FROM album_completeness
         WHERE album_id = ? AND checked_at >= datetime('now', ?)",
    )
    .bind(album_id)
    .bind(format!("-{CACHE_HOURS} hours"))
    .fetch_optional(&state.pool)
    .await
    .ok()??;
    let json: String = row.try_get("result_json").ok()?;
    serde_json::from_str(&json).ok()
}

async fn save_cached(
    state: &AppState,
    album: &AlbumSummary,
    result: &AlbumCompleteness,
) -> Result<(), ApiError> {
    let mut stored = result.clone();
    stored.checked_at = None;
    let json = serde_json::to_string(&stored)
        .map_err(|error| ApiError::internal("could not encode album completeness", error))?;
    sqlx::query(
        "INSERT INTO album_completeness (album_id, artist, album, result_json, checked_at)
         VALUES (?, ?, ?, ?, strftime('%Y-%m-%dT%H:%M:%fZ', 'now'))
         ON CONFLICT(album_id) DO UPDATE SET
           artist = excluded.artist,
           album = excluded.album,
           result_json = excluded.result_json,
           checked_at = excluded.checked_at",
    )
    .bind(&album.id)
    .bind(album.artist.as_deref().unwrap_or(""))
    .bind(&album.name)
    .bind(json)
    .execute(&state.pool)
    .await?;
    Ok(())
}

fn choose_catalog_album(
    candidates: &[DownloadAlbumResult],
    album: &AlbumSummary,
) -> Option<DownloadAlbumResult> {
    let artist = normalize_identity(album.artist.as_deref().unwrap_or(""));
    let name = normalize_identity(&album.name);
    let mut exact: Vec<&DownloadAlbumResult> = candidates
        .iter()
        .filter(|candidate| {
            normalize_identity(&candidate.artist) == artist && normalize_identity(&candidate.name) == name
        })
        .collect();
    if exact.is_empty() {
        return None;
    }
    exact.sort_by(|left, right| {
        let year_distance = |candidate: &DownloadAlbumResult| -> u32 {
            match (album.year, candidate.year) {
                (Some(owned), Some(found)) => owned.abs_diff(found),
                _ => 1000,
            }
        };
        year_distance(left)
            .cmp(&year_distance(right))
            .then_with(|| left.year.unwrap_or(9999).cmp(&right.year.unwrap_or(9999)))
            .then_with(|| {
                left.track_count
                    .unwrap_or(u32::MAX)
                    .cmp(&right.track_count.unwrap_or(u32::MAX))
            })
            .then_with(|| left.collection_id.cmp(&right.collection_id))
    });
    Some(exact[0].clone())
}

/// Check one library album. Cached results are reused for 24 hours unless
/// `force` is true. Catalogue lookup failures produce `unverified` instead of
/// blocking the library, and are not cached.
pub async fn check_album_with_tracks(
    state: &AppState,
    album: &AlbumSummary,
    owned_tracks: &[Track],
    force: bool,
) -> AlbumCompleteness {
    if let Some(cached) = load_cached(state, &album.id, force).await {
        return cached;
    }

    let owned_count = owned_tracks.len() as u32;

    // Albums downloaded by Shhhhify keep the exact catalogue release that was
    // checked at download time. That stored snapshot is the reference from
    // then on, so later catalogue changes cannot make a good album look
    // incomplete or silently switch it to another edition.
    if let Ok(Some(row)) = sqlx::query(
        "SELECT collection_id, artist, album, year, cover_url, tracks_json
         FROM download_jobs
         WHERE status = 'completed' AND collection_id IS NOT NULL
           AND artist = ? COLLATE NOCASE AND album = ? COLLATE NOCASE
         ORDER BY updated_at DESC LIMIT 1",
    )
    .bind(album.artist.as_deref().unwrap_or(""))
    .bind(&album.name)
    .fetch_optional(&state.pool)
    .await
    {
        if let (Ok(collection_id), Ok(tracks_json)) = (
            row.try_get::<String, _>("collection_id"),
            row.try_get::<String, _>("tracks_json"),
        ) {
            if let Ok(expected) = serde_json::from_str::<Vec<DownloadTrack>>(&tracks_json) {
                if !expected.is_empty() {
                    let mut result = classify_tracks(&expected, owned_tracks);
                    result.expected_track_count = expected.len() as u32;
                    result.canonical_collection_id = Some(collection_id.clone());
                    if result.status == INCOMPLETE {
                        result.catalog_album = Some(DownloadAlbumResult {
                            collection_id,
                            name: row.try_get("album").unwrap_or_else(|_| album.name.clone()),
                            artist: row
                                .try_get("artist")
                                .unwrap_or_else(|_| album.artist.clone().unwrap_or_default()),
                            artwork_url: row.try_get("cover_url").unwrap_or_default(),
                            year: row
                                .try_get::<Option<i64>, _>("year")
                                .ok()
                                .flatten()
                                .and_then(|value| u32::try_from(value).ok()),
                            track_count: Some(expected.len() as u32),
                            genre: String::new(),
                        });
                    } else {
                        result.catalog_album = None;
                    }
                    let _ = save_cached(state, album, &result).await;
                    return result;
                }
            }
        }
    }

    let term = format!(
        "{} {}",
        album.artist.as_deref().unwrap_or(""),
        album.name
    );
    let search = match downloads::search(state, &term, "albums").await {
        Ok(results) => results,
        Err(_) => {
            return AlbumCompleteness::unverified(
                "The album catalogue could not be checked right now.",
                owned_count,
                0,
            );
        }
    };

    let Some(candidate) = choose_catalog_album(&search.albums, album) else {
        let result = AlbumCompleteness::unverified(
            "No exact edition of this album was found in the catalogue.",
            owned_count,
            0,
        );
        let _ = save_cached(state, album, &result).await;
        return result;
    };

    let detail = match downloads::album_detail(state, &candidate.collection_id).await {
        Ok(detail) => detail,
        Err(_) => {
            return AlbumCompleteness::unverified(
                "The album catalogue could not be checked right now.",
                owned_count,
                0,
            );
        }
    };

    let mut result = classify_tracks(&detail.tracks, owned_tracks);
    let expected_count = detail.tracks.len() as u32;
    result.expected_track_count = expected_count;
    result.canonical_collection_id = Some(candidate.collection_id.clone());

    if result.status == COMPLETE {
        result.reason = String::new();
        result.catalog_album = None;
    } else if result.status == INCOMPLETE {
        result.catalog_album = Some(candidate);
        result.reason = format!(
            "{} of {} catalogue tracks are missing from this album.",
            result.missing_tracks.len(),
            expected_count
        );
    } else {
        result.catalog_album = None;
    }

    let _ = save_cached(state, album, &result).await;
    result
}

pub async fn check_album(
    state: &AppState,
    album: &AlbumSummary,
    force: bool,
) -> AlbumCompleteness {
    if let Some(cached) = load_cached(state, &album.id, force).await {
        return cached;
    }
    let Ok(client) = state.navidrome_client().await else {
        return AlbumCompleteness::unverified(
            "Navidrome is not connected, so this album could not be checked.",
            album.song_count.unwrap_or(0),
            0,
        );
    };
    match client.get_album(&album.id).await {
        Ok(detail) => check_album_with_tracks(state, &detail.album, &detail.tracks, force).await,
        Err(_) => AlbumCompleteness::unverified(
            "Navidrome could not return this album's track list.",
            album.song_count.unwrap_or(0),
            0,
        ),
    }
}

/// Drop cached completeness for an album identity after a download, replace
/// or removal so the next view checks the new state immediately.
pub async fn invalidate_identity(
    pool: &sqlx::SqlitePool,
    artist: &str,
    album: &str,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "DELETE FROM album_completeness
         WHERE artist = ? COLLATE NOCASE AND album = ? COLLATE NOCASE",
    )
    .bind(artist)
    .bind(album)
    .execute(pool)
    .await?;
    Ok(())
}

pub async fn library_integrity(
    state: &AppState,
    refresh: bool,
) -> Result<LibraryIntegrity, ApiError> {
    let client = state.navidrome_client().await?;
    let albums = client
        .get_album_list("alphabeticalByName", 500, 0)
        .await
        .map_err(ApiError::from_nav)?;
    let semaphore = std::sync::Arc::new(Semaphore::new(CHECK_CONCURRENCY));
    let mut tasks = JoinSet::new();
    for album in albums {
        let state = state.clone();
        let permit = semaphore
            .clone()
            .acquire_owned()
            .await
            .map_err(|error| ApiError::internal("integrity worker", error))?;
        tasks.spawn(async move {
            let _permit = permit;
            let completeness = check_album(&state, &album, refresh).await;
            IntegrityAlbum { album, completeness }
        });
    }
    let mut entries: Vec<IntegrityAlbum> = Vec::new();
    while let Some(joined) = tasks.join_next().await {
        if let Ok(entry) = joined {
            entries.push(entry);
        }
    }
    entries.sort_by(|left, right| {
        left.album
            .artist
            .as_deref()
            .unwrap_or("")
            .to_lowercase()
            .cmp(&right.album.artist.as_deref().unwrap_or("").to_lowercase())
            .then_with(|| left.album.name.to_lowercase().cmp(&right.album.name.to_lowercase()))
    });
    let complete = entries
        .iter()
        .filter(|entry| entry.completeness.status == COMPLETE)
        .count() as u32;
    let incomplete = entries
        .iter()
        .filter(|entry| entry.completeness.status == INCOMPLETE)
        .count() as u32;
    let unverified = entries
        .iter()
        .filter(|entry| entry.completeness.status == UNVERIFIED)
        .count() as u32;
    Ok(LibraryIntegrity {
        total: entries.len() as u32,
        complete,
        incomplete,
        unverified,
        albums: entries,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn expected(track_number: u32, title: &str) -> DownloadTrack {
        DownloadTrack {
            title: title.into(),
            artist: "Artist".into(),
            track_number,
            disc_number: 1,
            duration: 200,
        }
    }

    fn owned(track_number: Option<u32>, title: &str) -> Track {
        Track {
            id: format!("track-{track_number:?}-{title}"),
            title: title.into(),
            track: track_number,
            disc_number: Some(1),
            duration: Some(200),
            ..Track::default()
        }
    }

    #[test]
    fn complete_when_every_catalogue_track_is_present() {
        let result = classify_tracks(
            &[expected(1, "Opening"), expected(2, "Closing")],
            &[owned(Some(1), "Opening"), owned(Some(2), "Closing")],
        );
        assert_eq!(result.status, COMPLETE);
        assert!(result.missing_tracks.is_empty());
    }

    #[test]
    fn incomplete_with_missing_track_name() {
        let result = classify_tracks(
            &[expected(1, "Opening"), expected(2, "Closing")],
            &[owned(Some(1), "Opening")],
        );
        assert_eq!(result.status, INCOMPLETE);
        assert_eq!(result.missing_tracks.len(), 1);
        assert_eq!(result.missing_tracks[0].title, "Closing");
    }

    #[test]
    fn different_edition_is_not_called_incomplete() {
        let result = classify_tracks(
            &[expected(1, "Opening"), expected(2, "Closing")],
            &[owned(Some(1), "Opening"), owned(Some(2), "Regional bonus")],
        );
        assert_eq!(result.status, UNVERIFIED);
    }

    #[test]
    fn remaster_suffix_does_not_hide_a_match() {
        let result = classify_tracks(
            &[expected(1, "Opening")],
            &[owned(None, "Opening (Remastered 2011)")],
        );
        assert_eq!(result.status, COMPLETE);
    }
}
