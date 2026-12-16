use axum::{
    Json,
    body::Body,
    extract::{Path, State},
    http::{HeaderMap, HeaderValue, StatusCode, header},
    response::Response,
};

use crate::{
    error::ApiError,
    service::playback::{self, PlaybackEventInput, PlayerState},
    state::AppState,
};

pub async fn get_state(State(state): State<AppState>) -> Result<Json<PlayerState>, ApiError> {
    playback::load_state(&state).await.map(Json)
}

pub async fn put_state(
    State(state): State<AppState>,
    Json(input): Json<PlayerState>,
) -> Result<Json<serde_json::Value>, ApiError> {
    playback::save_state(&state, input).await?;
    Ok(Json(serde_json::json!({ "ok": true })))
}

pub async fn post_event(
    State(state): State<AppState>,
    Json(input): Json<PlaybackEventInput>,
) -> Result<Json<serde_json::Value>, ApiError> {
    playback::record_event(&state, input).await?;
    Ok(Json(serde_json::json!({ "ok": true })))
}

pub async fn stream(
    State(state): State<AppState>,
    Path(id): Path<String>,
    headers: HeaderMap,
) -> Result<Response, ApiError> {
    let range = headers
        .get(header::RANGE)
        .and_then(|value| value.to_str().ok());
    let data = playback::stream(&state, &id, range).await?;
    let mut builder = Response::builder()
        .status(data.status)
        .header(
            header::CONTENT_TYPE,
            HeaderValue::from_str(&data.content_type)
                .unwrap_or_else(|_| HeaderValue::from_static("audio/mpeg")),
        )
        .header(
            header::ACCEPT_RANGES,
            data.accept_ranges.as_deref().unwrap_or("bytes"),
        )
        .header(header::CACHE_CONTROL, "no-store");
    if let Some(content_range) = data.content_range {
        builder = builder.header(header::CONTENT_RANGE, content_range);
    }
    builder
        .body(Body::from(data.bytes))
        .map_err(|error| ApiError::internal("could not build stream response", error))
}

#[allow(dead_code)]
fn _status(_: StatusCode) {}
