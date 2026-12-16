use axum::{Json, extract::State};

use crate::{
    error::ApiError,
    service::recommendations::{self, DiscoverResult},
    state::AppState,
};

pub async fn discover(State(state): State<AppState>) -> Result<Json<DiscoverResult>, ApiError> {
    recommendations::discover(&state).await.map(Json)
}
