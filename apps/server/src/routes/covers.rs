use axum::{
    extract::{Path, Query, State},
    http::{HeaderValue, header},
    response::{IntoResponse, Response},
};
use serde::Deserialize;

use crate::{error::ApiError, service::covers, state::AppState};

#[derive(Debug, Deserialize)]
pub struct CoverQuery {
    size: Option<u32>,
}

pub async fn cover(
    State(state): State<AppState>,
    Path(id): Path<String>,
    Query(query): Query<CoverQuery>,
) -> Result<Response, ApiError> {
    let data = covers::cover(&state, &id, query.size).await?;
    let mut response = data.bytes.into_response();
    response.headers_mut().insert(
        header::CONTENT_TYPE,
        HeaderValue::from_str(&data.mime)
            .unwrap_or_else(|_| HeaderValue::from_static("image/jpeg")),
    );
    response.headers_mut().insert(
        header::CACHE_CONTROL,
        HeaderValue::from_static("public, max-age=604800, immutable"),
    );
    Ok(response)
}
