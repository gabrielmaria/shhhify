use axum::http::StatusCode;

use crate::{error::ApiError, navidrome::NavError, state::AppState};

pub struct CoverData {
    pub bytes: Vec<u8>,
    pub mime: String,
}

fn checked_cover_id(id: &str) -> Result<&str, ApiError> {
    let id = id.trim();
    let valid = !id.is_empty()
        && id.len() <= 200
        && id.chars().all(|character| {
            character.is_ascii_alphanumeric() || matches!(character, '-' | '_' | '.')
        });
    if !valid {
        return Err(ApiError::validation("That cover identifier is not valid."));
    }
    Ok(id)
}

pub(crate) fn sniff_image(bytes: &[u8]) -> Option<&'static str> {
    if bytes.starts_with(&[0xff, 0xd8, 0xff]) {
        Some("image/jpeg")
    } else if bytes.starts_with(&[0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a]) {
        Some("image/png")
    } else if bytes.starts_with(b"GIF87a") || bytes.starts_with(b"GIF89a") {
        Some("image/gif")
    } else if bytes.len() >= 12 && bytes.starts_with(b"RIFF") && &bytes[8..12] == b"WEBP" {
        Some("image/webp")
    } else {
        None
    }
}

/// Return cover bytes from the local cache or Navidrome. This is shared by the
/// HTTP adapter and the Tauri custom cover protocol.
pub async fn cover(
    state: &AppState,
    raw_id: &str,
    raw_size: Option<u32>,
) -> Result<CoverData, ApiError> {
    let id = checked_cover_id(raw_id)?;
    let size = raw_size.unwrap_or(300).clamp(64, 1200);
    let cache_path = state.cover_cache_file(id, Some(size));

    if let Ok(bytes) = tokio::fs::read(&cache_path).await {
        if let Some(mime) = sniff_image(&bytes) {
            return Ok(CoverData {
                bytes,
                mime: mime.to_string(),
            });
        }
    }

    let client = state.navidrome_client().await?;
    let (mime, bytes) = match client.get_cover(id, Some(size)).await {
        Ok(result) => result,
        Err(NavError::Api(message)) if message.contains("not found") => {
            return Err(ApiError::new(
                StatusCode::NOT_FOUND,
                "cover_not_found",
                "Cover art not found.",
            ));
        }
        Err(error) => return Err(ApiError::from_nav(error)),
    };

    if let Err(error) = write_cache(&cache_path, &bytes).await {
        tracing::warn!(%error, "Could not cache cover art");
    }
    Ok(CoverData { bytes, mime })
}

pub(crate) async fn write_cache(path: &std::path::Path, bytes: &[u8]) -> std::io::Result<()> {
    if let Some(parent) = path.parent() {
        tokio::fs::create_dir_all(parent).await?;
    }
    let temporary = path.with_extension(format!("{}.tmp", uuid::Uuid::new_v4()));
    tokio::fs::write(&temporary, bytes).await?;
    tokio::fs::rename(&temporary, path).await?;
    Ok(())
}
