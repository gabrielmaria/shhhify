import { useEffect, useState } from 'preact/hooks';
import { ArrowDownUp, ArrowUpRight } from 'lucide-preact';
import { apiGet } from '../api';
import {
  AlbumGrid,
  AlbumGridSkeleton,
  ArtistGrid,
  ArtistPortrait,
  Artwork,
  BackLink,
  DetailLoading,
  ErrorState,
  PageIntro,
  PlayCollectionButton,
  SectionHeading,
  TrackList,
} from '../components';
import { formatRuntime, formatTrackCount, pluralize } from '../format';
import { usePageTitle, useResource } from '../hooks';
import { Link, navigate } from '../router';
import type { AlbumDetail, AlbumSummary, ArtistDetail, ArtistSummary } from '../types';

export function ArtistsPage() {
  usePageTitle('Artists');
  const resource = useResource('artists', (signal) => apiGet<ArtistSummary[]>('/api/library/artists', signal));

  return (
    <div class="page">
      <PageIntro
        eyebrow=""
        title="Artists"
        note="Every artist in your Navidrome library."
      >
        {resource.status === 'success' && resource.data ? (
          <span class="count-pill">{pluralize(resource.data.length, 'artist')}</span>
        ) : null}
      </PageIntro>

      {resource.status === 'error' && resource.error ? (
        <ErrorState error={resource.error} onRetry={resource.reload} />
      ) : resource.status === 'loading' ? (
        <div class="artist-grid artist-grid--loading" aria-hidden="true">
          {Array.from({ length: 8 }).map((_, index) => (
            <div class="artist-card artist-card--skeleton" key={index}>
              <span class="skeleton skeleton--portrait" />
              <span class="skeleton skeleton--line skeleton--line-short" />
            </div>
          ))}
        </div>
      ) : resource.data && resource.data.length === 0 ? (
        <div class="empty-state">
          <h2>No artists yet.</h2>
          <p>Once Navidrome has scanned music, the artists will appear here.</p>
        </div>
      ) : resource.data ? (
        <ArtistGrid artists={resource.data} />
      ) : null}
    </div>
  );
}

export function ArtistPage({ id }: { id: string }) {
  const resource = useResource(`artist:${id}`, (signal) =>
    apiGet<ArtistDetail>(`/api/library/artists/${encodeURIComponent(id)}`, signal),
  );
  usePageTitle(resource.data?.name ?? 'Artist');

  return (
    <div class="page">
      <BackLink href="/artists">All artists</BackLink>
      {resource.status === 'error' && resource.error ? (
        <ErrorState error={resource.error} onRetry={resource.reload} />
      ) : resource.status !== 'success' || !resource.data ? (
        <DetailLoading label="Loading artist" />
      ) : (
        <>
          <header class="artist-header">
            <ArtistPortrait
              artist={resource.data}
              requestSize={720}
              className="artist-header__portrait"
              priority
              alt={`${resource.data.name} portrait`}
            />
            <div class="artist-header__copy">
              <p class="eyebrow">Artist</p>
              <h1>{resource.data.name}</h1>
              <p class="detail-meta">
                {pluralize(resource.data.albums.length, 'album')} in your library
              </p>
            </div>
          </header>

          <section class="detail-section">
            <SectionHeading eyebrow="Discography" title="Albums" />
            {resource.data.albums.length > 0 ? (
              <AlbumGrid albums={resource.data.albums} priorityCount={4} />
            ) : (
              <p class="muted-copy">Navidrome has no albums listed for this artist.</p>
            )}
          </section>
        </>
      )}
    </div>
  );
}

type AlbumSort = 'name' | 'newest' | 'recent' | 'frequent';

const SORTS: { value: AlbumSort; label: string }[] = [
  { value: 'name', label: 'Name' },
  { value: 'newest', label: 'Newest' },
  { value: 'recent', label: 'Recently played' },
  { value: 'frequent', label: 'Most played' },
];

function validSort(value: string | null): AlbumSort {
  return value === 'newest' || value === 'recent' || value === 'frequent' ? value : 'name';
}

export function AlbumsPage({ initialSort }: { initialSort: string | null }) {
  usePageTitle('Albums');
  const [sort, setSort] = useState<AlbumSort>(() => validSort(initialSort));
  const resource = useResource(`albums:${sort}`, (signal) =>
    apiGet<AlbumSummary[]>(`/api/library/albums?sort=${encodeURIComponent(sort)}`, signal),
  );

  useEffect(() => {
    setSort(validSort(initialSort));
  }, [initialSort]);

  useEffect(() => {
    const next = sort === 'name' ? '/albums' : `/albums?sort=${encodeURIComponent(sort)}`;
    if (`${window.location.pathname}${window.location.search}` !== next) {
      navigate(next, { replace: true });
    }
  }, [sort]);

  return (
    <div class="page">
      <PageIntro
        eyebrow=""
        title="Albums"
        note="Records from your Navidrome library."
      >
        {resource.status === 'success' && resource.data ? (
          <span class="count-pill">{pluralize(resource.data.length, 'album')}</span>
        ) : null}
      </PageIntro>

      <div class="toolbar">
        <span class="toolbar__label">
          <ArrowDownUp size={15} strokeWidth={1.8} aria-hidden="true" />
          Order by
        </span>
        <div class="segmented" role="group" aria-label="Order albums">
          {SORTS.map((option) => (
            <button
              key={option.value}
              type="button"
              class={`segmented__button${sort === option.value ? ' is-active' : ''}`}
              aria-pressed={sort === option.value}
              onClick={() => setSort(option.value)}
            >
              {option.label}
            </button>
          ))}
        </div>
      </div>

      {resource.status === 'error' && resource.error ? (
        <ErrorState error={resource.error} onRetry={resource.reload} />
      ) : resource.status === 'loading' ? (
        <AlbumGridSkeleton count={10} />
      ) : resource.data && resource.data.length > 0 ? (
        <AlbumGrid albums={resource.data} priorityCount={5} />
      ) : resource.status === 'success' ? (
        <div class="empty-state">
          <h2>No albums yet.</h2>
          <p>Once Navidrome has scanned music, the albums will appear here.</p>
        </div>
      ) : null}
    </div>
  );
}

export function AlbumPage({ id }: { id: string }) {
  const resource = useResource(`album:${id}`, (signal) =>
    apiGet<AlbumDetail>(`/api/library/albums/${encodeURIComponent(id)}`, signal),
  );
  usePageTitle(resource.data?.name ?? 'Album');

  return (
    <div class="page">
      <BackLink href="/albums">All albums</BackLink>
      {resource.status === 'error' && resource.error ? (
        <ErrorState error={resource.error} onRetry={resource.reload} />
      ) : resource.status !== 'success' || !resource.data ? (
        <DetailLoading label="Loading album" />
      ) : (
        <>
          <header class="album-header">
            <div class="album-header__art">
              <Artwork
                coverArt={resource.data.coverArt}
                name={resource.data.name}
                requestSize={800}
                priority
                alt={`${resource.data.name} artwork`}
              />
            </div>
            <div class="album-header__copy">
              <p class="eyebrow">Album</p>
              <h1>{resource.data.name}</h1>
              <p class="album-header__artist">
                {resource.data.artistId ? (
                  <Link href={`/artists/${encodeURIComponent(resource.data.artistId)}`}>
                    {resource.data.artist ?? 'Unknown artist'}
                    <ArrowUpRight size={15} strokeWidth={1.9} aria-hidden="true" />
                  </Link>
                ) : (
                  (resource.data.artist ?? 'Unknown artist')
                )}
              </p>
              <div class="meta-chips">
                {resource.data.year ? <span>{resource.data.year}</span> : null}
                <span>{formatTrackCount(resource.data.tracks.length)}</span>
                {resource.data.duration ? <span>{formatRuntime(resource.data.duration)}</span> : null}
                {resource.data.genre ? <span>{resource.data.genre}</span> : null}
              </div>
              <div class="collection-actions">
                <PlayCollectionButton tracks={resource.data.tracks} label="Play album" />
              </div>
              {resource.data.playCount ? (
                <p class="album-header__stat">{pluralize(resource.data.playCount, 'play')} recorded in Navidrome</p>
              ) : null}
            </div>
          </header>

          <section class="detail-section">
            <TrackList
              tracks={resource.data.tracks}
              showArtwork
              artworkOverride={resource.data.coverArt}
            />
          </section>
        </>
      )}
    </div>
  );
}
