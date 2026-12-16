use std::{
    collections::{HashMap, HashSet},
    path::PathBuf,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

use reqwest::{Client, redirect::Policy};
use sha2::{Digest, Sha256};
use sqlx::SqlitePool;
use tokio::sync::{Mutex as AsyncMutex, OwnedMutexGuard, Semaphore};

use crate::{db, error::ApiError, navidrome::NavidromeClient, secrets::SecretStore};

pub const NAVIDROME_SECRET_ACCOUNT: &str = "navidrome-password";
pub const SFTP_PRIVATE_KEY_ACCOUNT: &str = "sftp-private-key";
pub const YOUTUBE_COOKIES_ACCOUNT: &str = "youtube-cookies";
pub const SPOTIFY_CLIENT_ID_ACCOUNT: &str = "spotify-client-id";
pub const SPOTIFY_CLIENT_SECRET_ACCOUNT: &str = "spotify-client-secret";
pub const APP_VERSION: &str = env!("CARGO_PKG_VERSION");

/// Short-lived Spotify Client Credentials token. It lives only in memory.
#[derive(Debug, Clone)]
pub struct SpotifyToken {
    pub value: String,
    pub expires_at: Instant,
}

/// A cached artist-name lookup against a public photo provider. The URL is
/// `None` when the provider had no exact match, so repeated image sizes and
/// page loads do not hammer the same directory.
#[derive(Debug, Clone)]
pub struct ProviderLookup {
    pub url: Option<String>,
    pub expires_at: Instant,
}

pub struct DownloadRuntime {
    pub semaphore: Arc<Semaphore>,
    pub cancelled: Arc<Mutex<HashSet<String>>>,
}

impl DownloadRuntime {
    pub fn new(concurrency: usize) -> Self {
        Self {
            semaphore: Arc::new(Semaphore::new(concurrency.max(1))),
            cancelled: Arc::new(Mutex::new(HashSet::new())),
        }
    }

    pub fn is_cancelled(&self, job_id: &str) -> bool {
        self.cancelled
            .lock()
            .map(|set| set.contains(job_id))
            .unwrap_or(false)
    }

    pub fn clear_cancel(&self, job_id: &str) {
        if let Ok(mut set) = self.cancelled.lock() {
            set.remove(job_id);
        }
    }

    pub fn mark_cancelled(&self, job_id: &str) {
        if let Ok(mut set) = self.cancelled.lock() {
            set.insert(job_id.to_string());
        }
    }
}

#[derive(Clone)]
pub struct AppState {
    pub pool: SqlitePool,
    pub secrets: Arc<dyn SecretStore>,
    pub http: Client,
    /// Client for public image providers. Unlike the Navidrome client it may
    /// follow a small number of redirects (image CDNs commonly redirect).
    pub external_http: Client,
    pub cover_cache_dir: PathBuf,
    pub web_dir: PathBuf,
    pub downloads: Arc<DownloadRuntime>,
    pub spotify_token: Arc<AsyncMutex<Option<SpotifyToken>>>,
    pub provider_lookups: Arc<Mutex<HashMap<String, ProviderLookup>>>,
    pub provider_slots: Arc<Semaphore>,
    artist_image_locks: Arc<Mutex<HashMap<String, Arc<AsyncMutex<()>>>>>,
}

impl AppState {
    pub fn new(
        pool: SqlitePool,
        secrets: Arc<dyn SecretStore>,
        http: Client,
        cover_cache_dir: PathBuf,
        web_dir: PathBuf,
    ) -> Self {
        let external_http = Client::builder()
            .connect_timeout(Duration::from_secs(4))
            .timeout(Duration::from_secs(8))
            .redirect(Policy::limited(3))
            .user_agent(format!("Shhhhify/{}", APP_VERSION))
            .build()
            .expect("valid external client configuration");
        Self {
            pool,
            secrets,
            http,
            external_http,
            cover_cache_dir,
            web_dir,
            downloads: Arc::new(DownloadRuntime::new(2)),
            spotify_token: Arc::new(AsyncMutex::new(None)),
            provider_lookups: Arc::new(Mutex::new(HashMap::new())),
            provider_slots: Arc::new(Semaphore::new(4)),
            artist_image_locks: Arc::new(Mutex::new(HashMap::new())),
        }
    }

    /// Serialise lookups for the same artist image so a grid of portraits does
    /// not trigger duplicate metadata-provider requests.
    pub async fn lock_artist_image(&self, key: &str) -> OwnedMutexGuard<()> {
        let lock = {
            let mut locks = self
                .artist_image_locks
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            locks
                .entry(key.to_string())
                .or_insert_with(|| Arc::new(AsyncMutex::new(())))
                .clone()
        };
        lock.lock_owned().await
    }

    /// Root for temporary local download workspaces, next to the cover cache.
    pub fn downloads_dir(&self) -> PathBuf {
        self.cover_cache_dir
            .parent()
            .map(|parent| parent.join("downloads"))
            .unwrap_or_else(|| self.cover_cache_dir.join("downloads"))
    }

    /// Build a client for the saved Navidrome connection.
    pub async fn navidrome_client(&self) -> Result<NavidromeClient, ApiError> {
        let settings = db::load_navidrome(&self.pool)
            .await?
            .ok_or_else(ApiError::not_configured)?;
        let password = self
            .secrets
            .get(NAVIDROME_SECRET_ACCOUNT)
            .await?
            .ok_or_else(|| {
                ApiError::new(
                    axum::http::StatusCode::CONFLICT,
                    "secret_missing",
                    "The Navidrome password is not in Keychain. Enter it again in Settings.",
                )
            })?;
        NavidromeClient::new(
            self.http.clone(),
            &settings.base_url,
            &settings.username,
            &password,
        )
        .map_err(ApiError::from_nav)
    }

    /// Build a client from a candidate form payload, falling back to the saved
    /// password when the username matches the saved one.
    pub async fn test_client(
        &self,
        base_url: &str,
        username: &str,
        password: Option<&str>,
    ) -> Result<NavidromeClient, ApiError> {
        let password = match password.filter(|value| !value.is_empty()) {
            Some(value) => value.to_string(),
            None => {
                let saved = db::load_navidrome(&self.pool)
                    .await?
                    .ok_or_else(|| ApiError::validation("Enter the Navidrome password."))?;
                if saved.username != username.trim() {
                    return Err(ApiError::validation(
                        "Enter the password for this username before testing.",
                    ));
                }
                self.secrets
                    .get(NAVIDROME_SECRET_ACCOUNT)
                    .await?
                    .ok_or_else(|| ApiError::validation("Enter the Navidrome password."))?
            }
        };
        NavidromeClient::new(self.http.clone(), base_url, username, &password)
            .map_err(ApiError::from_nav)
    }

    pub fn cover_cache_file(&self, cover_id: &str, size: Option<u32>) -> PathBuf {
        let mut hasher = Sha256::new();
        hasher.update(size.unwrap_or(0).to_string().as_bytes());
        hasher.update(b":");
        hasher.update(cover_id.as_bytes());
        let name = format!("{:x}", hasher.finalize());
        self.cover_cache_dir.join(format!("{name}.img"))
    }
}
