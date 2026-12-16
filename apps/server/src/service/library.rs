use std::{collections::HashMap, sync::Arc};

use axum::Json;
use tokio::{sync::Semaphore, task::JoinSet};

use crate::{
    error::ApiError,
    navidrome::{
        NavidromeClient,
        models::{
            AlbumDetail, AlbumSummary, ArtistDetail, ArtistInfo, ArtistSummary, LibraryOverview,
            PlaylistDetail, PlaylistSummary, SearchResults, Track,
        },
    },
    state::AppState,
};

const ALBUM_LOOKUP_CONCURRENCY: usize = 8;

/// Make the album cover the single source of truth for every track on it.
/// Per-track artwork ids from Navidrome can differ from the album cover, which
/// made the same song show different images across pages and the player.
pub async fn sync_track_artwork(
    client: &NavidromeClient,
    tracks: &mut [Track],
    known_albums: &[AlbumSummary],
) {
    let mut covers: HashMap<String, Option<String>> = known_albums
        .iter()
        .map(|album| (album.id.clone(), album.cover_art.clone()))
        .collect();

    let mut missing: Vec<String> = tracks
        .iter()
        .filter_map(|track| track.album_id.clone())
        .filter(|album_id| !album_id.is_empty() && !covers.contains_key(album_id))
        .collect();
    missing.sort();
    missing.dedup();

    if !missing.is_empty() {
        let semaphore = Arc::new(Semaphore::new(ALBUM_LOOKUP_CONCURRENCY));
        let mut lookups = JoinSet::new();
        for album_id in missing {
            let client = client.clone();
            let semaphore = semaphore.clone();
            lookups.spawn(async move {
                let Ok(_permit) = semaphore.acquire_owned().await else {
                    return (album_id, None);
                };
                match client.get_album(&album_id).await {
                    Ok(detail) => (album_id, Some(detail.album.cover_art)),
                    Err(_) => (album_id, None),
                }
            });
        }
        while let Some(result) = lookups.join_next().await {
            if let Ok((album_id, Some(cover))) = result {
                covers.entry(album_id).or_insert(cover);
            }
        }
    }

    for track in tracks.iter_mut() {
        let Some(album_id) = track.album_id.as_deref() else {
            continue;
        };
        if let Some(cover) = covers.get(album_id) {
            track.cover_art = cover.clone();
        }
    }
}

fn checked_id(id: &str) -> Result<&str, ApiError> {
    let id = id.trim();
    if id.is_empty() || id.chars().count() > 256 || id.chars().any(char::is_control) {
        return Err(ApiError::validation(
            "That library item identifier is not valid.",
        ));
    }
    Ok(id)
}

pub async fn overview(state: &AppState) -> Result<Json<LibraryOverview>, ApiError> {
    let client = state.navidrome_client().await?;
    client
        .overview()
        .await
        .map(Json)
        .map_err(ApiError::from_nav)
}

pub async fn artists(state: &AppState) -> Result<Json<Vec<ArtistSummary>>, ApiError> {
    let client = state.navidrome_client().await?;
    client
        .get_artists()
        .await
        .map(Json)
        .map_err(ApiError::from_nav)
}

fn comparable_name(name: &str) -> String {
    let lowered = name.trim().to_lowercase();
    let without_article = lowered.strip_prefix("the ").unwrap_or(&lowered);
    without_article
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

fn decode_html_entities(text: &str) -> String {
    text.replace("&nbsp;", " ")
        .replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&apos;", "'")
        .replace("&#x27;", "'")
        .replace("&rsquo;", "’")
        .replace("&lsquo;", "‘")
        .replace("&ldquo;", "“")
        .replace("&rdquo;", "”")
        .replace("&ndash;", "–")
        .replace("&mdash;", "—")
}

/// Navidrome/Las.fm biographies arrive as small HTML fragments. The artist
/// page renders plain text, so strip tags, decode common entities and collapse
/// whitespace before truncating on a character boundary.
fn plain_text_biography(raw: &str) -> Option<String> {
    let mut stripped = String::with_capacity(raw.len());
    let mut in_tag = false;
    for character in raw.chars() {
        match character {
            '<' => {
                in_tag = true;
                if !stripped.ends_with(' ') {
                    stripped.push(' ');
                }
            }
            '>' if in_tag => in_tag = false,
            _ if in_tag => {}
            '\n' | '\r' | '\t' => stripped.push(' '),
            _ => stripped.push(character),
        }
    }
    let decoded = decode_html_entities(&stripped);
    let collapsed = decoded.split_whitespace().collect::<Vec<_>>().join(" ");
    if collapsed.is_empty() {
        return None;
    }
    const MAX_CHARS: usize = 1400;
    if collapsed.chars().count() <= MAX_CHARS {
        Some(collapsed)
    } else {
        let mut shortened: String = collapsed.chars().take(MAX_CHARS).collect();
        shortened.push('…');
        Some(shortened)
    }
}

fn local_similar_artists(
    similar: &[ArtistSummary],
    local: &[ArtistSummary],
    current_id: &str,
) -> Vec<ArtistSummary> {
    let mut seen = std::collections::HashSet::new();
    seen.insert(current_id.to_string());
    let mut result = Vec::new();
    for candidate in similar {
        let local_match = local.iter().find(|artist| {
            artist.id == candidate.id
                || comparable_name(&artist.name) == comparable_name(&candidate.name)
        });
        let Some(artist) = local_match else {
            continue;
        };
        if artist.id == current_id || !seen.insert(artist.id.clone()) {
            continue;
        }
        result.push(artist.clone());
        if result.len() >= 8 {
            break;
        }
    }
    result
}

fn fill_track_artwork(tracks: &mut [Track], albums: &[AlbumSummary]) {
    for track in tracks {
        if track.cover_art.is_some() {
            continue;
        }
        let album_cover = track
            .album_id
            .as_deref()
            .and_then(|album_id| albums.iter().find(|album| album.id == album_id))
            .and_then(|album| album.cover_art.clone());
        track.cover_art = album_cover;
    }
}

fn clean_top_tracks(mut tracks: Vec<Track>, albums: &[AlbumSummary]) -> Vec<Track> {
    let mut seen = std::collections::HashSet::new();
    tracks.retain(|track| seen.insert(track.id.clone()));
    tracks.truncate(5);
    fill_track_artwork(&mut tracks, albums);
    tracks
}

/// When Navidrome has no top-song data (for example after a fresh scan) use a
/// few tracks from the newest albums, ordered by their local play counts, so
/// the Popular section and Play button still work.
async fn fallback_top_tracks(client: &NavidromeClient, albums: &[AlbumSummary]) -> Vec<Track> {
    let mut newest: Vec<&AlbumSummary> = albums.iter().collect();
    newest.sort_by(|left, right| {
        right
            .year
            .unwrap_or(0)
            .cmp(&left.year.unwrap_or(0))
            .then_with(|| left.name.cmp(&right.name))
    });
    let mut collected = Vec::new();
    for album in newest.into_iter().take(3) {
        let Ok(detail) = client.get_album(&album.id).await else {
            continue;
        };
        let mut tracks = detail.tracks;
        let seed = AlbumSummary {
            cover_art: album.cover_art.clone(),
            ..album.clone()
        };
        fill_track_artwork(&mut tracks, std::slice::from_ref(&seed));
        collected.extend(tracks);
    }
    collected.sort_by(|left, right| {
        right
            .play_count
            .unwrap_or(0)
            .cmp(&left.play_count.unwrap_or(0))
    });
    clean_top_tracks(collected, albums)
}

pub async fn artist(state: &AppState, id: &str) -> Result<Json<ArtistDetail>, ApiError> {
    let id = checked_id(id)?;
    let client = state.navidrome_client().await?;
    let mut detail = client.get_artist(id).await.map_err(ApiError::from_nav)?;
    let artist_name = detail.artist.name.clone();

    let (top_result, info_result, local_result) = tokio::join!(
        client.get_top_songs(&artist_name, 5),
        client.get_artist_info(&detail.artist.id, 10),
        client.get_artists(),
    );

    let info = info_result.unwrap_or_else(|error| {
        tracing::debug!(code = ?error, "Artist info unavailable");
        ArtistInfo::default()
    });
    detail.biography = info.biography.as_deref().and_then(plain_text_biography);
    let local_artists = local_result.unwrap_or_else(|error| {
        tracing::debug!(code = ?error, "Local artists unavailable for similar-artist matching");
        Vec::new()
    });
    detail.similar_artists =
        local_similar_artists(&info.similar_artists, &local_artists, &detail.artist.id);

    match top_result {
        Ok(tracks) if !tracks.is_empty() => {
            detail.top_tracks = clean_top_tracks(tracks, &detail.albums);
        }
        Ok(_) => {
            detail.top_tracks = fallback_top_tracks(&client, &detail.albums).await;
        }
        Err(error) => {
            tracing::debug!(code = ?error, "Top songs unavailable; using album tracks");
            detail.top_tracks = fallback_top_tracks(&client, &detail.albums).await;
        }
    }

    Ok(Json(detail))
}

pub async fn albums(
    state: &AppState,
    sort: Option<&str>,
) -> Result<Json<Vec<crate::navidrome::models::AlbumSummary>>, ApiError> {
    let list_type = match sort.unwrap_or("name") {
        "name" => "alphabeticalByName",
        "newest" => "newest",
        "recent" => "recent",
        "frequent" => "frequent",
        _ => {
            return Err(ApiError::validation(
                "Sort must be one of: name, newest, recent, frequent.",
            ));
        }
    };
    let client = state.navidrome_client().await?;
    client
        .get_album_list(list_type, 500, 0)
        .await
        .map(Json)
        .map_err(ApiError::from_nav)
}

pub async fn album(state: &AppState, id: &str) -> Result<Json<AlbumDetail>, ApiError> {
    let id = checked_id(id)?;
    let client = state.navidrome_client().await?;
    let mut detail = client.get_album(id).await.map_err(ApiError::from_nav)?;
    let albums = [detail.album.clone()];
    sync_track_artwork(&client, &mut detail.tracks, &albums).await;
    detail.completeness = Some(
        super::completeness::check_album_with_tracks(state, &detail.album, &detail.tracks, false)
            .await,
    );
    Ok(Json(detail))
}

pub async fn playlists(state: &AppState) -> Result<Json<Vec<PlaylistSummary>>, ApiError> {
    let client = state.navidrome_client().await?;
    client
        .get_playlists()
        .await
        .map(Json)
        .map_err(ApiError::from_nav)
}

pub async fn playlist(state: &AppState, id: &str) -> Result<Json<PlaylistDetail>, ApiError> {
    let id = checked_id(id)?;
    let client = state.navidrome_client().await?;
    let mut detail = client.get_playlist(id).await.map_err(ApiError::from_nav)?;
    sync_track_artwork(&client, &mut detail.tracks, &[]).await;
    Ok(Json(detail))
}

pub async fn search(state: &AppState, q: &str) -> Result<Json<SearchResults>, ApiError> {
    let term = q.trim();
    if term.is_empty() {
        return Ok(Json(SearchResults {
            query: String::new(),
            artists: Vec::new(),
            albums: Vec::new(),
            tracks: Vec::new(),
        }));
    }
    if term.chars().count() > 200 || term.chars().any(|character| character == '\0') {
        return Err(ApiError::validation("Search terms are too long."));
    }
    let client = state.navidrome_client().await?;
    let mut results = client.search(term).await.map_err(ApiError::from_nav)?;
    let albums = results.albums.clone();
    sync_track_artwork(&client, &mut results.tracks, &albums).await;
    Ok(Json(results))
}
