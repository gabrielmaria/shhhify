use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct ServerInfo {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub server_version: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub api_version: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub kind: Option<String>,
    pub open_subsonic: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct ArtistSummary {
    pub id: String,
    pub name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub album_count: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cover_art: Option<String>,
    #[serde(default)]
    pub starred: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct AlbumSummary {
    pub id: String,
    pub name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub artist: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub artist_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cover_art: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub year: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub song_count: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub duration: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub genre: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub created: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub play_count: Option<u64>,
    #[serde(default)]
    pub starred: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct Track {
    pub id: String,
    pub title: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub artist: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub artist_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub album: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub album_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cover_art: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub duration: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub track: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub disc_number: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub year: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub genre: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bit_rate: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub suffix: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub content_type: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub play_count: Option<u64>,
    #[serde(default)]
    pub starred: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ArtistDetail {
    #[serde(flatten)]
    pub artist: ArtistSummary,
    pub albums: Vec<AlbumSummary>,
    /// Enriched by the library service from `getTopSongs`. Empty when the
    /// server does not support the endpoint or the artist has no tracks.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub top_tracks: Vec<Track>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub biography: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub similar_artists: Vec<ArtistSummary>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct ArtistInfo {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub biography: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub similar_artists: Vec<ArtistSummary>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AlbumDetail {
    #[serde(flatten)]
    pub album: AlbumSummary,
    pub tracks: Vec<Track>,
    /// Populated by the library service when an album page is opened. The
    /// Navidrome client itself leaves this empty.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub completeness: Option<crate::service::completeness::AlbumCompleteness>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct PlaylistSummary {
    pub id: String,
    pub name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub comment: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub owner: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub song_count: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub duration: Option<u64>,
    #[serde(default)]
    pub public: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cover_art: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub changed: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PlaylistDetail {
    #[serde(flatten)]
    pub playlist: PlaylistSummary,
    pub tracks: Vec<Track>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct SearchResults {
    pub query: String,
    pub artists: Vec<ArtistSummary>,
    pub albums: Vec<AlbumSummary>,
    pub tracks: Vec<Track>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct LibraryOverview {
    pub newest: Vec<AlbumSummary>,
    pub frequent: Vec<AlbumSummary>,
    pub recent: Vec<AlbumSummary>,
    pub artists: Vec<ArtistSummary>,
}

use serde_json::Value;

pub(crate) fn value_list<'a>(value: Option<&'a Value>) -> Vec<&'a Value> {
    match value {
        Some(Value::Array(items)) => items.iter().collect(),
        Some(Value::Object(_)) => vec![value.expect("checked above")],
        _ => Vec::new(),
    }
}

pub(crate) fn str_field(value: &Value, key: &str) -> Option<String> {
    match value.get(key) {
        Some(Value::String(text)) if !text.is_empty() => Some(text.clone()),
        Some(Value::Number(number)) => Some(number.to_string()),
        _ => None,
    }
}

fn u64_field(value: &Value, key: &str) -> Option<u64> {
    match value.get(key) {
        Some(Value::Number(number)) => number.as_u64(),
        Some(Value::String(text)) => text.parse().ok(),
        _ => None,
    }
}

fn u32_field(value: &Value, key: &str) -> Option<u32> {
    u64_field(value, key).and_then(|number| u32::try_from(number).ok())
}

fn bool_field(value: &Value, key: &str) -> bool {
    match value.get(key) {
        Some(Value::Bool(flag)) => *flag,
        Some(Value::String(text)) => text == "true",
        _ => false,
    }
}

pub(crate) fn parse_server_info(root: &Value) -> ServerInfo {
    ServerInfo {
        server_version: str_field(root, "serverVersion"),
        api_version: str_field(root, "version"),
        kind: str_field(root, "type"),
        open_subsonic: bool_field(root, "openSubsonic"),
    }
}

pub(crate) fn parse_artist(value: &Value) -> Option<ArtistSummary> {
    Some(ArtistSummary {
        id: str_field(value, "id")?,
        name: str_field(value, "name").unwrap_or_else(|| "Unknown artist".into()),
        album_count: u32_field(value, "albumCount"),
        cover_art: str_field(value, "coverArt"),
        starred: bool_field(value, "starred"),
    })
}

pub(crate) fn parse_album(value: &Value) -> Option<AlbumSummary> {
    Some(AlbumSummary {
        id: str_field(value, "id")?,
        name: str_field(value, "name").unwrap_or_else(|| "Untitled album".into()),
        artist: str_field(value, "artist"),
        artist_id: str_field(value, "artistId"),
        cover_art: str_field(value, "coverArt"),
        year: u32_field(value, "year"),
        song_count: u32_field(value, "songCount"),
        duration: u64_field(value, "duration"),
        genre: str_field(value, "genre"),
        created: str_field(value, "created"),
        play_count: u64_field(value, "playCount"),
        starred: bool_field(value, "starred"),
    })
}

pub(crate) fn parse_track(value: &Value) -> Option<Track> {
    Some(Track {
        id: str_field(value, "id")?,
        title: str_field(value, "title").unwrap_or_else(|| "Untitled track".into()),
        artist: str_field(value, "artist"),
        artist_id: str_field(value, "artistId"),
        album: str_field(value, "album"),
        album_id: str_field(value, "albumId"),
        cover_art: str_field(value, "coverArt"),
        duration: u64_field(value, "duration"),
        track: u32_field(value, "track"),
        disc_number: u32_field(value, "discNumber"),
        year: u32_field(value, "year"),
        genre: str_field(value, "genre"),
        bit_rate: u32_field(value, "bitRate"),
        suffix: str_field(value, "suffix"),
        content_type: str_field(value, "contentType"),
        play_count: u64_field(value, "playCount"),
        starred: bool_field(value, "starred"),
    })
}

pub(crate) fn parse_playlist(value: &Value) -> Option<PlaylistSummary> {
    Some(PlaylistSummary {
        id: str_field(value, "id")?,
        name: str_field(value, "name").unwrap_or_else(|| "Untitled playlist".into()),
        comment: str_field(value, "comment"),
        owner: str_field(value, "owner"),
        song_count: u32_field(value, "songCount"),
        duration: u64_field(value, "duration"),
        public: bool_field(value, "public"),
        cover_art: str_field(value, "coverArt"),
        changed: str_field(value, "changed"),
    })
}

pub(crate) fn parse_artists(value: &Value) -> Vec<ArtistSummary> {
    value_list(value.get("artist"))
        .into_iter()
        .filter_map(parse_artist)
        .collect()
}

pub(crate) fn parse_albums(value: &Value) -> Vec<AlbumSummary> {
    value_list(value.get("album"))
        .into_iter()
        .filter_map(parse_album)
        .collect()
}

pub(crate) fn parse_tracks(value: &Value) -> Vec<Track> {
    value_list(value.get("song"))
        .into_iter()
        .filter_map(parse_track)
        .collect()
}

pub(crate) fn parse_playlist_list(value: &Value) -> Vec<PlaylistSummary> {
    value_list(value.get("playlist"))
        .into_iter()
        .filter_map(parse_playlist)
        .collect()
}

pub(crate) fn parse_artist_info(root: &Value) -> Option<ArtistInfo> {
    let info = root.get("artistInfo2").or_else(|| root.get("artistInfo"))?;
    let biography = str_field(info, "biography").and_then(|text| {
        let trimmed = text.trim().to_string();
        (!trimmed.is_empty()).then_some(trimmed)
    });
    let similar_artists = value_list(info.get("similarArtist"))
        .into_iter()
        .filter_map(parse_artist)
        .collect();
    Some(ArtistInfo {
        biography,
        similar_artists,
    })
}
