use std::io::Write;

use serde::{Deserialize, Serialize};
use tempfile::NamedTempFile;

use crate::{
    error::ApiError,
    state::{AppState, YOUTUBE_COOKIES_ACCOUNT},
};

pub const BROWSERS: &[&str] = &["chrome", "safari", "firefox", "brave", "edge"];
const MAX_COOKIES_BYTES: usize = 2 * 1024 * 1024;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct YouTubeAuthSettings {
    pub mode: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub browser: Option<String>,
    pub cookies_configured: bool,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct YouTubeAuthInput {
    pub mode: String,
    #[serde(default)]
    pub browser: Option<String>,
    #[serde(default)]
    pub cookies_text: Option<String>,
}

/// Temporary cookie material handed to yt-dlp. The file has 0600 permissions
/// and is removed when this guard is dropped at the end of the job.
pub struct YtDlpAuth {
    pub args: Vec<String>,
    _temp: Option<NamedTempFile>,
}

async fn saved_row(state: &AppState) -> Result<(String, Option<String>), ApiError> {
    let row: Option<(String, Option<String>)> =
        sqlx::query_as("SELECT mode, browser FROM youtube_auth WHERE id = 1")
            .fetch_optional(&state.pool)
            .await?;
    Ok(row.unwrap_or_else(|| ("none".into(), None)))
}

async fn save_row(state: &AppState, mode: &str, browser: Option<&str>) -> Result<(), ApiError> {
    sqlx::query(
        "INSERT INTO youtube_auth (id, mode, browser, updated_at)
         VALUES (1, ?, ?, strftime('%Y-%m-%dT%H:%M:%fZ', 'now'))
         ON CONFLICT(id) DO UPDATE SET
           mode = excluded.mode,
           browser = excluded.browser,
           updated_at = excluded.updated_at",
    )
    .bind(mode)
    .bind(browser)
    .execute(&state.pool)
    .await?;
    Ok(())
}

pub async fn get_settings(state: &AppState) -> Result<YouTubeAuthSettings, ApiError> {
    let (mode, browser) = saved_row(state).await?;
    let cookies_configured = state.secrets.get(YOUTUBE_COOKIES_ACCOUNT).await?.is_some();
    let mode = match mode.as_str() {
        "browser" | "cookies" => mode,
        _ => "none".into(),
    };
    Ok(YouTubeAuthSettings {
        mode,
        browser: browser.filter(|name| BROWSERS.contains(&name.as_str())),
        cookies_configured,
    })
}

fn validate_cookies(text: &str) -> Result<(), ApiError> {
    if text.len() > MAX_COOKIES_BYTES {
        return Err(ApiError::validation(
            "That cookies file is too large (maximum 2 MB).",
        ));
    }
    if text.contains('\0') {
        return Err(ApiError::validation(
            "That cookies file contains invalid characters.",
        ));
    }
    let has_cookie = text.lines().any(|line| {
        let line = line.trim_end_matches('\r');
        let trimmed = line.trim_start();
        if trimmed.is_empty() {
            return false;
        }
        // Netscape exports begin with '#', except HttpOnly cookies which use
        // the special '#HttpOnly_' prefix.
        if trimmed.starts_with('#') && !trimmed.starts_with("#HttpOnly_") {
            return false;
        }
        line.contains('\t')
    });
    if !has_cookie {
        return Err(ApiError::validation(
            "That file does not look like a Netscape cookies.txt export. Export YouTube cookies with a cookies.txt extension and choose the file again.",
        ));
    }
    Ok(())
}

pub async fn save_settings(
    state: &AppState,
    input: YouTubeAuthInput,
) -> Result<YouTubeAuthSettings, ApiError> {
    let mode = input.mode.trim();
    let browser = input
        .browser
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_ascii_lowercase);
    let cookies_text = input.cookies_text.filter(|text| !text.trim().is_empty());

    match mode {
        "none" => {}
        "browser" => {
            let Some(browser) = browser.as_deref() else {
                return Err(ApiError::validation(
                    "Choose the browser with your YouTube session.",
                ));
            };
            if !BROWSERS.contains(&browser) {
                return Err(ApiError::validation(
                    "Choose Chrome, Safari, Firefox, Brave or Edge.",
                ));
            }
        }
        "cookies" => {
            if let Some(text) = &cookies_text {
                validate_cookies(text)?;
            } else if state.secrets.get(YOUTUBE_COOKIES_ACCOUNT).await?.is_none() {
                return Err(ApiError::validation(
                    "Choose a cookies.txt file exported from a browser signed in to YouTube.",
                ));
            }
        }
        _ => return Err(ApiError::validation("Unknown YouTube access mode.")),
    }

    let previous_secret = state.secrets.get(YOUTUBE_COOKIES_ACCOUNT).await?;
    if let Some(text) = &cookies_text {
        if mode != "cookies" {
            return Err(ApiError::validation(
                "Switch to the cookies file option before importing cookies.",
            ));
        }
        state.secrets.set(YOUTUBE_COOKIES_ACCOUNT, text).await?;
    }

    let stored_browser = if mode == "browser" {
        browser.as_deref()
    } else {
        None
    };
    if let Err(error) = save_row(state, mode, stored_browser).await {
        // Restore the previous Keychain value if the database write failed.
        match previous_secret {
            Some(secret) => {
                let _ = state.secrets.set(YOUTUBE_COOKIES_ACCOUNT, &secret).await;
            }
            None if cookies_text.is_some() => {
                let _ = state.secrets.delete(YOUTUBE_COOKIES_ACCOUNT).await;
            }
            None => {}
        }
        return Err(error);
    }
    get_settings(state).await
}

pub async fn delete_cookies(state: &AppState) -> Result<YouTubeAuthSettings, ApiError> {
    state.secrets.delete(YOUTUBE_COOKIES_ACCOUNT).await?;
    let (mode, _) = saved_row(state).await?;
    if mode == "cookies" {
        save_row(state, "none", None).await?;
    }
    get_settings(state).await
}

/// Authentication arguments for yt-dlp. Cookies are never placed on the
/// command line directly; a temporary file with 0600 permissions is used.
pub async fn ytdlp_auth(state: &AppState) -> Result<YtDlpAuth, String> {
    let (mode, browser) = saved_row(state)
        .await
        .map_err(|_| "Could not read YouTube access settings.".to_string())?;
    match mode.as_str() {
        "browser" => {
            let browser = browser.unwrap_or_default().to_ascii_lowercase();
            if !BROWSERS.contains(&browser.as_str()) {
                return Err("YouTube browser access is not configured correctly.".into());
            }
            Ok(YtDlpAuth {
                args: vec!["--cookies-from-browser".into(), browser],
                _temp: None,
            })
        }
        "cookies" => {
            let cookies = state
                .secrets
                .get(YOUTUBE_COOKIES_ACCOUNT)
                .await
                .map_err(|_| {
                    "macOS Keychain could not be accessed for YouTube cookies.".to_string()
                })?
                .ok_or_else(|| {
                    "YouTube cookies are missing from Keychain. Import cookies again in Downloads."
                        .to_string()
                })?;
            let mut file = NamedTempFile::new()
                .map_err(|error| format!("Could not create temporary cookie file: {error}"))?;
            file.write_all(cookies.as_bytes())
                .and_then(|_| file.flush())
                .map_err(|error| format!("Could not write temporary cookie file: {error}"))?;
            let path = file
                .path()
                .to_str()
                .ok_or_else(|| "Temporary cookie path is not valid UTF-8.".to_string())?
                .to_string();
            Ok(YtDlpAuth {
                args: vec!["--cookies".into(), path],
                _temp: Some(file),
            })
        }
        _ => Ok(YtDlpAuth {
            args: Vec::new(),
            _temp: None,
        }),
    }
}
