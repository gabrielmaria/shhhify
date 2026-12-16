use std::path::Path;

use sqlx::{
    SqlitePool,
    sqlite::{SqliteConnectOptions, SqliteJournalMode, SqlitePoolOptions},
};

use crate::sftp::SftpConfig;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NavidromeSettings {
    pub base_url: String,
    pub username: String,
}

pub async fn connect(path: &Path) -> Result<SqlitePool, sqlx::Error> {
    let options = SqliteConnectOptions::new()
        .filename(path)
        .create_if_missing(true)
        .journal_mode(SqliteJournalMode::Wal)
        .foreign_keys(true);
    let pool = SqlitePoolOptions::new()
        .max_connections(4)
        .connect_with(options)
        .await?;
    sqlx::migrate!("./migrations").run(&pool).await?;
    Ok(pool)
}

pub async fn load_navidrome(pool: &SqlitePool) -> Result<Option<NavidromeSettings>, sqlx::Error> {
    let row: Option<(String, String)> =
        sqlx::query_as("SELECT base_url, username FROM navidrome_settings WHERE id = 1")
            .fetch_optional(pool)
            .await?;
    Ok(row.map(|(base_url, username)| NavidromeSettings { base_url, username }))
}

pub async fn save_navidrome(
    pool: &SqlitePool,
    settings: &NavidromeSettings,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "INSERT INTO navidrome_settings (id, base_url, username, updated_at)
         VALUES (1, ?, ?, strftime('%Y-%m-%dT%H:%M:%fZ', 'now'))
         ON CONFLICT(id) DO UPDATE SET
           base_url = excluded.base_url,
           username = excluded.username,
           updated_at = excluded.updated_at",
    )
    .bind(&settings.base_url)
    .bind(&settings.username)
    .execute(pool)
    .await?;
    Ok(())
}

pub async fn delete_navidrome(pool: &SqlitePool) -> Result<(), sqlx::Error> {
    sqlx::query("DELETE FROM navidrome_settings WHERE id = 1")
        .execute(pool)
        .await?;
    Ok(())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AppPreferences {
    pub external_artist_images: bool,
    /// Incremented whenever photo providers or the online switch change so
    /// cached portraits from an older configuration are not reused.
    pub artist_photo_revision: i64,
}

pub async fn load_preferences(pool: &SqlitePool) -> Result<AppPreferences, sqlx::Error> {
    let row: Option<(i64, i64)> = sqlx::query_as(
        "SELECT external_artist_images, artist_photo_revision FROM app_preferences WHERE id = 1",
    )
    .fetch_optional(pool)
    .await?;
    Ok(AppPreferences {
        external_artist_images: row.map(|(value, _)| value != 0).unwrap_or(true),
        artist_photo_revision: row.map(|(_, revision)| revision).unwrap_or(0),
    })
}

pub async fn bump_artist_photo_revision(pool: &SqlitePool) -> Result<i64, sqlx::Error> {
    sqlx::query(
        "INSERT INTO app_preferences (id, external_artist_images, artist_photo_revision, updated_at)
         VALUES (1, 1, 1, strftime('%Y-%m-%dT%H:%M:%fZ', 'now'))
         ON CONFLICT(id) DO UPDATE SET
           artist_photo_revision = artist_photo_revision + 1,
           updated_at = excluded.updated_at",
    )
    .execute(pool)
    .await?;
    let (revision,): (i64,) =
        sqlx::query_as("SELECT artist_photo_revision FROM app_preferences WHERE id = 1")
            .fetch_one(pool)
            .await?;
    Ok(revision)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ArtistPhotoOverride {
    pub artist_id: String,
    pub image_url: String,
    pub source: String,
    pub updated_at: String,
}

pub async fn load_artist_photo_override(
    pool: &SqlitePool,
    artist_id: &str,
) -> Result<Option<ArtistPhotoOverride>, sqlx::Error> {
    let row: Option<(String, String, String, String)> = sqlx::query_as(
        "SELECT artist_id, image_url, source, updated_at
         FROM artist_photo_overrides WHERE artist_id = ?",
    )
    .bind(artist_id)
    .fetch_optional(pool)
    .await?;
    Ok(row.map(
        |(artist_id, image_url, source, updated_at)| ArtistPhotoOverride {
            artist_id,
            image_url,
            source,
            updated_at,
        },
    ))
}

pub async fn save_artist_photo_override(
    pool: &SqlitePool,
    artist_id: &str,
    image_url: &str,
    source: &str,
) -> Result<ArtistPhotoOverride, sqlx::Error> {
    let updated_at: (String,) = sqlx::query_as(
        "INSERT INTO artist_photo_overrides (artist_id, image_url, source, updated_at)
         VALUES (?, ?, ?, strftime('%Y-%m-%dT%H:%M:%fZ', 'now'))
         ON CONFLICT(artist_id) DO UPDATE SET
           image_url = excluded.image_url,
           source = excluded.source,
           updated_at = excluded.updated_at
         RETURNING updated_at",
    )
    .bind(artist_id)
    .bind(image_url)
    .bind(source)
    .fetch_one(pool)
    .await?;
    Ok(ArtistPhotoOverride {
        artist_id: artist_id.to_string(),
        image_url: image_url.to_string(),
        source: source.to_string(),
        updated_at: updated_at.0,
    })
}

pub async fn delete_artist_photo_override(
    pool: &SqlitePool,
    artist_id: &str,
) -> Result<bool, sqlx::Error> {
    let result = sqlx::query("DELETE FROM artist_photo_overrides WHERE artist_id = ?")
        .bind(artist_id)
        .execute(pool)
        .await?;
    Ok(result.rows_affected() > 0)
}

pub async fn save_preferences(
    pool: &SqlitePool,
    preferences: &AppPreferences,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "INSERT INTO app_preferences (id, external_artist_images, updated_at)
         VALUES (1, ?, strftime('%Y-%m-%dT%H:%M:%fZ', 'now'))
         ON CONFLICT(id) DO UPDATE SET
           external_artist_images = excluded.external_artist_images,
           updated_at = excluded.updated_at",
    )
    .bind(i64::from(preferences.external_artist_images))
    .execute(pool)
    .await?;
    Ok(())
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SftpKeyMeta {
    pub public_key: String,
    pub fingerprint: String,
}

pub async fn load_sftp_settings(pool: &SqlitePool) -> Result<Option<SftpConfig>, sqlx::Error> {
    let row: Option<(String, i64, String, String, String)> = sqlx::query_as(
        "SELECT host, port, username, library_path, staging_path FROM sftp_settings WHERE id = 1",
    )
    .fetch_optional(pool)
    .await?;
    let Some((host, port, username, library_path, staging_path)) = row else {
        return Ok(None);
    };
    let port = u16::try_from(port).unwrap_or(22);
    Ok(Some(SftpConfig {
        host,
        port,
        username,
        library_path,
        staging_path,
    }))
}

pub async fn save_sftp_settings(pool: &SqlitePool, config: &SftpConfig) -> Result<(), sqlx::Error> {
    sqlx::query(
        "INSERT INTO sftp_settings (id, host, port, username, library_path, staging_path, updated_at)
         VALUES (1, ?, ?, ?, ?, ?, strftime('%Y-%m-%dT%H:%M:%fZ', 'now'))
         ON CONFLICT(id) DO UPDATE SET
           host = excluded.host,
           port = excluded.port,
           username = excluded.username,
           library_path = excluded.library_path,
           staging_path = excluded.staging_path,
           updated_at = excluded.updated_at",
    )
    .bind(&config.host)
    .bind(i64::from(config.port))
    .bind(&config.username)
    .bind(&config.library_path)
    .bind(&config.staging_path)
    .execute(pool)
    .await?;
    Ok(())
}

pub async fn delete_sftp_settings(pool: &SqlitePool) -> Result<(), sqlx::Error> {
    sqlx::query("DELETE FROM sftp_settings WHERE id = 1")
        .execute(pool)
        .await?;
    Ok(())
}

pub async fn load_sftp_host_key(
    pool: &SqlitePool,
    host: &str,
    port: u16,
) -> Result<Option<String>, sqlx::Error> {
    let row: Option<(String,)> =
        sqlx::query_as("SELECT fingerprint FROM sftp_host_keys WHERE host = ? AND port = ?")
            .bind(host)
            .bind(i64::from(port))
            .fetch_optional(pool)
            .await?;
    Ok(row.map(|(fingerprint,)| fingerprint))
}

pub async fn pin_sftp_host_key(
    pool: &SqlitePool,
    host: &str,
    port: u16,
    fingerprint: &str,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "INSERT INTO sftp_host_keys (host, port, fingerprint)
         VALUES (?, ?, ?)
         ON CONFLICT(host, port) DO NOTHING",
    )
    .bind(host)
    .bind(i64::from(port))
    .bind(fingerprint)
    .execute(pool)
    .await?;
    Ok(())
}

pub async fn forget_sftp_host_key(
    pool: &SqlitePool,
    host: &str,
    port: u16,
) -> Result<(), sqlx::Error> {
    sqlx::query("DELETE FROM sftp_host_keys WHERE host = ? AND port = ?")
        .bind(host)
        .bind(i64::from(port))
        .execute(pool)
        .await?;
    Ok(())
}

pub async fn load_sftp_key_meta(pool: &SqlitePool) -> Result<Option<SftpKeyMeta>, sqlx::Error> {
    let row: Option<(String, String)> =
        sqlx::query_as("SELECT public_key, fingerprint FROM sftp_key_metadata WHERE id = 1")
            .fetch_optional(pool)
            .await?;
    Ok(row.map(|(public_key, fingerprint)| SftpKeyMeta {
        public_key,
        fingerprint,
    }))
}

pub async fn save_sftp_key_meta(pool: &SqlitePool, meta: &SftpKeyMeta) -> Result<(), sqlx::Error> {
    sqlx::query(
        "INSERT INTO sftp_key_metadata (id, public_key, fingerprint, created_at)
         VALUES (1, ?, ?, strftime('%Y-%m-%dT%H:%M:%fZ', 'now'))
         ON CONFLICT(id) DO UPDATE SET
           public_key = excluded.public_key,
           fingerprint = excluded.fingerprint,
           created_at = excluded.created_at",
    )
    .bind(&meta.public_key)
    .bind(&meta.fingerprint)
    .execute(pool)
    .await?;
    Ok(())
}
