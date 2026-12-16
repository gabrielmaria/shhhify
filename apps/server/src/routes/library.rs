use axum::{
    Json,
    extract::{Path, Query, State},
    http::{HeaderValue, header},
    response::{IntoResponse, Response},
};
use serde::Deserialize;

use crate::{
    error::ApiError,
    navidrome::models::{
        AlbumDetail, AlbumSummary, ArtistDetail, ArtistSummary, LibraryOverview, PlaylistDetail,
        PlaylistSummary, SearchResults,
    },
    service::{artist_images, library},
    state::AppState,
};

pub async fn overview(State(state): State<AppState>) -> Result<Json<LibraryOverview>, ApiError> {
    library::overview(&state).await
}

pub async fn artists(State(state): State<AppState>) -> Result<Json<Vec<ArtistSummary>>, ApiError> {
    library::artists(&state).await
}

pub async fn artist(
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> Result<Json<ArtistDetail>, ApiError> {
    library::artist(&state, &id).await
}

#[derive(Debug, Deserialize)]
pub struct ArtistImageQuery {
    size: Option<u32>,
    provider: Option<String>,
}

pub async fn artist_image(
    State(state): State<AppState>,
    Path(id): Path<String>,
    Query(query): Query<ArtistImageQuery>,
) -> Result<Response, ApiError> {
    let data =
        artist_images::artist_image(&state, &id, query.size, query.provider.as_deref()).await?;
    let mut response = data.bytes.into_response();
    response.headers_mut().insert(
        header::CONTENT_TYPE,
        HeaderValue::from_str(&data.mime)
            .unwrap_or_else(|_| HeaderValue::from_static("image/jpeg")),
    );
    response.headers_mut().insert(
        header::CACHE_CONTROL,
        HeaderValue::from_static("private, max-age=86400"),
    );
    Ok(response)
}

pub async fn artist_photo_options(
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> Result<Json<artist_images::ArtistPhotoOptions>, ApiError> {
    artist_images::artist_photo_options(&state, &id)
        .await
        .map(Json)
}

pub async fn save_artist_photo(
    State(state): State<AppState>,
    Path(id): Path<String>,
    Json(input): Json<artist_images::ArtistPhotoInput>,
) -> Result<Json<serde_json::Value>, ApiError> {
    artist_images::save_artist_photo(&state, &id, input)
        .await
        .map(Json)
}

pub async fn clear_artist_photo(
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> Result<Json<serde_json::Value>, ApiError> {
    artist_images::clear_artist_photo(&state, &id)
        .await
        .map(Json)
}

#[derive(Debug, Deserialize)]
pub struct AlbumsQuery {
    #[serde(default)]
    sort: Option<String>,
}

pub async fn albums(
    State(state): State<AppState>,
    Query(query): Query<AlbumsQuery>,
) -> Result<Json<Vec<AlbumSummary>>, ApiError> {
    library::albums(&state, query.sort.as_deref()).await
}

pub async fn album(
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> Result<Json<AlbumDetail>, ApiError> {
    library::album(&state, &id).await
}

pub async fn playlists(
    State(state): State<AppState>,
) -> Result<Json<Vec<PlaylistSummary>>, ApiError> {
    library::playlists(&state).await
}

pub async fn playlist(
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> Result<Json<PlaylistDetail>, ApiError> {
    library::playlist(&state, &id).await
}

#[derive(Debug, Deserialize)]
pub struct SearchQuery {
    #[serde(default)]
    q: String,
}

pub async fn search(
    State(state): State<AppState>,
    Query(query): Query<SearchQuery>,
) -> Result<Json<SearchResults>, ApiError> {
    library::search(&state, &query.q).await
}
