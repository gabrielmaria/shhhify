use std::collections::{HashMap, HashSet};

use serde::Serialize;
use sqlx::Row;

use crate::{
    error::ApiError,
    navidrome::models::{AlbumSummary, ArtistSummary, Track},
    state::AppState,
};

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
                if let Ok(detail) = client.get_album(&album.id).await {
                    if !detail.tracks.is_empty() {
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
            });
        }
    }

    Ok(DiscoverResult {
        personalized: found_signal && !sections.is_empty(),
        top_genres,
        sections,
    })
}
