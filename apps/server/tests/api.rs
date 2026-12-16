use std::{collections::HashMap, sync::Arc};

use axum::{
    Router,
    body::Body,
    extract::{Path, Query, State},
    http::{Request, StatusCode, header},
    response::{IntoResponse, Response},
    routing::get as axum_get,
};
use http_body_util::BodyExt;
use md5::{Digest, Md5};
use serde_json::{Value, json};
use shhhhify_server::{
    db,
    navidrome::client::http_client,
    routes,
    secrets::{MemorySecretStore, SecretStore},
    state::{
        AppState, NAVIDROME_SECRET_ACCOUNT, SFTP_PRIVATE_KEY_ACCOUNT, SPOTIFY_CLIENT_ID_ACCOUNT,
        SPOTIFY_CLIENT_SECRET_ACCOUNT, YOUTUBE_COOKIES_ACCOUNT,
    },
};
use tempfile::TempDir;
use tower::ServiceExt;

const PASSWORD: &str = "correct horse battery staple";

#[derive(Clone)]
struct MockState {
    password: String,
}

fn artist() -> Value {
    json!({
        "id": "ar-1", "name": "Mina Vale", "albumCount": 1, "starred": false
    })
}

fn album() -> Value {
    json!({
        "id": "al-1", "name": "Quiet Architecture", "artist": "Mina Vale", "artistId": "ar-1",
        "coverArt": "al-1", "year": 2025, "songCount": 2, "duration": 421, "genre": "Dream Pop",
        "created": "2025-04-01T10:00:00Z", "playCount": 9
    })
}

fn tracks() -> Value {
    json!([
        {
            "id": "tr-1", "title": "Paper Lanterns", "artist": "Mina Vale", "artistId": "ar-1",
            "album": "Quiet Architecture", "albumId": "al-1", "coverArt": "tr-1-cover", "duration": 201,
            "track": 1, "discNumber": 1, "year": 2025, "genre": "Dream Pop", "bitRate": 320,
            "suffix": "mp3", "contentType": "audio/mpeg", "playCount": 5, "path": "/private/secret/path.mp3"
        },
        {
            "id": "tr-2", "title": "Low Tide", "artist": "Mina Vale", "artistId": "ar-1",
            "album": "Quiet Architecture", "albumId": "al-1", "coverArt": "tr-2-cover", "duration": 220,
            "track": 2, "discNumber": 1, "year": 2025, "genre": "Dream Pop", "bitRate": 320,
            "suffix": "mp3", "contentType": "audio/mpeg", "playCount": 4
        }
    ])
}

fn check_auth(params: &HashMap<String, String>, mock: &MockState) -> bool {
    let username = params.get("u").map(String::as_str);
    let salt = params.get("s").map(String::as_str);
    let token = params.get("t").map(String::as_str);
    match (username, salt, token) {
        (Some("demo"), Some(salt), Some(token)) => {
            let mut hasher = Md5::new();
            hasher.update(mock.password.as_bytes());
            hasher.update(salt.as_bytes());
            token == format!("{:x}", hasher.finalize())
        }
        _ => false,
    }
}

async fn mock_navidrome(
    State(mock): State<MockState>,
    Path(file): Path<String>,
    Query(params): Query<HashMap<String, String>>,
) -> Response {
    if !check_auth(&params, &mock) {
        return axum::Json(json!({
            "subsonic-response": {
                "status": "failed", "version": "1.16.1",
                "error": { "code": 40, "message": "Wrong username or password" }
            }
        }))
        .into_response();
    }

    let method = file.trim_end_matches(".view");
    match method {
        "ping" => axum::Json(json!({
            "subsonic-response": {
                "status": "ok", "version": "1.16.1", "type": "navidrome",
                "serverVersion": "0.65.0", "openSubsonic": true
            }
        }))
        .into_response(),
        "getArtists" => axum::Json(json!({
            "subsonic-response": {
                "status": "ok", "version": "1.16.1",
                "artists": { "ignoredArticles": "The", "index": [{ "name": "M", "artist": [artist()] }] }
            }
        }))
        .into_response(),
        "getArtist" => axum::Json(json!({
            "subsonic-response": {
                "status": "ok", "version": "1.16.1",
                "artist": {
                    "id": "ar-1", "name": "Mina Vale", "albumCount": 1, "album": [album()]
                }
            }
        }))
        .into_response(),
        "getTopSongs" => axum::Json(json!({
            "subsonic-response": {
                "status": "ok", "version": "1.16.1",
                "topSongs": { "song": tracks() }
            }
        }))
        .into_response(),
        "getArtistInfo2" => axum::Json(json!({
            "subsonic-response": {
                "status": "ok", "version": "1.16.1",
                "artistInfo2": {
                    "biography": "<p>Mina Vale makes <b>quiet</b> pop &amp; dreamy songs.</p>",
                    "similarArtist": [
                        { "id": "ar-1", "name": "Mina Vale" },
                        { "id": "ar-9", "name": "Not In Library" }
                    ]
                }
            }
        }))
        .into_response(),
        "getAlbumList2" => axum::Json(json!({
            "subsonic-response": {
                "status": "ok", "version": "1.16.1",
                "albumList2": { "album": [album()] }
            }
        }))
        .into_response(),
        "getAlbum" => axum::Json(json!({
            "subsonic-response": {
                "status": "ok", "version": "1.16.1",
                "album": {
                    "id": "al-1", "name": "Quiet Architecture", "artist": "Mina Vale", "artistId": "ar-1",
                    "coverArt": "al-1", "year": 2025, "songCount": 2, "duration": 421, "genre": "Dream Pop",
                    "song": tracks()
                }
            }
        }))
        .into_response(),
        "search3" => axum::Json(json!({
            "subsonic-response": {
                "status": "ok", "version": "1.16.1",
                "searchResult3": { "artist": [artist()], "album": [album()], "song": tracks() }
            }
        }))
        .into_response(),
        "getPlaylists" => axum::Json(json!({
            "subsonic-response": {
                "status": "ok", "version": "1.16.1",
                "playlists": { "playlist": [playlist()] }
            }
        }))
        .into_response(),
        "getPlaylist" => axum::Json(json!({
            "subsonic-response": {
                "status": "ok", "version": "1.16.1",
                "playlist": {
                    "id": "pl-1", "name": "Late Light", "owner": "demo", "songCount": 2,
                    "duration": 421, "public": true, "entry": tracks()
                }
            }
        }))
        .into_response(),
        "getCoverArt" => Response::builder()
            .status(StatusCode::OK)
            .header(header::CONTENT_TYPE, "image/jpeg")
            .body(Body::from(vec![0xff, 0xd8, 0xff, 0xe0, 0x00, 0x10, b'J', b'F', b'I', b'F']))
            .unwrap(),
        _ => axum::Json(json!({
            "subsonic-response": {
                "status": "failed", "error": { "code": 70, "message": "Not found" }
            }
        }))
        .into_response(),
    }
}

fn playlist() -> Value {
    json!({
        "id": "pl-1", "name": "Late Light", "comment": "Slow evenings", "owner": "demo",
        "songCount": 2, "duration": 421, "public": true, "changed": "2025-06-01T10:00:00Z"
    })
}

async fn start_mock() -> (String, tokio::task::JoinHandle<()>) {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let app = Router::new()
        .route("/rest/{file}", axum_get(mock_navidrome))
        .with_state(MockState {
            password: PASSWORD.into(),
        });
    let handle = tokio::spawn(async move {
        let _ = axum::serve(listener, app).await;
    });
    (format!("http://{address}"), handle)
}

struct TestApp {
    router: Router,
    secrets: Arc<MemorySecretStore>,
    _temp: TempDir,
}

async fn test_app() -> TestApp {
    let temp = tempfile::tempdir().unwrap();
    let web_dir = temp.path().join("web");
    std::fs::create_dir_all(&web_dir).unwrap();
    std::fs::write(
        web_dir.join("index.html"),
        "<!doctype html><div id=\"app\"></div>",
    )
    .unwrap();
    let pool = db::connect(&temp.path().join("test.db")).await.unwrap();
    let secrets = Arc::new(MemorySecretStore::default());
    let state = AppState::new(
        pool,
        secrets.clone() as Arc<dyn SecretStore>,
        http_client(),
        temp.path().join("covers"),
        web_dir,
    );
    TestApp {
        router: routes::router(state),
        secrets,
        _temp: temp,
    }
}

async fn call(app: &Router, request: Request<Body>) -> (StatusCode, Value) {
    let response = app.clone().oneshot(request).await.unwrap();
    let status = response.status();
    let bytes = response.into_body().collect().await.unwrap().to_bytes();
    let json = serde_json::from_slice(&bytes)
        .unwrap_or_else(|_| json!({ "raw": String::from_utf8_lossy(&bytes) }));
    (status, json)
}

fn get(uri: &str) -> Request<Body> {
    Request::builder().uri(uri).body(Body::empty()).unwrap()
}

fn send_json(method: &str, uri: &str, body: Value) -> Request<Body> {
    Request::builder()
        .method(method)
        .uri(uri)
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(body.to_string()))
        .unwrap()
}

fn settings_body(url: &str, username: &str, password: Option<&str>) -> Value {
    let mut body = json!({ "baseUrl": url, "username": username });
    if let Some(password) = password {
        body["password"] = json!(password);
    }
    body
}

#[tokio::test]
async fn settings_keep_secrets_out_of_responses_and_enable_browsing() {
    let (mock_url, mock_handle) = start_mock().await;
    let app = test_app().await;

    let (status, body) = call(&app.router, get("/api/navidrome/status")).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["configured"], json!(false));

    let (status, body) = call(&app.router, get("/api/library/overview")).await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(body["error"]["code"], json!("not_configured"));

    // Missing password is rejected before anything is stored.
    let (status, body) = call(
        &app.router,
        send_json(
            "PUT",
            "/api/settings/navidrome",
            settings_body(&mock_url, "demo", None),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(body["error"]["code"], json!("validation"));

    // URLs carrying credentials are rejected.
    let (status, _) = call(
        &app.router,
        send_json(
            "PUT",
            "/api/settings/navidrome",
            settings_body("http://user:pw@127.0.0.1:1234", "demo", Some(PASSWORD)),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);

    // Save a wrong password, then prove the connection test does not leak it.
    let (status, body) = call(
        &app.router,
        send_json(
            "PUT",
            "/api/settings/navidrome",
            settings_body(&mock_url, "demo", Some("wrong secret")),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert!(body.get("password").is_none());
    assert_eq!(body["passwordConfigured"], json!(true));

    let (status, body) = call(
        &app.router,
        send_json(
            "POST",
            "/api/settings/navidrome/test",
            settings_body(&mock_url, "demo", None),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["ok"], json!(false));
    assert_eq!(body["error"]["code"], json!("navidrome_auth"));
    assert!(!body.to_string().contains("wrong secret"));

    // Replace the secret without storing it in the response or settings API.
    let (status, _) = call(
        &app.router,
        send_json(
            "PUT",
            "/api/settings/navidrome",
            settings_body(&mock_url, "demo", Some(PASSWORD)),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK);

    let (status, body) = call(&app.router, get("/api/settings/navidrome")).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["baseUrl"], json!(mock_url));
    assert_eq!(body["username"], json!("demo"));
    assert_eq!(body["passwordConfigured"], json!(true));
    assert!(body.get("password").is_none());
    assert!(!body.to_string().contains(PASSWORD));

    // The secret is in the secret store, not in SQLite.
    assert_eq!(
        app.secrets
            .get(NAVIDROME_SECRET_ACCOUNT)
            .await
            .unwrap()
            .as_deref(),
        Some(PASSWORD)
    );
    let db_bytes = tokio::fs::read(app._temp.path().join("test.db"))
        .await
        .unwrap();
    assert!(!String::from_utf8_lossy(&db_bytes).contains(PASSWORD));

    let (status, body) = call(&app.router, get("/api/navidrome/status")).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["connected"], json!(true));
    assert_eq!(body["server"]["serverVersion"], json!("0.65.0"));
    assert_eq!(body["server"]["openSubsonic"], json!(true));

    let (status, body) = call(&app.router, get("/api/library/overview")).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["newest"][0]["name"], json!("Quiet Architecture"));
    assert_eq!(body["artists"][0]["name"], json!("Mina Vale"));
    assert_eq!(body["frequent"][0]["id"], json!("al-1"));

    let (status, body) = call(&app.router, get("/api/library/artists")).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body.as_array().unwrap().len(), 1);

    let (status, body) = call(&app.router, get("/api/library/artists/ar-1")).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["name"], json!("Mina Vale"));
    assert_eq!(body["albums"][0]["id"], json!("al-1"));
    assert_eq!(body["topTracks"].as_array().unwrap().len(), 2);
    assert_eq!(body["topTracks"][0]["title"], json!("Paper Lanterns"));
    assert_eq!(
        body["biography"],
        json!("Mina Vale makes quiet pop & dreamy songs.")
    );
    // Similar artists are only exposed when they exist in this library.
    assert!(body.get("similarArtists").is_none());

    let (status, body) = call(&app.router, get("/api/library/albums?sort=name")).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body[0]["id"], json!("al-1"));

    let (status, _body) = call(&app.router, get("/api/library/albums?sort=sideways")).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);

    let (status, body) = call(&app.router, get("/api/library/albums/al-1")).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["tracks"].as_array().unwrap().len(), 2);
    assert_eq!(body["tracks"][0]["title"], json!("Paper Lanterns"));
    // Every track inherits the album cover, even when Navidrome reports
    // per-track artwork ids that differ.
    assert_eq!(body["tracks"][0]["coverArt"], json!("al-1"));
    assert_eq!(body["tracks"][1]["coverArt"], json!("al-1"));
    // Server-side file paths must never cross the API boundary.
    assert!(!body.to_string().contains("secret/path"));

    let (status, body) = call(&app.router, get("/api/library/search?q=mina")).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["artists"][0]["id"], json!("ar-1"));
    assert_eq!(body["albums"][0]["id"], json!("al-1"));
    assert_eq!(body["tracks"][0]["id"], json!("tr-1"));
    assert_eq!(body["tracks"][0]["coverArt"], json!("al-1"));
    assert_eq!(body["tracks"][1]["coverArt"], json!("al-1"));

    let (status, body) = call(&app.router, get("/api/library/playlists")).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body[0]["name"], json!("Late Light"));

    let (status, body) = call(&app.router, get("/api/library/playlists/pl-1")).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["tracks"].as_array().unwrap().len(), 2);
    assert_eq!(body["tracks"][0]["coverArt"], json!("al-1"));
    assert_eq!(body["tracks"][1]["coverArt"], json!("al-1"));

    let (status, body) = call(&app.router, get("/api/discover")).await;
    assert_eq!(status, StatusCode::OK);
    let daily_mix = body["sections"]
        .as_array()
        .unwrap()
        .iter()
        .find(|section| section["id"] == json!("daily-mix"))
        .expect("daily mix section");
    assert!(!daily_mix["tracks"].as_array().unwrap().is_empty());
    assert!(
        daily_mix["tracks"]
            .as_array()
            .unwrap()
            .iter()
            .all(|track| track["coverArt"] == json!("al-1"))
    );

    // Covers are proxied, validated and cached locally.
    let response = app
        .router
        .clone()
        .oneshot(get("/api/covers/al-1?size=300"))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(response.headers()[header::CONTENT_TYPE], "image/jpeg");
    let cache_files: Vec<_> = std::fs::read_dir(app._temp.path().join("covers"))
        .unwrap()
        .filter_map(Result::ok)
        .collect();
    assert_eq!(cache_files.len(), 1);

    let (status, _) = call(&app.router, get("/api/covers/..%2Fsecret")).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);

    // Password can be reused when only the URL changes, but a new username requires a new password.
    let (status, _) = call(
        &app.router,
        send_json(
            "PUT",
            "/api/settings/navidrome",
            settings_body(&format!("{mock_url}/"), "demo", None),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let (status, body) = call(
        &app.router,
        send_json(
            "PUT",
            "/api/settings/navidrome",
            settings_body(&mock_url, "someone-else", None),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(body["error"]["code"], json!("validation"));

    let (status, _) = call(&app.router, get("/api/settings/navidrome")).await;
    assert_eq!(status, StatusCode::OK);
    let response = app
        .router
        .clone()
        .oneshot(
            Request::builder()
                .method("DELETE")
                .uri("/api/settings/navidrome")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(
        app.secrets.get(NAVIDROME_SECRET_ACCOUNT).await.unwrap(),
        None
    );

    mock_handle.abort();
}

fn sftp_body(port: u16, staging_path: &str) -> Value {
    json!({
        "host": "127.0.0.1",
        "port": port,
        "username": "navidrome-sftp",
        "libraryPath": "/Music",
        "stagingPath": staging_path
    })
}

#[tokio::test]
async fn sftp_settings_generate_a_key_without_exposing_it_and_validate_paths() {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let closed_port = listener.local_addr().unwrap().port();
    drop(listener);
    let app = test_app().await;

    let (status, body) = call(&app.router, get("/api/settings/sftp")).await;
    assert_eq!(status, StatusCode::OK);
    assert!(body["config"].is_null());
    assert!(body["key"].is_null());

    // A connection cannot be saved before a publisher key exists.
    let (status, body) = call(
        &app.router,
        send_json(
            "PUT",
            "/api/settings/sftp",
            sftp_body(closed_port, "/.music-incoming"),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(body["error"]["code"], json!("validation"));

    // Generate the key. Only the public half may leave the backend.
    let (status, body) = call(
        &app.router,
        Request::builder()
            .method("POST")
            .uri("/api/settings/sftp/key")
            .body(Body::empty())
            .unwrap(),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert!(
        body["publicKey"]
            .as_str()
            .unwrap()
            .starts_with("ssh-ed25519 ")
    );
    assert!(body["fingerprint"].as_str().unwrap().starts_with("SHA256:"));
    assert!(!body.to_string().contains("PRIVATE KEY"));
    let fingerprint = body["fingerprint"].as_str().unwrap().to_string();

    let private = app
        .secrets
        .get(SFTP_PRIVATE_KEY_ACCOUNT)
        .await
        .unwrap()
        .expect("private key in secret store");
    assert!(private.starts_with("-----BEGIN OPENSSH PRIVATE KEY-----"));
    let db_bytes = tokio::fs::read(app._temp.path().join("test.db"))
        .await
        .unwrap();
    assert!(!String::from_utf8_lossy(&db_bytes).contains("BEGIN OPENSSH PRIVATE KEY"));

    let (status, body) = call(&app.router, get("/api/settings/sftp")).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["key"]["fingerprint"], json!(fingerprint));
    assert!(!body.to_string().contains("PRIVATE KEY"));

    // Paths that put staging inside the scanned library are rejected.
    for bad_staging in ["/Music/incoming", "/Music", "/"] {
        let (status, body) = call(
            &app.router,
            send_json(
                "PUT",
                "/api/settings/sftp",
                sftp_body(closed_port, bad_staging),
            ),
        )
        .await;
        assert_eq!(
            status,
            StatusCode::UNPROCESSABLE_ENTITY,
            "staging {bad_staging}"
        );
        assert_eq!(body["error"]["code"], json!("validation"));
    }

    // Valid settings are normalised and saved; no secrets appear in the response.
    let (status, body) = call(
        &app.router,
        send_json(
            "PUT",
            "/api/settings/sftp",
            json!({
                "host": " LocalHost ",
                "port": closed_port,
                "username": "navidrome-sftp",
                "libraryPath": "/Music/",
                "stagingPath": "//.music-incoming/"
            }),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["config"]["host"], json!("localhost"));
    assert_eq!(body["config"]["libraryPath"], json!("/Music"));
    assert_eq!(body["config"]["stagingPath"], json!("/.music-incoming"));
    assert!(body.get("privateKey").is_none());
    assert!(!body.to_string().contains("PRIVATE KEY"));

    // A closed port yields a structured connection test failure, not a crash or leak.
    let (status, body) = call(
        &app.router,
        send_json(
            "POST",
            "/api/settings/sftp/test",
            sftp_body(closed_port, "/.music-incoming"),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["ok"], json!(false));
    assert_eq!(body["error"]["code"], json!("sftp_unreachable"));
    assert!(!body.to_string().contains("PRIVATE KEY"));

    let response = app
        .router
        .clone()
        .oneshot(
            Request::builder()
                .method("DELETE")
                .uri("/api/settings/sftp")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let (status, body) = call(&app.router, get("/api/settings/sftp")).await;
    assert_eq!(status, StatusCode::OK);
    assert!(body["config"].is_null());
    // Removing the connection does not discard the publisher key.
    assert_eq!(body["key"]["fingerprint"], json!(fingerprint));
}

#[tokio::test]
async fn youtube_access_keeps_cookies_in_the_secret_store_and_validates_modes() {
    let app = test_app().await;
    let (status, body) = call(&app.router, get("/api/settings/youtube")).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["mode"], json!("none"));
    assert_eq!(body["cookiesConfigured"], json!(false));

    // Browser mode requires a supported browser.
    let (status, _) = call(
        &app.router,
        send_json(
            "PUT",
            "/api/settings/youtube",
            json!({ "mode": "browser", "browser": "netscape" }),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);

    // Cookies mode requires a valid Netscape cookies export.
    let (status, _) = call(
        &app.router,
        send_json("PUT", "/api/settings/youtube", json!({ "mode": "cookies" })),
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    let (status, _) = call(
        &app.router,
        send_json(
            "PUT",
            "/api/settings/youtube",
            json!({ "mode": "cookies", "cookiesText": "not a cookies file" }),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);

    let cookies = "# Netscape HTTP Cookie File\n.youtube.com\tTRUE\t/\tTRUE\t2147483647\tSID\tsecret-cookie-value\n";
    let (status, body) = call(
        &app.router,
        send_json(
            "PUT",
            "/api/settings/youtube",
            json!({ "mode": "cookies", "cookiesText": cookies }),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["mode"], json!("cookies"));
    assert_eq!(body["cookiesConfigured"], json!(true));
    assert!(!body.to_string().contains("secret-cookie-value"));
    assert_eq!(
        app.secrets
            .get(YOUTUBE_COOKIES_ACCOUNT)
            .await
            .unwrap()
            .as_deref(),
        Some(cookies)
    );
    let db_bytes = tokio::fs::read(app._temp.path().join("test.db"))
        .await
        .unwrap();
    assert!(!String::from_utf8_lossy(&db_bytes).contains("secret-cookie-value"));

    // Browser mode can be stored without exposing cookies, and stored cookies remain available.
    let (status, body) = call(
        &app.router,
        send_json(
            "PUT",
            "/api/settings/youtube",
            json!({ "mode": "browser", "browser": "Chrome" }),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["browser"], json!("chrome"));
    assert_eq!(body["cookiesConfigured"], json!(true));

    // Removing saved cookies resets cookies mode to none.
    let (status, _) = call(
        &app.router,
        send_json("PUT", "/api/settings/youtube", json!({ "mode": "cookies" })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let response = app
        .router
        .clone()
        .oneshot(
            Request::builder()
                .method("DELETE")
                .uri("/api/settings/youtube/cookies")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(
        app.secrets.get(YOUTUBE_COOKIES_ACCOUNT).await.unwrap(),
        None
    );
    let (status, body) = call(&app.router, get("/api/settings/youtube")).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["mode"], json!("none"));
    assert_eq!(body["cookiesConfigured"], json!(false));
}

#[tokio::test]
async fn spa_deep_links_and_unknown_api_routes_are_handled_separately() {
    let app = test_app().await;

    let response = app
        .router
        .clone()
        .oneshot(get("/albums/al-1"))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(response.headers()[header::CONTENT_TYPE], "text/html");
    let bytes = response.into_body().collect().await.unwrap().to_bytes();
    assert!(String::from_utf8_lossy(&bytes).contains("<div id=\"app\">"));

    let (status, body) = call(&app.router, get("/api/does-not-exist")).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_eq!(body["error"]["code"], json!("not_found"));

    // Existing assets are still served directly, not as the SPA shell.
    std::fs::create_dir_all(app._temp.path().join("web/assets")).unwrap();
    std::fs::write(
        app._temp.path().join("web/assets/app.js"),
        "console.log('ok')",
    )
    .unwrap();
    let response = app
        .router
        .clone()
        .oneshot(get("/assets/app.js"))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    assert!(
        response.headers()[header::CONTENT_TYPE]
            .to_str()
            .unwrap()
            .contains("javascript")
    );
}

#[tokio::test]
async fn artist_photo_preference_defaults_on_and_persists() {
    let app = test_app().await;
    let (status, body) = call(&app.router, get("/api/settings/preferences")).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["externalArtistImages"], json!(true));

    let (status, body) = call(
        &app.router,
        send_json(
            "PUT",
            "/api/settings/preferences",
            json!({ "externalArtistImages": false }),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["externalArtistImages"], json!(false));

    let (status, body) = call(&app.router, get("/api/settings/preferences")).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["externalArtistImages"], json!(false));
}

#[tokio::test]
async fn unreachable_navidrome_is_a_clean_failure() {
    // Bind then drop a listener so the port is almost certainly closed.
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    drop(listener);

    let app = test_app().await;
    let (status, body) = call(
        &app.router,
        send_json(
            "PUT",
            "/api/settings/navidrome",
            settings_body(&format!("http://{address}"), "demo", Some(PASSWORD)),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let _ = body;

    let (status, body) = call(&app.router, get("/api/navidrome/status")).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["connected"], json!(false));
    assert_eq!(body["error"]["code"], json!("navidrome_unreachable"));

    let (status, body) = call(&app.router, get("/api/library/overview")).await;
    assert_eq!(status, StatusCode::BAD_GATEWAY);
    assert_eq!(body["error"]["code"], json!("navidrome_unreachable"));
}

#[tokio::test]
async fn artist_photo_settings_and_overrides_stay_private_and_work_offline() {
    let (mock_url, mock_handle) = start_mock().await;
    let app = test_app().await;
    let (status, _) = call(
        &app.router,
        send_json(
            "PUT",
            "/api/settings/navidrome",
            settings_body(&mock_url, "demo", Some(PASSWORD)),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK);

    let (status, body) = call(&app.router, get("/api/settings/artist-photos/spotify")).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["configured"], json!(false));

    // Both halves of the credential are required.
    let (status, body) = call(
        &app.router,
        send_json(
            "PUT",
            "/api/settings/artist-photos/spotify",
            json!({ "clientId": "client-id", "clientSecret": "spotify-super-secret" }),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["configured"], json!(true));
    assert!(!body.to_string().contains("spotify-super-secret"));
    assert_eq!(
        app.secrets
            .get(SPOTIFY_CLIENT_ID_ACCOUNT)
            .await
            .unwrap()
            .as_deref(),
        Some("client-id")
    );
    assert_eq!(
        app.secrets
            .get(SPOTIFY_CLIENT_SECRET_ACCOUNT)
            .await
            .unwrap()
            .as_deref(),
        Some("spotify-super-secret")
    );
    let db_bytes = tokio::fs::read(app._temp.path().join("test.db"))
        .await
        .unwrap();
    assert!(!String::from_utf8_lossy(&db_bytes).contains("spotify-super-secret"));

    let (status, body) = call(&app.router, get("/api/settings/artist-photos/spotify")).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["configured"], json!(true));
    assert!(body.get("clientSecret").is_none());
    assert!(body.get("clientId").is_none());

    // Turn online lookups off so the picker and image endpoint stay local.
    let (status, _) = call(
        &app.router,
        send_json(
            "PUT",
            "/api/settings/preferences",
            json!({ "externalArtistImages": false }),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK);

    let (status, body) = call(&app.router, get("/api/library/artists/ar-1/photo-options")).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["selected"], json!("automatic"));
    assert_eq!(body["onlineEnabled"], json!(false));
    assert_eq!(body["spotifyConfigured"], json!(true));
    assert_eq!(body["candidates"], json!([]));

    // A stored choice is reflected by the picker without exposing any secret.
    let second_pool = db::connect(&app._temp.path().join("test.db"))
        .await
        .unwrap();
    db::save_artist_photo_override(
        &second_pool,
        "ar-1",
        "https://images.example.test/mina.jpg",
        "custom",
    )
    .await
    .unwrap();
    let (status, body) = call(&app.router, get("/api/library/artists/ar-1/photo-options")).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["selected"], json!("custom"));
    assert_eq!(
        body["customUrl"],
        json!("https://images.example.test/mina.jpg")
    );

    // Invalid custom URLs are rejected before any network request.
    let (status, body) = call(
        &app.router,
        send_json(
            "PUT",
            "/api/library/artists/ar-1/photo",
            json!({ "source": "custom", "imageUrl": "http://images.example.test/mina.jpg" }),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(body["error"]["code"], json!("validation"));

    // Clearing a choice returns the artist to automatic selection.
    let (status, body) = call(
        &app.router,
        axum::http::Request::builder()
            .method("DELETE")
            .uri("/api/library/artists/ar-1/photo")
            .body(Body::empty())
            .unwrap(),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["ok"], json!(true));
    let (status, body) = call(&app.router, get("/api/library/artists/ar-1/photo-options")).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["selected"], json!("automatic"));

    // The local chain still works with online photos off.
    let response = app
        .router
        .clone()
        .oneshot(get("/api/library/artists/ar-1/image?size=128"))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    assert!(
        response.headers()[header::CONTENT_TYPE]
            .to_str()
            .unwrap()
            .starts_with("image/")
    );

    // Removing Spotify credentials clears both Keychain entries.
    let (status, body) = call(
        &app.router,
        axum::http::Request::builder()
            .method("DELETE")
            .uri("/api/settings/artist-photos/spotify")
            .body(Body::empty())
            .unwrap(),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["configured"], json!(false));
    assert!(
        app.secrets
            .get(SPOTIFY_CLIENT_SECRET_ACCOUNT)
            .await
            .unwrap()
            .is_none()
    );
    assert!(
        app.secrets
            .get(SPOTIFY_CLIENT_ID_ACCOUNT)
            .await
            .unwrap()
            .is_none()
    );

    mock_handle.abort();
}
