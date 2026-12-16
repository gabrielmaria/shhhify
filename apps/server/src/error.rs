use axum::{
    Json,
    http::StatusCode,
    response::{IntoResponse, Response},
};
use serde_json::json;

use crate::{navidrome::NavError, secrets::SecretError};

#[derive(Debug)]
pub struct ApiError {
    pub status: StatusCode,
    pub code: &'static str,
    pub message: String,
}

impl ApiError {
    pub fn new(status: StatusCode, code: &'static str, message: impl Into<String>) -> Self {
        Self {
            status,
            code,
            message: message.into(),
        }
    }

    pub fn validation(message: impl Into<String>) -> Self {
        Self::new(StatusCode::UNPROCESSABLE_ENTITY, "validation", message)
    }

    pub fn not_configured() -> Self {
        Self::new(
            StatusCode::CONFLICT,
            "not_configured",
            "Connect Navidrome in Settings to browse your library.",
        )
    }

    pub fn internal(context: &'static str, error: impl std::fmt::Display) -> Self {
        tracing::error!(%error, context, "Internal error");
        Self::new(
            StatusCode::INTERNAL_SERVER_ERROR,
            "internal",
            "Something went wrong inside Shhhhify.",
        )
    }

    pub fn from_nav(error: NavError) -> Self {
        match error {
            NavError::InvalidConfig(message) => Self::new(
                StatusCode::BAD_REQUEST,
                "invalid_navidrome_url",
                format!("Check the Navidrome address: {message}"),
            ),
            NavError::Auth => Self::new(
                StatusCode::BAD_GATEWAY,
                "navidrome_auth",
                error.user_message(),
            ),
            NavError::Unreachable | NavError::Timeout | NavError::Http(_) => Self::new(
                StatusCode::BAD_GATEWAY,
                "navidrome_unreachable",
                error.user_message(),
            ),
            NavError::Forbidden => Self::new(
                StatusCode::BAD_GATEWAY,
                "navidrome_forbidden",
                error.user_message(),
            ),
            NavError::Api(_) | NavError::Protocol => Self::new(
                StatusCode::BAD_GATEWAY,
                "navidrome_error",
                error.user_message(),
            ),
        }
    }
}

impl From<sqlx::Error> for ApiError {
    fn from(error: sqlx::Error) -> Self {
        Self::internal("database operation failed", error)
    }
}

impl From<SecretError> for ApiError {
    fn from(error: SecretError) -> Self {
        Self::new(
            StatusCode::INTERNAL_SERVER_ERROR,
            "keychain_unavailable",
            format!(
                "macOS Keychain could not be accessed ({}). Unlock Keychain and try again.",
                error
            ),
        )
    }
}

impl serde::Serialize for ApiError {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: serde::Serializer,
    {
        use serde::ser::SerializeStruct;
        let mut state = serializer.serialize_struct("ApiError", 3)?;
        state.serialize_field("status", &self.status.as_u16())?;
        state.serialize_field("code", self.code)?;
        state.serialize_field("message", &self.message)?;
        state.end()
    }
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        (
            self.status,
            Json(json!({
                "error": {
                    "code": self.code,
                    "message": self.message,
                }
            })),
        )
            .into_response()
    }
}
