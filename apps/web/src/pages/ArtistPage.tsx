import { useEffect, useRef, useState } from 'preact/hooks';
import {
  Camera,
  Check,
  Image as ImageIcon,
  Link2,
  Loader2,
  Pause,
  Play,
  Shuffle,
  UserRound,
  X,
} from 'lucide-preact';
import { apiGet, apiSend, artistImageUrl, errorMessage } from '../api';
import {
  AlbumCard,
  ArtistCard,
  BackLink,
  ErrorState,
  Skeleton,
  TrackList,
} from '../components';
import { formatRuntime, initials, pluralize } from '../format';
import { usePageTitle, useResource } from '../hooks';
import { usePlayer } from '../player';
import { Link } from '../router';
import type {
  AlbumSummary,
  ArtistDetail,
  ArtistPhotoOptions,
  ArtistSummary,
  Track,
} from '../types';

interface ArtistStats {
  albums: number;
  songs: number;
  runtime: string;
  genres: string[];
  years: string;
}

function shuffleCopy<T>(items: T[]): T[] {
  const copy = [...items];
  for (let index = copy.length - 1; index > 0; index -= 1) {
    const swapIndex = Math.floor(Math.random() * (index + 1));
    [copy[index], copy[swapIndex]] = [copy[swapIndex], copy[index]];
  }
  return copy;
}

function sortByNewest(albums: AlbumSummary[]): AlbumSummary[] {
  return albums
    .map((album, index) => ({ album, index }))
    .sort((left, right) => {
      const yearDelta = (right.album.year ?? 0) - (left.album.year ?? 0);
      return yearDelta !== 0 ? yearDelta : left.index - right.index;
    })
    .map(({ album }) => album);
}

function artistStats(albums: AlbumSummary[]): ArtistStats {
  const songs = albums.reduce((sum, album) => sum + (album.songCount ?? 0), 0);
  const seconds = albums.reduce((sum, album) => sum + (album.duration ?? 0), 0);
  const genres = Array.from(
    new Set(
      albums
        .map((album) => album.genre?.trim())
        .filter((genre): genre is string => Boolean(genre)),
    ),
  ).slice(0, 3);
  const years = albums
    .map((album) => album.year)
    .filter((year): year is number => typeof year === 'number' && year > 0);
  const firstYear = years.length > 0 ? Math.min(...years) : null;
  const lastYear = years.length > 0 ? Math.max(...years) : null;
  const yearLabel =
    firstYear === null || lastYear === null
      ? ''
      : firstYear === lastYear
        ? String(firstYear)
        : `${firstYear}–${lastYear}`;
  return {
    albums: albums.length,
    songs,
    runtime: formatRuntime(seconds),
    genres,
    years: yearLabel,
  };
}

function heroMeta(stats: ArtistStats): string[] {
  return [
    pluralize(stats.albums, 'album'),
    stats.songs > 0 ? pluralize(stats.songs, 'song') : null,
    stats.runtime || null,
  ].filter((value): value is string => Boolean(value));
}

function ArtistHero({
  artist,
  stats,
  imageVersion,
  onChangePhoto,
}: {
  artist: ArtistDetail;
  stats: ArtistStats;
  imageVersion: number;
  onChangePhoto: () => void;
}) {
  const player = usePlayer();
  const [imageFailed, setImageFailed] = useState(false);
  const imageSrc = artistImageUrl(artist.id, 1200, { version: imageVersion });
  const topTracks = artist.topTracks ?? [];
  const meta = heroMeta(stats);
  const isCurrentCollection = Boolean(
    player.currentTrack && topTracks.some((track) => track.id === player.currentTrack?.id),
  );
  const showingPause = isCurrentCollection && player.playing;
  const playLabel = showingPause ? 'Pause' : isCurrentCollection ? 'Resume' : 'Play';

  useEffect(() => {
    setImageFailed(false);
  }, [imageSrc]);

  function handlePlay() {
    if (topTracks.length === 0) return;
    if (isCurrentCollection) player.togglePlay();
    else player.playTracks(topTracks, 0);
  }

  function handleShuffle() {
    if (topTracks.length === 0) return;
    player.playTracks(shuffleCopy(topTracks), 0);
  }

  return (
    <header class={`artist-hero${imageFailed || !imageSrc ? ' is-fallback' : ''}`}>
      {!imageFailed && imageSrc ? (
        <img
          class="artist-hero__image"
          src={imageSrc}
          alt=""
          loading="eager"
          decoding="async"
          onError={() => setImageFailed(true)}
        />
      ) : (
        <span class="artist-hero__initials" aria-hidden="true">
          {initials(artist.name)}
        </span>
      )}
      <div class="artist-hero__scrim" aria-hidden="true" />

      <div class="artist-hero__top">
        <BackLink href="/artists">All artists</BackLink>
        <button
          class="artist-photo-button"
          type="button"
          aria-haspopup="dialog"
          onClick={onChangePhoto}
        >
          <Camera size={15} strokeWidth={1.9} aria-hidden="true" />
          <span>Change photo</span>
        </button>
      </div>

      <div class="artist-hero__content">
        <p class="artist-hero__eyebrow">Artist</p>
        <h1>{artist.name}</h1>
        <p class="artist-hero__meta">{meta.join(' · ')}</p>
        <div class="artist-hero__actions">
          <button
            class="artist-action artist-action--primary"
            type="button"
            onClick={handlePlay}
            disabled={topTracks.length === 0}
          >
            {showingPause ? (
              <Pause size={18} strokeWidth={2.2} fill="currentColor" aria-hidden="true" />
            ) : (
              <Play size={18} strokeWidth={2.2} fill="currentColor" aria-hidden="true" />
            )}
            {playLabel}
          </button>
          <button
            class="artist-action artist-action--ghost"
            type="button"
            onClick={handleShuffle}
            disabled={topTracks.length === 0}
          >
            <Shuffle size={17} strokeWidth={2} aria-hidden="true" />
            Shuffle
          </button>
        </div>
      </div>
    </header>
  );
}

function Discography({ albums }: { albums: AlbumSummary[] }) {
  const [expanded, setExpanded] = useState(false);
  const ordered = sortByNewest(albums);
  const canExpand = ordered.length > 4;

  return (
    <section class="artist-section" aria-labelledby="artist-albums-title">
      <div class="artist-section__heading">
        <div>
          <p class="eyebrow">Discography</p>
          <h2 id="artist-albums-title">Albums</h2>
        </div>
        {canExpand ? (
          <button
            class="artist-text-button"
            type="button"
            aria-expanded={expanded}
            onClick={() => setExpanded((value) => !value)}
          >
            {expanded ? 'Show less' : `Show all ${ordered.length}`}
          </button>
        ) : null}
      </div>
      {ordered.length > 0 ? (
        <div class={`artist-shelf${expanded ? ' is-expanded' : ''}`}>
          {ordered.map((album, index) => (
            <div class="artist-shelf__item" key={album.id}>
              <AlbumCard album={album} priority={index < 4} />
            </div>
          ))}
        </div>
      ) : (
        <p class="muted-copy">Navidrome has no albums listed for this artist.</p>
      )}
    </section>
  );
}

function AboutCard({ artist, stats }: { artist: ArtistDetail; stats: ArtistStats }) {
  const [expanded, setExpanded] = useState(false);
  const biography = artist.biography?.trim() ?? '';
  const canExpand = biography.length > 360;
  const facts: { label: string; value: string }[] = [
    { label: 'Albums', value: String(stats.albums) },
    ...(stats.songs > 0 ? [{ label: 'Songs', value: String(stats.songs) }] : []),
    ...(stats.runtime ? [{ label: 'Runtime', value: stats.runtime }] : []),
    ...(stats.years ? [{ label: 'Years', value: stats.years }] : []),
    ...(stats.genres.length > 0 ? [{ label: 'Genres', value: stats.genres.join(', ') }] : []),
  ];

  return (
    <section class="artist-panel artist-about" aria-labelledby="artist-about-title">
      <h2 id="artist-about-title">About</h2>
      {biography ? (
        <>
          <p class={`artist-about__bio${canExpand && !expanded ? ' is-clamped' : ''}`}>
            {biography}
          </p>
          {canExpand ? (
            <button
              class="artist-text-button artist-about__more"
              type="button"
              aria-expanded={expanded}
              onClick={() => setExpanded((value) => !value)}
            >
              {expanded ? 'Show less' : 'Read more'}
            </button>
          ) : null}
        </>
      ) : null}
      <dl class="artist-facts">
        {facts.map((fact) => (
          <div key={fact.label}>
            <dt>{fact.label}</dt>
            <dd>{fact.value}</dd>
          </div>
        ))}
      </dl>
    </section>
  );
}

function SimilarArtists({ artists }: { artists: ArtistSummary[] }) {
  if (artists.length === 0) return null;
  return (
    <section class="artist-panel artist-similar" aria-labelledby="artist-similar-title">
      <h2 id="artist-similar-title">Similar artists</h2>
      <div class="artist-similar__grid">
        {artists.map((artist) => (
          <ArtistCard key={artist.id} artist={artist} />
        ))}
      </div>
    </section>
  );
}

function ArtistPageSkeleton() {
  return (
    <div class="artist-skeleton" role="status" aria-live="polite">
      <Skeleton className="artist-skeleton__hero" />
      <div class="artist-skeleton__grid">
        <div class="artist-skeleton__main">
          <Skeleton className="skeleton--line skeleton--line-short" />
          <Skeleton className="artist-skeleton__row" />
          <Skeleton className="artist-skeleton__row" />
          <Skeleton className="artist-skeleton__row" />
          <Skeleton className="artist-skeleton__row" />
        </div>
        <div class="artist-skeleton__aside">
          <Skeleton className="artist-skeleton__panel" />
        </div>
      </div>
      <span class="sr-only">Loading artist</span>
    </div>
  );
}

const OPTION_DESCRIPTIONS: Record<string, string> = {
  automatic: 'Best available from your sources',
  spotify: 'Spotify press photo',
  deezer: 'Deezer portrait',
  wikipedia: 'Wikipedia image',
};

function PhotoDialog({
  artist,
  onClose,
  onApplied,
}: {
  artist: ArtistDetail;
  onClose: () => void;
  onApplied: () => void;
}) {
  const dialogRef = useRef<HTMLDivElement>(null);
  const [options, setOptions] = useState<ArtistPhotoOptions | null>(null);
  const [loading, setLoading] = useState(true);
  const [loadError, setLoadError] = useState<string | null>(null);
  const [selected, setSelected] = useState('automatic');
  const [customUrl, setCustomUrl] = useState('');
  const [applying, setApplying] = useState<string | null>(null);
  const [actionError, setActionError] = useState<string | null>(null);
  const [previewStamp] = useState(() => Date.now());

  useEffect(() => {
    const controller = new AbortController();
    setLoading(true);
    setLoadError(null);
    apiGet<ArtistPhotoOptions>(
      `/api/library/artists/${encodeURIComponent(artist.id)}/photo-options`,
      controller.signal,
    )
      .then((data) => {
        if (controller.signal.aborted) return;
        setOptions(data);
        setSelected(data.selected);
        setCustomUrl(data.customUrl ?? '');
      })
      .catch((error: unknown) => {
        if (controller.signal.aborted) return;
        setLoadError(errorMessage(error));
      })
      .finally(() => {
        if (!controller.signal.aborted) setLoading(false);
      });
    return () => controller.abort();
  }, [artist.id]);

  useEffect(() => {
    const previousFocus = document.activeElement instanceof HTMLElement ? document.activeElement : null;
    const previousOverflow = document.body.style.overflow;
    document.body.style.overflow = 'hidden';
    dialogRef.current?.focus();

    function handleKeyDown(event: KeyboardEvent) {
      if (event.key === 'Escape') {
        event.preventDefault();
        onClose();
        return;
      }
      if (event.key !== 'Tab' || !dialogRef.current) return;
      const focusable = Array.from(
        dialogRef.current.querySelectorAll<HTMLElement>(
          'button:not([disabled]), a[href], input:not([disabled]), [tabindex]:not([tabindex="-1"])',
        ),
      ).filter((element) => element.offsetParent !== null);
      if (focusable.length === 0) return;
      const first = focusable[0];
      const last = focusable[focusable.length - 1];
      if (event.shiftKey && (document.activeElement === first || document.activeElement === dialogRef.current)) {
        event.preventDefault();
        last.focus();
      } else if (!event.shiftKey && document.activeElement === last) {
        event.preventDefault();
        first.focus();
      }
    }

    document.addEventListener('keydown', handleKeyDown);
    return () => {
      document.removeEventListener('keydown', handleKeyDown);
      document.body.style.overflow = previousOverflow;
      previousFocus?.focus();
    };
  }, [onClose]);

  async function applyPhoto(source: string, imageUrl?: string) {
    if (applying) return;
    setApplying(source);
    setActionError(null);
    try {
      const path = `/api/library/artists/${encodeURIComponent(artist.id)}/photo`;
      if (source === 'automatic') {
        await apiSend('DELETE', path);
      } else {
        await apiSend('PUT', path, {
          source,
          ...(imageUrl ? { imageUrl } : {}),
        });
      }
      onApplied();
    } catch (error) {
      setActionError(errorMessage(error));
      setApplying(null);
    }
  }

  const automaticPreview = artistImageUrl(artist.id, 360, { version: `picker-${previewStamp}` });
  const candidates = options?.candidates ?? [];
  const hasSpotifyCandidate = candidates.some((candidate) => candidate.source === 'spotify');

  return (
    <div
      class="photo-dialog-backdrop"
      role="presentation"
      onMouseDown={(event) => {
        if (event.target === event.currentTarget) onClose();
      }}
    >
      <div
        class="photo-dialog"
        role="dialog"
        aria-modal="true"
        aria-labelledby="photo-dialog-title"
        tabIndex={-1}
        ref={dialogRef}
      >
        <header class="photo-dialog__head">
          <div>
            <p class="eyebrow">Artist photo</p>
            <h2 id="photo-dialog-title">Choose a photo</h2>
            <p>Pick a source or paste a direct image link. Changes apply straight away.</p>
          </div>
          <button
            class="photo-dialog__close"
            type="button"
            onClick={onClose}
            aria-label="Close photo picker"
          >
            <X size={19} strokeWidth={1.9} aria-hidden="true" />
          </button>
        </header>

        <div class="photo-dialog__body">
          {options && !options.onlineEnabled ? (
            <p class="photo-dialog__note">
              Online photo search is off.{' '}
              <Link href="/settings" onClick={onClose}>
                Turn it on in Settings
              </Link>{' '}
              to choose from Spotify, Deezer or Wikipedia.
            </p>
          ) : null}
          {options && options.onlineEnabled && !options.spotifyConfigured ? (
            <p class="photo-dialog__note">
              Want Spotify&rsquo;s press photos?{' '}
              <Link href="/settings" onClick={onClose}>
                Connect Spotify in Settings
              </Link>
              .
            </p>
          ) : null}
          {options &&
          options.onlineEnabled &&
          options.spotifyConfigured &&
          !loading &&
          !hasSpotifyCandidate ? (
            <p class="photo-dialog__note">
              Spotify is connected, but no exact match was found for this artist.
            </p>
          ) : null}

          {loading ? (
            <div class="photo-dialog__loading" role="status">
              <Loader2 class="spin" size={18} strokeWidth={2} aria-hidden="true" />
              Looking for photos&hellip;
            </div>
          ) : (
            <div class="photo-options" role="group" aria-label="Photo choices">
              <button
                class={`photo-option${selected === 'automatic' ? ' is-current' : ''}`}
                type="button"
                onClick={() => void applyPhoto('automatic')}
                disabled={Boolean(applying)}
              >
                <span class="photo-option__preview">
                  <span class="photo-option__placeholder" aria-hidden="true">
                    <ImageIcon size={26} strokeWidth={1.5} />
                  </span>
                  {automaticPreview ? <img src={automaticPreview} alt="" loading="lazy" /> : null}
                  {applying === 'automatic' ? (
                    <span class="photo-option__spinner" aria-hidden="true">
                      <Loader2 class="spin" size={20} strokeWidth={2} />
                    </span>
                  ) : null}
                  {selected === 'automatic' ? (
                    <span class="photo-option__badge">
                      <Check size={12} strokeWidth={2.4} aria-hidden="true" />
                      Current
                    </span>
                  ) : null}
                </span>
                <span class="photo-option__copy">
                  <strong>Automatic</strong>
                  <small>{OPTION_DESCRIPTIONS.automatic}</small>
                </span>
              </button>

              {candidates.map((candidate) => {
                const preview = artistImageUrl(artist.id, 360, { provider: candidate.source });
                return (
                  <button
                    key={candidate.source}
                    class={`photo-option${selected === candidate.source ? ' is-current' : ''}`}
                    type="button"
                    onClick={() => void applyPhoto(candidate.source)}
                    disabled={Boolean(applying)}
                  >
                    <span class="photo-option__preview">
                      <span class="photo-option__placeholder" aria-hidden="true">
                        <UserRound size={26} strokeWidth={1.5} />
                      </span>
                      {preview ? (
                        <img
                          src={preview}
                          alt=""
                          loading="lazy"
                          onError={(event) => {
                            (event.currentTarget as HTMLImageElement).style.display = 'none';
                          }}
                        />
                      ) : null}
                      {applying === candidate.source ? (
                        <span class="photo-option__spinner" aria-hidden="true">
                          <Loader2 class="spin" size={20} strokeWidth={2} />
                        </span>
                      ) : null}
                      {selected === candidate.source ? (
                        <span class="photo-option__badge">
                          <Check size={12} strokeWidth={2.4} aria-hidden="true" />
                          Current
                        </span>
                      ) : null}
                    </span>
                    <span class="photo-option__copy">
                      <strong>{candidate.label}</strong>
                      <small>{OPTION_DESCRIPTIONS[candidate.source] ?? 'Artist photo'}</small>
                    </span>
                  </button>
                );
              })}
            </div>
          )}

          {loadError ? (
            <p class="photo-dialog__error" role="alert">
              Could not check the photo directories. {loadError} You can still paste an image URL below.
            </p>
          ) : null}

          {actionError ? (
            <p class="photo-dialog__error" role="alert">
              {actionError}
            </p>
          ) : null}

          <form
            class="photo-dialog__custom"
            onSubmit={(event) => {
              event.preventDefault();
              const url = customUrl.trim();
              if (!url) {
                setActionError('Enter an HTTPS image URL.');
                return;
              }
              void applyPhoto('custom', url);
            }}
          >
            <div class="photo-dialog__custom-head">
              <label for="artist-photo-url">Or use an image URL</label>
              {selected === 'custom' ? (
                <span class="photo-dialog__current-pill">
                  <Check size={11} strokeWidth={2.4} aria-hidden="true" />
                  Current
                </span>
              ) : null}
            </div>
            <div class="photo-dialog__url-row">
              <span class="photo-dialog__url-icon" aria-hidden="true">
                <Link2 size={16} strokeWidth={1.9} />
              </span>
              <input
                id="artist-photo-url"
                name="artist-photo-url"
                type="url"
                inputMode="url"
                placeholder="https://example.com/artist.jpg"
                value={customUrl}
                onInput={(event) => {
                  setCustomUrl((event.currentTarget as HTMLInputElement).value);
                  setActionError(null);
                }}
                autoComplete="off"
                spellcheck={false}
                disabled={Boolean(applying)}
              />
              <button
                class="btn btn--primary btn--small"
                type="submit"
                disabled={Boolean(applying) || !customUrl.trim()}
              >
                {applying === 'custom' ? (
                  <Loader2 class="spin" size={15} strokeWidth={2} aria-hidden="true" />
                ) : null}
                Use URL
              </button>
            </div>
            <p class="field__help">
              HTTPS only. Shhhhify downloads the image and checks it before saving. The image is
              cached on this Mac.
            </p>
          </form>
        </div>
      </div>
    </div>
  );
}

export function ArtistPage({ id }: { id: string }) {
  const resource = useResource(`artist:${id}`, (signal) =>
    apiGet<ArtistDetail>(`/api/library/artists/${encodeURIComponent(id)}`, signal),
  );
  usePageTitle(resource.data?.name ?? 'Artist');
  const [imageVersion, setImageVersion] = useState(0);
  const [photoDialogOpen, setPhotoDialogOpen] = useState(false);

  useEffect(() => {
    setImageVersion(0);
    setPhotoDialogOpen(false);
  }, [id]);

  if (resource.status === 'error' && resource.error) {
    return (
      <div class="page artist-page">
        <BackLink href="/artists">All artists</BackLink>
        <ErrorState error={resource.error} onRetry={resource.reload} />
      </div>
    );
  }

  if (resource.status !== 'success' || !resource.data) {
    return (
      <div class="page artist-page">
        <BackLink href="/artists">All artists</BackLink>
        <ArtistPageSkeleton />
      </div>
    );
  }

  const artist = resource.data;
  const albums = artist.albums ?? [];
  const topTracks: Track[] = artist.topTracks ?? [];
  const similarArtists = artist.similarArtists ?? [];
  const stats = artistStats(albums);

  return (
    <div class="page artist-page">
      <ArtistHero
        artist={artist}
        stats={stats}
        imageVersion={imageVersion}
        onChangePhoto={() => setPhotoDialogOpen(true)}
      />

      <div class="artist-layout">
        <div class="artist-main">
          {topTracks.length > 0 ? (
            <section class="artist-section artist-popular" aria-labelledby="artist-popular-title">
              <div class="artist-section__heading">
                <h2 id="artist-popular-title">Popular</h2>
              </div>
              <TrackList tracks={topTracks} numbering="popular" showArtwork showPlayCount />
            </section>
          ) : null}
          <Discography albums={albums} />
        </div>

        <aside class="artist-aside" aria-label="About this artist">
          <AboutCard artist={artist} stats={stats} />
          <SimilarArtists artists={similarArtists} />
        </aside>
      </div>

      {photoDialogOpen ? (
        <PhotoDialog
          artist={artist}
          onClose={() => setPhotoDialogOpen(false)}
          onApplied={() => {
            setImageVersion((value) => value + 1);
            setPhotoDialogOpen(false);
          }}
        />
      ) : null}
    </div>
  );
}
