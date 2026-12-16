use axum::Json;
use serde::{Deserialize, Serialize};

use crate::{
    db::{self, AppPreferences},
    error::ApiError,
    state::AppState,
};

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Preferences {
    pub external_artist_images: bool,
}

impl From<AppPreferences> for Preferences {
    fn from(value: AppPreferences) -> Self {
        Self {
            external_artist_images: value.external_artist_images,
        }
    }
}

pub async fn get_preferences(state: &AppState) -> Result<Json<Preferences>, ApiError> {
    Ok(Json(db::load_preferences(&state.pool).await?.into()))
}

pub async fn save_preferences(
    state: &AppState,
    input: Preferences,
) -> Result<Json<Preferences>, ApiError> {
    let next = AppPreferences {
        external_artist_images: input.external_artist_images,
    };
    db::save_preferences(&state.pool, &next).await?;
    Ok(Json(next.into()))
}
