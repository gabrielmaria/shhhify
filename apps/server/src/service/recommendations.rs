use std::collections::{HashMap, HashSet};

use serde::Serialize;
use sqlx::Row;

use crate::{
    error::ApiError,
    navidrome::models::{AlbumSummary, ArtistSummary, Track},
    state::AppState,
};

use super::downloads::DownloadAlbumResult;

/// An album from the external catalogue proposed by Discover. Downloads are
/// always whole albums: the status and action describe what a single click
/// does, never an individual track.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DiscoverSuggestion {
    #[serde(flatten)]
    pub album: DownloadAlbumResult,
    /// `missing`, `incomplete` or `downloading`.
    pub status: String,
    pub reason: String,
    pub library_album_id: Option<String>,
    #[serde(default)]
    pub missing_track_count: u32,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DiscoverSection {
    pub id: String,
    pub eyebrow: String,
    pub title: String,
    pub note: String,
    pub albums: Vec<AlbumSummary>,
    pub artists: Vec<ArtistSummary>,
    pub tracks: Vec<Track>,
    #[serde(default)]
    pub suggestions: Vec<DiscoverSuggestion>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DiscoverResult {
    pub personalized: bool,
    pub top_genres: Vec<String>,
    pub sections: Vec<DiscoverSection>,
}

fn norm(value: &str) -> String {
    value.trim().to_lowercase()
}

fn sorted_scores(scores: &HashMap<String, f64>, minimum: f64) -> Vec<(String, f64)> {
    let mut items: Vec<(String, f64)> = scores
        .iter()
        .filter(|(_, score)| **score > minimum)
        .map(|(key, score)| (key.clone(), *score))
        .collect();
    items.sort_by(|left, right| {
        right
            .1
            .total_cmp(&left.1)
            .then_with(|| left.0.cmp(&right.0))
    });
    items
}

fn dedupe_albums(albums: Vec<AlbumSummary>, limit: usize) -> Vec<AlbumSummary> {
    let mut seen = HashSet::new();
    albums
        .into_iter()
        .filter(|album| seen.insert(album.id.clone()))
        .take(limit)
        .collect()
}

fn genre_matches(candidate: &str, wanted: &str) -> bool {
    let left: HashSet<String> = candidate
        .to_lowercase()
        .split(|character: char| !character.is_alphanumeric())
        .filter(|word| word.len() > 2)
        .map(str::to_string)
        .collect();
    let right: HashSet<String> = wanted
        .to_lowercase()
        .split(|character: char| !character.is_alphanumeric())
        .filter(|word| word.len() > 2)
        .map(str::to_string)
        .collect();
    !left.is_empty() && !left.is_disjoint(&right)
}

fn album_identity_key(artist: &str, name: &str) -> String {
    format!(
        "{}|{}",
        super::completeness::normalize_identity(artist),
        super::completeness::normalize_identity(name)
    )
}

struct ActiveDownload {
    collection_id: Option<String>,
    identity: String,
}

async fn active_downloads(pool: &sqlx::SqlitePool) -> Vec<ActiveDownload> {
    let rows = sqlx::query(
        "SELECT collection_id, artist, album FROM download_jobs
         WHERE status IN ('queued','downloading','processing','transferring','verifying','waiting_navidrome')",
    )
    .fetch_all(pool)
    .await
    .unwrap_or_default();
    rows.into_iter()
        .map(|row| ActiveDownload {
            collection_id: row.try_get("collection_id").ok().flatten(),
            identity: album_identity_key(
                &row.try_get::<String, _>("artist").unwrap_or_default(),
                &row.try_get::<String, _>("album").unwrap_or_default(),
            ),
        })
        .collect()
}

/// Turn one catalogue result into a one-click album suggestion, or drop it
/// when the album is already complete or cannot be safely offered.
#[allow(clippy::too_many_arguments)]
async fn suggest_album(
    state: &AppState,
    candidate: DownloadAlbumResult,
    reason: String,
    owned: &[AlbumSummary],
    active: &[ActiveDownload],
    seen_collections: &mut HashSet<String>,
    seen_identities: &mut HashSet<String>,
) -> Option<DiscoverSuggestion> {
    if candidate.track_count == Some(1) {
        // Singles are loose tracks. Discovery only proposes whole albums/EPs.
        return None;
    }
    let identity = album_identity_key(&candidate.artist, &candidate.name);
    let collection_id = candidate.collection_id.clone();
    if !seen_identities.insert(identity.clone()) {
        return None;
    }
    if active.iter().any(|job| {
        job.collection_id.as_deref() == Some(collection_id.as_str()) || job.identity == identity
    }) {
        if !seen_collections.insert(collection_id) {
            return None;
        }
        return Some(DiscoverSuggestion {
            album: candidate,
            status: "downloading".into(),
            reason,
            library_album_id: None,
            missing_track_count: 0,
        });
    }

    let wanted_artist = super::completeness::normalize_identity(&candidate.artist);
    let owned_album = owned.iter().find(|album| {
        super::completeness::normalize_identity(album.artist.as_deref().unwrap_or(""))
            == wanted_artist
            && super::completeness::normalize_identity(&album.name)
                == super::completeness::normalize_identity(&candidate.name)
    });

    if let Some(owned_album) = owned_album {
        let completeness = super::completeness::check_album(state, owned_album, false).await;
        match completeness.status.as_str() {
            super::completeness::INCOMPLETE => {
                let Some(canonical) = completeness.catalog_album.clone() else {
                    return None;
                };
                if !seen_collections.insert(canonical.collection_id.clone()) {
                    return None;
                }
                return Some(DiscoverSuggestion {
                    album: canonical,
                    status: "incomplete".into(),
                    reason,
                    library_album_id: Some(owned_album.id.clone()),
                    missing_track_count: completeness.missing_tracks.len() as u32,
                });
            }
            _ => return None,
        }
    }

    if !seen_collections.insert(collection_id) {
        return None;
    }
    Some(DiscoverSuggestion {
        album: candidate,
        status: "missing".into(),
        reason,
        library_album_id: None,
        missing_track_count: 0,
    })
}

/// Build deterministic recommendations from library metadata, Navidrome play
/// counts and this app's local listening history. No external model is needed.
pub async fn discover(state: &AppState) -> Result<DiscoverResult, ApiError> {
    let client = state.navidrome_client().await?;
    let (overview_result, catalog_result) = tokio::join!(
        client.overview(),
        client.get_album_list("alphabeticalByName", 500, 0)
    );
    let overview = overview_result.map_err(ApiError::from_nav)?;
    let mut catalog = catalog_result.unwrap_or_default();
    if catalog.is_empty() {
        catalog = overview
            .newest
            .iter()
            .chain(overview.frequent.iter())
            .chain(overview.recent.iter())
            .cloned()
            .collect();
    }
    let mut seen = HashSet::new();
    catalog.retain(|album| seen.insert(album.id.clone()));

    let mut artist_scores: HashMap<String, f64> = HashMap::new();
    let mut genre_scores: HashMap<String, f64> = HashMap::new();
    let mut genre_labels: HashMap<String, String> = HashMap::new();

    for album in &overview.frequent {
        let plays = album.play_count.unwrap_or(0) as f64;
        let weight = plays.sqrt().max(0.25);
        if let Some(artist) = &album.artist {
            *artist_scores.entry(norm(artist)).or_default() += weight * 0.5;
        }
        if let Some(genre) = &album.genre {
            if !genre.trim().is_empty() {
                genre_labels
                    .entry(norm(genre))
                    .or_insert_with(|| genre.clone());
                *genre_scores.entry(norm(genre)).or_default() += weight;
            }
        }
    }

    // Local playback events (play/complete positive, skip negative).
    let rows = sqlx::query(
        "SELECT artist, album,
                SUM(CASE event WHEN 'play' THEN 1.0 WHEN 'complete' THEN 1.5 WHEN 'skip' THEN -0.65 ELSE 0 END) AS score
         FROM playback_events
         WHERE created_at >= datetime('now', '-90 days')
         GROUP BY artist, album",
    )
    .fetch_all(&state.pool)
    .await?;
    let mut played_albums: HashSet<String> = HashSet::new();
    let mut played_artists: HashMap<String, f64> = HashMap::new();
    let mut found_signal = catalog
        .iter()
        .any(|album| album.play_count.unwrap_or(0) > 0)
        || !overview.frequent.is_empty()
            && overview
                .frequent
                .iter()
                .any(|album| album.play_count.unwrap_or(0) > 0);

    for row in rows {
        let artist: String = row.get("artist");
        let album: String = row.get("album");
        let score: f64 = row.try_get("score").unwrap_or(0.0);
        if score.abs() > 0.01 {
            found_signal = true;
        }
        let weight = score.max(0.0);
        if weight > 0.0 {
            *played_artists.entry(norm(&artist)).or_default() += weight;
            *artist_scores.entry(norm(&artist)).or_default() += weight * 0.6;
        }
        if let Some(catalog_album) = catalog.iter().find(|candidate| {
            candidate
                .artist
                .as_deref()
                .is_some_and(|name| name.eq_ignore_ascii_case(&artist))
                && candidate.name.eq_ignore_ascii_case(&album)
        }) {
            played_albums.insert(catalog_album.id.clone());
            if let Some(genre) = &catalog_album.genre {
                if !genre.trim().is_empty() {
                    genre_labels
                        .entry(norm(genre))
                        .or_insert_with(|| genre.clone());
                    *genre_scores.entry(norm(genre)).or_default() += weight.max(0.2);
                }
            }
        }
    }
    for (key, value) in &mut artist_scores {
        if let Some(local) = played_artists.get(key) {
            *value += local * 0.4;
        }
    }

    let top_genre_keys: Vec<String> = sorted_scores(&genre_scores, 0.0)
        .into_iter()
        .take(4)
        .map(|(key, _)| key)
        .collect();
    let top_genres: Vec<String> = top_genre_keys
        .iter()
        .filter_map(|key| genre_labels.get(key).cloned())
        .collect();
    let top_genre_keys_set: HashSet<String> = top_genre_keys.iter().cloned().collect();

    // Seeds for external discovery. With no listening history yet, the
    // library's own genres and artists still provide a useful starting point.
    let discovery_genres: Vec<String> = if !top_genres.is_empty() {
        top_genres.clone()
    } else {
        let mut counts: HashMap<String, (String, usize)> = HashMap::new();
        for album in &catalog {
            if let Some(genre) = album.genre.as_deref().map(str::trim).filter(|g| !g.is_empty()) {
                let entry = counts.entry(norm(genre)).or_insert_with(|| (genre.to_string(), 0));
                entry.1 += 1;
            }
        }
        let mut ranked: Vec<(String, usize)> = counts
            .into_values()
            .map(|(label, count)| (label, count))
            .collect();
        ranked.sort_by(|left, right| right.1.cmp(&left.1).then_with(|| left.0.cmp(&right.0)));
        ranked.into_iter().take(3).map(|(label, _)| label).collect()
    };
    let mut top_artist_labels: Vec<String> = Vec::new();
    for (key, _) in sorted_scores(&artist_scores, 0.0) {
        if let Some(label) = catalog.iter().find_map(|album| {
            album
                .artist
                .as_deref()
                .filter(|artist| norm(artist) == key)
                .map(str::to_string)
        }) {
            if !top_artist_labels
                .iter()
                .any(|existing| norm(existing) == norm(&label))
            {
                top_artist_labels.push(label);
            }
        }
        if top_artist_labels.len() >= 3 {
            break;
        }
    }
    if top_artist_labels.is_empty() {
        for album in catalog.iter().take(12) {
            if let Some(artist) = album.artist.as_deref() {
                if !top_artist_labels
                    .iter()
                    .any(|existing| norm(existing) == norm(artist))
                {
                    top_artist_labels.push(artist.to_string());
                }
            }
            if top_artist_labels.len() >= 2 {
                break;
            }
        }
    }
    let top_artist_key = played_artists
        .iter()
        .max_by(|left, right| left.1.total_cmp(right.1))
        .map(|(key, _)| key.clone())
        .or_else(|| {
            artist_scores
                .iter()
                .max_by(|left, right| left.1.total_cmp(right.1))
                .map(|(key, _)| key.clone())
        });

    let recent_ids: HashSet<String> = overview
        .recent
        .iter()
        .map(|album| album.id.clone())
        .collect();
    let frequent_ids: HashSet<String> = overview
        .frequent
        .iter()
        .map(|album| album.id.clone())
        .collect();

    let score_album = |album: &AlbumSummary| -> f64 {
        let genre_score = album
            .genre
            .as_deref()
            .and_then(|genre| genre_scores.get(&norm(genre)))
            .copied()
            .unwrap_or(0.0);
        let artist_score = album
            .artist
            .as_deref()
            .and_then(|artist| artist_scores.get(&norm(artist)))
            .copied()
            .unwrap_or(0.0);
        let freshness = if played_albums.contains(&album.id) || recent_ids.contains(&album.id) {
            0.0
        } else {
            1.1
        };
        let popularity = if frequent_ids.contains(&album.id) {
            0.35
        } else {
            0.0
        };
        genre_score * 1.2 + artist_score * 0.55 + freshness + popularity
    };

    let mut ranked_catalog = catalog.clone();
    ranked_catalog.sort_by(|left, right| {
        score_album(right)
            .total_cmp(&score_album(left))
            .then_with(|| left.name.cmp(&right.name))
    });

    let mut sections: Vec<DiscoverSection> = Vec::new();

    // True discovery: albums from the catalogue that are not complete in the
    // library yet. Everything here is album-level so one click always means
    // one complete album download.
    let active = active_downloads(&state.pool).await;
    let mut seen_suggestions: HashSet<String> = HashSet::new();
    let mut seen_suggestion_identities: HashSet<String> = HashSet::new();

    let mut artist_suggestions: Vec<DiscoverSuggestion> = Vec::new();
    for artist in top_artist_labels.iter().take(2) {
        if artist_suggestions.len() >= 6 {
            break;
        }
        let Ok(results) = super::downloads::search(state, artist, "albums").await else {
            continue;
        };
        for candidate in results.albums {
            if artist_suggestions.len() >= 6 {
                break;
            }
            if norm(&candidate.artist) != norm(artist) {
                continue;
            }
            let reason = if found_signal {
                format!("More from {artist}, an artist you listen to")
            } else {
                format!("More from {artist}, already in your library")
            };
            if let Some(suggestion) = suggest_album(
                state,
                candidate,
                reason,
                &catalog,
                &active,
                &mut seen_suggestions,
                &mut seen_suggestion_identities,
            )
            .await
            {
                artist_suggestions.push(suggestion);
            }
        }
    }
    if !artist_suggestions.is_empty() {
        let artist_names: Vec<String> = top_artist_labels.iter().take(2).cloned().collect();
        sections.push(DiscoverSection {
            id: "outside-artists".into(),
            eyebrow: "New to your library".into(),
            title: "More from artists you play".into(),
            note: format!(
                "Albums by {} that are not complete in Navidrome yet. One click downloads the whole album.",
                artist_names.join(" and ")
            ),
            albums: Vec::new(),
            artists: Vec::new(),
            tracks: Vec::new(),
            suggestions: artist_suggestions,
        });
    }

    let mut genre_suggestions: Vec<DiscoverSuggestion> = Vec::new();
    for genre in discovery_genres.iter().take(2) {
        if genre_suggestions.len() >= 6 {
            break;
        }
        let Ok(results) = super::downloads::search(state, genre, "albums").await else {
            continue;
        };
        for candidate in results.albums {
            if genre_suggestions.len() >= 6 {
                break;
            }
            if !genre_matches(&candidate.genre, genre) {
                continue;
            }
            let reason = if found_signal {
                format!("Because {genre} is part of your listening")
            } else {
                format!("A {genre} album to explore from your library's genres")
            };
            if let Some(suggestion) = suggest_album(
                state,
                candidate,
                reason,
                &catalog,
                &active,
                &mut seen_suggestions,
                &mut seen_suggestion_identities,
            )
            .await
            {
                genre_suggestions.push(suggestion);
            }
        }
    }
    if !genre_suggestions.is_empty() {
        sections.push(DiscoverSection {
            id: "outside-genres".into(),
            eyebrow: "Outside your library".into(),
            title: "New albums in your lanes".into(),
            note: "Catalogue albums matched to the genres you listen to. Every download is the complete album."
                .into(),
            albums: Vec::new(),
            artists: Vec::new(),
            tracks: Vec::new(),
            suggestions: genre_suggestions,
        });
    }

    if found_signal {
        // Daily Mix: interleave a few tracks from the best-fitting albums.
        let mix_albums: Vec<AlbumSummary> = ranked_catalog
            .iter()
            .filter(|album| {
                album
                    .genre
                    .as_deref()
                    .is_some_and(|genre| top_genre_keys_set.contains(&norm(genre)))
                    || album.artist.as_deref().is_some_and(|artist| {
                        top_artist_key.as_deref() == Some(norm(artist).as_str())
                    })
            })
            .take(4)
            .cloned()
            .collect();
        if !mix_albums.is_empty() {
            let mut details: Vec<Vec<Track>> = Vec::new();
            for album in &mix_albums {
                if let Ok(mut detail) = client.get_album(&album.id).await {
                    if !detail.tracks.is_empty() {
                        let albums = [detail.album.clone()];
                        super::library::sync_track_artwork(&client, &mut detail.tracks, &albums)
                            .await;
                        details.push(detail.tracks);
                    }
                }
            }
            let mut mix_tracks: Vec<Track> = Vec::new();
            let mut round = 0;
            loop {
                let mut added = false;
                for tracks in &details {
                    if let Some(track) = tracks.get(round) {
                        mix_tracks.push(track.clone());
                        added = true;
                        if mix_tracks.len() >= 18 {
                            break;
                        }
                    }
                }
                if !added || mix_tracks.len() >= 18 {
                    break;
                }
                round += 1;
            }
            if !mix_tracks.is_empty() {
                sections.push(DiscoverSection {
                    id: "daily-mix".into(),
                    eyebrow: "Made for you".into(),
                    title: "Daily Mix".into(),
                    note: format!(
                        "A fresh order drawn from {}. Deterministic for today, reshuffled as your listening changes.",
                        if top_genres.is_empty() {
                            "your library".to_string()
                        } else {
                            format!("your taste for {}", top_genres.iter().take(2).cloned().collect::<Vec<_>>().join(" and "))
                        }
                    ),
                    albums: Vec::new(),
                    artists: Vec::new(),
                    tracks: mix_tracks,
                    suggestions: Vec::new(),
                });
            }
        }

        if let Some(primary_genre) = top_genres.first() {
            let mix_ids: HashSet<String> = sections
                .iter()
                .flat_map(|section| section.albums.iter().map(|album| album.id.clone()))
                .collect();
            let similar: Vec<AlbumSummary> = ranked_catalog
                .iter()
                .filter(|album| {
                    !mix_ids.contains(&album.id)
                        && album
                            .genre
                            .as_deref()
                            .is_some_and(|genre| norm(genre) == norm(primary_genre))
                        && !album
                            .artist
                            .as_deref()
                            .is_some_and(|artist| Some(norm(artist)) == top_artist_key)
                })
                .take(6)
                .cloned()
                .collect();
            if !similar.is_empty() {
                sections.push(DiscoverSection {
                    id: "more-genre".into(),
                    eyebrow: "Same lane".into(),
                    title: format!("More {primary_genre}"),
                    note: "Other records already in your library that share the genre you return to most."
                        .into(),
                    albums: dedupe_albums(similar, 6),
                    artists: Vec::new(),
                    tracks: Vec::new(),
                    suggestions: Vec::new(),
                });
            }
        }

        let rediscover: Vec<AlbumSummary> = {
            let mut albums: Vec<AlbumSummary> = catalog
                .iter()
                .filter(|album| {
                    !played_albums.contains(&album.id)
                        && !recent_ids.contains(&album.id)
                        && (album.play_count.unwrap_or(0) > 0 || score_album(album) > 1.2)
                })
                .cloned()
                .collect();
            albums.sort_by(|left, right| {
                score_album(right)
                    .total_cmp(&score_album(left))
                    .then_with(|| left.name.cmp(&right.name))
            });
            albums.into_iter().take(6).collect()
        };
        if !rediscover.is_empty() {
            sections.push(DiscoverSection {
                id: "rediscover".into(),
                eyebrow: "Back on the turntable".into(),
                title: "Rediscover".into(),
                note: "Records that fit your taste but have not been in your recent listening."
                    .into(),
                albums: dedupe_albums(rediscover, 6),
                artists: Vec::new(),
                tracks: Vec::new(),
                    suggestions: Vec::new(),
            });
        }

        let fresh: Vec<AlbumSummary> = overview
            .newest
            .iter()
            .filter(|album| {
                album
                    .genre
                    .as_deref()
                    .is_some_and(|genre| top_genre_keys_set.contains(&norm(genre)))
            })
            .take(6)
            .cloned()
            .collect();
        if !fresh.is_empty() {
            sections.push(DiscoverSection {
                id: "new-in-genres".into(),
                eyebrow: "Fresh on the shelf".into(),
                title: "New in your genres".into(),
                note: "The newest arrivals that match the sounds you already reach for.".into(),
                albums: dedupe_albums(fresh, 6),
                artists: Vec::new(),
                tracks: Vec::new(),
                    suggestions: Vec::new(),
            });
        }
    }

    if sections.is_empty() {
        let newest = dedupe_albums(overview.newest.clone(), 8);
        if !newest.is_empty() {
            sections.push(DiscoverSection {
                id: "newest".into(),
                eyebrow: "Start here".into(),
                title: "Recently added".into(),
                note: "Listen to a few tracks and recommendations will take shape from your own taste."
                    .into(),
                albums: newest,
                artists: Vec::new(),
                tracks: Vec::new(),
                    suggestions: Vec::new(),
            });
        }
        let frequent = dedupe_albums(overview.frequent.clone(), 6);
        if !frequent.is_empty() {
            sections.push(DiscoverSection {
                id: "frequent".into(),
                eyebrow: "From your library".into(),
                title: "Most played in Navidrome".into(),
                note: "The records Navidrome already knows you return to.".into(),
                albums: frequent,
                artists: Vec::new(),
                tracks: Vec::new(),
                    suggestions: Vec::new(),
            });
        }
        if !overview.artists.is_empty() {
            sections.push(DiscoverSection {
                id: "artists".into(),
                eyebrow: "People in your collection".into(),
                title: "Artists".into(),
                note: String::new(),
                albums: Vec::new(),
                artists: overview.artists.iter().take(8).cloned().collect(),
                tracks: Vec::new(),
                    suggestions: Vec::new(),
            });
        }
    }

    Ok(DiscoverResult {
        personalized: found_signal && !sections.is_empty(),
        top_genres,
        sections,
    })
}
