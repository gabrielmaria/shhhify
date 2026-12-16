use axum::{Json, extract::State};

use crate::{
    error::ApiError,
    service::sftp::{self, KeyInfo, SftpInput, SftpSettingsResponse, SftpTestResponse},
    state::AppState,
};

pub async fn get_settings(
    State(state): State<AppState>,
) -> Result<Json<SftpSettingsResponse>, ApiError> {
    sftp::get_settings(&state).await
}

pub async fn save_settings(
    State(state): State<AppState>,
    Json(input): Json<SftpInput>,
) -> Result<Json<SftpSettingsResponse>, ApiError> {
    sftp::save_settings(&state, input).await
}

pub async fn delete_settings(
    State(state): State<AppState>,
) -> Result<Json<serde_json::Value>, ApiError> {
    sftp::delete_settings(&state).await
}

pub async fn generate_key(State(state): State<AppState>) -> Result<Json<KeyInfo>, ApiError> {
    sftp::generate_key(&state).await
}

pub async fn test_settings(
    State(state): State<AppState>,
    Json(input): Json<SftpInput>,
) -> Result<Json<SftpTestResponse>, ApiError> {
    sftp::test_settings(&state, input).await
}
