<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="apps/web/public/logo-white.png">
    <source media="(prefers-color-scheme: light)" srcset="docs/logo-black.png">
    <img src="docs/logo-black.png" alt="Shhhhify" width="360">
  </picture>
</p>

# Shhhhify

A quiet, local-first music player for macOS that turns your Navidrome library into a native desktop app.

## Preview

![Shhhhify home screen](docs/screenshots/home.webp)

| Discover | Albums |
| --- | --- |
| ![Discover recommendations](docs/screenshots/discover.webp) | ![Album grid](docs/screenshots/albums.webp) |

| Album | Downloads |
| --- | --- |
| ![Album detail](docs/screenshots/album.webp) | ![Downloads and queue](docs/screenshots/downloads.webp) |

## Features

- Browse and search your Navidrome library: artists, albums, playlists and tracks.
- Play music with a persistent queue, seek, volume, shuffle, repeat and scrobbling.
- Discover recommendations built from your listening history and play counts.
- Artist pages with photos, top tracks, discography and similar artists.
- Download albums through iTunes search, yt-dlp and FFmpeg, then publish them to your library over SFTP.

## Build

Requires macOS, Rust, Node.js and a Navidrome server.

```bash
npm --prefix apps/web install
npm --prefix apps/desktop install
npm --prefix apps/web run build
npm --prefix apps/desktop run tauri build -- --bundles app
open target/release/bundle/macos/Shhhhify.app
```

The app is built with Tauri 2, Rust and Preact. Passwords and keys are stored in the macOS Keychain; SQLite holds only non-secret settings and playback state.

## License

MIT — see [LICENSE](LICENSE).
