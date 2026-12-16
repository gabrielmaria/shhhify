import { ArrowUpRight, KeyRound, Library, ShieldCheck } from 'lucide-preact';
import { apiGet } from '../api';
import {
  AlbumGrid,
  AlbumGridSkeleton,
  Artwork,
  ArtistChip,
  EmptyState,
  ErrorState,
  SectionHeading,
  Skeleton,
} from '../components';
import { useConnection } from '../connection';
import { formatRuntime, formatTrackCount, greeting, pluralize } from '../format';
import { usePageTitle, useResource } from '../hooks';
import { Link } from '../router';
import type { AlbumSummary, LibraryOverview } from '../types';

function uniqueAlbums(primary: AlbumSummary[], secondary: AlbumSummary[], excluded: Set<string>): AlbumSummary[] {
  const seen = new Set(excluded);
  const result: AlbumSummary[] = [];
  for (const album of [...primary, ...secondary]) {
    if (seen.has(album.id)) continue;
    seen.add(album.id);
    result.push(album);
  }
  return result;
}

export function HomePage() {
  usePageTitle('Home');
  const connection = useConnection();
  const overview = useResource(connection.status?.connected ? 'overview' : null, (signal) =>
    apiGet<LibraryOverview>('/api/library/overview', signal),
  );

  if (connection.loading && !connection.status) {
    return <HomeSkeleton />;
  }
  if (connection.serviceError) {
    return (
      <div class="page page--home">
        <ErrorState
          error={{ code: 'backend_unreachable', message: connection.serviceError }}
          title="The local service is not answering"
          onRetry={() => void connection.refresh()}
        />
      </div>
    );
  }
  if (!connection.status?.configured) {
    return <Onboarding />;
  }
  if (!connection.status.connected) {
    return (
      <div class="page page--home">
        <ErrorState
          error={
            connection.status.error ?? {
              code: 'navidrome_unreachable',
              message: 'Could not reach Navidrome. Check the server and Tailscale.',
            }
          }
          title="The library is out of reach"
          onRetry={() => void connection.refresh()}
        />
      </div>
    );
  }
  if (overview.status === 'error' && overview.error) {
    return (
      <div class="page page--home">
        <ErrorState
          error={overview.error}
          title="The library is out of reach"
          onRetry={overview.reload}
        />
      </div>
    );
  }
  if (overview.status !== 'success' || !overview.data) {
    return <HomeSkeleton />;
  }

  const data = overview.data;
  const featured = data.newest[0];
  const fresh = data.newest.slice(1, 7);
  const recent = uniqueAlbums(data.recent, data.frequent, new Set(featured ? [featured.id] : [])).slice(0, 4);
  const excluded = new Set<string>(featured ? [featured.id] : []);
  recent.forEach((album) => excluded.add(album.id));
  const mostPlayed = uniqueAlbums(data.frequent, data.newest, excluded).slice(0, 4);
  const isEmpty = !featured && data.artists.length === 0;

  return (
    <div class="page page--home">
      <header class="home-intro">
        <div>
          <h1>{greeting()}</h1>
          <p class="home-intro__note">Your Navidrome library, ready to play.</p>
        </div>
        <div class="home-intro__stamp" aria-label="Connection details">
          <span class="status-dot status-dot--ok" aria-hidden="true" />
          <span>
            <small>Live from</small>
            <strong>
              {connection.status.server?.serverVersion?.split(/\s+/)[0]
                ? `Navidrome ${connection.status.server.serverVersion.split(/\s+/)[0]}`
                : 'Navidrome'}
            </strong>
          </span>
        </div>
      </header>

      {isEmpty ? (
        <EmptyState title="Your Navidrome library is empty." icon="music">
          Add music to Navidrome and let it finish a scan. It will appear here without any import step.
        </EmptyState>
      ) : null}

      {featured ? (
        <Link
          class="feature-hero"
          href={`/albums/${encodeURIComponent(featured.id)}`}
          aria-label={`Open ${featured.name}${featured.artist ? ` by ${featured.artist}` : ''}`}
        >
          <div class="feature-hero__copy">
            <p class="eyebrow eyebrow--accent">Just added</p>
            <h2>{featured.name}</h2>
            <p class="feature-hero__artist">{featured.artist ?? 'Unknown artist'}</p>
            <div class="meta-chips">
              {featured.year ? <span>{featured.year}</span> : null}
              <span>{formatTrackCount(featured.songCount) || 'Album'}</span>
              {featured.genre ? <span>{featured.genre}</span> : null}
              {featured.duration ? <span>{formatRuntime(featured.duration)}</span> : null}
            </div>
            <span class="feature-hero__cta">
              Open album
              <span class="feature-hero__cta-icon" aria-hidden="true">
                <ArrowUpRight size={19} strokeWidth={2} />
              </span>
            </span>
          </div>
          <div class="feature-hero__art">
            <Artwork
              coverArt={featured.coverArt}
              name={featured.name}
              requestSize={1000}
              priority
              alt={`${featured.name} artwork`}
            />
          </div>
        </Link>
      ) : null}

      {fresh.length > 0 ? (
        <section class="home-section">
          <SectionHeading
            eyebrow="New on the shelf"
            title="Recently added"
            action={{ href: '/albums', label: 'All albums' }}
          />
          <AlbumGrid albums={fresh} priorityCount={2} />
        </section>
      ) : null}

      {recent.length > 0 ? (
        <section class="home-section">
          <SectionHeading eyebrow="Pick up the thread" title="Back in rotation" />
          <AlbumGrid albums={recent} />
        </section>
      ) : null}

      {mostPlayed.length > 0 ? (
        <section class="home-section">
          <SectionHeading eyebrow="The ones you return to" title="Most played" />
          <AlbumGrid albums={mostPlayed} />
        </section>
      ) : null}

      {data.artists.length > 0 ? (
        <section class="home-section">
          <SectionHeading
            eyebrow="On the shelves"
            title="Artists"
            action={{ href: '/artists', label: `All ${pluralize(data.artists.length, 'artist')}` }}
          />
          <div class="artist-strip">
            {data.artists.slice(0, 8).map((artist) => (
              <ArtistChip key={artist.id} artist={artist} />
            ))}
          </div>
        </section>
      ) : null}
    </div>
  );
}

function Onboarding() {
  return (
    <div class="page page--onboarding">
      <section class="onboarding">
        <div class="onboarding__copy">
          <p class="eyebrow eyebrow--accent">Get started</p>
          <h1>Connect your Navidrome library.</h1>
          <p class="onboarding__lead">
            Shhhhify plays the music you already keep in Navidrome. Connect the server once and
            your artists, albums and playlists appear as they are.
          </p>
          <Link class="btn btn--primary btn--large" href="/settings">
            Connect Navidrome
            <ArrowUpRight size={18} strokeWidth={2} aria-hidden="true" />
          </Link>
          <ul class="onboarding__facts">
            <li>
              <span class="fact-icon" aria-hidden="true">
                <KeyRound size={17} strokeWidth={1.8} />
              </span>
              <span>
                <strong>Kept in Keychain</strong>
                The password lives in macOS Keychain and never reaches this page.
              </span>
            </li>
            <li>
              <span class="fact-icon" aria-hidden="true">
                <Library size={17} strokeWidth={1.8} />
              </span>
              <span>
                <strong>No import step</strong>
                Artists, covers and tracks are read live through Navidrome.
              </span>
            </li>
            <li>
              <span class="fact-icon" aria-hidden="true">
                <ShieldCheck size={17} strokeWidth={1.8} />
              </span>
              <span>
                <strong>Private over Tailscale</strong>
                The server stays on your network. Nothing is published to the internet.
              </span>
            </li>
          </ul>
        </div>
      </section>
    </div>
  );
}

function HomeSkeleton() {
  return (
    <div class="page page--home" role="status" aria-live="polite">
      <div class="home-intro">
        <div>
          <Skeleton className="skeleton--eyebrow" />
          <Skeleton className="skeleton--title skeleton--title-wide" />
          <Skeleton className="skeleton--line" />
        </div>
      </div>
      <div class="feature-hero feature-hero--skeleton" aria-hidden="true">
        <div class="feature-hero__copy">
          <Skeleton className="skeleton--eyebrow" />
          <Skeleton className="skeleton--hero-title" />
          <Skeleton className="skeleton--line" />
          <Skeleton className="skeleton--line skeleton--line-short" />
        </div>
        <div class="feature-hero__art">
          <Skeleton className="skeleton--hero-art" />
        </div>
      </div>
      <AlbumGridSkeleton count={4} />
      <span class="sr-only">Loading your library</span>
    </div>
  );
}
