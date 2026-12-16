use std::{
    path::{Path, PathBuf},
    time::{Duration, Instant, SystemTime},
};

use axum::http::StatusCode;
use reqwest::Client;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};
use url::Url;

use crate::{
    db::{self, ArtistPhotoOverride},
    error::ApiError,
    state::{
        AppState, ProviderLookup, SPOTIFY_CLIENT_ID_ACCOUNT, SPOTIFY_CLIENT_SECRET_ACCOUNT,
        SpotifyToken,
    },
};

use super::covers::{self, CoverData};

const CACHE_TTL: Duration = Duration::from_secs(30 * 24 * 60 * 60);
const PLACEHOLDER_TTL: Duration = Duration::from_secs(6 * 60 * 60);
const PROVIDER_LOOKUP_TIMEOUT: Duration = Duration::from_secs(4);
const EXTERNAL_PORTRAIT_BUDGET: Duration = Duration::from_secs(8);
const MAX_IMAGE_BYTES: usize = 8 * 1024 * 1024;
const DEEZER_SEARCH_URL: &str = "https://api.deezer.com/search/artist";
const WIKIPEDIA_API_URL: &str = "https://en.wikipedia.org/w/api.php";
const SPOTIFY_TOKEN_URL: &str = "https://accounts.spotify.com/api/token";
const SPOTIFY_SEARCH_URL: &str = "https://api.spotify.com/v1/search";
/// Last.fm's generic star placeholder. Serving it would look like a broken
/// artist portrait, so it is treated as "no image".
const LASTFM_PLACEHOLDER: &str = "2a96cbd8b46e442fc41c2b86b821562f";

const PHOTO_PROVIDERS: [&str; 3] = ["spotify", "deezer", "wikipedia"];
const LABEL_SPOTIFY: &str = "Spotify";
const LABEL_DEEZER: &str = "Deezer";
const LABEL_WIKIPEDIA: &str = "Wikipedia";

enum ResolvedImage {
    Real(CoverData),
    Placeholder(CoverData),
}

#[derive(Debug, Clone)]
pub(crate) struct SpotifyFailure {
    pub message: String,
}

fn spotify_failure(message: impl Into<String>) -> SpotifyFailure {
    SpotifyFailure {
        message: message.into(),
    }
}

fn checked_artist_id(raw: &str) -> Result<&str, ApiError> {
    let id = raw.trim();
    if id.is_empty() || id.chars().count() > 256 || id.chars().any(char::is_control) {
        return Err(ApiError::validation(
            "That library item identifier is not valid.",
        ));
    }
    Ok(id)
}

fn cache_key(id: &str, size: u32, mode: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(format!("artist:{id}:{size}:{mode}").as_bytes());
    format!("{:x}", hasher.finalize())
}

fn cache_files(state: &AppState, id: &str, size: u32, mode: &str) -> (PathBuf, PathBuf) {
    let dir = state.cover_cache_dir.join("artists");
    let key = cache_key(id, size, mode);
    (
        dir.join(format!("{key}.img")),
        dir.join(format!("{key}.placeholder")),
    )
}

fn is_fresh(path: &Path, ttl: Duration) -> bool {
    let Ok(metadata) = std::fs::metadata(path) else {
        return false;
    };
    metadata
        .modified()
        .ok()
        .and_then(|modified| SystemTime::now().duration_since(modified).ok())
        .is_some_and(|age| age <= ttl)
}

fn svg_mime(bytes: &[u8]) -> Option<&'static str> {
    let text = std::str::from_utf8(bytes).ok()?.trim_start();
    text.starts_with("<svg").then_some("image/svg+xml")
}

async fn cached_image(path: &Path) -> Option<CoverData> {
    let bytes = tokio::fs::read(path).await.ok()?;
    let mime = covers::sniff_image(&bytes).or_else(|| svg_mime(&bytes))?;
    Some(CoverData {
        bytes,
        mime: mime.to_string(),
    })
}

async fn remember_image(path: &Path, placeholder: &Path, data: &CoverData) {
    if let Err(error) = covers::write_cache(path, &data.bytes).await {
        tracing::warn!(%error, "Could not cache artist image");
    }
    let _ = tokio::fs::remove_file(placeholder).await;
}

async fn remember_placeholder(path: &Path, data: &CoverData) {
    if let Err(error) = covers::write_cache(path, &data.bytes).await {
        tracing::warn!(%error, "Could not cache artist placeholder");
    }
}

async fn navidrome_cover(state: &AppState, cover_id: &str, size: u32) -> Option<CoverData> {
    match covers::cover(state, cover_id, Some(size)).await {
        Ok(data) => Some(data),
        Err(error) => {
            if error.status != StatusCode::NOT_FOUND {
                tracing::debug!(code = error.code, "Artist cover could not be read");
            }
            None
        }
    }
}

fn fold_char(character: char) -> Option<&'static str> {
    Some(match character {
        'á' | 'à' | 'â' | 'ã' | 'ä' | 'å' | 'ā' | 'ă' | 'ą' => "a",
        'æ' => "ae",
        'ç' | 'ć' | 'č' => "c",
        'ď' | 'đ' => "d",
        'é' | 'è' | 'ê' | 'ë' | 'ē' | 'ĕ' | 'ė' | 'ę' | 'ě' => "e",
        'ğ' => "g",
        'í' | 'ì' | 'î' | 'ï' | 'ī' | 'ĭ' | 'į' | 'ı' => "i",
        'ł' => "l",
        'ñ' | 'ń' | 'ň' => "n",
        'ó' | 'ò' | 'ô' | 'õ' | 'ö' | 'ø' | 'ō' | 'ŏ' | 'ő' => "o",
        'œ' => "oe",
        'ŕ' | 'ř' => "r",
        'ś' | 'š' | 'ş' => "s",
        'ß' => "ss",
        'ť' | 'ţ' => "t",
        'ú' | 'ù' | 'û' | 'ü' | 'ū' | 'ŭ' | 'ů' | 'ű' | 'ų' => "u",
        'ý' | 'ÿ' => "y",
        'ź' | 'ż' | 'ž' => "z",
        _ => return None,
    })
}

pub(crate) fn normalise_artist_name(name: &str) -> String {
    let lowered = name
        .to_lowercase()
        .replace('&', " and ")
        .replace('+', " and ");
    let mut output = String::new();
    let mut pending_space = false;
    for character in lowered.chars() {
        let folded = fold_char(character);
        if folded.is_some() || character.is_alphanumeric() {
            if pending_space && !output.is_empty() {
                output.push(' ');
            }
            pending_space = false;
            match folded {
                Some(text) => output.push_str(text),
                None => output.push(character),
            }
        } else {
            pending_space = true;
        }
    }
    if let Some(rest) = output.strip_prefix("the ") {
        output = rest.to_string();
    }
    output
}

pub(crate) fn names_match(left: &str, right: &str) -> bool {
    let left = normalise_artist_name(left);
    let right = normalise_artist_name(right);
    !left.is_empty() && left == right
}

fn primary_artist_name(name: &str) -> String {
    let trimmed = name.trim();
    let lowered = trimmed.to_lowercase();
    for marker in [" feat. ", " feat ", " featuring ", " ft. ", " ft "] {
        if let Some(index) = lowered.find(marker) {
            if let Some(prefix) = trimmed.get(..index) {
                let prefix = prefix.trim();
                if !prefix.is_empty() {
                    return prefix.to_string();
                }
            }
        }
    }
    trimmed.to_string()
}

fn search_terms(artist_name: &str) -> Vec<String> {
    let primary = primary_artist_name(artist_name);
    let mut terms: Vec<String> = Vec::new();
    let mut push = |candidate: String| {
        let candidate = candidate.trim().to_string();
        if !candidate.is_empty()
            && !terms
                .iter()
                .any(|term| term.eq_ignore_ascii_case(&candidate))
        {
            terms.push(candidate);
        }
    };
    push(primary.clone());
    push(artist_name.to_string());
    let lowered = primary.to_lowercase();
    if lowered.starts_with("the ") {
        if let Some(rest) = primary.get(4..) {
            push(rest.to_string());
        }
    }
    terms
}

fn allowed_remote_url(raw: &str) -> Option<Url> {
    let url = Url::parse(raw).ok()?;
    if !matches!(url.scheme(), "https" | "http") {
        return None;
    }
    if !url.username().is_empty() || url.password().is_some() {
        return None;
    }
    if raw.contains(LASTFM_PLACEHOLDER) {
        return None;
    }
    // Deezer uses an empty image hash for its generic silhouette placeholder.
    if raw.contains("/artist//") {
        return None;
    }
    Some(url)
}

#[derive(Debug, Clone, Copy)]
enum ImagePolicy {
    Provider(&'static str),
    Custom,
}

fn provider_host_allowed(provider: &str, raw_url: &str) -> bool {
    let Some(url) = allowed_remote_url(raw_url) else {
        return false;
    };
    if url.scheme() != "https" {
        return false;
    }
    let Some(host) = url.host_str().map(str::to_ascii_lowercase) else {
        return false;
    };
    match provider {
        "spotify" => host == "i.scdn.co" || host.ends_with(".scdn.co"),
        "deezer" => host == "cdn-images.dzcdn.net" || host.ends_with(".dzcdn.net"),
        "wikipedia" => host == "upload.wikimedia.org" || host.ends_with(".wikimedia.org"),
        _ => false,
    }
}

fn policy_allows(policy: ImagePolicy, url: &Url) -> bool {
    match policy {
        ImagePolicy::Provider(provider) => provider_host_allowed(provider, url.as_str()),
        ImagePolicy::Custom => {
            if url.scheme() != "https" {
                return false;
            }
            let Some(host) = url.host_str() else {
                return false;
            };
            let host = host.to_ascii_lowercase();
            if host == "localhost" || host.ends_with(".local") {
                return false;
            }
            match url.host() {
                Some(url::Host::Ipv4(address)) => {
                    !(address.is_private()
                        || address.is_loopback()
                        || address.is_link_local()
                        || address.is_broadcast()
                        || address.is_unspecified()
                        || address.is_multicast())
                }
                Some(url::Host::Ipv6(address)) => {
                    let segments = address.segments();
                    !(address.is_loopback()
                        || address.is_unspecified()
                        || address.is_multicast()
                        || (segments[0] & 0xfe00) == 0xfc00
                        || (segments[0] & 0xffc0) == 0xfe80)
                }
                _ => true,
            }
        }
    }
}

fn validate_custom_image_url(raw: &str) -> Result<Url, ApiError> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err(ApiError::validation("Enter an HTTPS image URL."));
    }
    if trimmed.len() > 2048 || trimmed.chars().any(char::is_control) {
        return Err(ApiError::validation(
            "That image URL is too long or not valid.",
        ));
    }
    let url = Url::parse(trimmed)
        .map_err(|_| ApiError::validation("Enter a complete HTTPS image URL."))?;
    if url.scheme() != "https" {
        return Err(ApiError::validation("Use an HTTPS image URL."));
    }
    if !url.username().is_empty() || url.password().is_some() {
        return Err(ApiError::validation(
            "Remove the username and password from the image URL.",
        ));
    }
    if url.host_str().is_none() {
        return Err(ApiError::validation("That image URL has no host."));
    }
    if !policy_allows(ImagePolicy::Custom, &url) {
        return Err(ApiError::validation(
            "Use a public HTTPS address, not a local or private network address.",
        ));
    }
    if raw.contains(LASTFM_PLACEHOLDER) || raw.contains("/artist//") {
        return Err(ApiError::validation(
            "That address points to a generic placeholder, not an artist photo.",
        ));
    }
    Ok(url)
}

fn provider_label(provider: &str) -> Option<&'static str> {
    match provider {
        "spotify" => Some(LABEL_SPOTIFY),
        "deezer" => Some(LABEL_DEEZER),
        "wikipedia" => Some(LABEL_WIKIPEDIA),
        _ => None,
    }
}

fn provider_static(provider: &str) -> Option<&'static str> {
    PHOTO_PROVIDERS
        .iter()
        .copied()
        .find(|candidate| *candidate == provider)
}

fn pick_deezer_portrait<'a>(body: &'a Value, artist_name: &str) -> Option<&'a str> {
    let candidates = body.get("data")?.as_array()?;
    let primary = primary_artist_name(artist_name);
    for candidate in candidates {
        let Some(name) = candidate.get("name").and_then(Value::as_str) else {
            continue;
        };
        if !names_match(name, artist_name) && !names_match(name, &primary) {
            continue;
        }
        for key in [
            "picture_xl",
            "picture_big",
            "picture_medium",
            "picture_small",
        ] {
            if let Some(url) = candidate
                .get(key)
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|url| !url.is_empty())
                .filter(|url| allowed_remote_url(url).is_some())
            {
                return Some(url);
            }
        }
    }
    None
}

fn pick_spotify_portrait<'a>(body: &'a Value, artist_name: &str) -> Option<&'a str> {
    let candidates = body.get("artists")?.get("items")?.as_array()?;
    let primary = primary_artist_name(artist_name);
    let mut best: Option<(u64, u64, &Value)> = None;
    for candidate in candidates {
        let Some(name) = candidate.get("name").and_then(Value::as_str) else {
            continue;
        };
        if !names_match(name, artist_name) && !names_match(name, &primary) {
            continue;
        }
        let followers = candidate
            .get("followers")
            .and_then(|followers| followers.get("total"))
            .and_then(Value::as_u64)
            .unwrap_or(0);
        let popularity = candidate
            .get("popularity")
            .and_then(Value::as_u64)
            .unwrap_or(0);
        let better = best.is_none_or(|(best_followers, best_popularity, _)| {
            (followers, popularity) > (best_followers, best_popularity)
        });
        if better {
            best = Some((followers, popularity, candidate));
        }
    }
    let item = best?.2;
    item.get("images")?
        .as_array()?
        .iter()
        .filter_map(|image| {
            let url = image.get("url").and_then(Value::as_str)?.trim();
            if url.is_empty() || !provider_host_allowed("spotify", url) {
                return None;
            }
            let width = image.get("width").and_then(Value::as_u64).unwrap_or(0);
            let height = image.get("height").and_then(Value::as_u64).unwrap_or(0);
            Some((width.max(height), url))
        })
        .max_by_key(|(size, _)| *size)
        .map(|(_, url)| url)
}

async fn deezer_portrait(client: &Client, artist_name: &str) -> Option<String> {
    for term in search_terms(artist_name) {
        let response = match client
            .get(DEEZER_SEARCH_URL)
            .query(&[("q", term.as_str()), ("limit", "8")])
            .send()
            .await
        {
            Ok(response) => response,
            Err(_) => return None,
        };
        if !response.status().is_success() {
            continue;
        }
        let Ok(body) = response.json::<Value>().await else {
            continue;
        };
        if let Some(url) = pick_deezer_portrait(&body, artist_name) {
            return Some(url.to_string());
        }
    }
    None
}

fn music_words_match(text: &str) -> bool {
    let lowered = text.to_lowercase();
    lowered
        .split(|character: char| !character.is_alphanumeric())
        .any(|word| {
            matches!(
                word,
                "band"
                    | "musician"
                    | "musicians"
                    | "singer"
                    | "singers"
                    | "rapper"
                    | "rappers"
                    | "duo"
                    | "group"
                    | "dj"
                    | "djs"
                    | "producer"
                    | "producers"
                    | "songwriter"
                    | "songwriters"
                    | "composer"
                    | "composers"
                    | "orchestra"
                    | "choir"
                    | "guitarist"
                    | "drummer"
                    | "pianist"
                    | "vocalist"
                    | "musical"
                    | "music"
            )
        })
        || lowered.contains("hip hop")
        || lowered.contains("hip-hop")
        || lowered.contains("recording artist")
        || lowered.contains("rock group")
        || lowered.contains("pop group")
        || lowered.contains("record producer")
}

fn wikipedia_title_score(title: &str, artist_name: &str, description: Option<&str>) -> Option<u8> {
    let trimmed = title.trim();
    let score = match trimmed.split_once('(') {
        None => names_match(trimmed, artist_name).then_some(2)?,
        Some((base, rest)) => {
            if !names_match(base.trim(), artist_name) {
                return None;
            }
            let suffix = rest.trim_end().strip_suffix(')').unwrap_or(rest);
            music_words_match(suffix).then_some(1)?
        }
    };
    // A plain title such as "Lumen Field" can be a stadium rather than a band.
    // Wikipedia's short description is the cheapest way to reject those pages.
    if let Some(description) = description.map(str::trim).filter(|value| !value.is_empty()) {
        if !music_words_match(description) {
            return None;
        }
    }
    Some(score)
}

fn wikipedia_page_image(page: &Value) -> Option<&str> {
    let thumbnail = page
        .get("thumbnail")
        .and_then(|image| image.get("source"))
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|url| !url.is_empty())
        .filter(|url| provider_host_allowed("wikipedia", url));
    thumbnail.or_else(|| {
        page.get("original")
            .and_then(|image| image.get("source"))
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|url| !url.is_empty())
            .filter(|url| provider_host_allowed("wikipedia", url))
    })
}

fn pick_wikipedia_portrait<'a>(body: &'a Value, artist_name: &str) -> Option<&'a str> {
    let pages = body.get("query")?.get("pages")?.as_object()?;
    let mut best: Option<(u8, &str)> = None;
    for page in pages.values() {
        let Some(title) = page.get("title").and_then(Value::as_str) else {
            continue;
        };
        let description = page.get("description").and_then(Value::as_str);
        let Some(score) = wikipedia_title_score(title, artist_name, description) else {
            continue;
        };
        let Some(url) = wikipedia_page_image(page) else {
            continue;
        };
        if best.is_none_or(|(best_score, _)| score > best_score) {
            best = Some((score, url));
        }
    }
    best.map(|(_, url)| url)
}

async fn wikipedia_portrait(client: &Client, artist_name: &str) -> Option<String> {
    for term in search_terms(artist_name) {
        let response = match client
            .get(WIKIPEDIA_API_URL)
            .query(&[
                ("action", "query"),
                ("format", "json"),
                ("generator", "search"),
                ("gsrnamespace", "0"),
                ("gsrsearch", term.as_str()),
                ("gsrlimit", "8"),
                ("prop", "pageimages|description"),
                ("piprop", "thumbnail|original"),
                ("pithumbsize", "1200"),
            ])
            .send()
            .await
        {
            Ok(response) => response,
            Err(_) => return None,
        };
        if !response.status().is_success() {
            continue;
        }
        let Ok(body) = response.json::<Value>().await else {
            continue;
        };
        if let Some(url) = pick_wikipedia_portrait(&body, artist_name) {
            return Some(url.to_string());
        }
    }
    None
}

async fn spotify_credentials(state: &AppState) -> Option<(String, String)> {
    let client_id = state
        .secrets
        .get(SPOTIFY_CLIENT_ID_ACCOUNT)
        .await
        .ok()
        .flatten()?;
    let client_secret = state
        .secrets
        .get(SPOTIFY_CLIENT_SECRET_ACCOUNT)
        .await
        .ok()
        .flatten()?;
    (!client_id.trim().is_empty() && !client_secret.trim().is_empty())
        .then_some((client_id, client_secret))
}

pub(crate) async fn clear_spotify_token(state: &AppState) {
    *state.spotify_token.lock().await = None;
}

/// Obtain a Client Credentials token. The token is cached in memory until
/// shortly before it expires and is never written to disk.
pub(crate) async fn spotify_access_token(
    state: &AppState,
    force_refresh: bool,
) -> Result<String, SpotifyFailure> {
    let mut guard = state.spotify_token.lock().await;
    if !force_refresh {
        if let Some(token) = guard.as_ref() {
            if token.expires_at > Instant::now() + Duration::from_secs(5) {
                return Ok(token.value.clone());
            }
        }
    }
    let Some((client_id, client_secret)) = spotify_credentials(state).await else {
        return Err(spotify_failure(
            "Save a Spotify Client ID and Client Secret first.",
        ));
    };
    let response = state
        .external_http
        .post(SPOTIFY_TOKEN_URL)
        .basic_auth(client_id.trim(), Some(client_secret.trim()))
        .form(&[("grant_type", "client_credentials")])
        .send()
        .await
        .map_err(|_| {
            spotify_failure("Spotify could not be reached. Check the connection and try again.")
        })?;
    let status = response.status();
    if !status.is_success() {
        let message = match status.as_u16() {
            400 | 401 | 403 => "Spotify rejected the Client ID or Client Secret.",
            429 => "Spotify is rate-limiting requests. Try again in a moment.",
            500..=599 => "Spotify is temporarily unavailable. Try again in a moment.",
            _ => "Spotify did not accept these credentials.",
        };
        return Err(spotify_failure(message));
    }
    let Ok(body) = response.json::<Value>().await else {
        return Err(spotify_failure("Spotify returned an unexpected response."));
    };
    let Some(token) = body
        .get("access_token")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|token| !token.is_empty())
        .map(str::to_string)
    else {
        return Err(spotify_failure("Spotify returned an unexpected response."));
    };
    let expires_in = body
        .get("expires_in")
        .and_then(Value::as_u64)
        .unwrap_or(3600);
    let lifetime = expires_in.saturating_sub(60).max(30);
    *guard = Some(SpotifyToken {
        value: token.clone(),
        expires_at: Instant::now() + Duration::from_secs(lifetime),
    });
    Ok(token)
}

async fn spotify_portrait(client: &Client, state: &AppState, artist_name: &str) -> Option<String> {
    for attempt in 0..2 {
        let token = match spotify_access_token(state, attempt > 0).await {
            Ok(token) => token,
            Err(error) => {
                tracing::debug!(message = %error.message, "Spotify photo lookup unavailable");
                return None;
            }
        };
        let mut retry_with_fresh_token = false;
        for term in search_terms(artist_name) {
            let response = match client
                .get(SPOTIFY_SEARCH_URL)
                .bearer_auth(&token)
                .query(&[("q", term.as_str()), ("type", "artist"), ("limit", "10")])
                .send()
                .await
            {
                Ok(response) => response,
                Err(_) => return None,
            };
            if response.status() == StatusCode::UNAUTHORIZED && attempt == 0 {
                retry_with_fresh_token = true;
                break;
            }
            if response.status() == StatusCode::TOO_MANY_REQUESTS {
                tracing::debug!("Spotify rate-limited an artist photo lookup");
                return None;
            }
            if !response.status().is_success() {
                continue;
            }
            let Ok(body) = response.json::<Value>().await else {
                continue;
            };
            if let Some(url) = pick_spotify_portrait(&body, artist_name) {
                return Some(url.to_string());
            }
        }
        if !retry_with_fresh_token {
            return None;
        }
        clear_spotify_token(state).await;
    }
    None
}

fn lookup_key(provider: &str, revision: i64, artist_name: &str) -> String {
    format!(
        "{provider}:r{revision}:{}",
        normalise_artist_name(artist_name)
    )
}

fn cached_lookup(state: &AppState, key: &str) -> Option<Option<String>> {
    let now = Instant::now();
    let mut guard = state
        .provider_lookups
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    if let Some(entry) = guard.get(key) {
        if entry.expires_at > now {
            return Some(entry.url.clone());
        }
        guard.remove(key);
    }
    None
}

fn remember_lookup(state: &AppState, key: String, url: Option<String>) {
    let ttl = if url.is_some() {
        Duration::from_secs(6 * 60 * 60)
    } else {
        Duration::from_secs(30 * 60)
    };
    let mut guard = state
        .provider_lookups
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    if guard.len() > 512 {
        let now = Instant::now();
        guard.retain(|_, entry| entry.expires_at > now);
    }
    guard.insert(
        key,
        ProviderLookup {
            url,
            expires_at: Instant::now() + ttl,
        },
    );
}

/// Run one provider lookup behind a concurrency permit and a short cache.
/// Positive and negative results are cached so a grid of portraits does not
/// repeat the same directory search for every image size.
async fn cached_provider_lookup<F>(
    state: &AppState,
    provider: &str,
    revision: i64,
    artist_name: &str,
    future: F,
) -> Option<String>
where
    F: std::future::Future<Output = Option<String>>,
{
    let key = lookup_key(provider, revision, artist_name);
    if let Some(cached) = cached_lookup(state, &key) {
        return cached;
    }
    let permit = state.provider_slots.clone().acquire_owned().await.ok()?;
    if let Some(cached) = cached_lookup(state, &key) {
        return cached;
    }
    let result = tokio::time::timeout(PROVIDER_LOOKUP_TIMEOUT, future)
        .await
        .ok()
        .flatten()
        .filter(|url| provider_host_allowed(provider, url));
    drop(permit);
    remember_lookup(state, key, result.clone());
    result
}

async fn provider_url(
    state: &AppState,
    client: &Client,
    provider: &'static str,
    artist_name: &str,
    revision: i64,
) -> Option<String> {
    match provider {
        "spotify" => {
            cached_provider_lookup(
                state,
                "spotify",
                revision,
                artist_name,
                spotify_portrait(client, state, artist_name),
            )
            .await
        }
        "deezer" => {
            cached_provider_lookup(
                state,
                "deezer",
                revision,
                artist_name,
                deezer_portrait(client, artist_name),
            )
            .await
        }
        "wikipedia" => {
            cached_provider_lookup(
                state,
                "wikipedia",
                revision,
                artist_name,
                wikipedia_portrait(client, artist_name),
            )
            .await
        }
        _ => None,
    }
}

async fn fetch_remote_image(
    client: &Client,
    raw_url: &str,
    policy: ImagePolicy,
) -> Option<CoverData> {
    let url = allowed_remote_url(raw_url)?;
    if !policy_allows(policy, &url) {
        return None;
    }
    let response = client.get(url).send().await.ok()?;
    if !response.status().is_success() {
        return None;
    }
    if response
        .content_length()
        .is_some_and(|length| length as usize > MAX_IMAGE_BYTES)
    {
        return None;
    }
    let bytes = response.bytes().await.ok()?;
    if bytes.is_empty() || bytes.len() > MAX_IMAGE_BYTES {
        return None;
    }
    let mime = covers::sniff_image(&bytes)?;
    Some(CoverData {
        bytes: bytes.to_vec(),
        mime: mime.to_string(),
    })
}

async fn external_portrait_inner(
    state: &AppState,
    client: &Client,
    artist_name: &str,
    revision: i64,
) -> Option<CoverData> {
    for provider in PHOTO_PROVIDERS {
        let Some(url) = provider_url(state, client, provider, artist_name, revision).await else {
            continue;
        };
        if let Some(data) = fetch_remote_image(client, &url, ImagePolicy::Provider(provider)).await
        {
            return Some(data);
        }
    }
    None
}

async fn external_portrait(
    state: &AppState,
    client: &Client,
    artist_name: &str,
    revision: i64,
) -> Option<CoverData> {
    tokio::time::timeout(
        EXTERNAL_PORTRAIT_BUDGET,
        external_portrait_inner(state, client, artist_name, revision),
    )
    .await
    .ok()
    .flatten()
}

fn xml_escape(input: &str) -> String {
    input
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&apos;")
}

fn artist_initials(name: &str) -> String {
    let words: Vec<String> = name
        .split_whitespace()
        .filter_map(|word| {
            word.chars()
                .find(|character| character.is_alphanumeric())
                .map(|character| character.to_uppercase().collect::<String>())
        })
        .collect();
    if words.is_empty() {
        "?".to_string()
    } else if words.len() == 1 {
        words[0].clone()
    } else {
        format!("{}{}", words[0], words[words.len() - 1])
    }
}

const AVATAR_PALETTES: [(&str, &str, &str); 8] = [
    ("#6d4c41", "#2e1f1a", "#f7efe3"),
    ("#3f5d6b", "#172a33", "#f2f4ee"),
    ("#6b4f6e", "#2a1d2e", "#f6eef2"),
    ("#4e6147", "#1d2a1a", "#f1f5ec"),
    ("#7a5a3a", "#2d2015", "#fbf3e6"),
    ("#455670", "#1a2233", "#eef2f8"),
    ("#7a4343", "#2c1717", "#fbeee8"),
    ("#54636b", "#1f282d", "#eef4f4"),
];

fn generated_avatar(name: &str) -> CoverData {
    let digest = Sha256::digest(name.as_bytes());
    let palette = AVATAR_PALETTES[usize::from(digest[0]) % AVATAR_PALETTES.len()];
    let initials = xml_escape(&artist_initials(name));
    let svg = format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 600 600" width="600" height="600"><defs><linearGradient id="g" x1="0" y1="0" x2="1" y2="1"><stop offset="0" stop-color="{}"/><stop offset="1" stop-color="{}"/></linearGradient></defs><rect width="600" height="600" fill="url(#g)"/><text x="300" y="300" text-anchor="middle" dominant-baseline="central" font-family="-apple-system, BlinkMacSystemFont, 'Helvetica Neue', Arial, sans-serif" font-size="230" font-weight="600" letter-spacing="4" fill="{}">{}</text></svg>"#,
        palette.0, palette.1, palette.2, initials
    );
    CoverData {
        bytes: svg.into_bytes(),
        mime: "image/svg+xml".to_string(),
    }
}

fn override_mode_token(override_row: Option<&ArtistPhotoOverride>) -> String {
    let Some(row) = override_row else {
        return "none".to_string();
    };
    let mut hasher = Sha256::new();
    hasher.update(row.source.as_bytes());
    hasher.update(b":");
    hasher.update(row.image_url.as_bytes());
    hasher.update(b":");
    hasher.update(row.updated_at.as_bytes());
    format!("{:x}", hasher.finalize())[..16].to_string()
}

fn override_policy(source: &str) -> Option<ImagePolicy> {
    if source == "custom" {
        return Some(ImagePolicy::Custom);
    }
    provider_static(source).map(ImagePolicy::Provider)
}

async fn fetch_override_image(state: &AppState, row: &ArtistPhotoOverride) -> Option<CoverData> {
    let policy = override_policy(&row.source)?;
    if matches!(policy, ImagePolicy::Custom) {
        validate_custom_image_url(&row.image_url).ok()?;
    }
    fetch_remote_image(&state.external_http, &row.image_url, policy).await
}

async fn resolve_artist_image(
    state: &AppState,
    client: &Client,
    artist_name: &str,
    album_cover: Option<&str>,
    artist_cover: Option<&str>,
    size: u32,
    allow_external: bool,
    revision: i64,
    override_row: Option<&ArtistPhotoOverride>,
) -> Result<ResolvedImage, ApiError> {
    // 1. A photo deliberately chosen for this artist always wins. Custom URLs
    //    are explicit user content and keep working when online lookups are off.
    if let Some(row) = override_row {
        if let Some(data) = fetch_override_image(state, row).await {
            return Ok(ResolvedImage::Real(data));
        }
        tracing::debug!("Chosen artist photo could not be loaded; trying automatic sources");
    }

    // 2. Public photo directories, matched strictly by normalized artist name.
    if allow_external {
        if let Some(data) = external_portrait(state, client, artist_name, revision).await {
            return Ok(ResolvedImage::Real(data));
        }
    }

    // 3. Artwork Navidrome already associates with the artist.
    if let Some(cover_art) = artist_cover {
        if let Some(data) = navidrome_cover(state, cover_art, size).await {
            return Ok(ResolvedImage::Real(data));
        }
    }

    // 4. A representative album cover keeps every card populated.
    if let Some(cover_art) = album_cover {
        if let Some(data) = navidrome_cover(state, cover_art, size).await {
            return Ok(ResolvedImage::Real(data));
        }
    }

    // 5. Nothing matched: a deterministic initials avatar.
    Ok(ResolvedImage::Placeholder(generated_avatar(artist_name)))
}

/// Resolve an artist portrait. `provider` is only used by the photo picker to
/// request a preview from one specific provider; normal page requests omit it
/// and use the full automatic chain.
pub async fn artist_image(
    state: &AppState,
    raw_id: &str,
    raw_size: Option<u32>,
    raw_provider: Option<&str>,
) -> Result<CoverData, ApiError> {
    let id = checked_artist_id(raw_id)?;
    let size = raw_size.unwrap_or(600).clamp(64, 1200);
    let preferences = db::load_preferences(&state.pool).await?;
    let allow_external = preferences.external_artist_images;
    let revision = preferences.artist_photo_revision;

    if let Some(provider_raw) = raw_provider
        .map(str::trim)
        .filter(|value| !value.is_empty())
    {
        let provider = provider_static(provider_raw)
            .ok_or_else(|| ApiError::validation("That artist photo source is not supported."))?;
        if !allow_external {
            return Err(ApiError::new(
                StatusCode::CONFLICT,
                "artist_photos_offline",
                "Online artist photos are turned off in Settings.",
            ));
        }
        let mode = format!("candidate:{provider}:r{revision}");
        let (cache_path, placeholder_path) = cache_files(state, id, size, &mode);
        if is_fresh(&cache_path, CACHE_TTL) {
            if let Some(data) = cached_image(&cache_path).await {
                return Ok(data);
            }
        }
        let _guard = state
            .lock_artist_image(&format!("{id}:{size}:{mode}"))
            .await;
        if is_fresh(&cache_path, CACHE_TTL) {
            if let Some(data) = cached_image(&cache_path).await {
                return Ok(data);
            }
        }
        let client = state.navidrome_client().await?;
        let detail = client.get_artist(id).await.map_err(ApiError::from_nav)?;
        let Some(url) = provider_url(
            state,
            &state.external_http,
            provider,
            &detail.artist.name,
            revision,
        )
        .await
        else {
            return Err(ApiError::new(
                StatusCode::NOT_FOUND,
                "artist_photo_unavailable",
                "No matching photo was found from that source.",
            ));
        };
        let Some(data) =
            fetch_remote_image(&state.external_http, &url, ImagePolicy::Provider(provider)).await
        else {
            return Err(ApiError::new(
                StatusCode::BAD_GATEWAY,
                "artist_photo_unavailable",
                "That source's photo could not be downloaded.",
            ));
        };
        remember_image(&cache_path, &placeholder_path, &data).await;
        return Ok(data);
    }

    let override_row = db::load_artist_photo_override(&state.pool, id).await?;
    let mode = format!(
        "{}:r{}:o{}",
        if allow_external { "online" } else { "local" },
        revision,
        override_mode_token(override_row.as_ref())
    );
    let (cache_path, placeholder_path) = cache_files(state, id, size, &mode);
    if is_fresh(&cache_path, CACHE_TTL) {
        if let Some(data) = cached_image(&cache_path).await {
            return Ok(data);
        }
    }
    if is_fresh(&placeholder_path, PLACEHOLDER_TTL) {
        if let Some(data) = cached_image(&placeholder_path).await {
            return Ok(data);
        }
    }

    let _guard = state
        .lock_artist_image(&format!("{id}:{size}:{mode}"))
        .await;

    // Another request may have resolved the image while this one waited.
    if is_fresh(&cache_path, CACHE_TTL) {
        if let Some(data) = cached_image(&cache_path).await {
            return Ok(data);
        }
    }
    if is_fresh(&placeholder_path, PLACEHOLDER_TTL) {
        if let Some(data) = cached_image(&placeholder_path).await {
            return Ok(data);
        }
    }

    let client = state.navidrome_client().await?;
    let detail = client.get_artist(id).await.map_err(ApiError::from_nav)?;
    let album_cover = detail
        .albums
        .iter()
        .filter(|album| album.cover_art.is_some())
        .max_by_key(|album| album.year.unwrap_or(0))
        .or_else(|| detail.albums.iter().find(|album| album.cover_art.is_some()))
        .and_then(|album| album.cover_art.as_deref());

    match resolve_artist_image(
        state,
        &state.external_http,
        &detail.artist.name,
        album_cover,
        detail.artist.cover_art.as_deref(),
        size,
        allow_external,
        revision,
        override_row.as_ref(),
    )
    .await?
    {
        ResolvedImage::Real(data) => {
            remember_image(&cache_path, &placeholder_path, &data).await;
            Ok(data)
        }
        ResolvedImage::Placeholder(data) => {
            remember_placeholder(&placeholder_path, &data).await;
            Ok(data)
        }
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ArtistPhotoCandidate {
    pub source: &'static str,
    pub label: &'static str,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ArtistPhotoOptions {
    /// "automatic", "spotify", "deezer", "wikipedia" or "custom".
    pub selected: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub custom_url: Option<String>,
    pub candidates: Vec<ArtistPhotoCandidate>,
    pub spotify_configured: bool,
    pub online_enabled: bool,
}

fn selected_source(override_row: Option<&ArtistPhotoOverride>) -> String {
    match override_row {
        None => "automatic".to_string(),
        Some(row) if row.source == "custom" => "custom".to_string(),
        Some(row) if provider_static(&row.source).is_some() => row.source.clone(),
        Some(_) => "automatic".to_string(),
    }
}

pub async fn artist_photo_options(
    state: &AppState,
    raw_id: &str,
) -> Result<ArtistPhotoOptions, ApiError> {
    let id = checked_artist_id(raw_id)?;
    let preferences = db::load_preferences(&state.pool).await?;
    let revision = preferences.artist_photo_revision;
    let override_row = db::load_artist_photo_override(&state.pool, id).await?;
    let spotify_configured = spotify_credentials(state).await.is_some();
    let client = state.navidrome_client().await?;
    let detail = client.get_artist(id).await.map_err(ApiError::from_nav)?;
    let artist_name = detail.artist.name.as_str();

    let mut candidates = Vec::new();
    if preferences.external_artist_images {
        let (spotify, deezer, wikipedia) = tokio::join!(
            provider_url(
                state,
                &state.external_http,
                "spotify",
                artist_name,
                revision
            ),
            provider_url(state, &state.external_http, "deezer", artist_name, revision),
            provider_url(
                state,
                &state.external_http,
                "wikipedia",
                artist_name,
                revision
            ),
        );
        for (provider, found) in [
            ("spotify", spotify.is_some()),
            ("deezer", deezer.is_some()),
            ("wikipedia", wikipedia.is_some()),
        ] {
            if found {
                if let Some(label) = provider_label(provider) {
                    candidates.push(ArtistPhotoCandidate {
                        source: provider,
                        label,
                    });
                }
            }
        }
    }

    let selected = selected_source(override_row.as_ref());
    let custom_url = override_row
        .as_ref()
        .filter(|row| row.source == "custom")
        .map(|row| row.image_url.clone());
    Ok(ArtistPhotoOptions {
        selected,
        custom_url,
        candidates,
        spotify_configured,
        online_enabled: preferences.external_artist_images,
    })
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ArtistPhotoInput {
    pub source: String,
    #[serde(default)]
    pub image_url: Option<String>,
}

pub async fn save_artist_photo(
    state: &AppState,
    raw_id: &str,
    input: ArtistPhotoInput,
) -> Result<serde_json::Value, ApiError> {
    let id = checked_artist_id(raw_id)?;
    let preferences = db::load_preferences(&state.pool).await?;
    let revision = preferences.artist_photo_revision;
    let source = input.source.trim().to_ascii_lowercase();

    let (image_url, stored_source) = if source == "custom" {
        let raw_url = input.image_url.as_deref().unwrap_or("");
        let validated = validate_custom_image_url(raw_url)?;
        if fetch_remote_image(
            &state.external_http,
            validated.as_str(),
            ImagePolicy::Custom,
        )
        .await
        .is_none()
        {
            return Err(ApiError::validation(
                "That URL did not return a usable image. Use a direct HTTPS link to a JPEG, PNG or WebP image.",
            ));
        }
        (validated.as_str().trim().to_string(), "custom".to_string())
    } else if let Some(provider) = provider_static(&source) {
        if !preferences.external_artist_images {
            return Err(ApiError::validation(
                "Turn on online artist photos in Settings before choosing a directory photo.",
            ));
        }
        let client = state.navidrome_client().await?;
        let detail = client.get_artist(id).await.map_err(ApiError::from_nav)?;
        let Some(url) = provider_url(
            state,
            &state.external_http,
            provider,
            &detail.artist.name,
            revision,
        )
        .await
        else {
            return Err(ApiError::validation(
                "No matching photo was found from that source. Try another one.",
            ));
        };
        if fetch_remote_image(&state.external_http, &url, ImagePolicy::Provider(provider))
            .await
            .is_none()
        {
            return Err(ApiError::validation(
                "That photo could not be downloaded. Try another source.",
            ));
        }
        (url, provider.to_string())
    } else {
        return Err(ApiError::validation("Choose a valid artist photo source."));
    };

    db::save_artist_photo_override(&state.pool, id, &image_url, &stored_source).await?;
    Ok(serde_json::json!({ "ok": true }))
}

pub async fn clear_artist_photo(
    state: &AppState,
    raw_id: &str,
) -> Result<serde_json::Value, ApiError> {
    let id = checked_artist_id(raw_id)?;
    db::delete_artist_photo_override(&state.pool, id).await?;
    Ok(serde_json::json!({ "ok": true }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn artist_names_match_case_and_spacing() {
        assert!(names_match("Radiohead", " radiohead "));
        assert!(names_match("The Beatles", "Beatles"));
        assert!(names_match("Beyoncé", "Beyonce"));
        assert!(names_match("Simon & Garfunkel", "Simon and Garfunkel"));
        assert!(names_match("AC/DC", "AC DC"));
        assert!(!names_match("Radiohead", "Radio Active"));
        assert!(!names_match("", "Radiohead"));
    }

    #[test]
    fn primary_artist_name_strips_collaboration_suffixes() {
        assert_eq!(primary_artist_name("Mina Vale feat. Someone"), "Mina Vale");
        assert_eq!(primary_artist_name("Mina Vale ft. Someone"), "Mina Vale");
        assert_eq!(primary_artist_name("Mina Vale"), "Mina Vale");
    }

    #[test]
    fn search_terms_include_primary_and_without_the() {
        let terms = search_terms("The Beatles feat. Someone");
        assert_eq!(
            terms,
            vec!["The Beatles", "The Beatles feat. Someone", "Beatles"]
        );
    }

    #[test]
    fn deezer_pick_requires_a_matching_name() {
        let body = json!({
            "data": [
                { "name": "Radiohead Tribute", "picture_xl": "https://cdn-images.dzcdn.net/images/artist/wrong/1000x1000.jpg" },
                { "name": "Radiohead", "picture_xl": "https://cdn-images.dzcdn.net/images/artist/right/1000x1000.jpg" }
            ]
        });
        assert_eq!(
            pick_deezer_portrait(&body, "Radiohead"),
            Some("https://cdn-images.dzcdn.net/images/artist/right/1000x1000.jpg")
        );
    }

    #[test]
    fn deezer_pick_skips_placeholder_pictures() {
        let body = json!({
            "data": [
                {
                    "name": "Mina Vale",
                    "picture_xl": "https://cdn-images.dzcdn.net/images/artist//1000x1000-000000-80-0-0.jpg",
                    "picture_big": "https://cdn-images.dzcdn.net/images/artist//500x500-000000-80-0-0.jpg"
                },
                {
                    "name": "Mina Vale",
                    "picture_xl": "https://cdn-images.dzcdn.net/images/artist/real/1000x1000.jpg"
                }
            ]
        });
        assert_eq!(
            pick_deezer_portrait(&body, "Mina Vale"),
            Some("https://cdn-images.dzcdn.net/images/artist/real/1000x1000.jpg")
        );
    }

    #[test]
    fn spotify_pick_requires_exact_name_and_takes_largest_image() {
        let body = json!({
            "artists": {
                "items": [
                    {
                        "name": "Mina Vale Tribute",
                        "followers": { "total": 9000000 },
                        "images": [{ "url": "https://i.scdn.co/image/wrong", "width": 640, "height": 640 }]
                    },
                    {
                        "name": "Mina Vale",
                        "followers": { "total": 1200 },
                        "popularity": 55,
                        "images": [
                            { "url": "https://i.scdn.co/image/small", "width": 160, "height": 160 },
                            { "url": "https://i.scdn.co/image/large", "width": 640, "height": 640 },
                            { "url": "https://i.scdn.co/image/medium", "width": 320, "height": 320 }
                        ]
                    },
                    {
                        "name": "Mina Vale",
                        "followers": { "total": 900000 },
                        "popularity": 70,
                        "images": [
                            { "url": "https://i.scdn.co/image/popular", "width": 640, "height": 640 }
                        ]
                    }
                ]
            }
        });
        assert_eq!(
            pick_spotify_portrait(&body, "Mina Vale"),
            Some("https://i.scdn.co/image/popular")
        );
        assert_eq!(pick_spotify_portrait(&body, "Nobody Here"), None);
    }

    #[test]
    fn wikipedia_pick_accepts_exact_or_music_pages_only() {
        let body = json!({
            "query": {
                "pages": {
                    "1": {
                        "title": "Muse (disambiguation)",
                        "description": "Wikimedia disambiguation page",
                        "thumbnail": { "source": "https://upload.wikimedia.org/wrong.jpg" }
                    },
                    "2": {
                        "title": "Muse (band)",
                        "description": "English rock band",
                        "thumbnail": { "source": "https://upload.wikimedia.org/muse.jpg" }
                    },
                    "3": {
                        "title": "Muse (album)",
                        "description": "Album by the band Muse",
                        "thumbnail": { "source": "https://upload.wikimedia.org/album.jpg" }
                    },
                    "4": {
                        "title": "Muses",
                        "description": "Greek goddesses",
                        "thumbnail": { "source": "https://upload.wikimedia.org/muses.jpg" }
                    }
                }
            }
        });
        assert_eq!(
            pick_wikipedia_portrait(&body, "Muse"),
            Some("https://upload.wikimedia.org/muse.jpg")
        );

        let exact = json!({
            "query": {
                "pages": {
                    "1": {
                        "title": "Adele",
                        "description": "English singer-songwriter",
                        "original": { "source": "https://upload.wikimedia.org/adele-original.jpg" },
                        "thumbnail": { "source": "https://upload.wikimedia.org/adele-thumb.jpg" }
                    }
                }
            }
        });
        assert_eq!(
            pick_wikipedia_portrait(&exact, "Adele"),
            Some("https://upload.wikimedia.org/adele-thumb.jpg")
        );

        let stadium = json!({
            "query": {
                "pages": {
                    "1": {
                        "title": "Lumen Field",
                        "description": "Stadium in Seattle, Washington",
                        "thumbnail": { "source": "https://upload.wikimedia.org/stadium.jpg" }
                    }
                }
            }
        });
        assert_eq!(pick_wikipedia_portrait(&stadium, "Lumen Field"), None);
    }

    #[test]
    fn remote_urls_reject_unsafe_or_placeholder_sources() {
        assert!(allowed_remote_url("https://example.test/photo.jpg").is_some());
        assert!(allowed_remote_url("file:///etc/passwd").is_none());
        assert!(allowed_remote_url("https://user:pass@example.test/photo.jpg").is_none());
        assert!(
            allowed_remote_url(&format!("https://lastfm.example/{LASTFM_PLACEHOLDER}.png"))
                .is_none()
        );
        assert!(
            allowed_remote_url(
                "https://cdn-images.dzcdn.net/images/artist//1000x1000-000000-80-0-0.jpg"
            )
            .is_none()
        );
    }

    #[test]
    fn provider_hosts_are_restricted_to_their_cdn() {
        assert!(provider_host_allowed(
            "spotify",
            "https://i.scdn.co/image/abc"
        ));
        assert!(!provider_host_allowed(
            "spotify",
            "https://example.test/photo.jpg"
        ));
        assert!(!provider_host_allowed(
            "spotify",
            "http://i.scdn.co/image/abc"
        ));
        assert!(provider_host_allowed(
            "deezer",
            "https://cdn-images.dzcdn.net/images/artist/abc/1000x1000.jpg"
        ));
        assert!(provider_host_allowed(
            "wikipedia",
            "https://upload.wikimedia.org/wikipedia/commons/a/ab/Artist.jpg"
        ));
        assert!(!provider_host_allowed(
            "wikipedia",
            "https://example.test/artist.jpg"
        ));
    }

    #[test]
    fn custom_image_urls_require_public_https() {
        assert!(validate_custom_image_url("https://images.example.test/artist.jpg").is_ok());
        assert!(validate_custom_image_url("http://images.example.test/artist.jpg").is_err());
        assert!(validate_custom_image_url("https://localhost/artist.jpg").is_err());
        assert!(validate_custom_image_url("https://127.0.0.1/artist.jpg").is_err());
        assert!(validate_custom_image_url("https://10.0.0.8/artist.jpg").is_err());
        assert!(validate_custom_image_url("https://192.168.1.4/artist.jpg").is_err());
        assert!(validate_custom_image_url("https://[::1]/artist.jpg").is_err());
        assert!(validate_custom_image_url("https://user:pass@images.example.test/a.jpg").is_err());
        assert!(
            validate_custom_image_url(
                "https://images.example.test/2a96cbd8b46e442fc41c2b86b821562f.png"
            )
            .is_err()
        );
    }

    #[test]
    fn generated_avatar_is_svg_with_initials() {
        let avatar = generated_avatar("Mina Vale");
        assert_eq!(avatar.mime, "image/svg+xml");
        let svg = String::from_utf8(avatar.bytes).unwrap();
        assert!(svg.starts_with("<svg"));
        assert!(svg.contains(">MV</text>"));
        assert!(svg_mime(svg.as_bytes()).is_some());
        assert_eq!(xml_escape("<&>"), "&lt;&amp;&gt;");
    }
}
