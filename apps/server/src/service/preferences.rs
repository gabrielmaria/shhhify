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
    let previous = db::load_preferences(&state.pool).await?;
    let next = AppPreferences {
        external_artist_images: input.external_artist_images,
        artist_photo_revision: previous.artist_photo_revision,
    };
    db::save_preferences(&state.pool, &next).await?;
    if previous.external_artist_images != next.external_artist_images {
        db::bump_artist_photo_revision(&state.pool).await?;
    }
    Ok(Json(next.into()))
}
