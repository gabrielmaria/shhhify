import { useEffect } from 'preact/hooks';
import { isTauriRuntime } from './tauri';
import { ConnectionProvider } from './connection';
import { PlayerProvider } from './player';
import { safeDecode } from './format';
import { usePageTitle } from './hooks';
import { Link, navigate, useLocation } from './router';
import { AppShell } from './shell';
import { DiscoverPage } from './pages/DiscoverPage';
import { DownloadsPage } from './pages/DownloadsPage';
import { HomePage } from './pages/HomePage';
import { AlbumPage, AlbumsPage, ArtistsPage } from './pages/LibraryPages';
import { ArtistPage } from './pages/ArtistPage';
import { PlaylistPage, PlaylistsPage } from './pages/PlaylistPages';
import { SearchPage } from './pages/SearchPage';
import { SettingsPage } from './pages/SettingsPage';
import { ArrowUpRight } from 'lucide-preact';

function resolvePage(path: string, search: string) {
  if (path === '/') return <HomePage />;
  if (path === '/discover') return <DiscoverPage />;
  if (path === '/search') return <SearchPage />;
  if (path === '/artists') return <ArtistsPage />;
  if (path === '/albums') {
    return <AlbumsPage initialSort={new URLSearchParams(search).get('sort')} />;
  }
  if (path === '/playlists') return <PlaylistsPage />;
  if (path === '/downloads') return <DownloadsPage />;
  if (path === '/settings') return <SettingsPage />;

  const artist = path.match(/^\/artists\/([^/]+)$/);
  if (artist) return <ArtistPage id={safeDecode(artist[1])} />;

  const album = path.match(/^\/albums\/([^/]+)$/);
  if (album) return <AlbumPage id={safeDecode(album[1])} />;

  const playlist = path.match(/^\/playlists\/([^/]+)$/);
  if (playlist) return <PlaylistPage id={safeDecode(playlist[1])} />;

  return <NotFoundPage />;
}

function NotFoundPage() {
  usePageTitle('Not found');
  return (
    <div class="page">
      <div class="not-found">
        <p class="eyebrow">404</p>
        <h1>This shelf is empty.</h1>
        <p>The page you were looking for does not exist. Your music is still where you left it.</p>
        <Link class="btn btn--primary" href="/">
          Back home
          <ArrowUpRight size={17} strokeWidth={2} aria-hidden="true" />
        </Link>
      </div>
    </div>
  );
}

export function App() {
  const location = useLocation();
  const normalized = location.path === '/' ? '/' : location.path.replace(/\/+$/, '') || '/';

  useEffect(() => {
    if (!isTauriRuntime()) return;
    let unlisten: (() => void) | undefined;
    let disposed = false;
    import('@tauri-apps/api/event').then(({ listen }) =>
      listen<string>('navigate', (event) => {
        if (typeof event.payload === 'string') navigate(`/${event.payload.replace(/^\/+/, '')}`);
      }).then((stop) => {
        if (disposed) stop();
        else unlisten = stop;
      }),
    );
    return () => {
      disposed = true;
      unlisten?.();
    };
  }, []);

  return (
    <ConnectionProvider>
      <PlayerProvider>
        <AppShell path={normalized}>{resolvePage(normalized, location.search)}</AppShell>
      </PlayerProvider>
    </ConnectionProvider>
  );
}
