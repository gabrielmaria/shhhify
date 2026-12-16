use axum::{Json, extract::State};

use crate::{
    error::ApiError,
    service::youtube_auth::{self, YouTubeAuthInput, YouTubeAuthSettings},
    state::AppState,
};

pub async fn get_settings(
    State(state): State<AppState>,
) -> Result<Json<YouTubeAuthSettings>, ApiError> {
    youtube_auth::get_settings(&state).await.map(Json)
}

pub async fn save_settings(
    State(state): State<AppState>,
    Json(input): Json<YouTubeAuthInput>,
) -> Result<Json<YouTubeAuthSettings>, ApiError> {
    youtube_auth::save_settings(&state, input).await.map(Json)
}

pub async fn delete_cookies(
    State(state): State<AppState>,
) -> Result<Json<YouTubeAuthSettings>, ApiError> {
    youtube_auth::delete_cookies(&state).await.map(Json)
}
