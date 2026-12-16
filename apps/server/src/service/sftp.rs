use axum::Json;
use serde::{Deserialize, Serialize};

use crate::{
    db::{self, SftpKeyMeta},
    error::ApiError,
    sftp::{
        SftpConfig, SftpError, SftpTestInfo, generate_publisher_key, test_sftp_connection,
        validate_sftp_config,
    },
    state::{AppState, SFTP_PRIVATE_KEY_ACCOUNT},
};

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct KeyInfo {
    public_key: String,
    fingerprint: String,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SftpSettingsResponse {
    config: Option<SftpConfig>,
    key: Option<KeyInfo>,
    #[serde(skip_serializing_if = "Option::is_none")]
    host_key_fingerprint: Option<String>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SftpErrorInfo {
    code: String,
    message: String,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SftpTestResponse {
    ok: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    info: Option<SftpTestInfo>,
    #[serde(skip_serializing_if = "Option::is_none")]
    error: Option<SftpErrorInfo>,
}

fn input_config(input: SftpInput) -> Result<SftpConfig, ApiError> {
    validate_sftp_config(&SftpConfig {
        host: input.host,
        port: input.port,
        username: input.username,
        library_path: input.library_path,
        staging_path: input.staging_path,
    })
    .map_err(|error| ApiError::validation(error.user_message()))
}

async fn key_info(state: &AppState) -> Result<Option<KeyInfo>, ApiError> {
    Ok(db::load_sftp_key_meta(&state.pool)
        .await?
        .map(|meta| KeyInfo {
            public_key: meta.public_key,
            fingerprint: meta.fingerprint,
        }))
}

pub async fn get_settings(state: &AppState) -> Result<Json<SftpSettingsResponse>, ApiError> {
    let config = db::load_sftp_settings(&state.pool).await?;
    let key = key_info(&state).await?;
    let host_key_fingerprint = match &config {
        Some(config) => db::load_sftp_host_key(&state.pool, &config.host, config.port).await?,
        None => None,
    };
    Ok(Json(SftpSettingsResponse {
        config,
        key,
        host_key_fingerprint,
    }))
}

pub async fn save_settings(
    state: &AppState,
    input: SftpInput,
) -> Result<Json<SftpSettingsResponse>, ApiError> {
    let config = input_config(input)?;
    let key = key_info(&state).await?;
    if key.is_none() {
        return Err(ApiError::validation(
            "Generate the publisher key before saving the SFTP connection.",
        ));
    }
    db::save_sftp_settings(&state.pool, &config).await?;
    let host_key_fingerprint =
        db::load_sftp_host_key(&state.pool, &config.host, config.port).await?;
    Ok(Json(SftpSettingsResponse {
        config: Some(config),
        key,
        host_key_fingerprint,
    }))
}

pub async fn delete_settings(state: &AppState) -> Result<Json<serde_json::Value>, ApiError> {
    if let Some(config) = db::load_sftp_settings(&state.pool).await? {
        db::forget_sftp_host_key(&state.pool, &config.host, config.port).await?;
    }
    db::delete_sftp_settings(&state.pool).await?;
    Ok(Json(serde_json::json!({ "ok": true })))
}

pub async fn generate_key(state: &AppState) -> Result<Json<KeyInfo>, ApiError> {
    let generated = generate_publisher_key()
        .map_err(|error| ApiError::internal("publisher key generation failed", error))?;
    let meta = SftpKeyMeta {
        public_key: generated.public_key.clone(),
        fingerprint: generated.fingerprint.clone(),
    };

    let previous_secret = state.secrets.get(SFTP_PRIVATE_KEY_ACCOUNT).await?;
    let previous_meta = db::load_sftp_key_meta(&state.pool).await?;

    state
        .secrets
        .set(SFTP_PRIVATE_KEY_ACCOUNT, &generated.private_key)
        .await?;

    if let Err(error) = db::save_sftp_key_meta(&state.pool, &meta).await {
        // Keep the Keychain item consistent with the metadata if the DB write fails.
        match previous_secret {
            Some(secret) => {
                let _ = state.secrets.set(SFTP_PRIVATE_KEY_ACCOUNT, &secret).await;
            }
            None => {
                let _ = state.secrets.delete(SFTP_PRIVATE_KEY_ACCOUNT).await;
            }
        }
        let _ = previous_meta;
        return Err(error.into());
    }

    Ok(Json(KeyInfo {
        public_key: generated.public_key,
        fingerprint: generated.fingerprint,
    }))
}

pub async fn test_settings(
    state: &AppState,
    input: SftpInput,
) -> Result<Json<SftpTestResponse>, ApiError> {
    let config = input_config(input)?;
    let meta = db::load_sftp_key_meta(&state.pool)
        .await?
        .ok_or_else(|| ApiError::validation("Generate the publisher key first."))?;
    let private_key = state
        .secrets
        .get(SFTP_PRIVATE_KEY_ACCOUNT)
        .await?
        .ok_or_else(|| {
            ApiError::new(
                axum::http::StatusCode::CONFLICT,
                "secret_missing",
                "The SFTP publisher key is not in Keychain. Generate a new key and install it on the server.",
            )
        })?;
    let pinned = db::load_sftp_host_key(&state.pool, &config.host, config.port).await?;

    let test_config = config.clone();
    let test_public = meta.public_key.clone();
    let test_expected = pinned.clone();
    let result = tokio::task::spawn_blocking(move || {
        test_sftp_connection(
            &test_config,
            &private_key,
            &test_public,
            test_expected.as_deref(),
        )
    })
    .await
    .map_err(|error| ApiError::internal("SFTP test worker failed", error))?;

    match result {
        Ok(info) => {
            if info.host_key_newly_pinned {
                db::pin_sftp_host_key(
                    &state.pool,
                    &config.host,
                    config.port,
                    &info.host_key_fingerprint,
                )
                .await?;
            }
            Ok(Json(SftpTestResponse {
                ok: true,
                info: Some(info),
                error: None,
            }))
        }
        Err(error @ SftpError::HostKeyMismatch { .. }) => Ok(Json(SftpTestResponse {
            ok: false,
            info: None,
            error: Some(SftpErrorInfo {
                code: error.code().into(),
                message: error.user_message(),
            }),
        })),
        Err(error) => Ok(Json(SftpTestResponse {
            ok: false,
            info: None,
            error: Some(SftpErrorInfo {
                code: error.code().into(),
                message: error.user_message(),
            }),
        })),
    }
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SftpInput {
    host: String,
    port: u16,
    username: String,
    library_path: String,
    staging_path: String,
}
