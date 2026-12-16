use axum::Json;
use serde::{Deserialize, Serialize};

use crate::{
    db::{self, NavidromeSettings},
    error::ApiError,
    navidrome::{NavError, models::ServerInfo, validate_base_url},
    state::{AppState, NAVIDROME_SECRET_ACCOUNT},
};

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SettingsResponse {
    base_url: Option<String>,
    username: Option<String>,
    password_configured: bool,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ConnectionInput {
    base_url: String,
    username: String,
    #[serde(default)]
    password: Option<String>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ConnectionError {
    code: String,
    message: String,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TestResponse {
    ok: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    server: Option<ServerInfo>,
    #[serde(skip_serializing_if = "Option::is_none")]
    error: Option<ConnectionError>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ConnectionStatus {
    configured: bool,
    connected: bool,
    base_url: Option<String>,
    username: Option<String>,
    password_configured: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    server: Option<ServerInfo>,
    #[serde(skip_serializing_if = "Option::is_none")]
    error: Option<ConnectionError>,
}

fn nav_error_code(error: &NavError) -> &'static str {
    match error {
        NavError::InvalidConfig(_) => "invalid_navidrome_url",
        NavError::Unreachable => "navidrome_unreachable",
        NavError::Timeout => "navidrome_timeout",
        NavError::Http(_) => "navidrome_http_error",
        NavError::Auth => "navidrome_auth",
        NavError::Forbidden => "navidrome_forbidden",
        NavError::Api(_) => "navidrome_error",
        NavError::Protocol => "navidrome_protocol",
    }
}

fn clean_username(input: &str) -> Result<String, ApiError> {
    let username = input.trim();
    if username.is_empty() {
        return Err(ApiError::validation("Enter the Navidrome username."));
    }
    if username.chars().count() > 128 || username.chars().any(char::is_control) {
        return Err(ApiError::validation(
            "That Navidrome username is not valid.",
        ));
    }
    Ok(username.to_string())
}

fn clean_base_url(input: &str) -> Result<String, ApiError> {
    validate_base_url(input).map_err(|error| ApiError::from_nav(error))
}

fn password_was_supplied(input: &Option<String>) -> Option<&str> {
    input.as_deref().filter(|password| !password.is_empty())
}

pub async fn get_settings(state: &AppState) -> Result<Json<SettingsResponse>, ApiError> {
    let saved = db::load_navidrome(&state.pool).await?;
    let password_configured = state.secrets.get(NAVIDROME_SECRET_ACCOUNT).await?.is_some();
    Ok(Json(match saved {
        Some(saved) => SettingsResponse {
            base_url: Some(saved.base_url),
            username: Some(saved.username),
            password_configured,
        },
        None => SettingsResponse {
            base_url: None,
            username: None,
            password_configured: false,
        },
    }))
}

pub async fn save_settings(
    state: &AppState,
    input: ConnectionInput,
) -> Result<Json<SettingsResponse>, ApiError> {
    let base_url = clean_base_url(&input.base_url)?;
    let username = clean_username(&input.username)?;
    let new_password = password_was_supplied(&input.password).map(str::to_string);

    let previous = db::load_navidrome(&state.pool).await?;
    let stored_password = state.secrets.get(NAVIDROME_SECRET_ACCOUNT).await?;

    if new_password.is_none() {
        let same_user = previous
            .as_ref()
            .is_some_and(|saved| saved.username == username);
        if !same_user || stored_password.is_none() {
            return Err(ApiError::validation(
                "Enter the Navidrome password to save this connection.",
            ));
        }
    }

    let next = NavidromeSettings { base_url, username };
    db::save_navidrome(&state.pool, &next).await?;

    if let Some(password) = new_password {
        if let Err(error) = state.secrets.set(NAVIDROME_SECRET_ACCOUNT, &password).await {
            // Keep the database consistent with the previous working connection.
            match previous {
                Some(previous) => {
                    let _ = db::save_navidrome(&state.pool, &previous).await;
                }
                None => {
                    let _ = db::delete_navidrome(&state.pool).await;
                }
            }
            return Err(error.into());
        }
    }

    Ok(Json(SettingsResponse {
        base_url: Some(next.base_url),
        username: Some(next.username),
        password_configured: true,
    }))
}

pub async fn delete_settings(state: &AppState) -> Result<Json<serde_json::Value>, ApiError> {
    state.secrets.delete(NAVIDROME_SECRET_ACCOUNT).await?;
    db::delete_navidrome(&state.pool).await?;
    Ok(Json(serde_json::json!({ "ok": true })))
}

pub async fn test_settings(
    state: &AppState,
    input: ConnectionInput,
) -> Result<Json<TestResponse>, ApiError> {
    let base_url = clean_base_url(&input.base_url)?;
    let username = clean_username(&input.username)?;
    let client = state
        .test_client(
            &base_url,
            &username,
            input.password.as_deref().filter(|value| !value.is_empty()),
        )
        .await?;

    Ok(Json(match client.ping().await {
        Ok(server) => TestResponse {
            ok: true,
            server: Some(server),
            error: None,
        },
        Err(error) => TestResponse {
            ok: false,
            server: None,
            error: Some(ConnectionError {
                code: nav_error_code(&error).into(),
                message: error.user_message(),
            }),
        },
    }))
}

pub async fn connection_status(state: &AppState) -> Result<Json<ConnectionStatus>, ApiError> {
    let Some(saved) = db::load_navidrome(&state.pool).await? else {
        return Ok(Json(ConnectionStatus {
            configured: false,
            connected: false,
            base_url: None,
            username: None,
            password_configured: false,
            server: None,
            error: None,
        }));
    };

    let password_configured = state.secrets.get(NAVIDROME_SECRET_ACCOUNT).await?.is_some();

    if !password_configured {
        return Ok(Json(ConnectionStatus {
            configured: true,
            connected: false,
            base_url: Some(saved.base_url),
            username: Some(saved.username),
            password_configured: false,
            server: None,
            error: Some(ConnectionError {
                code: "secret_missing".into(),
                message: "The Navidrome password is not in Keychain. Enter it again in Settings."
                    .into(),
            }),
        }));
    }

    let client = match state.navidrome_client().await {
        Ok(client) => client,
        Err(error) => {
            return Ok(Json(ConnectionStatus {
                configured: true,
                connected: false,
                base_url: Some(saved.base_url),
                username: Some(saved.username),
                password_configured,
                server: None,
                error: Some(ConnectionError {
                    code: error.code.into(),
                    message: error.message,
                }),
            }));
        }
    };

    Ok(Json(match client.ping().await {
        Ok(server) => ConnectionStatus {
            configured: true,
            connected: true,
            base_url: Some(saved.base_url),
            username: Some(saved.username),
            password_configured,
            server: Some(server),
            error: None,
        },
        Err(error) => ConnectionStatus {
            configured: true,
            connected: false,
            base_url: Some(saved.base_url),
            username: Some(saved.username),
            password_configured,
            server: None,
            error: Some(ConnectionError {
                code: nav_error_code(&error).into(),
                message: error.user_message(),
            }),
        },
    }))
}
