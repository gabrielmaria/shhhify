<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="apps/web/public/logo-white.png">
    <source media="(prefers-color-scheme: light)" srcset="apps/web/public/logo.png">
    <img src="apps/web/public/logo.png" alt="Shhhhify" width="360">
  </picture>
</p>

# Shhhhify

A quiet, local-first home for a music library that already lives in Navidrome.

The primary client is now a **native macOS app built with Tauri 2**. It runs the Rust core in-process, calls it over Tauri IPC instead of a localhost server, and renders the interface in the system WebView. The old browser/HTTP mode remains for development and tests.

The application now covers the full loop:

- **Navidrome library browsing** through the Subsonic API: artists, albums, tracks, playlists, search, metadata and cover art.
- **Playback and history**: streamed audio with byte-range seeking, persistent queue and position, shuffle/repeat, volume, queue panel, local play/skip/complete events and Navidrome scrobbling.
- **Downloads and publishing**: album search through the iTunes catalogue, then yt-dlp + FFmpeg on this Mac, MP3 320 kbps with tags and cover art, resumable job state, SFTP upload, checksum read-back verification, atomic move into `/Music`, and a Navidrome scan trigger.
- **Recommendations**: a Discover view built from Navidrome play counts and local listening history — Daily Mix, favourite genres, rediscovery and new arrivals in those genres.
- **SFTP connection management**: dedicated Ed25519 publisher key in Keychain, pinned SSH host key, connection and staging verification.

Nothing is imported into a second library. Navidrome remains the source of truth.

## Preview

The screenshots below are from the development build running against the offline mock Navidrome server, populated with a small sample catalogue of real albums and artwork from the public iTunes catalogue.

![Shhhhify home screen](docs/screenshots/home.webp)

| Discover | Albums |
| --- | --- |
| ![Discover recommendations](docs/screenshots/discover.webp) | ![Album grid](docs/screenshots/albums.webp) |

| Album | Downloads |
| --- | --- |
| ![Album detail](docs/screenshots/album.webp) | ![Downloads and queue](docs/screenshots/downloads.webp) |

## What works in this build

- Native macOS `.app` built with Tauri 2 (about 18.6 MB), no localhost server in desktop mode.
- Native menu with `Cmd+,` for Settings; closing the window hides the app so playback and downloads continue; clicking the Dock icon brings the window back.
- Settings for Navidrome and SFTP, with all secrets in macOS Keychain (Navidrome password and SFTP private key).
- Home, Discover, Search, Artists, Albums, Playlists and Downloads pages.
- Persistent bottom player with artwork, play/pause, previous/next, seek, volume, shuffle, repeat and a queue panel.
- Album, playlist, search and Discover track lists are playable; current track and playing state are highlighted.
- Playback state survives restarts (queue, current track, position, volume, shuffle, repeat).
- Play/complete/skip events stored locally and scrobbled to Navidrome when appropriate.
- Album download search (iTunes Search API) with **Albums / Artists / Tracks** tabs, artist discographies and release badges (Album, Single, EP). A result never downloads immediately: it opens an album preview with cover, year, duration and the complete track list before the Download button.
- Completed downloads can be removed from the library with confirmation. The app deletes only the album folder derived from that job's artist and album, removes the artist folder only if empty, clears the published path and triggers a Navidrome rescan; the job becomes “Removed”.
- Duplicate checks against active jobs and the existing Navidrome library.
- Background download queue with two concurrent jobs, statuses Queued → Downloading → Processing → Transferring → Verifying → Waiting for Navidrome → Completed, progress, cancellation, failure details and retry.
- Smarter YouTube acquisition: five results per query are tried, unrestricted results are preferred, age-restricted/live/overlong videos are skipped, and alternate queries (`audio`, `topic`, plain title) are attempted before a track fails.
- Optional YouTube authentication in Downloads: cookies from Chrome/Safari/Firefox/Brave/Edge, or an imported Netscape `cookies.txt` stored in Keychain and passed to yt-dlp through a temporary 0600 file. Restricted results are allowed when authentication is configured. Errors explain when cookies are missing, expired or not age-verified.
- Local MP3 output with ID3 tags and embedded artwork; tools are located even when the app is launched from Finder (`/opt/homebrew/bin`, Homebrew paths, `SHHHHIFY_YTDLP`, `SHHHHIFY_FFMPEG`).
- SFTP staging, upload, SHA-256 read-back verification, conflict-safe publication and atomic album-directory rename.
- Discover recommendations from real listening signals, with a cold-start view when there is no history yet.

## Not implemented yet

- Mobile apps (iOS/Android) — desktop macOS is the current target.
- A native Rust audio output engine, hardware media keys and "Now Playing" integration in Control Center. Playback currently uses the system WebKit media element inside the Tauri window.
- External similarity sources such as Last.fm/ListenBrainz APIs; recommendations currently use library metadata, Navidrome play counts and local history only.
- Playlist/favourite editing, gapless playback, equaliser and offline caching.
- DASH integration. The download flow is independent and does not call DASH or touch its database.
- Developer ID code signing/notarisation. Rebuilt app bundles are ad-hoc signed, so macOS may ask for Keychain access again after a rebuild; choose **Always Allow** after each new local build. A stable Apple signing identity removes that prompt.
- A local account/login system. The backend is a single-user local service and must not be exposed on a LAN or the public internet as-is.

## Architecture

```text
Shhhhify.app — Tauri 2 + WKWebView
  │  Tauri IPC (no localhost server in the app)
  ▼
Rust core (shared library + Axum adapter for development)
  ├─ settings service ─ SQLite (non-secret values only)
  ├─ secrets service ─── macOS Keychain (Navidrome password, SFTP private key)
  ├─ Navidrome client ── Tailscale / HTTP ──► Navidrome Subsonic API
  │                                           library · art · playlists · stream · scrobble
  ├─ cover + stream protocols ─ `cover://` and `stream://` (byte-range proxy)
  ├─ playback service ── SQLite queue, position, events
  ├─ downloads service ─ yt-dlp + FFmpeg locally ──► SFTP staging ──► `/Music/<Artist>/<Album>`
  ├─ recommendations ─── Navidrome play counts + local events (no external model)
  └─ SFTP client ─────── Tailscale / SSH key ──► restricted SFTP account
```

- **Navidrome is the source of truth.** The app keeps no artists/albums/tracks database. It uses short request-scoped caches and an image cache keyed by cover ID and size; these can be deleted at any time. Album tracks inherit the album cover, and artist portraits are resolved from public artist directories (Deezer and Wikipedia, when online portraits are enabled in Settings), then Navidrome artwork or a representative album cover, and finally a generated initials avatar, then cached locally.
- **SQLite** stores non-secret data only: Navidrome base URL/username, SFTP host/port/username/paths, the SFTP public key and fingerprint, pinned SSH host-key fingerprints, playback queue/position, and playback events. Passwords and private keys are never written to it.
- **Downloads** run locally on this Mac using `yt-dlp` and `ffmpeg` (the same method as the user's DASH). Completed MP3 files are uploaded through SFTP into staging, verified by reading the remote files back and comparing SHA-256, and only a complete album directory is renamed into the library. A failed transfer never leaves a partial album in Navidrome's view.
- **Keychain** items: service `com.shhhhify.desktop`, accounts `navidrome-password` and `sftp-private-key`. Values are readable only by the backend and never returned by an API response.
- **Subsonic authentication:** each request generates a random salt and sends `MD5(password + salt)`. The password itself is never sent to Navidrome or placed in a URL. Request URLs use a no-redirect HTTP client and request errors are logged without their URL.
- **No server file paths** cross the API. Subsonic's `path` field is discarded when tracks are normalised.
- The backend binds to `127.0.0.1` by default, enables no CORS, rejects embedded credentials in URLs, validates IDs and query lengths, and sets CSP, `nosniff`, referrer and frame-ancestors headers.

The core services live in `apps/server/src/service/`. The Axum routes and the Tauri commands are thin adapters over the same functions. In the desktop app, `cover://localhost/<id>?size=…` is served by a Tauri URI-scheme handler that reuses the same cover cache and Navidrome client; the frontend's `api.ts` switches between HTTP fetch and Tauri `invoke` automatically. The packaged app starts no HTTP listener.

## Requirements

- macOS (Keychain, WKWebView and media playback use native macOS frameworks).
- Xcode Command Line Tools (Tauri macOS build).
- Rust stable (tested with 1.100.1).
- Node.js 22+ and npm (tested with Node 26) for building the frontend.
- `ffmpeg` and `yt-dlp` available locally for downloads:

```bash
brew install ffmpeg yt-dlp
```

When launched from Finder, the app searches `PATH` plus `/opt/homebrew/bin`, `/usr/local/bin` and `/usr/bin`. Override explicitly with `SHHHHIFY_FFMPEG` or `SHHHHIFY_YTDLP` if needed.

## Build and run the macOS app

From the repository root:

```bash
npm --prefix apps/web install
npm --prefix apps/desktop install
npm --prefix apps/web run build
npm --prefix apps/desktop run tauri build -- --bundles app
open target/release/bundle/macos/Shhhhify.app
```

The built bundle is `target/release/bundle/macos/Shhhhify.app` (about 18.6 MB). `npm --prefix apps/desktop run tauri build` additionally creates a `.dmg`. For live development:

```bash
npm --prefix apps/desktop run tauri dev
```

The app reads and writes the same data directory and Keychain items as the previous web build, so the existing Navidrome and SFTP settings carry over.

The local build is ad-hoc signed, so after rebuilding, macOS may ask permission to read the existing Keychain item for `com.shhhhify.desktop`. Choose **Always Allow**. For distribution, sign the bundle with a stable Apple Developer ID.

## Web development mode

The browser build is still useful for UI iteration and HTTP contract tests:

```bash
npm --prefix apps/web run build
cargo run --release -p shhhhify-server
```

Open <http://127.0.0.1:8788> and choose **Connect Navidrome**.

Enter:

- **Server address:** your Navidrome base URL reachable through Tailscale, for example `http://your-server:4533` (include `http://` or `https://`, no credentials in the URL).
- **Username:** your Navidrome username.
- **Password:** your Navidrome password. It goes into macOS Keychain; the field is cleared after saving and the password is never shown again.

Test first, then save. Removing the saved connection deletes both the SQLite row and the Keychain item; it does not touch Navidrome.

### Development mode

Run the backend and Vite separately:

```bash
# terminal 1
cargo run -p shhhhify-server

# terminal 2
npm --prefix apps/web run dev
```

Open <http://127.0.0.1:5173>. Vite proxies `/api` to `127.0.0.1:8788`, so cookies and streaming requests stay same-origin. The Rust backend also serves the production build from `apps/web/dist`.

### Configuration

| Variable | Default | Purpose |
|---|---|---|
| `SHHHHIFY_BIND` | `127.0.0.1:8788` | Listen address. Keep loopback unless you add an authentication layer. |
| `SHHHHIFY_DATA_DIR` | `~/Library/Application Support/Shhhhify` | SQLite database and cover cache. |
| `SHHHHIFY_WEB_DIR` | `apps/web/dist` next to the server package | Built frontend to serve. |
| `SHHHHIFY_KEYCHAIN_SERVICE` | `com.shhhhify.desktop` | Keychain service name. Use a different value for isolated development instances. |
| `RUST_LOG` | `shhhhify_server=info,tower_http=info` | Logging filter. Request bodies and secrets are never logged. |

Local data consists of:

```text
~/Library/Application Support/Shhhhify/
  shhhhify.db      non-secret settings, SFTP public key and trusted host-key pins
  covers/          evictable JPEG/PNG/WebP response cache
```

Deleting the cover cache is always safe. Delete the saved connection from Settings to remove the Keychain secret and database row.

## Tests

```bash
cargo test
```

The backend test suite starts an in-process mock Navidrome HTTP server and verifies:

- saving/reading/clearing settings;
- validation of server URLs, usernames, missing passwords and invalid sort options;
- the password is present in the secret store and **absent from SQLite and every API response**;
- connection failures and rejected credentials produce clean, non-leaky errors;
- overview, artist, album, playlist, search and cover endpoints;
- server file paths never cross the API boundary;
- deep links get the SPA shell with HTTP 200 while unknown `/api` paths get JSON 404;
- an unreachable Navidrome produces a clean connection status and library error;
- SFTP publisher-key generation keeps the private key in the secret store, out of SQLite and out of every response;
- SFTP path validation rejects traversal and staging paths inside (or containing) the music directory;
- an unreachable SFTP endpoint produces a structured `sftp_unreachable` failure;
- YouTube access validates modes and browser names, accepts only Netscape cookie exports, keeps cookie contents in the secret store and out of SQLite/API responses, and clears them together with cookies mode.

End-to-end checks performed against the real server and real Navidrome:

- playback started from an album in the native app and in the browser/dev build, including Range streaming and live progress;
- a complete download-to-library cycle with a small Creative Commons album: catalogue search → yt-dlp → FFmpeg MP3/tags/cover → SFTP staging → checksum verification → atomic move → Navidrome scan → album visible in the library; the test album was then removed and Navidrome rescanned;
- staging was empty after publication and no partial album appeared in the library.

The frontend is type-checked and built by `npm --prefix apps/web run build`. The Tauri bundle is built by `npm --prefix apps/desktop run tauri build -- --bundles app`.

### Manual development with the mock server

A standalone mock exists for UI work without touching the real library:

```bash
node tools/mock/server.mjs
# Mock Navidrome listens on http://127.0.0.1:4545
# development login: demo / demo-music
```

Point the app at `http://127.0.0.1:4545`. The covers are original generated stand-ins in `tools/mock/covers/` and are not used by the application itself. To avoid touching the normal Keychain item while testing, run a separate backend instance:

```bash
SHHHHIFY_DATA_DIR=/tmp/shhhhify-dev \
SHHHHIFY_KEYCHAIN_SERVICE=com.shhhhify.desktop.dev \
cargo run -p shhhhify-server
```

The mock does not implement playback or downloads. It exists solely to exercise the connection and browsing surface.

## Project layout

```text
apps/desktop/
  src/main.rs               Tauri setup, IPC commands, cover:// + stream:// protocols, menu, hide-on-close
  tauri.conf.json           window, CSP, bundle, app identifier
  capabilities/default.json
  icons/                    generated app icon set
apps/server/
  migrations/               settings, SFTP, playback, downloads schema
  src/
    service/                settings, library, covers, sftp, playback, downloads, recommendations
    navidrome/              Subsonic client, streaming, scrobble, scan, typed models
    sftp/                   publisher key, connection test, upload/verify/publish
    routes/                 HTTP adapters for development and tests
    secrets.rs              Keychain and in-memory test secret stores
    db.rs, state.rs         SQLite access, shared state, download runtime
  tests/api.rs              end-to-end HTTP contract tests
apps/web/
  src/
    pages/                  Home, Discover, Search, library, playlists, Downloads, Settings/SFTP
    player.tsx, player-bar.tsx  persistent playback state and global player UI
    api.ts, tauri.ts        automatic HTTP / Tauri IPC transport
    errors.ts               shared ApiError
    components.tsx          artwork, cards, playable track list, states, skeletons
    router.tsx              small History API router and Link
    styles.css              self-hosted font, tokens, responsive layout
  public/fonts/             Geist variable (SIL OFL)
  public/                   favicon and web manifest
tools/mock/                 offline Navidrome stand-in and generated cover fixtures
```

## License

MIT — see [LICENSE](LICENSE).

## Future work

Mobile apps (iOS/Android), a native Rust audio output engine with hardware media keys and Control Center “Now Playing”, external similarity sources for recommendations, playlist/favourite editing, and a signed/notarised distribution build.
