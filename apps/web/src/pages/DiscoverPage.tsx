import { useEffect, useState } from 'preact/hooks';
import {
  CheckCircle2,
  CircleAlert,
  Download,
  Loader2,
  RefreshCw,
  ShieldCheck,
} from 'lucide-preact';
import { apiGet, apiSend, coverUrl, errorMessage } from '../api';
import {
  AlbumGrid,
  AlbumGridSkeleton,
  ArtistGrid,
  EmptyState,
  ErrorState,
  PageIntro,
  SectionHeading,
  TrackList,
} from '../components';
import { formatTrackCount } from '../format';
import { usePageTitle, useResource } from '../hooks';
import { Link } from '../router';
import type {
  AlbumCompleteness,
  DiscoverResult,
  DiscoverSection,
  DiscoverSuggestion,
  DownloadAlbumResult,
  DownloadJob,
  LibraryIntegrity,
} from '../types';

function SuggestionArt({ suggestion }: { suggestion: DiscoverSuggestion }) {
  const [failed, setFailed] = useState(false);
  useEffect(() => setFailed(false), [suggestion.artworkUrl]);
  if (!suggestion.artworkUrl || failed) {
    return (
      <div class="suggestion-card__art suggestion-card__art--fallback" aria-hidden="true">
        <span>{suggestion.name.slice(0, 1).toUpperCase()}</span>
      </div>
    );
  }
  return (
    <div class="suggestion-card__art">
      <img
        src={suggestion.artworkUrl}
        alt=""
        loading="lazy"
        decoding="async"
        referrerpolicy="no-referrer"
        onError={() => setFailed(true)}
      />
    </div>
  );
}

function statusBadge(suggestion: DiscoverSuggestion, queued: boolean): string {
  if (queued) return 'Queued';
  if (suggestion.status === 'incomplete') {
    return `${suggestion.missingTrackCount ?? 0} track${suggestion.missingTrackCount === 1 ? '' : 's'} missing`;
  }
  if (suggestion.status === 'downloading') return 'Downloading';
  return 'Not in your library';
}

interface SuggestionProps {
  suggestion: DiscoverSuggestion;
  queued: Record<string, string>;
  busyCollection: string | null;
  error?: string;
  onDownload: (album: DownloadAlbumResult) => void;
}

function SuggestionCard({ suggestion, queued, busyCollection, error, onDownload }: SuggestionProps) {
  const isQueued = Boolean(queued[suggestion.collectionId]);
  const isDownloading = suggestion.status === 'downloading' || isQueued;
  const isBusy = busyCollection === suggestion.collectionId;
  const actionLabel =
    suggestion.status === 'incomplete' ? 'Replace with complete album' : 'Download album';

  return (
    <article class="suggestion-card">
      <SuggestionArt suggestion={suggestion} />
      <div class="suggestion-card__body">
        <div class="suggestion-card__topline">
          <span
            class={`suggestion-badge suggestion-badge--${isDownloading ? 'downloading' : suggestion.status}`}
          >
            {statusBadge(suggestion, isQueued)}
          </span>
          {suggestion.year ? <span class="suggestion-card__year">{suggestion.year}</span> : null}
        </div>
        <h3 class="suggestion-card__title">{suggestion.name}</h3>
        <p class="suggestion-card__artist">{suggestion.artist}</p>
        <p class="suggestion-card__reason">{suggestion.reason}</p>
        <div class="suggestion-card__meta">
          {suggestion.trackCount ? <span>{formatTrackCount(suggestion.trackCount)}</span> : null}
          {suggestion.genre ? <span>{suggestion.genre}</span> : null}
          <span>Whole album only</span>
        </div>
        <div class="suggestion-card__actions">
          {isDownloading ? (
            <Link class="btn btn--ghost btn--small" href="/downloads">
              <Loader2 class="spin" size={15} aria-hidden="true" />
              {isQueued ? 'Queued' : 'Downloading'}
            </Link>
          ) : (
            <button
              type="button"
              class="btn btn--primary btn--small"
              disabled={isBusy}
              onClick={() => onDownload(suggestion)}
            >
              {isBusy ? (
                <Loader2 class="spin" size={15} aria-hidden="true" />
              ) : (
                <Download size={15} strokeWidth={1.9} aria-hidden="true" />
              )}
              {isBusy ? 'Adding…' : actionLabel}
            </button>
          )}
          {suggestion.libraryAlbumId && !isDownloading ? (
            <Link
              class="suggestion-card__library-link"
              href={`/albums/${encodeURIComponent(suggestion.libraryAlbumId)}`}
            >
              Open current album
            </Link>
          ) : null}
        </div>
        {error ? (
          <p class="suggestion-card__error" role="alert">
            {error}
          </p>
        ) : null}
      </div>
    </article>
  );
}

interface IntegrityProps {
  integrity: LibraryIntegrity | null;
  loading: boolean;
  refreshing: boolean;
  error: string | null;
  queued: Record<string, string>;
  busyCollection: string | null;
  actionErrors: Record<string, string>;
  onRefresh: () => void;
  onFix: (album: AlbumCompleteness) => void;
}

function IntegrityPanel({
  integrity,
  loading,
  refreshing,
  error,
  queued,
  busyCollection,
  actionErrors,
  onRefresh,
  onFix,
}: IntegrityProps) {
  const incomplete = integrity?.albums.filter((album) => album.completeness.status === 'incomplete') ?? [];
  const unverified = integrity?.albums.filter((album) => album.completeness.status === 'unverified') ?? [];

  return (
    <section class="integrity-panel" aria-label="Album completeness in your library">
      <div class="integrity-panel__head">
        <div>
          <p class="eyebrow">Library check</p>
          <h2>Every album, checked whole</h2>
          <p class="integrity-panel__note">
            Albums are compared with their exact catalogue edition. A missing track is never downloaded alone:
            the complete album replaces the incomplete copy.
          </p>
        </div>
        <button
          type="button"
          class="btn btn--ghost btn--small"
          disabled={refreshing || loading}
          onClick={onRefresh}
        >
          {refreshing ? (
            <Loader2 class="spin" size={15} aria-hidden="true" />
          ) : (
            <RefreshCw size={15} strokeWidth={1.8} aria-hidden="true" />
          )}
          {refreshing ? 'Checking…' : 'Check again'}
        </button>
      </div>

      {error ? (
        <p class="integrity-panel__error" role="alert">
          <CircleAlert size={16} aria-hidden="true" /> {error}
        </p>
      ) : loading && !integrity ? (
        <div class="integrity-panel__loading" role="status">
          <Loader2 class="spin" size={17} aria-hidden="true" /> Checking albums against the catalogue…
        </div>
      ) : integrity ? (
        <>
          <div class="integrity-stats">
            <span class="integrity-stat integrity-stat--ok">
              <CheckCircle2 size={15} aria-hidden="true" /> {integrity.complete} complete
            </span>
            <span class="integrity-stat integrity-stat--bad">
              <CircleAlert size={15} aria-hidden="true" /> {integrity.incomplete} incomplete
            </span>
            <span class="integrity-stat">
              <ShieldCheck size={15} aria-hidden="true" /> {integrity.unverified} not verified
            </span>
            <span class="integrity-stat integrity-stat--quiet">{integrity.total} albums in total</span>
          </div>

          {incomplete.length > 0 ? (
            <div class="integrity-list">
              {incomplete.map((entry) => {
                const completeness = entry.completeness;
                const catalog = completeness.catalogAlbum;
                const isBusy = Boolean(catalog && busyCollection === catalog.collectionId);
                const isQueued = Boolean(catalog && queued[catalog.collectionId]);
                return (
                  <article class="integrity-row" key={entry.id}>
                    <img
                      class="integrity-row__art"
                      src={coverUrl(entry.coverArt, 160) ?? ''}
                      alt=""
                      loading="lazy"
                    />
                    <div class="integrity-row__copy">
                      <strong>
                        <Link href={`/albums/${encodeURIComponent(entry.id)}`}>{entry.name}</Link>
                      </strong>
                      <span>{entry.artist ?? 'Unknown artist'}</span>
                      <small>
                        {completeness.missingTracks
                          .slice(0, 3)
                          .map((track) => track.title)
                          .join(', ')}
                        {completeness.missingTracks.length > 3 ? '…' : ''}
                      </small>
                    </div>
                    {catalog ? (
                      <button
                        type="button"
                        class="btn btn--primary btn--small"
                        disabled={isBusy || isQueued}
                        onClick={() => onFix(completeness)}
                      >
                        {isBusy || isQueued ? (
                          <Loader2 class="spin" size={14} aria-hidden="true" />
                        ) : (
                          <Download size={14} strokeWidth={1.9} aria-hidden="true" />
                        )}
                        {isQueued ? 'Queued' : isBusy ? 'Adding…' : 'Replace with complete album'}
                      </button>
                    ) : null}
                    {catalog && actionErrors[catalog.collectionId] ? (
                      <p class="integrity-row__error" role="alert">
                        {actionErrors[catalog.collectionId]}
                      </p>
                    ) : null}
                  </article>
                );
              })}
            </div>
          ) : (
            <p class="integrity-panel__allgood">
              <CheckCircle2 size={16} aria-hidden="true" /> No incomplete albums were found.
            </p>
          )}

          {unverified.length > 0 ? (
            <details class="integrity-unverified">
              <summary>{unverified.length} album{unverified.length === 1 ? '' : 's'} could not be verified automatically</summary>
              <ul>
                {unverified.map((entry) => (
                  <li key={entry.id}>
                    <Link href={`/albums/${encodeURIComponent(entry.id)}`}>
                      {entry.name} — {entry.artist ?? 'Unknown artist'}
                    </Link>
                    <span>{entry.completeness.reason}</span>
                  </li>
                ))}
              </ul>
            </details>
          ) : null}
        </>
      ) : null}
    </section>
  );
}

export function DiscoverPage() {
  usePageTitle('Discover');
  const resource = useResource('discover', (signal) => apiGet<DiscoverResult>('/api/discover', signal));

  const [queued, setQueued] = useState<Record<string, string>>({});
  const [busyCollection, setBusyCollection] = useState<string | null>(null);
  const [actionErrors, setActionErrors] = useState<Record<string, string>>({});

  const [integrity, setIntegrity] = useState<LibraryIntegrity | null>(null);
  const [integrityLoading, setIntegrityLoading] = useState(true);
  const [integrityRefreshing, setIntegrityRefreshing] = useState(false);
  const [integrityError, setIntegrityError] = useState<string | null>(null);

  async function loadIntegrity(refresh: boolean) {
    if (refresh) setIntegrityRefreshing(true);
    else setIntegrityLoading(true);
    setIntegrityError(null);
    try {
      const data = await apiGet<LibraryIntegrity>(
        `/api/downloads/integrity${refresh ? '?refresh=true' : ''}`,
      );
      setIntegrity(data);
    } catch (error) {
      setIntegrityError(errorMessage(error));
    } finally {
      setIntegrityLoading(false);
      setIntegrityRefreshing(false);
    }
  }

  useEffect(() => {
    void loadIntegrity(false);
  }, []);

  async function enqueue(album: DownloadAlbumResult) {
    if (busyCollection) return;
    setBusyCollection(album.collectionId);
    setActionErrors((current) => {
      const next = { ...current };
      delete next[album.collectionId];
      return next;
    });
    try {
      const job = await apiSend<DownloadJob>('POST', '/api/downloads/album', album);
      setQueued((current) => ({ ...current, [album.collectionId]: job.id }));
    } catch (error) {
      setActionErrors((current) => ({
        ...current,
        [album.collectionId]: errorMessage(error),
      }));
    } finally {
      setBusyCollection(null);
    }
  }

  function fixAlbum(completeness: AlbumCompleteness) {
    if (completeness.catalogAlbum) void enqueue(completeness.catalogAlbum);
  }

  function renderSuggestionSection(section: DiscoverSection) {
    const suggestions = section.suggestions ?? [];
    if (suggestions.length === 0) return null;
    return (
      <section class="discover-section" key={section.id}>
        <SectionHeading eyebrow={section.eyebrow} title={section.title}>
          {section.note || undefined}
        </SectionHeading>
        <div class="suggestion-grid">
          {suggestions.map((suggestion) => (
            <SuggestionCard
              key={suggestion.collectionId}
              suggestion={suggestion}
              queued={queued}
              busyCollection={busyCollection}
              error={actionErrors[suggestion.collectionId]}
              onDownload={(album) => void enqueue(album)}
            />
          ))}
        </div>
      </section>
    );
  }

  const hasSuggestions =
    resource.data?.sections.some((section) => (section.suggestions?.length ?? 0) > 0) ?? false;

  return (
    <div class="page page--discover">
      <PageIntro
        eyebrow=""
        title="Discover"
        note={
          resource.data?.personalized
            ? 'Albums outside your library chosen from what you listen to. One click downloads the whole album.'
            : 'New albums from the catalogue, starting from the genres and artists in your library. One click downloads the whole album.'
        }
      >
        {resource.data?.personalized ? <span class="count-pill">Personalised</span> : null}
      </PageIntro>

      <IntegrityPanel
        integrity={integrity}
        loading={integrityLoading}
        refreshing={integrityRefreshing}
        error={integrityError}
        queued={queued}
        busyCollection={busyCollection}
        actionErrors={actionErrors}
        onRefresh={() => void loadIntegrity(true)}
        onFix={fixAlbum}
      />

      {resource.data && resource.data.topGenres.length > 0 ? (
        <div class="taste-row" aria-label="Genres shaping your recommendations">
          <span class="taste-row__label">Your taste right now</span>
          <div class="taste-row__chips">
            {resource.data.topGenres.map((genre) => (
              <span key={genre}>{genre}</span>
            ))}
          </div>
        </div>
      ) : null}

      {resource.status === 'error' && resource.error ? (
        <ErrorState error={resource.error} onRetry={resource.reload} />
      ) : resource.status !== 'success' || !resource.data ? (
        <div class="discover-loading" role="status" aria-live="polite">
          <AlbumGridSkeleton count={6} />
          <span class="sr-only">Building recommendations</span>
        </div>
      ) : resource.data.sections.length === 0 ? (
        <EmptyState title="Nothing to recommend yet." icon="music">
          Add some music to Navidrome and play a few tracks. Recommendations appear as soon as there is something to go on.
        </EmptyState>
      ) : (
        <div class="discover-sections">
          {!hasSuggestions ? (
            <p class="discover-catalogue-note" role="status">
              No new catalogue albums could be loaded right now. Your library recommendations are below.
            </p>
          ) : null}
          {resource.data.sections.map((section) => {
            if ((section.suggestions?.length ?? 0) > 0) {
              return renderSuggestionSection(section);
            }
            return (
              <section class="discover-section" key={section.id}>
                <SectionHeading eyebrow={section.eyebrow} title={section.title}>
                  {section.note || undefined}
                </SectionHeading>
                {section.tracks.length > 0 ? (
                  <TrackList tracks={section.tracks} numbering="sequence" showAlbum showArtwork />
                ) : null}
                {section.albums.length > 0 ? <AlbumGrid albums={section.albums} /> : null}
                {section.artists.length > 0 ? <ArtistGrid artists={section.artists} /> : null}
              </section>
            );
          })}
        </div>
      )}
    </div>
  );
}
