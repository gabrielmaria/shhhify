import { useEffect, useState } from 'preact/hooks';
import {
  ArrowDownUp,
  ArrowUpRight,
  CheckCircle2,
  CircleAlert,
  Download,
  Loader2,
  ShieldCheck,
} from 'lucide-preact';
import { apiGet, apiSend, errorMessage } from '../api';
import {
  AlbumGrid,
  AlbumGridSkeleton,
  ArtistGrid,
  Artwork,
  BackLink,
  DetailLoading,
  ErrorState,
  PageIntro,
  PlayCollectionButton,
  TrackList,
} from '../components';
import { formatRuntime, formatTrackCount, pluralize } from '../format';
import { usePageTitle, useResource } from '../hooks';
import { Link, navigate } from '../router';
import type { AlbumDetail, AlbumSummary, ArtistSummary, DownloadJob } from '../types';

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
  const [fixing, setFixing] = useState(false);
  const [queuedJobId, setQueuedJobId] = useState<string | null>(null);
  const [fixError, setFixError] = useState<string | null>(null);

  useEffect(() => {
    setFixing(false);
    setQueuedJobId(null);
    setFixError(null);
  }, [id]);

  async function replaceAlbum() {
    const catalog = resource.data?.completeness?.catalogAlbum;
    if (!catalog || fixing) return;
    setFixing(true);
    setFixError(null);
    try {
      const job = await apiSend<DownloadJob>('POST', '/api/downloads/album', catalog);
      setQueuedJobId(job.id);
    } catch (error) {
      setFixError(errorMessage(error));
    } finally {
      setFixing(false);
    }
  }

  const completeness = resource.data?.completeness;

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
              {completeness ? (
                <div class={`album-completeness album-completeness--${completeness.status}`}>
                  <p class="album-completeness__line">
                    {completeness.status === 'complete' ? (
                      <CheckCircle2 size={16} aria-hidden="true" />
                    ) : completeness.status === 'incomplete' ? (
                      <CircleAlert size={16} aria-hidden="true" />
                    ) : (
                      <ShieldCheck size={16} aria-hidden="true" />
                    )}
                    <span>
                      <strong>
                        {completeness.status === 'complete'
                          ? 'Complete album'
                          : completeness.status === 'incomplete'
                            ? 'Incomplete album'
                            : 'Not verified'}
                      </strong>
                      {completeness.status === 'complete'
                        ? ` · all ${completeness.expectedTrackCount} catalogue tracks present`
                        : ` · ${completeness.reason}`}
                    </span>
                  </p>
                  {completeness.status === 'incomplete' && completeness.catalogAlbum ? (
                    <div class="album-completeness__action">
                      <button
                        type="button"
                        class="btn btn--primary btn--small"
                        disabled={fixing || Boolean(queuedJobId)}
                        onClick={() => void replaceAlbum()}
                      >
                        {fixing || queuedJobId ? (
                          <Loader2 class="spin" size={15} aria-hidden="true" />
                        ) : (
                          <Download size={15} strokeWidth={1.9} aria-hidden="true" />
                        )}
                        {queuedJobId
                          ? 'Replacement queued'
                          : fixing
                            ? 'Adding…'
                            : 'Replace with complete album'}
                      </button>
                      {queuedJobId ? <Link href="/downloads">Follow the download</Link> : null}
                    </div>
                  ) : null}
                  {fixError ? (
                    <p class="album-completeness__error" role="alert">
                      {fixError}
                    </p>
                  ) : null}
                </div>
              ) : null}
              {resource.data.playCount ? (
                <p class="album-header__stat">{pluralize(resource.data.playCount, 'play')} recorded in Navidrome</p>
              ) : null}
            </div>
          </header>

          {completeness?.status === 'incomplete' && completeness.missingTracks.length > 0 ? (
            <section class="detail-section album-missing" aria-label="Tracks missing from this album">
              <h2>Missing from this album</h2>
              <p>
                These catalogue tracks are not in Navidrome. Completing the album downloads and verifies the whole
                release, then replaces this copy atomically.
              </p>
              <ol>
                {completeness.missingTracks.map((track) => (
                  <li key={`${track.discNumber}-${track.trackNumber}-${track.title}`}>
                    <span>
                      {track.discNumber > 1 ? `Disc ${track.discNumber} · ` : ''}
                      {String(track.trackNumber).padStart(2, '0')}
                    </span>
                    {track.title}
                  </li>
                ))}
              </ol>
            </section>
          ) : null}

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
