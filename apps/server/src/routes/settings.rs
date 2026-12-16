use axum::{Json, extract::State};

use crate::{
    error::ApiError,
    service::{
        preferences::{self, Preferences},
        settings::{self, ConnectionInput, ConnectionStatus, SettingsResponse, TestResponse},
    },
    state::AppState,
};

pub async fn get_settings(
    State(state): State<AppState>,
) -> Result<Json<SettingsResponse>, ApiError> {
    settings::get_settings(&state).await
}

pub async fn save_settings(
    State(state): State<AppState>,
    Json(input): Json<ConnectionInput>,
) -> Result<Json<SettingsResponse>, ApiError> {
    settings::save_settings(&state, input).await
}

pub async fn delete_settings(
    State(state): State<AppState>,
) -> Result<Json<serde_json::Value>, ApiError> {
    settings::delete_settings(&state).await
}

pub async fn test_settings(
    State(state): State<AppState>,
    Json(input): Json<ConnectionInput>,
) -> Result<Json<TestResponse>, ApiError> {
    settings::test_settings(&state, input).await
}

pub async fn connection_status(
    State(state): State<AppState>,
) -> Result<Json<ConnectionStatus>, ApiError> {
    settings::connection_status(&state).await
}

pub async fn get_preferences(State(state): State<AppState>) -> Result<Json<Preferences>, ApiError> {
    preferences::get_preferences(&state).await
}

pub async fn save_preferences(
    State(state): State<AppState>,
    Json(input): Json<Preferences>,
) -> Result<Json<Preferences>, ApiError> {
    preferences::save_preferences(&state, input).await
}
