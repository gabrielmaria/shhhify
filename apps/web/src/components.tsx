import { useEffect, useRef, useState } from 'preact/hooks';
import type { ComponentChildren, TargetedPointerEvent } from 'preact';
import {
  AlertCircle,
  ArrowLeft,
  ArrowUpRight,
  Disc3,
  ListPlus,
  Pause,
  Play,
  RefreshCw,
  SearchX,
  Settings,
  UserRound,
  WifiOff,
} from 'lucide-preact';
import { artistImageUrl, coverUrl, errorMessage, type ApiError } from './api';
import { usePlayer } from './player';
import { formatDuration, formatPlayCount, formatTrackCount, pluralize } from './format';
import { Link } from './router';
import type { AlbumSummary, ArtistSummary, Track } from './types';

type ArtworkSize = 'xs' | 'sm' | 'md' | 'lg' | 'hero';

export function Artwork({
  coverArt,
  name,
  requestSize = 500,
  className = '',
  priority = false,
  size,
  alt,
}: {
  coverArt?: string | null;
  name: string;
  requestSize?: number;
  className?: string;
  priority?: boolean;
  size?: ArtworkSize;
  alt?: string;
}) {
  const [failed, setFailed] = useState(false);

  useEffect(() => {
    setFailed(false);
  }, [coverArt]);

  const classes = ['artwork', size ? `artwork--${size}` : '', className].filter(Boolean).join(' ');
  const source = coverUrl(coverArt, requestSize);

  if (!source || failed) {
    return (
      <div
        class={`${classes} artwork--fallback`}
        role="img"
        aria-label={alt ?? `${name} artwork`}
      >
        <Disc3 size={28} strokeWidth={1.4} aria-hidden="true" />
      </div>
    );
  }

  return (
    <img
      class={classes}
      src={source}
      alt={alt ?? `${name} artwork`}
      loading={priority ? 'eager' : 'lazy'}
      decoding="async"
      onError={() => setFailed(true)}
    />
  );
}

export function ArtistPortrait({
  artist,
  requestSize = 480,
  className = '',
  priority = false,
  alt,
}: {
  artist: Pick<ArtistSummary, 'id' | 'name'>;
  requestSize?: number;
  className?: string;
  priority?: boolean;
  alt?: string;
}) {
  const [failed, setFailed] = useState(false);

  useEffect(() => {
    setFailed(false);
  }, [artist.id]);

  const source = artistImageUrl(artist.id, requestSize);
  const classes = ['portrait', className].filter(Boolean).join(' ');

  if (!source || failed) {
    return (
      <div class={`${classes} portrait--fallback`} role="img" aria-label={alt ?? `${artist.name} portrait`}>
        <UserRound size={30} strokeWidth={1.4} aria-hidden="true" />
      </div>
    );
  }

  return (
    <img
      class={classes}
      src={source}
      alt={alt ?? `${artist.name} portrait`}
      loading={priority ? 'eager' : 'lazy'}
      decoding="async"
      onError={() => setFailed(true)}
    />
  );
}

export function BackLink({ href, children }: { href: string; children: ComponentChildren }) {
  return (
    <Link class="back-link" href={href}>
      <ArrowLeft size={16} strokeWidth={1.8} aria-hidden="true" />
      <span>{children}</span>
    </Link>
  );
}

export function SectionHeading({
  title,
  action,
  children,
}: {
  eyebrow?: string;
  title: string;
  action?: { href: string; label: string };
  children?: ComponentChildren;
}) {
  return (
    <div class="section-heading">
      <div class="section-heading__copy">
        <h2>{title}</h2>
        {children ? <p class="section-heading__note">{children}</p> : null}
      </div>
      {action ? (
        <Link class="text-link" href={action.href}>
          {action.label}
          <ArrowUpRight size={15} strokeWidth={1.9} aria-hidden="true" />
        </Link>
      ) : null}
    </div>
  );
}

export function AlbumCard({ album, priority = false }: { album: AlbumSummary; priority?: boolean }) {
  const href = `/albums/${encodeURIComponent(album.id)}`;
  return (
    <Link class="album-card" href={href} aria-label={`${album.name}${album.artist ? ` by ${album.artist}` : ''}`}>
      <div class="album-card__art">
        <Artwork
          coverArt={album.coverArt}
          name={album.name}
          requestSize={420}
          priority={priority}
          alt=""
        />
        <span class="album-card__cue" aria-hidden="true">
          <ArrowUpRight size={17} strokeWidth={2} />
        </span>
      </div>
      <div class="album-card__meta">
        <h3 title={album.name}>{album.name}</h3>
        <p>{album.artist ?? 'Unknown artist'}</p>
        <span class="meta-line">
          {[album.year ? String(album.year) : null, formatTrackCount(album.songCount)]
            .filter(Boolean)
            .join(' · ')}
        </span>
      </div>
    </Link>
  );
}

export function AlbumGrid({ albums, priorityCount = 0 }: { albums: AlbumSummary[]; priorityCount?: number }) {
  return (
    <div class="album-grid">
      {albums.map((album, index) => (
        <AlbumCard key={album.id} album={album} priority={index < priorityCount} />
      ))}
    </div>
  );
}

export function ArtistCard({ artist }: { artist: ArtistSummary }) {
  const href = `/artists/${encodeURIComponent(artist.id)}`;
  return (
    <Link class="artist-card" href={href} aria-label={`${artist.name}, ${pluralize(artist.albumCount ?? 0, 'album')}`}>
      <ArtistPortrait artist={artist} requestSize={480} className="artist-card__portrait" alt="" />
      <div class="artist-card__meta">
        <h3>{artist.name}</h3>
        <p>{pluralize(artist.albumCount ?? 0, 'album')}</p>
      </div>
    </Link>
  );
}

export function ArtistGrid({ artists }: { artists: ArtistSummary[] }) {
  return (
    <div class="artist-grid">
      {artists.map((artist) => (
        <ArtistCard key={artist.id} artist={artist} />
      ))}
    </div>
  );
}

export function ArtistChip({ artist }: { artist: ArtistSummary }) {
  return (
    <Link class="artist-chip" href={`/artists/${encodeURIComponent(artist.id)}`}>
      <ArtistPortrait artist={artist} requestSize={128} className="artist-chip__badge" alt="" />
      <span class="artist-chip__copy">
        <strong>{artist.name}</strong>
        <small>{pluralize(artist.albumCount ?? 0, 'album')}</small>
      </span>
      <ArrowUpRight class="artist-chip__arrow" size={15} strokeWidth={1.8} aria-hidden="true" />
    </Link>
  );
}

export function PageIntro({
  title,
  note,
  children,
}: {
  eyebrow: string;
  title: string;
  note?: string;
  children?: ComponentChildren;
}) {
  return (
    <header class="page-intro">
      <div class="page-intro__copy">
        <h1>{title}</h1>
        {note ? <p class="page-intro__note">{note}</p> : null}
      </div>
      {children ? <div class="page-intro__aside">{children}</div> : null}
    </header>
  );
}

export function PlayCollectionButton({
  tracks,
  label,
}: {
  tracks: Track[];
  label: string;
}) {
  const player = usePlayer();
  const isCurrentCollection = Boolean(
    player.currentTrack && tracks.some((track) => track.id === player.currentTrack?.id),
  );
  const showingPause = isCurrentCollection && player.playing;
  return (
    <button
      type="button"
      class="btn btn--primary collection-play"
      disabled={tracks.length === 0}
      onClick={() => {
        if (isCurrentCollection) player.togglePlay();
        else player.playTracks(tracks, 0);
      }}
    >
      {showingPause ? (
        <Pause size={16} strokeWidth={2} aria-hidden="true" />
      ) : (
        <Play size={16} strokeWidth={2} aria-hidden="true" />
      )}
      {showingPause ? 'Pause' : isCurrentCollection ? 'Resume' : label}
    </button>
  );
}

export function TrackList({
  tracks,
  numbering = 'track',
  showAlbum = false,
  showArtwork = false,
  artworkOverride,
  showPlayCount = false,
}: {
  tracks: Track[];
  numbering?: 'track' | 'sequence' | 'popular';
  showAlbum?: boolean;
  showArtwork?: boolean;
  /** Use one image for every row, e.g. the album cover on an album page. */
  artworkOverride?: string | null;
  /** Adds a play-count column when at least one track has a positive count. */
  showPlayCount?: boolean;
}) {
  if (tracks.length === 0) {
    return <p class="track-empty">No tracks are listed here.</p>;
  }
  const hasPlayCount = showPlayCount && tracks.some((track) => (track.playCount ?? 0) > 0);

  const discs = new Map<number, { track: Track; sequence: number }[]>();
  let sequence = 0;
  for (const track of tracks) {
    sequence += 1;
    const disc = track.discNumber && track.discNumber > 0 ? track.discNumber : 1;
    const group = discs.get(disc) ?? [];
    group.push({ track, sequence });
    discs.set(disc, group);
  }
  const multiDisc = discs.size > 1;

  return (
    <div
      class={`track-list${showAlbum ? ' track-list--with-album' : ''}${showArtwork ? ' track-list--with-art' : ''}${hasPlayCount ? ' track-list--with-plays' : ''}`}
    >
      <div class="track-list__legend" aria-hidden="true">
        <span class="track-row__index">#</span>
        {showArtwork ? <span class="track-row__art track-row__art--ghost" /> : null}
        <span class="track-row__main">Title</span>
        {showAlbum ? <span class="track-row__album">Album</span> : null}
        {hasPlayCount ? <span class="track-row__plays">Plays</span> : null}
        <span class="track-row__time">Time</span>
      </div>
      {Array.from(discs.entries()).map(([disc, entries]) => (
        <section class="track-disc" key={disc} aria-label={multiDisc ? `Disc ${disc}` : 'Tracks'}>
          {multiDisc ? <h3 class="disc-label">Disc {disc}</h3> : null}
          <ol class="track-rows">
            {entries.map(({ track, sequence: position }) => (
              <SwipeTrackRow
                key={`${track.id}-${position}`}
                track={track}
                tracks={tracks}
                position={position}
                numbering={numbering}
                showAlbum={showAlbum}
                showArtwork={showArtwork}
                artworkOverride={artworkOverride}
                hasPlayCount={hasPlayCount}
              />
            ))}
          </ol>
        </section>
      ))}
    </div>
  );
}

const SWIPE_START = 8;
const SWIPE_COMMIT = 92;
const SWIPE_MAX = 180;
const SWIPE_VELOCITY = 0.55;
const WHEEL_IDLE_MS = 220;

interface SwipeGesture {
  pointerId: number;
  startX: number;
  startY: number;
  lastX: number;
  lastTime: number;
  velocity: number;
  locked: boolean;
  blocked: boolean;
  cancelled: boolean;
  moved: boolean;
  dragging: boolean;
  offset: number;
}

function SwipeTrackRow({
  track,
  tracks,
  position,
  numbering,
  showAlbum,
  showArtwork,
  artworkOverride,
  hasPlayCount,
}: {
  track: Track;
  tracks: Track[];
  position: number;
  numbering: 'track' | 'sequence' | 'popular';
  showAlbum: boolean;
  showArtwork: boolean;
  artworkOverride?: string | null;
  hasPlayCount: boolean;
}) {
  const player = usePlayer();
  const shellRef = useRef<HTMLLIElement>(null);
  const surfaceRef = useRef<HTMLDivElement>(null);
  const gestureRef = useRef<SwipeGesture | null>(null);
  const suppressClickRef = useRef(false);
  const suppressTimerRef = useRef<number | null>(null);
  const wheelOffsetRef = useRef(0);
  const wheelConsumedRef = useRef(false);
  const wheelIdleTimerRef = useRef<number | null>(null);
  const addToQueueRef = useRef(player.addToQueue);
  addToQueueRef.current = player.addToQueue;
  const trackRef = useRef(track);
  trackRef.current = track;

  const number = numbering === 'track' ? (track.track ?? position) : position;
  const isCurrent = player.currentTrack?.id === track.id;

  const paintOffset = (offset: number, dragging: boolean) => {
    const surface = surfaceRef.current;
    const shell = shellRef.current;
    if (!surface || !shell) return;
    surface.style.transform = offset === 0 ? '' : `translate3d(${offset}px, 0, 0)`;
    shell.classList.toggle('is-dragging', dragging);
    shell.classList.toggle('is-armed', offset >= SWIPE_COMMIT);
  };

  const settle = () => {
    const surface = surfaceRef.current;
    const shell = shellRef.current;
    if (shell) {
      shell.classList.remove('is-dragging');
      shell.classList.remove('is-armed');
    }
    if (surface) surface.style.transform = '';
  };

  const suppressNextClick = () => {
    suppressClickRef.current = true;
    if (suppressTimerRef.current !== null) window.clearTimeout(suppressTimerRef.current);
    suppressTimerRef.current = window.setTimeout(() => {
      suppressClickRef.current = false;
      suppressTimerRef.current = null;
    }, 80);
  };

  const resetWheel = () => {
    if (wheelIdleTimerRef.current !== null) {
      window.clearTimeout(wheelIdleTimerRef.current);
      wheelIdleTimerRef.current = null;
    }
    wheelOffsetRef.current = 0;
    wheelConsumedRef.current = false;
  };

  useEffect(() => {
    const surface = surfaceRef.current;
    if (!surface) return;

    const handleWheel = (event: WheelEvent) => {
      if (event.ctrlKey) return;
      const unit =
        event.deltaMode === 1 ? 16 : event.deltaMode === 2 ? window.innerHeight : 1;
      const dx = event.deltaX * unit;
      const dy = event.deltaY * unit;
      if (Math.abs(dx) < 0.5) return;
      if (Math.abs(dy) > Math.abs(dx) * 0.9) return;

      // With natural scrolling, two fingers moving right produce a negative deltaX;
      // the row follows the fingers and slides right to reveal "Add to queue".
      const amount = -dx;

      if (wheelConsumedRef.current) {
        if (wheelOffsetRef.current === 0) event.preventDefault();
        if (Math.abs(dy) <= Math.abs(dx) * 0.9) {
          if (wheelIdleTimerRef.current !== null) window.clearTimeout(wheelIdleTimerRef.current);
          wheelIdleTimerRef.current = window.setTimeout(() => {
            wheelIdleTimerRef.current = null;
            wheelConsumedRef.current = false;
          }, WHEEL_IDLE_MS);
        }
        return;
      }

      if (amount <= 0 && wheelOffsetRef.current === 0) return;
      event.preventDefault();

      let offset = Math.max(0, wheelOffsetRef.current + amount);
      if (offset > SWIPE_MAX) offset = SWIPE_MAX + (offset - SWIPE_MAX) * 0.15;
      offset = Math.min(offset, SWIPE_MAX + 60);
      wheelOffsetRef.current = offset;

      if (offset >= SWIPE_COMMIT) {
        wheelOffsetRef.current = 0;
        wheelConsumedRef.current = true;
        suppressNextClick();
        settle();
        addToQueueRef.current(trackRef.current);
      } else {
        paintOffset(offset, true);
      }

      if (wheelIdleTimerRef.current !== null) window.clearTimeout(wheelIdleTimerRef.current);
      wheelIdleTimerRef.current = window.setTimeout(() => {
        wheelIdleTimerRef.current = null;
        wheelOffsetRef.current = 0;
        wheelConsumedRef.current = false;
        settle();
      }, WHEEL_IDLE_MS);
    };

    surface.addEventListener('wheel', handleWheel, { passive: false });
    return () => {
      surface.removeEventListener('wheel', handleWheel);
      if (wheelIdleTimerRef.current !== null) window.clearTimeout(wheelIdleTimerRef.current);
      if (suppressTimerRef.current !== null) window.clearTimeout(suppressTimerRef.current);
    };
  }, []);

  const handlePointerDown = (event: TargetedPointerEvent<HTMLDivElement>) => {
    if (event.pointerType === 'mouse' && event.button !== 0) return;
    resetWheel();
    settle();
    const target = event.target as Element | null;
    const blocked = Boolean(
      target && typeof target.closest === 'function' && target.closest('a, button, input, select, textarea'),
    );
    gestureRef.current = {
      pointerId: event.pointerId,
      startX: event.clientX,
      startY: event.clientY,
      lastX: event.clientX,
      lastTime: performance.now(),
      velocity: 0,
      locked: false,
      blocked,
      cancelled: false,
      moved: false,
      dragging: false,
      offset: 0,
    };
  };

  const handlePointerMove = (event: TargetedPointerEvent<HTMLDivElement>) => {
    const gesture = gestureRef.current;
    if (!gesture || gesture.pointerId !== event.pointerId) return;
    if (event.pointerType === 'mouse' && event.buttons === 0) {
      gestureRef.current = null;
      settle();
      return;
    }
    const dx = event.clientX - gesture.startX;
    const dy = event.clientY - gesture.startY;

    if (gesture.blocked) {
      // Starts on a link or button: let that control work, but remember a drag
      // so releasing elsewhere does not fire the row's play click.
      if (Math.abs(dx) >= SWIPE_START || Math.abs(dy) >= SWIPE_START) {
        gesture.moved = true;
        gesture.cancelled = true;
      }
      return;
    }

    if (!gesture.locked) {
      if (Math.abs(dx) < SWIPE_START && Math.abs(dy) < SWIPE_START) return;
      gesture.moved = true;
      if (Math.abs(dy) >= Math.abs(dx) || dx < 0) {
        // Vertical scrolls or leftward drags are not queue gestures; swallow the trailing click.
        gesture.cancelled = true;
        gesture.locked = true;
        return;
      }
      gesture.locked = true;
    }
    if (gesture.cancelled) return;

    if (!gesture.dragging) {
      gesture.dragging = true;
      // Touch pointers already have implicit capture; explicitly capturing them
      // makes some WebKit/Chromium builds drop and re-acquire capture mid-drag.
      if (event.pointerType !== 'touch') {
        try {
          event.currentTarget.setPointerCapture(event.pointerId);
        } catch {
          // Pointer capture is best-effort; the drag still works inside the row.
        }
      }
    }

    let offset = dx;
    if (offset > SWIPE_MAX) offset = SWIPE_MAX + (offset - SWIPE_MAX) * 0.2;
    gesture.offset = offset;

    const now = performance.now();
    const elapsed = now - gesture.lastTime;
    if (elapsed > 0) gesture.velocity = (event.clientX - gesture.lastX) / elapsed;
    gesture.lastX = event.clientX;
    gesture.lastTime = now;

    paintOffset(offset, true);
    event.preventDefault();
  };

  const finishGesture = (event: TargetedPointerEvent<HTMLDivElement>, allowCommit: boolean) => {
    const gesture = gestureRef.current;
    if (!gesture || gesture.pointerId !== event.pointerId) return;
    gestureRef.current = null;
    if (gesture.cancelled || !gesture.dragging) {
      if (gesture.moved) suppressNextClick();
      return;
    }

    const passedThreshold =
      gesture.offset >= SWIPE_COMMIT || (gesture.velocity > SWIPE_VELOCITY && gesture.offset > 32);
    suppressNextClick();
    settle();
    if (allowCommit && passedThreshold) {
      player.addToQueue(track);
    }
  };

  return (
    <li class={`track-row-shell${isCurrent ? ' is-current' : ''}`} ref={shellRef}>
      <div class="track-row-swipe" aria-hidden="true">
        <ListPlus size={18} strokeWidth={1.9} />
        <span>Add to queue</span>
      </div>
      <div
        ref={surfaceRef}
        class={`track-row track-row--playable${isCurrent ? ' is-current' : ''}`}
        role="button"
        tabIndex={0}
        aria-current={isCurrent ? 'true' : undefined}
        aria-label={`Play ${track.title} by ${track.artist ?? 'Unknown artist'}`}
        onClick={() => player.playTracks(tracks, position - 1)}
        onClickCapture={(event) => {
          if (!suppressClickRef.current) return;
          suppressClickRef.current = false;
          event.preventDefault();
          event.stopPropagation();
        }}
        onKeyDown={(event) => {
          if (event.key === 'Enter' || event.key === ' ') {
            event.preventDefault();
            player.playTracks(tracks, position - 1);
          }
        }}
        onPointerDown={handlePointerDown}
        onPointerMove={handlePointerMove}
        onPointerUp={(event) => finishGesture(event, true)}
        onPointerCancel={(event) => finishGesture(event, false)}
        onLostPointerCapture={(event) => finishGesture(event, false)}
        onDragStart={(event) => event.preventDefault()}
      >
        <span class="track-row__index">
          {isCurrent && player.playing ? (
            <span class="playing-bars" aria-hidden="true"><i /><i /><i /></span>
          ) : numbering === 'popular' ? (
            String(position)
          ) : (
            String(number).padStart(2, '0')
          )}
        </span>
        {showArtwork ? (
          <span class="track-row__art">
            <Artwork
              coverArt={artworkOverride ?? track.coverArt}
              name={track.album ?? track.title}
              requestSize={128}
              alt=""
            />
          </span>
        ) : null}
        <span class="track-row__main">
          <strong title={track.title}>{track.title}</strong>
          {numbering !== 'popular' ? (
            <span class="track-row__artist">
              {track.artist ?? 'Unknown artist'}
              {!showAlbum && track.album ? <span class="track-row__mobile-album"> · {track.album}</span> : null}
            </span>
          ) : null}
        </span>
        {showAlbum ? (
          <span class="track-row__album">
            {track.albumId ? (
              <Link
                href={`/albums/${encodeURIComponent(track.albumId)}`}
                onClick={(event) => event.stopPropagation()}
              >
                {track.album ?? 'Album'}
              </Link>
            ) : (
              (track.album ?? '—')
            )}
          </span>
        ) : null}
        {hasPlayCount ? (
          <span class="track-row__plays" title={`${(track.playCount ?? 0).toLocaleString('en-US')} plays`}>
            {formatPlayCount(track.playCount)}
          </span>
        ) : null}
        <span class="track-row__time">{formatDuration(track.duration)}</span>
      </div>
      <button
        type="button"
        class="track-row__queue"
        aria-label={`Add ${track.title} to queue`}
        title="Add to queue"
        onClick={() => player.addToQueue(track)}
      >
        <ListPlus size={17} strokeWidth={1.9} aria-hidden="true" />
      </button>
    </li>
  );
}

export function ErrorState({
  error,
  title = 'This view could not be loaded',
  onRetry,
}: {
  error: ApiError | { code: string; message: string };
  title?: string;
  onRetry?: () => void;
}) {
  const notConfigured = error.code === 'not_configured' || error.code === 'secret_missing';
  const friendly = error instanceof Error ? error.message : error.message;

  return (
    <div class="state-panel error-panel" role="alert">
      <div class="state-panel__icon" aria-hidden="true">
        {notConfigured ? <Settings size={24} strokeWidth={1.7} /> : <WifiOff size={24} strokeWidth={1.7} />}
      </div>
      <div class="state-panel__copy">
        <p class="eyebrow">{notConfigured ? 'Connection needed' : 'Connection interrupted'}</p>
        <h2>{notConfigured ? 'Connect Navidrome to see your library.' : title}</h2>
        <p>{friendly}</p>
        <div class="state-panel__actions">
          <Link class="btn btn--primary" href="/settings">
            <Settings size={16} strokeWidth={1.9} aria-hidden="true" />
            Connection settings
          </Link>
          {onRetry && !notConfigured ? (
            <button class="btn btn--ghost" type="button" onClick={onRetry}>
              <RefreshCw size={16} strokeWidth={1.9} aria-hidden="true" />
              Try again
            </button>
          ) : null}
        </div>
      </div>
    </div>
  );
}

export function EmptyState({
  title,
  children,
  icon = 'search',
}: {
  title: string;
  children?: ComponentChildren;
  icon?: 'search' | 'music';
}) {
  return (
    <div class="empty-state">
      <div class="empty-state__icon" aria-hidden="true">
        {icon === 'search' ? <SearchX size={24} strokeWidth={1.6} /> : <AlertCircle size={24} strokeWidth={1.6} />}
      </div>
      <h2>{title}</h2>
      {children ? <p>{children}</p> : null}
    </div>
  );
}

export function Skeleton({ className = '' }: { className?: string }) {
  return <span class={`skeleton ${className}`} aria-hidden="true" />;
}

export function AlbumGridSkeleton({ count = 8 }: { count?: number }) {
  return (
    <div class="album-grid" aria-hidden="true">
      {Array.from({ length: count }).map((_, index) => (
        <div class="album-card album-card--skeleton" key={index}>
          <Skeleton className="skeleton--art" />
          <Skeleton className="skeleton--line skeleton--line-title" />
          <Skeleton className="skeleton--line skeleton--line-short" />
        </div>
      ))}
    </div>
  );
}

export function PageLoading({ label = 'Loading your library' }: { label?: string }) {
  return (
    <div class="page-loading" role="status" aria-live="polite">
      <div class="page-loading__head">
        <Skeleton className="skeleton--eyebrow" />
        <Skeleton className="skeleton--title" />
      </div>
      <AlbumGridSkeleton />
      <span class="sr-only">{label}</span>
    </div>
  );
}

export function DetailLoading({ label = 'Loading' }: { label?: string }) {
  return (
    <div class="detail-loading" role="status" aria-live="polite">
      <Skeleton className="skeleton--eyebrow" />
      <div class="detail-loading__body">
        <Skeleton className="skeleton--detail-art" />
        <div class="detail-loading__copy">
          <Skeleton className="skeleton--title" />
          <Skeleton className="skeleton--line" />
          <Skeleton className="skeleton--line skeleton--line-short" />
        </div>
      </div>
      <Skeleton className="skeleton--list" />
      <span class="sr-only">{label}</span>
    </div>
  );
}

export function friendlyError(error: unknown): { code: string; message: string } {
  if (error instanceof Error) {
    const candidate = error as Error & { code?: string };
    return { code: candidate.code ?? 'error', message: candidate.message };
  }
  return { code: 'error', message: errorMessage(error) };
}

export { errorMessage };
