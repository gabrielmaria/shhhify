use std::time::Duration;

use md5::{Digest, Md5};
use reqwest::{Client, header, redirect::Policy};
use serde_json::Value;
use thiserror::Error;
use url::Url;
use uuid::Uuid;

use super::models::{
    AlbumDetail, AlbumSummary, ArtistDetail, ArtistInfo, ArtistSummary, LibraryOverview,
    PlaylistDetail, PlaylistSummary, SearchResults, ServerInfo, Track, parse_album, parse_albums,
    parse_artist, parse_artist_info, parse_artists, parse_playlist, parse_playlist_list,
    parse_server_info, parse_tracks, value_list,
};

const API_VERSION: &str = "1.16.1";
const CLIENT_NAME: &str = "Shhhhify";
const MAX_COVER_BYTES: usize = 10 * 1024 * 1024;

#[derive(Debug, Clone)]
pub struct StreamData {
    pub status: u16,
    pub content_type: String,
    pub content_range: Option<String>,
    pub accept_ranges: Option<String>,
    pub bytes: Vec<u8>,
}

#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum NavError {
    #[error("Invalid Navidrome address: {0}")]
    InvalidConfig(String),
    #[error("Navidrome could not be reached")]
    Unreachable,
    #[error("Navidrome did not answer in time")]
    Timeout,
    #[error("Navidrome returned an HTTP error")]
    Http(u16),
    #[error("Navidrome rejected the credentials")]
    Auth,
    #[error("This Navidrome account is not authorised for that operation")]
    Forbidden,
    #[error("{0}")]
    Api(String),
    #[error("Navidrome returned an unexpected response")]
    Protocol,
}

impl NavError {
    pub fn user_message(&self) -> String {
        match self {
            Self::InvalidConfig(message) => format!("Check the server address: {message}"),
            Self::Unreachable => {
                "Could not reach Navidrome. Check the address, the server, and that Tailscale is connected."
                    .into()
            }
            Self::Timeout => "Navidrome did not respond in time. Try again in a moment.".into(),
            Self::Http(status) => format!(
                "Navidrome returned HTTP {status}. Check that the address points to Navidrome."
            ),
            Self::Auth => "Navidrome rejected that username or password.".into(),
            Self::Forbidden => "That Navidrome account is not allowed to perform this request.".into(),
            Self::Api(message) => format!("Navidrome reported: {message}"),
            Self::Protocol => "Navidrome returned something this app could not read.".into(),
        }
    }

    fn from_reqwest(error: reqwest::Error) -> Self {
        if error.is_timeout() {
            Self::Timeout
        } else {
            tracing::warn!(error = %error.without_url(), "Navidrome request failed");
            Self::Unreachable
        }
    }
}

/// Validate and normalise the Navidrome base URL. Credentials embedded in the
/// URL, query strings and fragments are rejected so they can never end up in logs.
pub fn validate_base_url(input: &str) -> Result<String, NavError> {
    let trimmed = input.trim();
    if trimmed.is_empty() {
        return Err(NavError::InvalidConfig("the address is empty".into()));
    }
    let parsed = Url::parse(trimmed).map_err(|_| {
        NavError::InvalidConfig("enter a complete http:// or https:// address".into())
    })?;
    if !matches!(parsed.scheme(), "http" | "https") {
        return Err(NavError::InvalidConfig(
            "only http:// and https:// addresses are supported".into(),
        ));
    }
    if parsed.host_str().is_none() {
        return Err(NavError::InvalidConfig("the address has no host".into()));
    }
    if !parsed.username().is_empty() || parsed.password().is_some() {
        return Err(NavError::InvalidConfig(
            "credentials must not be included in the address".into(),
        ));
    }
    if parsed.query().is_some() || parsed.fragment().is_some() {
        return Err(NavError::InvalidConfig(
            "the address must not include a query string or fragment".into(),
        ));
    }
    Ok(parsed.as_str().trim_end_matches('/').to_string())
}

/// A Subsonic-compatible client. It holds the password only in memory and
/// never writes it to logs or network URLs; requests use a random salt and MD5 token.
#[derive(Clone)]
pub struct NavidromeClient {
    http: Client,
    base_url: String,
    username: String,
    password: String,
}

impl std::fmt::Debug for NavidromeClient {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("NavidromeClient")
            .field("base_url", &self.base_url)
            .field("username", &self.username)
            .finish_non_exhaustive()
    }
}

pub fn http_client() -> Client {
    Client::builder()
        .connect_timeout(Duration::from_secs(5))
        .timeout(Duration::from_secs(15))
        .redirect(Policy::none())
        .user_agent(format!("Shhhhify/{}", env!("CARGO_PKG_VERSION")))
        .build()
        .expect("valid reqwest client configuration")
}

impl NavidromeClient {
    pub fn new(
        http: Client,
        base_url: &str,
        username: &str,
        password: &str,
    ) -> Result<Self, NavError> {
        let base_url = validate_base_url(base_url)?;
        if username.trim().is_empty() {
            return Err(NavError::InvalidConfig("the username is empty".into()));
        }
        if password.is_empty() {
            return Err(NavError::InvalidConfig("the password is empty".into()));
        }
        Ok(Self {
            http,
            base_url,
            username: username.to_string(),
            password: password.to_string(),
        })
    }

    fn build_url(&self, method: &str, params: &[(&str, String)]) -> Result<Url, NavError> {
        let mut url = Url::parse(&format!("{}/rest/{method}.view", self.base_url))
            .map_err(|_| NavError::InvalidConfig("the server address is not a valid URL".into()))?;
        let salt: String = Uuid::new_v4()
            .simple()
            .to_string()
            .chars()
            .take(12)
            .collect();
        let mut hasher = Md5::new();
        hasher.update(self.password.as_bytes());
        hasher.update(salt.as_bytes());
        let token = format!("{:x}", hasher.finalize());

        {
            let mut query = url.query_pairs_mut();
            query
                .append_pair("u", &self.username)
                .append_pair("t", &token)
                .append_pair("s", &salt)
                .append_pair("v", API_VERSION)
                .append_pair("c", CLIENT_NAME)
                .append_pair("f", "json");
            for (key, value) in params {
                query.append_pair(key, value);
            }
        }
        Ok(url)
    }

    async fn call(&self, method: &str, params: &[(&str, String)]) -> Result<Value, NavError> {
        let url = self.build_url(method, params)?;
        let response = self
            .http
            .get(url)
            .send()
            .await
            .map_err(NavError::from_reqwest)?;
        let status = response.status();
        let bytes = response.bytes().await.map_err(NavError::from_reqwest)?;

        let body: Value = serde_json::from_slice(&bytes).map_err(|_| {
            if status.is_success() {
                NavError::Protocol
            } else {
                NavError::Http(status.as_u16())
            }
        })?;
        let root = body.get("subsonic-response").ok_or(NavError::Protocol)?;

        if root.get("status").and_then(Value::as_str) != Some("ok") {
            let code = root
                .get("error")
                .and_then(|error| error.get("code"))
                .and_then(Value::as_u64)
                .unwrap_or(0);
            let message = root
                .get("error")
                .and_then(|error| error.get("message"))
                .and_then(Value::as_str)
                .unwrap_or("unknown error")
                .to_string();
            return Err(match code {
                40 | 41 => NavError::Auth,
                50 => NavError::Forbidden,
                _ => NavError::Api(message),
            });
        }
        if !status.is_success() {
            return Err(NavError::Http(status.as_u16()));
        }
        Ok(root.clone())
    }

    pub async fn ping(&self) -> Result<ServerInfo, NavError> {
        let root = self.call("ping", &[]).await?;
        Ok(parse_server_info(&root))
    }

    pub async fn get_artists(&self) -> Result<Vec<ArtistSummary>, NavError> {
        let root = self.call("getArtists", &[]).await?;
        let artists_container = root.get("artists").ok_or(NavError::Protocol)?;
        let mut seen = std::collections::HashSet::new();
        let mut artists = Vec::new();
        for index in value_list(artists_container.get("index")) {
            for artist in parse_artists(index) {
                if seen.insert(artist.id.clone()) {
                    artists.push(artist);
                }
            }
        }
        Ok(artists)
    }

    pub async fn get_artist(&self, id: &str) -> Result<ArtistDetail, NavError> {
        let root = self.call("getArtist", &[("id", id.to_string())]).await?;
        let raw = root.get("artist").ok_or(NavError::Protocol)?;
        let mut artist = parse_artist(raw).ok_or(NavError::Protocol)?;
        let albums = parse_albums(raw);
        if artist.album_count.is_none() {
            artist.album_count = Some(albums.len() as u32);
        }
        Ok(ArtistDetail {
            artist,
            albums,
            top_tracks: Vec::new(),
            biography: None,
            similar_artists: Vec::new(),
        })
    }

    /// Navidrome's most-played songs for an artist. Older servers may not
    /// implement this endpoint; callers treat errors as "no popular tracks".
    pub async fn get_top_songs(&self, artist: &str, count: u32) -> Result<Vec<Track>, NavError> {
        let root = self
            .call(
                "getTopSongs",
                &[("artist", artist.to_string()), ("count", count.to_string())],
            )
            .await?;
        Ok(root.get("topSongs").map(parse_tracks).unwrap_or_default())
    }

    /// Biography and similar artists from Navidrome's metadata agents. The
    /// payload is optional: Navidrome may return an empty artistInfo2 node.
    pub async fn get_artist_info(&self, id: &str, count: u32) -> Result<ArtistInfo, NavError> {
        let root = self
            .call(
                "getArtistInfo2",
                &[("id", id.to_string()), ("count", count.to_string())],
            )
            .await?;
        Ok(parse_artist_info(&root).unwrap_or_default())
    }

    pub async fn get_album(&self, id: &str) -> Result<AlbumDetail, NavError> {
        let root = self.call("getAlbum", &[("id", id.to_string())]).await?;
        let raw = root.get("album").ok_or(NavError::Protocol)?;
        let album = parse_album(raw).ok_or(NavError::Protocol)?;
        let tracks = parse_tracks(raw);
        Ok(AlbumDetail {
            album,
            tracks,
            completeness: None,
        })
    }

    pub async fn get_album_list(
        &self,
        list_type: &str,
        size: u32,
        offset: u32,
    ) -> Result<Vec<AlbumSummary>, NavError> {
        let root = self
            .call(
                "getAlbumList2",
                &[
                    ("type", list_type.to_string()),
                    ("size", size.to_string()),
                    ("offset", offset.to_string()),
                ],
            )
            .await?;
        let container = root.get("albumList2").ok_or(NavError::Protocol)?;
        Ok(parse_albums(container))
    }

    pub async fn overview(&self) -> Result<LibraryOverview, NavError> {
        let (newest, frequent, recent, artists) = tokio::try_join!(
            self.get_album_list("newest", 12, 0),
            self.get_album_list("frequent", 12, 0),
            self.get_album_list("recent", 12, 0),
            self.get_artists(),
        )?;
        Ok(LibraryOverview {
            newest,
            frequent,
            recent,
            artists: artists.into_iter().take(14).collect(),
        })
    }

    pub async fn search(&self, query: &str) -> Result<SearchResults, NavError> {
        let root = self
            .call(
                "search3",
                &[
                    ("query", query.to_string()),
                    ("artistCount", "8".into()),
                    ("artistOffset", "0".into()),
                    ("albumCount", "18".into()),
                    ("albumOffset", "0".into()),
                    ("songCount", "20".into()),
                    ("songOffset", "0".into()),
                ],
            )
            .await?;
        let result = root.get("searchResult3").ok_or(NavError::Protocol)?;
        Ok(SearchResults {
            query: query.to_string(),
            artists: parse_artists(result),
            albums: parse_albums(result),
            tracks: parse_tracks(result),
        })
    }

    pub async fn get_playlists(&self) -> Result<Vec<PlaylistSummary>, NavError> {
        let root = self.call("getPlaylists", &[]).await?;
        Ok(root
            .get("playlists")
            .map(parse_playlist_list)
            .unwrap_or_default())
    }

    pub async fn get_playlist(&self, id: &str) -> Result<PlaylistDetail, NavError> {
        let root = self.call("getPlaylist", &[("id", id.to_string())]).await?;
        let raw = root.get("playlist").ok_or(NavError::Protocol)?;
        let playlist = parse_playlist(raw).ok_or(NavError::Protocol)?;
        let wrapped = serde_json::json!({
            "song": raw.get("entry").cloned().unwrap_or(Value::Null)
        });
        let tracks: Vec<Track> = parse_tracks(&wrapped);
        Ok(PlaylistDetail { playlist, tracks })
    }

    pub async fn start_scan(&self) -> Result<(), NavError> {
        self.call("startScan", &[]).await?;
        Ok(())
    }

    pub async fn scan_status(&self) -> Result<bool, NavError> {
        let root = self.call("getScanStatus", &[]).await?;
        Ok(root
            .get("scanStatus")
            .and_then(|status| status.get("scanning"))
            .and_then(Value::as_bool)
            .unwrap_or(false))
    }

    pub async fn scrobble(&self, track_id: &str, submission: bool) -> Result<(), NavError> {
        let mut params = vec![
            ("id", track_id.to_string()),
            ("submission", submission.to_string()),
        ];
        if submission {
            let time = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|duration| duration.as_millis().to_string())
                .unwrap_or_default();
            params.push(("time", time));
        }
        self.call("scrobble", &params).await?;
        Ok(())
    }

    /// Fetch raw audio bytes with an optional HTTP Range header. Navidrome
    /// serves byte-range requests (206) for original files, which lets the
    /// player seek without downloading whole tracks up front.
    pub async fn stream_raw(
        &self,
        track_id: &str,
        range: Option<&str>,
    ) -> Result<StreamData, NavError> {
        let params = vec![("id", track_id.to_string()), ("format", "raw".to_string())];
        let url = self.build_url("stream", &params)?;
        let mut request = self.http.get(url);
        if let Some(range) = range {
            request = request.header(header::RANGE, range);
        }
        let response = request.send().await.map_err(NavError::from_reqwest)?;
        let status = response.status();
        let content_type = response
            .headers()
            .get(header::CONTENT_TYPE)
            .and_then(|value| value.to_str().ok())
            .unwrap_or("audio/mpeg")
            .to_string();
        let content_range = response
            .headers()
            .get(header::CONTENT_RANGE)
            .and_then(|value| value.to_str().ok())
            .map(str::to_string);
        let accept_ranges = response
            .headers()
            .get(header::ACCEPT_RANGES)
            .and_then(|value| value.to_str().ok())
            .map(str::to_string);
        let bytes = response.bytes().await.map_err(NavError::from_reqwest)?;
        if !status.is_success() {
            return Err(NavError::Http(status.as_u16()));
        }
        Ok(StreamData {
            status: status.as_u16(),
            content_type,
            content_range,
            accept_ranges,
            bytes: bytes.to_vec(),
        })
    }

    /// Fetch cover art bytes and return the verified image MIME type.
    pub async fn get_cover(
        &self,
        cover_id: &str,
        size: Option<u32>,
    ) -> Result<(String, Vec<u8>), NavError> {
        let mut params = vec![("id", cover_id.to_string())];
        if let Some(size) = size {
            params.push(("size", size.to_string()));
        }
        let url = self.build_url("getCoverArt", &params)?;
        let response = self
            .http
            .get(url)
            .send()
            .await
            .map_err(NavError::from_reqwest)?;
        let status = response.status();
        let bytes = response.bytes().await.map_err(NavError::from_reqwest)?;
        if bytes.len() > MAX_COVER_BYTES {
            return Err(NavError::Protocol);
        }
        if !status.is_success() {
            return Err(NavError::Http(status.as_u16()));
        }
        if let Some(mime) = sniff_image(&bytes) {
            return Ok((mime.to_string(), bytes.to_vec()));
        }
        // Cover endpoints return a small JSON error document on failure.
        if let Ok(body) = serde_json::from_slice::<Value>(&bytes) {
            if let Some(code) = body
                .pointer("/subsonic-response/error/code")
                .and_then(Value::as_u64)
            {
                return Err(match code {
                    40 | 41 => NavError::Auth,
                    50 => NavError::Forbidden,
                    70 => NavError::Api("cover art not found".into()),
                    _ => NavError::Protocol,
                });
            }
        }
        Err(NavError::Protocol)
    }
}

fn sniff_image(bytes: &[u8]) -> Option<&'static str> {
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalises_base_urls_and_rejects_credentials() {
        assert_eq!(
            validate_base_url(" http://casita:4533/ ").unwrap(),
            "http://casita:4533"
        );
        assert!(validate_base_url("ftp://casita").is_err());
        assert!(validate_base_url("http://user:pass@casita:4533").is_err());
        assert!(validate_base_url("http://casita:4533/?x=1").is_err());
        assert!(validate_base_url("not a url").is_err());
    }

    #[test]
    fn sniffs_supported_images() {
        assert_eq!(sniff_image(&[0xff, 0xd8, 0xff, 0]), Some("image/jpeg"));
        assert_eq!(sniff_image(b"<html>login</html>"), None);
    }
}
