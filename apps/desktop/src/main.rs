#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::{fs, sync::Arc};

use serde_json::json;
use shhhhify_server::{
    config::default_data_dir,
    db,
    error::ApiError,
    navidrome::{
        client::http_client,
        models::{
            AlbumDetail, AlbumSummary, ArtistDetail, ArtistSummary, LibraryOverview,
            PlaylistDetail, PlaylistSummary, SearchResults,
        },
    },
    secrets::{KeychainStore, SecretStore},
    service,
    service::{
        artist_images::{ArtistPhotoInput, ArtistPhotoOptions},
        artist_photos::{PhotoProviderTestResponse, SpotifyPhotoInput, SpotifyPhotoSettings},
        completeness::LibraryIntegrity,
        downloads::{DownloadAlbumDetail, DownloadAlbumResult, DownloadJob, DownloadSearchResults},
        playback::{PlaybackEventInput, PlayerState},
        preferences::Preferences,
        recommendations::DiscoverResult,
        settings::{
            ConnectionInput as NavidromeInput, ConnectionStatus, SettingsResponse, TestResponse,
        },
        sftp::{KeyInfo as SftpKeyInfo, SftpInput, SftpSettingsResponse, SftpTestResponse},
        youtube_auth::{YouTubeAuthInput, YouTubeAuthSettings},
    },
    state::AppState,
};
use tauri::{
    menu::{MenuBuilder, MenuItemBuilder, SubmenuBuilder},
    Emitter, Manager, RunEvent, WindowEvent,
};
use url::Url;

const KEYCHAIN_SERVICE: &str = "com.shhhhify.desktop";

fn build_state() -> Result<AppState, Box<dyn std::error::Error>> {
    let data_dir = default_data_dir().map_err(std::io::Error::other)?;
    fs::create_dir_all(&data_dir)?;
    let covers_dir = data_dir.join("covers");
    fs::create_dir_all(&covers_dir)?;
    let pool = tauri::async_runtime::block_on(db::connect(&data_dir.join("shhhhify.db")))?;
    let secrets: Arc<dyn SecretStore> = Arc::new(KeychainStore::new(KEYCHAIN_SERVICE));
    Ok(AppState::new(
        pool,
        secrets,
        http_client(),
        covers_dir,
        data_dir,
    ))
}

#[tauri::command]
async fn get_navidrome_settings(
    state: tauri::State<'_, AppState>,
) -> Result<SettingsResponse, ApiError> {
    let state = state.inner().clone();
    service::settings::get_settings(&state)
        .await
        .map(|json| json.0)
}

#[tauri::command]
async fn save_navidrome_settings(
    state: tauri::State<'_, AppState>,
    input: NavidromeInput,
) -> Result<SettingsResponse, ApiError> {
    let state = state.inner().clone();
    service::settings::save_settings(&state, input)
        .await
        .map(|json| json.0)
}

#[tauri::command]
async fn delete_navidrome_settings(
    state: tauri::State<'_, AppState>,
) -> Result<serde_json::Value, ApiError> {
    let state = state.inner().clone();
    service::settings::delete_settings(&state)
        .await
        .map(|json| json.0)
}

#[tauri::command]
async fn test_navidrome_settings(
    state: tauri::State<'_, AppState>,
    input: NavidromeInput,
) -> Result<TestResponse, ApiError> {
    let state = state.inner().clone();
    service::settings::test_settings(&state, input)
        .await
        .map(|json| json.0)
}

#[tauri::command]
async fn navidrome_status(state: tauri::State<'_, AppState>) -> Result<ConnectionStatus, ApiError> {
    let state = state.inner().clone();
    service::settings::connection_status(&state)
        .await
        .map(|json| json.0)
}

#[tauri::command]
async fn get_preferences(state: tauri::State<'_, AppState>) -> Result<Preferences, ApiError> {
    let state = state.inner().clone();
    service::preferences::get_preferences(&state)
        .await
        .map(|json| json.0)
}

#[tauri::command]
async fn save_preferences(
    state: tauri::State<'_, AppState>,
    input: Preferences,
) -> Result<Preferences, ApiError> {
    let state = state.inner().clone();
    service::preferences::save_preferences(&state, input)
        .await
        .map(|json| json.0)
}

#[tauri::command]
async fn get_spotify_photo_settings(
    state: tauri::State<'_, AppState>,
) -> Result<SpotifyPhotoSettings, ApiError> {
    let state = state.inner().clone();
    service::artist_photos::get_spotify_settings(&state)
        .await
        .map(|json| json.0)
}

#[tauri::command]
async fn save_spotify_photo_settings(
    state: tauri::State<'_, AppState>,
    input: SpotifyPhotoInput,
) -> Result<SpotifyPhotoSettings, ApiError> {
    let state = state.inner().clone();
    service::artist_photos::save_spotify_settings(&state, input)
        .await
        .map(|json| json.0)
}

#[tauri::command]
async fn delete_spotify_photo_settings(
    state: tauri::State<'_, AppState>,
) -> Result<SpotifyPhotoSettings, ApiError> {
    let state = state.inner().clone();
    service::artist_photos::delete_spotify_settings(&state)
        .await
        .map(|json| json.0)
}

#[tauri::command]
async fn test_spotify_photo_settings(
    state: tauri::State<'_, AppState>,
) -> Result<PhotoProviderTestResponse, ApiError> {
    let state = state.inner().clone();
    service::artist_photos::test_spotify_settings(&state)
        .await
        .map(|json| json.0)
}

#[tauri::command]
async fn library_overview(state: tauri::State<'_, AppState>) -> Result<LibraryOverview, ApiError> {
    let state = state.inner().clone();
    service::library::overview(&state).await.map(|json| json.0)
}

#[tauri::command]
async fn library_artists(
    state: tauri::State<'_, AppState>,
) -> Result<Vec<ArtistSummary>, ApiError> {
    let state = state.inner().clone();
    service::library::artists(&state).await.map(|json| json.0)
}

#[tauri::command]
async fn library_artist(
    state: tauri::State<'_, AppState>,
    id: String,
) -> Result<ArtistDetail, ApiError> {
    let state = state.inner().clone();
    service::library::artist(&state, &id)
        .await
        .map(|json| json.0)
}

#[tauri::command]
async fn library_artist_photo_options(
    state: tauri::State<'_, AppState>,
    id: String,
) -> Result<ArtistPhotoOptions, ApiError> {
    let state = state.inner().clone();
    service::artist_images::artist_photo_options(&state, &id).await
}

#[tauri::command]
async fn library_artist_save_photo(
    state: tauri::State<'_, AppState>,
    id: String,
    input: ArtistPhotoInput,
) -> Result<serde_json::Value, ApiError> {
    let state = state.inner().clone();
    service::artist_images::save_artist_photo(&state, &id, input).await
}

#[tauri::command]
async fn library_artist_clear_photo(
    state: tauri::State<'_, AppState>,
    id: String,
) -> Result<serde_json::Value, ApiError> {
    let state = state.inner().clone();
    service::artist_images::clear_artist_photo(&state, &id).await
}

#[tauri::command]
async fn library_albums(
    state: tauri::State<'_, AppState>,
    sort: Option<String>,
) -> Result<Vec<AlbumSummary>, ApiError> {
    let state = state.inner().clone();
    service::library::albums(&state, sort.as_deref())
        .await
        .map(|json| json.0)
}

#[tauri::command]
async fn library_album(
    state: tauri::State<'_, AppState>,
    id: String,
) -> Result<AlbumDetail, ApiError> {
    let state = state.inner().clone();
    service::library::album(&state, &id)
        .await
        .map(|json| json.0)
}

#[tauri::command]
async fn library_playlists(
    state: tauri::State<'_, AppState>,
) -> Result<Vec<PlaylistSummary>, ApiError> {
    let state = state.inner().clone();
    service::library::playlists(&state).await.map(|json| json.0)
}

#[tauri::command]
async fn library_playlist(
    state: tauri::State<'_, AppState>,
    id: String,
) -> Result<PlaylistDetail, ApiError> {
    let state = state.inner().clone();
    service::library::playlist(&state, &id)
        .await
        .map(|json| json.0)
}

#[tauri::command]
async fn library_search(
    state: tauri::State<'_, AppState>,
    q: String,
) -> Result<SearchResults, ApiError> {
    let state = state.inner().clone();
    service::library::search(&state, &q)
        .await
        .map(|json| json.0)
}

#[tauri::command]
async fn get_sftp_settings(
    state: tauri::State<'_, AppState>,
) -> Result<SftpSettingsResponse, ApiError> {
    let state = state.inner().clone();
    service::sftp::get_settings(&state).await.map(|json| json.0)
}

#[tauri::command]
async fn save_sftp_settings(
    state: tauri::State<'_, AppState>,
    input: SftpInput,
) -> Result<SftpSettingsResponse, ApiError> {
    let state = state.inner().clone();
    service::sftp::save_settings(&state, input)
        .await
        .map(|json| json.0)
}

#[tauri::command]
async fn delete_sftp_settings(
    state: tauri::State<'_, AppState>,
) -> Result<serde_json::Value, ApiError> {
    let state = state.inner().clone();
    service::sftp::delete_settings(&state)
        .await
        .map(|json| json.0)
}

#[tauri::command]
async fn generate_sftp_key(state: tauri::State<'_, AppState>) -> Result<SftpKeyInfo, ApiError> {
    let state = state.inner().clone();
    service::sftp::generate_key(&state).await.map(|json| json.0)
}

#[tauri::command]
async fn test_sftp_settings(
    state: tauri::State<'_, AppState>,
    input: SftpInput,
) -> Result<SftpTestResponse, ApiError> {
    let state = state.inner().clone();
    service::sftp::test_settings(&state, input)
        .await
        .map(|json| json.0)
}

#[tauri::command]
async fn playback_get_state(state: tauri::State<'_, AppState>) -> Result<PlayerState, ApiError> {
    let state = state.inner().clone();
    service::playback::load_state(&state).await
}

#[tauri::command]
async fn playback_save_state(
    state: tauri::State<'_, AppState>,
    input: PlayerState,
) -> Result<serde_json::Value, ApiError> {
    let state = state.inner().clone();
    service::playback::save_state(&state, input).await?;
    Ok(json!({ "ok": true }))
}

#[tauri::command]
async fn playback_record_event(
    state: tauri::State<'_, AppState>,
    input: PlaybackEventInput,
) -> Result<serde_json::Value, ApiError> {
    let state = state.inner().clone();
    service::playback::record_event(&state, input).await?;
    Ok(json!({ "ok": true }))
}

#[tauri::command]
async fn get_youtube_auth(
    state: tauri::State<'_, AppState>,
) -> Result<YouTubeAuthSettings, ApiError> {
    let state = state.inner().clone();
    service::youtube_auth::get_settings(&state).await
}

#[tauri::command]
async fn save_youtube_auth(
    state: tauri::State<'_, AppState>,
    input: YouTubeAuthInput,
) -> Result<YouTubeAuthSettings, ApiError> {
    let state = state.inner().clone();
    service::youtube_auth::save_settings(&state, input).await
}

#[tauri::command]
async fn delete_youtube_cookies(
    state: tauri::State<'_, AppState>,
) -> Result<YouTubeAuthSettings, ApiError> {
    let state = state.inner().clone();
    service::youtube_auth::delete_cookies(&state).await
}

#[tauri::command]
async fn discover_recommendations(
    state: tauri::State<'_, AppState>,
) -> Result<DiscoverResult, ApiError> {
    let state = state.inner().clone();
    service::recommendations::discover(&state).await
}

#[tauri::command]
async fn downloads_search(
    state: tauri::State<'_, AppState>,
    q: String,
    kind: String,
) -> Result<DownloadSearchResults, ApiError> {
    let state = state.inner().clone();
    service::downloads::search(&state, &q, &kind).await
}

#[tauri::command]
async fn downloads_artist(
    state: tauri::State<'_, AppState>,
    id: String,
) -> Result<Vec<DownloadAlbumResult>, ApiError> {
    let state = state.inner().clone();
    service::downloads::artist_albums(&state, &id).await
}

#[tauri::command]
async fn downloads_album(
    state: tauri::State<'_, AppState>,
    id: String,
) -> Result<DownloadAlbumDetail, ApiError> {
    let state = state.inner().clone();
    service::downloads::album_detail(&state, &id).await
}

#[tauri::command]
async fn downloads_remove(
    state: tauri::State<'_, AppState>,
    id: String,
) -> Result<DownloadJob, ApiError> {
    let state = state.inner().clone();
    service::downloads::remove_job_album(&state, &id).await
}

#[tauri::command]
async fn downloads_enqueue_album(
    state: tauri::State<'_, AppState>,
    input: DownloadAlbumResult,
) -> Result<DownloadJob, ApiError> {
    let state = state.inner().clone();
    service::downloads::enqueue_album(&state, input).await
}

#[tauri::command]
async fn downloads_jobs(state: tauri::State<'_, AppState>) -> Result<Vec<DownloadJob>, ApiError> {
    let state = state.inner().clone();
    service::downloads::list_jobs(&state.pool).await
}

#[tauri::command]
async fn downloads_integrity(
    state: tauri::State<'_, AppState>,
    refresh: Option<String>,
) -> Result<LibraryIntegrity, ApiError> {
    let state = state.inner().clone();
    let refresh = matches!(refresh.as_deref(), Some("1" | "true" | "yes"));
    service::completeness::library_integrity(&state, refresh).await
}

#[tauri::command]
async fn downloads_retry(
    state: tauri::State<'_, AppState>,
    id: String,
) -> Result<DownloadJob, ApiError> {
    let state = state.inner().clone();
    service::downloads::retry_job(&state, &id).await
}

#[tauri::command]
async fn downloads_cancel(
    state: tauri::State<'_, AppState>,
    id: String,
) -> Result<DownloadJob, ApiError> {
    let state = state.inner().clone();
    service::downloads::cancel_job(&state, &id).await
}

fn cover_response(
    result: Result<service::covers::CoverData, ApiError>,
) -> tauri::http::Response<Vec<u8>> {
    match result {
        Ok(data) => tauri::http::Response::builder()
            .status(200)
            .header("Content-Type", data.mime)
            .header("Cache-Control", "public, max-age=604800, immutable")
            .body(data.bytes)
            .unwrap_or_else(|_| tauri::http::Response::new(Vec::new())),
        Err(error) => tauri::http::Response::builder()
            .status(error.status.as_u16())
            .header("Content-Type", "application/json")
            .body(json!({ "error": error.message }).to_string().into_bytes())
            .unwrap_or_else(|_| tauri::http::Response::new(Vec::new())),
    }
}

fn main() {
    let state = build_state().unwrap_or_else(|error| {
        eprintln!("Shhhhify could not start: {error}");
        std::process::exit(1);
    });

    tauri::Builder::default()
        .manage(state)
        .setup(|app| {
            let preferences = MenuItemBuilder::with_id("preferences", "Settings…")
                .accelerator("CmdOrCtrl+,")
                .build(app)?;
            let app_menu = SubmenuBuilder::new(app, "Shhhhify")
                .about(None)
                .separator()
                .item(&preferences)
                .separator()
                .services()
                .hide()
                .hide_others()
                .show_all()
                .separator()
                .quit()
                .build()?;
            let edit_menu = SubmenuBuilder::new(app, "Edit")
                .undo()
                .redo()
                .separator()
                .cut()
                .copy()
                .paste()
                .select_all()
                .build()?;
            let window_menu = SubmenuBuilder::new(app, "Window")
                .minimize()
                .maximize()
                .separator()
                .close_window()
                .build()?;
            let menu = MenuBuilder::new(app)
                .item(&app_menu)
                .item(&edit_menu)
                .item(&window_menu)
                .build()?;
            app.set_menu(menu)?;
            Ok(())
        })
        .on_menu_event(|app, event| {
            if event.id() == "preferences" {
                let _ = app.emit("navigate", "settings");
            }
        })
        .on_window_event(|window, event| {
            // Closing the window hides the app so playback and downloads keep
            // running. Cmd+Q still exits through the application menu.
            if let WindowEvent::CloseRequested { api, .. } = event {
                api.prevent_close();
                let _ = window.hide();
            }
        })
        .invoke_handler(tauri::generate_handler![
            get_navidrome_settings,
            save_navidrome_settings,
            delete_navidrome_settings,
            test_navidrome_settings,
            navidrome_status,
            get_preferences,
            save_preferences,
            get_spotify_photo_settings,
            save_spotify_photo_settings,
            delete_spotify_photo_settings,
            test_spotify_photo_settings,
            library_overview,
            library_artists,
            library_artist,
            library_artist_photo_options,
            library_artist_save_photo,
            library_artist_clear_photo,
            library_albums,
            library_album,
            library_playlists,
            library_playlist,
            library_search,
            get_sftp_settings,
            save_sftp_settings,
            delete_sftp_settings,
            generate_sftp_key,
            test_sftp_settings,
            playback_get_state,
            playback_save_state,
            playback_record_event,
            downloads_search,
            downloads_artist,
            downloads_album,
            downloads_enqueue_album,
            downloads_jobs,
            downloads_integrity,
            downloads_retry,
            downloads_cancel,
            downloads_remove,
            discover_recommendations,
            get_youtube_auth,
            save_youtube_auth,
            delete_youtube_cookies
        ])
        .register_asynchronous_uri_scheme_protocol("cover", |ctx, request, responder| {
            let app = ctx.app_handle().clone();
            tauri::async_runtime::spawn(async move {
                let state = app.state::<AppState>().inner().clone();
                let parsed = Url::parse(&request.uri().to_string()).ok();
                let raw_id = request.uri().path().trim_start_matches('/').to_string();
                let id = percent_encoding::percent_decode_str(&raw_id)
                    .decode_utf8_lossy()
                    .to_string();
                let size = parsed.and_then(|url| {
                    url.query_pairs()
                        .find(|(key, _)| key == "size")
                        .and_then(|(_, value)| value.parse::<u32>().ok())
                });
                let result = service::covers::cover(&state, &id, size).await;
                responder.respond(cover_response(result));
            });
        })
        .register_asynchronous_uri_scheme_protocol("artist", |ctx, request, responder| {
            let app = ctx.app_handle().clone();
            tauri::async_runtime::spawn(async move {
                let state = app.state::<AppState>().inner().clone();
                let parsed = Url::parse(&request.uri().to_string()).ok();
                let raw_id = request.uri().path().trim_start_matches('/').to_string();
                let id = percent_encoding::percent_decode_str(&raw_id)
                    .decode_utf8_lossy()
                    .to_string();
                let query = parsed.as_ref();
                let size = query.and_then(|url| {
                    url.query_pairs()
                        .find(|(key, _)| key == "size")
                        .and_then(|(_, value)| value.parse::<u32>().ok())
                });
                let provider = query.and_then(|url| {
                    url.query_pairs()
                        .find(|(key, _)| key == "provider")
                        .map(|(_, value)| value.into_owned())
                });
                let result =
                    service::artist_images::artist_image(&state, &id, size, provider.as_deref())
                        .await;
                let response = match result {
                    Ok(data) => tauri::http::Response::builder()
                        .status(200)
                        .header("Content-Type", data.mime)
                        .header("Cache-Control", "private, max-age=86400")
                        .body(data.bytes)
                        .unwrap_or_else(|_| tauri::http::Response::new(Vec::new())),
                    Err(error) => tauri::http::Response::builder()
                        .status(error.status.as_u16())
                        .header("Content-Type", "application/json")
                        .body(json!({ "error": error.message }).to_string().into_bytes())
                        .unwrap_or_else(|_| tauri::http::Response::new(Vec::new())),
                };
                responder.respond(response);
            });
        })
        .register_asynchronous_uri_scheme_protocol("stream", |ctx, request, responder| {
            let app = ctx.app_handle().clone();
            tauri::async_runtime::spawn(async move {
                let state = app.state::<AppState>().inner().clone();
                let raw_id = request.uri().path().trim_start_matches('/').to_string();
                let id = percent_encoding::percent_decode_str(&raw_id)
                    .decode_utf8_lossy()
                    .to_string();
                let range = request
                    .headers()
                    .get("range")
                    .and_then(|value| value.to_str().ok())
                    .map(str::to_string);
                let result = service::playback::stream(&state, &id, range.as_deref()).await;
                let response = match result {
                    Ok(data) => {
                        let mut builder = tauri::http::Response::builder()
                            .status(data.status.as_u16())
                            .header("Content-Type", data.content_type)
                            .header(
                                "Accept-Ranges",
                                data.accept_ranges.unwrap_or_else(|| "bytes".into()),
                            )
                            .header("Cache-Control", "no-store");
                        if let Some(content_range) = data.content_range {
                            builder = builder.header("Content-Range", content_range);
                        }
                        builder
                            .body(data.bytes)
                            .unwrap_or_else(|_| tauri::http::Response::new(Vec::new()))
                    }
                    Err(error) => tauri::http::Response::builder()
                        .status(error.status.as_u16())
                        .header("Content-Type", "application/json")
                        .body(json!({ "error": error.message }).to_string().into_bytes())
                        .unwrap_or_else(|_| tauri::http::Response::new(Vec::new())),
                };
                responder.respond(response);
            });
        })
        .build(tauri::generate_context!())
        .expect("error while building Shhhhify")
        .run(|app, event| {
            if let RunEvent::Reopen {
                has_visible_windows: false,
                ..
            } = event
            {
                if let Some(window) = app.get_webview_window("main") {
                    let _ = window.show();
                    let _ = window.set_focus();
                }
            }
        });
}
