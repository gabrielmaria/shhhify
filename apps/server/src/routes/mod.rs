use axum::{
    Json, Router,
    http::{HeaderValue, header},
    routing::{get, post},
};
use tower_http::{
    services::{ServeDir, ServeFile},
    set_header::SetResponseHeaderLayer,
    trace::TraceLayer,
};

use crate::state::AppState;

mod covers;
mod discover;
mod downloads;
mod library;
mod playback;
mod settings;
mod sftp;
mod youtube;

pub fn router(state: AppState) -> Router {
    let api = Router::new()
        .route("/health", get(health))
        .route(
            "/settings/navidrome",
            get(settings::get_settings)
                .put(settings::save_settings)
                .delete(settings::delete_settings),
        )
        .route("/settings/navidrome/test", post(settings::test_settings))
        .route(
            "/settings/artist-photos/spotify",
            get(settings::get_spotify_photo_settings)
                .put(settings::save_spotify_photo_settings)
                .delete(settings::delete_spotify_photo_settings),
        )
        .route(
            "/settings/artist-photos/spotify/test",
            post(settings::test_spotify_photo_settings),
        )
        .route(
            "/settings/preferences",
            get(settings::get_preferences).put(settings::save_preferences),
        )
        .route(
            "/settings/sftp",
            get(sftp::get_settings)
                .put(sftp::save_settings)
                .delete(sftp::delete_settings),
        )
        .route("/settings/sftp/key", post(sftp::generate_key))
        .route("/settings/sftp/test", post(sftp::test_settings))
        .route(
            "/settings/youtube",
            get(youtube::get_settings).put(youtube::save_settings),
        )
        .route(
            "/settings/youtube/cookies",
            axum::routing::delete(youtube::delete_cookies),
        )
        .route("/navidrome/status", get(settings::connection_status))
        .route("/library/overview", get(library::overview))
        .route("/library/artists", get(library::artists))
        .route("/library/artists/{id}/image", get(library::artist_image))
        .route(
            "/library/artists/{id}/photo-options",
            get(library::artist_photo_options),
        )
        .route(
            "/library/artists/{id}/photo",
            axum::routing::put(library::save_artist_photo).delete(library::clear_artist_photo),
        )
        .route("/library/artists/{id}", get(library::artist))
        .route("/library/albums", get(library::albums))
        .route("/library/albums/{id}", get(library::album))
        .route("/library/playlists", get(library::playlists))
        .route("/library/playlists/{id}", get(library::playlist))
        .route("/library/search", get(library::search))
        .route("/discover", get(discover::discover))
        .route(
            "/playback/state",
            get(playback::get_state).put(playback::put_state),
        )
        .route("/playback/events", post(playback::post_event))
        .route("/stream/{id}", get(playback::stream))
        .route("/downloads/search", get(downloads::search))
        .route("/downloads/artists/{id}", get(downloads::artist_albums))
        .route("/downloads/albums/{id}", get(downloads::album_detail))
        .route("/downloads/album", post(downloads::enqueue_album))
        .route("/downloads/jobs", get(downloads::jobs))
        .route("/downloads/integrity", get(downloads::integrity))
        .route("/downloads/jobs/{id}/retry", post(downloads::retry))
        .route("/downloads/jobs/{id}/cancel", post(downloads::cancel))
        .route("/downloads/jobs/{id}/remove", post(downloads::remove))
        .route("/covers/{id}", get(covers::cover))
        .fallback(api_not_found)
        .with_state(state.clone());

    // Unknown client-side routes receive the SPA shell with HTTP 200 so deep
    // links and refreshes work. The API router above handles unknown API paths.
    let index = state.web_dir.join("index.html");
    let static_files = ServeDir::new(&state.web_dir).fallback(ServeFile::new(index));

    Router::new()
        .nest("/api", api)
        .fallback_service(static_files)
        .layer(SetResponseHeaderLayer::if_not_present(
            header::CONTENT_SECURITY_POLICY,
            HeaderValue::from_static(
                "default-src 'self'; img-src 'self' data: blob: cover: artist: https:; style-src 'self' 'unsafe-inline'; font-src 'self'; connect-src 'self'; script-src 'self'; base-uri 'none'; form-action 'self'; frame-ancestors 'none'",
            ),
        ))
        .layer(SetResponseHeaderLayer::if_not_present(
            header::X_CONTENT_TYPE_OPTIONS,
            HeaderValue::from_static("nosniff"),
        ))
        .layer(SetResponseHeaderLayer::if_not_present(
            header::REFERRER_POLICY,
            HeaderValue::from_static("no-referrer"),
        ))
        .layer(TraceLayer::new_for_http())
}

async fn api_not_found() -> (axum::http::StatusCode, Json<serde_json::Value>) {
    (
        axum::http::StatusCode::NOT_FOUND,
        Json(serde_json::json!({
            "error": { "code": "not_found", "message": "That API endpoint does not exist." }
        })),
    )
}

async fn health() -> Json<serde_json::Value> {
    Json(serde_json::json!({
        "ok": true,
        "version": crate::state::APP_VERSION,
    }))
}
