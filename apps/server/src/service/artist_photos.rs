use axum::Json;
use serde::{Deserialize, Serialize};

use crate::{
    db,
    error::ApiError,
    state::{AppState, SPOTIFY_CLIENT_ID_ACCOUNT, SPOTIFY_CLIENT_SECRET_ACCOUNT},
};

use super::artist_images::{clear_spotify_token, spotify_access_token};

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SpotifyPhotoSettings {
    pub configured: bool,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SpotifyPhotoInput {
    #[serde(default)]
    pub client_id: Option<String>,
    #[serde(default)]
    pub client_secret: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PhotoProviderTestResponse {
    pub ok: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub message: Option<String>,
}

fn clean_credential(raw: &str, label: &str) -> Result<String, ApiError> {
    let value = raw.trim();
    if value.is_empty() {
        return Err(ApiError::validation(format!("Enter the Spotify {label}.")));
    }
    if value.chars().count() > 256 || value.chars().any(char::is_control) {
        return Err(ApiError::validation(format!(
            "That Spotify {label} is not valid."
        )));
    }
    Ok(value.to_string())
}

async fn settings(state: &AppState) -> Result<SpotifyPhotoSettings, ApiError> {
    let client_id = state.secrets.get(SPOTIFY_CLIENT_ID_ACCOUNT).await?;
    let client_secret = state.secrets.get(SPOTIFY_CLIENT_SECRET_ACCOUNT).await?;
    Ok(SpotifyPhotoSettings {
        configured: client_id.is_some() && client_secret.is_some(),
    })
}

pub async fn get_spotify_settings(
    state: &AppState,
) -> Result<Json<SpotifyPhotoSettings>, ApiError> {
    Ok(Json(settings(state).await?))
}

pub async fn save_spotify_settings(
    state: &AppState,
    input: SpotifyPhotoInput,
) -> Result<Json<SpotifyPhotoSettings>, ApiError> {
    let client_id = clean_credential(input.client_id.as_deref().unwrap_or(""), "Client ID")?;
    let client_secret = clean_credential(
        input.client_secret.as_deref().unwrap_or(""),
        "Client Secret",
    )?;

    let previous_id = state.secrets.get(SPOTIFY_CLIENT_ID_ACCOUNT).await?;
    let previous_secret = state.secrets.get(SPOTIFY_CLIENT_SECRET_ACCOUNT).await?;

    state
        .secrets
        .set(SPOTIFY_CLIENT_ID_ACCOUNT, &client_id)
        .await?;
    if let Err(error) = state
        .secrets
        .set(SPOTIFY_CLIENT_SECRET_ACCOUNT, &client_secret)
        .await
    {
        match previous_id.as_deref() {
            Some(value) => {
                let _ = state.secrets.set(SPOTIFY_CLIENT_ID_ACCOUNT, value).await;
            }
            None => {
                let _ = state.secrets.delete(SPOTIFY_CLIENT_ID_ACCOUNT).await;
            }
        }
        return Err(error.into());
    }

    if let Err(error) = db::bump_artist_photo_revision(&state.pool).await {
        // Keep Keychain consistent with the previous working configuration.
        match previous_secret.as_deref() {
            Some(value) => {
                let _ = state
                    .secrets
                    .set(SPOTIFY_CLIENT_SECRET_ACCOUNT, value)
                    .await;
            }
            None => {
                let _ = state.secrets.delete(SPOTIFY_CLIENT_SECRET_ACCOUNT).await;
            }
        }
        match previous_id.as_deref() {
            Some(value) => {
                let _ = state.secrets.set(SPOTIFY_CLIENT_ID_ACCOUNT, value).await;
            }
            None => {
                let _ = state.secrets.delete(SPOTIFY_CLIENT_ID_ACCOUNT).await;
            }
        }
        return Err(error.into());
    }
    clear_spotify_token(state).await;
    Ok(Json(settings(state).await?))
}

pub async fn delete_spotify_settings(
    state: &AppState,
) -> Result<Json<SpotifyPhotoSettings>, ApiError> {
    state.secrets.delete(SPOTIFY_CLIENT_SECRET_ACCOUNT).await?;
    state.secrets.delete(SPOTIFY_CLIENT_ID_ACCOUNT).await?;
    db::bump_artist_photo_revision(&state.pool).await?;
    clear_spotify_token(state).await;
    Ok(Json(SpotifyPhotoSettings { configured: false }))
}

pub async fn test_spotify_settings(
    state: &AppState,
) -> Result<Json<PhotoProviderTestResponse>, ApiError> {
    let reply = match spotify_access_token(state, true).await {
        Ok(_) => PhotoProviderTestResponse {
            ok: true,
            message: Some("Spotify accepted these credentials.".into()),
        },
        Err(error) => PhotoProviderTestResponse {
            ok: false,
            message: Some(error.message),
        },
    };
    Ok(Json(reply))
}
