use axum::Json;

use crate::{
    error::ApiError,
    navidrome::models::{
        AlbumDetail, ArtistDetail, ArtistSummary, LibraryOverview, PlaylistDetail, PlaylistSummary,
        SearchResults,
    },
    state::AppState,
};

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

pub async fn artist(state: &AppState, id: &str) -> Result<Json<ArtistDetail>, ApiError> {
    let id = checked_id(id)?;
    let client = state.navidrome_client().await?;
    client
        .get_artist(id)
        .await
        .map(Json)
        .map_err(ApiError::from_nav)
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
    // The album cover is the single source of truth for every track on it. Some
    // Navidrome libraries expose different per-track artwork ids, which made the
    // player show a different image from the album page.
    if let Some(album_cover) = detail.album.cover_art.clone() {
        for track in &mut detail.tracks {
            track.cover_art = Some(album_cover.clone());
        }
    }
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
    client
        .get_playlist(id)
        .await
        .map(Json)
        .map_err(ApiError::from_nav)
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
    client
        .search(term)
        .await
        .map(Json)
        .map_err(ApiError::from_nav)
}
