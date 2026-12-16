use std::{
    path::{Path, PathBuf},
    time::{Duration, SystemTime},
};

use axum::http::StatusCode;
use reqwest::Client;
use serde_json::Value;
use sha2::{Digest, Sha256};
use url::Url;

use crate::{db, error::ApiError, state::AppState};

use super::covers::{self, CoverData};

const CACHE_TTL: Duration = Duration::from_secs(30 * 24 * 60 * 60);
const PLACEHOLDER_TTL: Duration = Duration::from_secs(6 * 60 * 60);
const EXTERNAL_LOOKUP_TIMEOUT: Duration = Duration::from_secs(6);
const MAX_IMAGE_BYTES: usize = 8 * 1024 * 1024;
const DEEZER_SEARCH_URL: &str = "https://api.deezer.com/search/artist";
const WIKIPEDIA_API_URL: &str = "https://en.wikipedia.org/w/api.php";
/// Last.fm's generic star placeholder. Serving it would look like a broken
/// artist portrait, so it is treated as "no image".
const LASTFM_PLACEHOLDER: &str = "2a96cbd8b46e442fc41c2b86b821562f";

enum ResolvedImage {
    Real(CoverData),
    Placeholder(CoverData),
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

fn normalise_artist_name(name: &str) -> String {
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

fn names_match(left: &str, right: &str) -> bool {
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

fn wikipedia_title_score(title: &str, artist_name: &str) -> Option<u8> {
    let trimmed = title.trim();
    match trimmed.split_once('(') {
        None => names_match(trimmed, artist_name).then_some(2),
        Some((base, rest)) => {
            if !names_match(base.trim(), artist_name) {
                return None;
            }
            let suffix = rest.trim_end().strip_suffix(')').unwrap_or(rest);
            let music_related = suffix
                .split(|character: char| !character.is_alphanumeric())
                .filter(|word| !word.is_empty())
                .any(|word| {
                    matches!(
                        word.to_lowercase().as_str(),
                        "band"
                            | "musician"
                            | "singer"
                            | "rapper"
                            | "duo"
                            | "group"
                            | "dj"
                            | "producer"
                            | "songwriter"
                            | "composer"
                            | "orchestra"
                            | "choir"
                            | "guitarist"
                            | "drummer"
                            | "pianist"
                            | "vocalist"
                            | "music"
                            | "musical"
                            | "artist"
                    )
                });
            music_related.then_some(1)
        }
    }
}

fn pick_wikipedia_portrait<'a>(body: &'a Value, artist_name: &str) -> Option<&'a str> {
    let pages = body.get("query")?.get("pages")?.as_object()?;
    let mut best: Option<(u8, &str)> = None;
    for page in pages.values() {
        let Some(title) = page.get("title").and_then(Value::as_str) else {
            continue;
        };
        let Some(score) = wikipedia_title_score(title, artist_name) else {
            continue;
        };
        let Some(url) = page
            .get("thumbnail")
            .and_then(|thumbnail| thumbnail.get("source"))
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|url| !url.is_empty())
            .filter(|url| allowed_remote_url(url).is_some())
        else {
            continue;
        };
        if best.map_or(true, |(best_score, _)| score > best_score) {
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
                ("prop", "pageimages"),
                ("piprop", "thumbnail"),
                ("pithumbsize", "600"),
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

async fn fetch_remote_image(client: &Client, raw_url: &str) -> Option<CoverData> {
    let url = allowed_remote_url(raw_url)?;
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

async fn external_portrait(client: &Client, artist_name: &str) -> Option<CoverData> {
    if let Some(url) = deezer_portrait(client, artist_name).await {
        if let Some(data) = fetch_remote_image(client, &url).await {
            return Some(data);
        }
    }
    if let Some(url) = wikipedia_portrait(client, artist_name).await {
        if let Some(data) = fetch_remote_image(client, &url).await {
            return Some(data);
        }
    }
    None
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

async fn is_external_enabled(state: &AppState) -> bool {
    db::load_preferences(&state.pool)
        .await
        .map(|preferences| preferences.external_artist_images)
        .unwrap_or(true)
}

async fn resolve_artist_image(
    state: &AppState,
    id: &str,
    size: u32,
    allow_external: bool,
) -> Result<ResolvedImage, ApiError> {
    let client = state.navidrome_client().await?;
    let detail = client.get_artist(id).await.map_err(ApiError::from_nav)?;
    let artist_name = detail.artist.name.as_str();

    if allow_external {
        // 1. Public artist directories. These are keyless and matched strictly
        //    by artist name so a search result never points at a different act.
        if let Ok(Some(data)) = tokio::time::timeout(
            EXTERNAL_LOOKUP_TIMEOUT,
            external_portrait(&state.external_http, artist_name),
        )
        .await
        {
            return Ok(ResolvedImage::Real(data));
        }
    }

    // 2. Artwork Navidrome already associates with the artist.
    if let Some(cover_art) = detail.artist.cover_art.as_deref() {
        if let Some(data) = navidrome_cover(state, cover_art, size).await {
            return Ok(ResolvedImage::Real(data));
        }
    }

    // 3. A representative album cover keeps every artist card populated when
    //    no public portrait is found. When online portraits are disabled this
    //    is also the primary local source.
    let fallback = detail
        .albums
        .iter()
        .filter(|album| album.cover_art.is_some())
        .max_by_key(|album| album.year.unwrap_or(0))
        .or_else(|| detail.albums.iter().find(|album| album.cover_art.is_some()));
    if let Some(cover_art) = fallback.and_then(|album| album.cover_art.as_deref()) {
        if let Some(data) = navidrome_cover(state, cover_art, size).await {
            return Ok(ResolvedImage::Real(data));
        }
    }

    // 4. Nothing matched: render a deterministic initials avatar so the
    //    endpoint always returns an image.
    Ok(ResolvedImage::Placeholder(generated_avatar(artist_name)))
}

/// Resolve an artist portrait from public image APIs first, falling back to
/// Navidrome artwork, an album cover and finally a generated initials avatar.
/// Every result is verified to be an image and cached locally.
pub async fn artist_image(
    state: &AppState,
    raw_id: &str,
    raw_size: Option<u32>,
) -> Result<CoverData, ApiError> {
    let id = checked_artist_id(raw_id)?;
    let size = raw_size.unwrap_or(600).clamp(64, 1200);
    let allow_external = is_external_enabled(state).await;
    let mode = if allow_external { "online" } else { "local" };

    let (cache_path, placeholder_path) = cache_files(state, id, size, mode);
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

    match resolve_artist_image(state, id, size, allow_external).await? {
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
                { "name": "Radiohead Tribute", "picture_xl": "https://example.test/wrong.jpg" },
                { "name": "Radiohead", "picture_xl": "https://example.test/right.jpg" }
            ]
        });
        assert_eq!(
            pick_deezer_portrait(&body, "Radiohead"),
            Some("https://example.test/right.jpg")
        );
        assert_eq!(pick_deezer_portrait(&body, "Portishead"), None);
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
                    "picture_xl": "https://example.test/real.jpg"
                }
            ]
        });
        assert_eq!(
            pick_deezer_portrait(&body, "Mina Vale"),
            Some("https://example.test/real.jpg")
        );
    }

    #[test]
    fn wikipedia_pick_accepts_exact_or_music_pages_only() {
        let body = json!({
            "query": {
                "pages": {
                    "1": {
                        "title": "Muse (disambiguation)",
                        "thumbnail": { "source": "https://example.test/wrong.jpg" }
                    },
                    "2": {
                        "title": "Muse (band)",
                        "thumbnail": { "source": "https://example.test/muse.jpg" }
                    },
                    "3": {
                        "title": "Muse (album)",
                        "thumbnail": { "source": "https://example.test/album.jpg" }
                    },
                    "4": {
                        "title": "Muses",
                        "thumbnail": { "source": "https://example.test/muses.jpg" }
                    }
                }
            }
        });
        assert_eq!(
            pick_wikipedia_portrait(&body, "Muse"),
            Some("https://example.test/muse.jpg")
        );

        let exact = json!({
            "query": {
                "pages": {
                    "1": {
                        "title": "Adele",
                        "thumbnail": { "source": "https://example.test/adele.jpg" }
                    }
                }
            }
        });
        assert_eq!(
            pick_wikipedia_portrait(&exact, "Adele"),
            Some("https://example.test/adele.jpg")
        );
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
