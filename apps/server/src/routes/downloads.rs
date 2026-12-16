use axum::{
    Json,
    extract::{Path, Query, State},
};
use serde::Deserialize;

use crate::{
    error::ApiError,
    service::{
        completeness::{self, LibraryIntegrity},
        downloads::{
            self, DownloadAlbumDetail, DownloadAlbumResult, DownloadJob, DownloadSearchResults,
        },
    },
    state::AppState,
};

#[derive(Debug, Deserialize)]
pub struct SearchQuery {
    #[serde(default)]
    q: String,
    #[serde(default, rename = "type")]
    kind: Option<String>,
}

pub async fn search(
    State(state): State<AppState>,
    Query(query): Query<SearchQuery>,
) -> Result<Json<DownloadSearchResults>, ApiError> {
    downloads::search(&state, &query.q, query.kind.as_deref().unwrap_or("albums"))
        .await
        .map(Json)
}

pub async fn artist_albums(
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> Result<Json<Vec<DownloadAlbumResult>>, ApiError> {
    downloads::artist_albums(&state, &id).await.map(Json)
}

pub async fn album_detail(
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> Result<Json<DownloadAlbumDetail>, ApiError> {
    downloads::album_detail(&state, &id).await.map(Json)
}

pub async fn enqueue_album(
    State(state): State<AppState>,
    Json(input): Json<DownloadAlbumResult>,
) -> Result<Json<DownloadJob>, ApiError> {
    downloads::enqueue_album(&state, input).await.map(Json)
}

pub async fn jobs(State(state): State<AppState>) -> Result<Json<Vec<DownloadJob>>, ApiError> {
    downloads::list_jobs(&state.pool).await.map(Json)
}

#[derive(Debug, Deserialize)]
pub struct IntegrityQuery {
    refresh: Option<String>,
}

pub async fn integrity(
    State(state): State<AppState>,
    Query(query): Query<IntegrityQuery>,
) -> Result<Json<LibraryIntegrity>, ApiError> {
    let refresh = matches!(query.refresh.as_deref(), Some("1" | "true" | "yes"));
    completeness::library_integrity(&state, refresh).await.map(Json)
}

pub async fn retry(
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> Result<Json<DownloadJob>, ApiError> {
    downloads::retry_job(&state, &id).await.map(Json)
}

pub async fn cancel(
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> Result<Json<DownloadJob>, ApiError> {
    downloads::cancel_job(&state, &id).await.map(Json)
}

pub async fn remove(
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> Result<Json<DownloadJob>, ApiError> {
    downloads::remove_job_album(&state, &id).await.map(Json)
}
