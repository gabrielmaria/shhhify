import { ArrowUpRight, Globe2, LockKeyhole } from 'lucide-preact';
import { apiGet } from '../api';
import {
  Artwork,
  BackLink,
  DetailLoading,
  EmptyState,
  ErrorState,
  PageIntro,
  PlayCollectionButton,
  Skeleton,
  TrackList,
} from '../components';
import { formatRuntime, formatTrackCount, pluralize } from '../format';
import { usePageTitle, useResource } from '../hooks';
import { Link } from '../router';
import type { PlaylistDetail, PlaylistSummary } from '../types';

export function PlaylistsPage() {
  usePageTitle('Playlists');
  const resource = useResource('playlists', (signal) => apiGet<PlaylistSummary[]>('/api/library/playlists', signal));

  return (
    <div class="page">
      <PageIntro
        eyebrow="Set in order"
        title="Playlists"
        note="The playlists you keep in Navidrome, ready to open. Nothing is copied or recreated here."
      >
        {resource.status === 'success' && resource.data ? (
          <span class="count-pill">{pluralize(resource.data.length, 'playlist')}</span>
        ) : null}
      </PageIntro>

      {resource.status === 'error' && resource.error ? (
        <ErrorState error={resource.error} onRetry={resource.reload} />
      ) : resource.status === 'loading' ? (
        <div class="playlist-list" aria-hidden="true">
          {Array.from({ length: 4 }).map((_, index) => (
            <div class="playlist-card playlist-card--skeleton" key={index}>
              <Skeleton className="skeleton--playlist-art" />
              <div>
                <Skeleton className="skeleton--line skeleton--line-title" />
                <Skeleton className="skeleton--line skeleton--line-short" />
              </div>
            </div>
          ))}
        </div>
      ) : resource.data && resource.data.length > 0 ? (
        <div class="playlist-list">
          {resource.data.map((playlist) => (
            <Link
              class="playlist-card"
              href={`/playlists/${encodeURIComponent(playlist.id)}`}
              key={playlist.id}
              aria-label={`Open playlist ${playlist.name}`}
            >
              <Artwork
                coverArt={playlist.coverArt}
                name={playlist.name}
                requestSize={320}
                className="playlist-card__art"
                alt=""
              />
              <div class="playlist-card__copy">
                <h2>{playlist.name}</h2>
                <p class="playlist-card__comment">
                  {playlist.comment || (playlist.owner ? `Kept by ${playlist.owner}` : 'Playlist')}
                </p>
                <div class="playlist-card__meta">
                  <span>{formatTrackCount(playlist.songCount) || 'Playlist'}</span>
                  {playlist.duration ? <span>{formatRuntime(playlist.duration)}</span> : null}
                  <span class={`visibility${playlist.public ? ' is-public' : ''}`}>
                    {playlist.public ? (
                      <Globe2 size={13} strokeWidth={1.8} aria-hidden="true" />
                    ) : (
                      <LockKeyhole size={13} strokeWidth={1.8} aria-hidden="true" />
                    )}
                    {playlist.public ? 'Public' : 'Private'}
                  </span>
                </div>
              </div>
              <span class="playlist-card__arrow" aria-hidden="true">
                <ArrowUpRight size={18} strokeWidth={1.9} />
              </span>
            </Link>
          ))}
        </div>
      ) : resource.status === 'success' ? (
        <EmptyState title="No playlists in Navidrome yet." icon="music">
          Playlists you create in Navidrome will appear here as soon as they exist there.
        </EmptyState>
      ) : null}
    </div>
  );
}

export function PlaylistPage({ id }: { id: string }) {
  const resource = useResource(`playlist:${id}`, (signal) =>
    apiGet<PlaylistDetail>(`/api/library/playlists/${encodeURIComponent(id)}`, signal),
  );
  usePageTitle(resource.data?.name ?? 'Playlist');

  return (
    <div class="page">
      <BackLink href="/playlists">All playlists</BackLink>
      {resource.status === 'error' && resource.error ? (
        <ErrorState error={resource.error} onRetry={resource.reload} />
      ) : resource.status !== 'success' || !resource.data ? (
        <DetailLoading label="Loading playlist" />
      ) : (
        <>
          <header class="album-header playlist-header">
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
              <p class="eyebrow">Playlist</p>
              <h1>{resource.data.name}</h1>
              {resource.data.comment ? <p class="playlist-header__comment">{resource.data.comment}</p> : null}
              <div class="meta-chips">
                <span>{formatTrackCount(resource.data.tracks.length)}</span>
                {resource.data.duration ? <span>{formatRuntime(resource.data.duration)}</span> : null}
                {resource.data.owner ? <span>By {resource.data.owner}</span> : null}
                <span>{resource.data.public ? 'Public' : 'Private'}</span>
              </div>
              <div class="collection-actions">
                <PlayCollectionButton tracks={resource.data.tracks} label="Play playlist" />
              </div>
              {resource.data.changed ? (
                <p class="album-header__stat">Last changed {friendlyChanged(resource.data.changed)}</p>
              ) : null}
            </div>
          </header>

          <section class="detail-section">
            <TrackList
              tracks={resource.data.tracks}
              numbering="sequence"
              showAlbum
              showArtwork
            />
          </section>
        </>
      )}
    </div>
  );
}

function friendlyChanged(value: string): string {
  const date = new Date(value);
  if (Number.isNaN(date.getTime())) return value;
  return new Intl.DateTimeFormat(undefined, { day: 'numeric', month: 'short', year: 'numeric' }).format(date);
}
