import { useEffect, useRef, useState } from 'preact/hooks';
import {
  ArrowLeft,
  CheckCircle2,
  ChevronDown,
  CircleAlert,
  Disc3,
  Download,
  FileText,
  KeyRound,
  Loader2,
  Music2,
  RefreshCw,
  Search,
  Trash2,
  UserRound,
  X,
} from 'lucide-preact';
import { apiGet, apiSend, errorMessage } from '../api';
import { EmptyState, PageIntro, SectionHeading } from '../components';
import { formatDuration, formatRuntime, initials, pluralize, toneFor } from '../format';
import { usePageTitle } from '../hooks';
import type {
  DownloadAlbumDetail,
  DownloadAlbumResult,
  DownloadArtistResult,
  DownloadJob,
  DownloadSearchResults,
  YouTubeAuthMode,
  YouTubeAuthSettings,
} from '../types';

const ACTIVE = new Set(['queued', 'downloading', 'processing', 'transferring', 'verifying', 'waiting_navidrome']);
const YOUTUBE_BROWSERS = ['chrome', 'safari', 'firefox', 'brave', 'edge'] as const;

const STATUS_LABEL: Record<string, string> = {
  queued: 'Queued',
  downloading: 'Downloading',
  processing: 'Processing',
  transferring: 'Transferring',
  verifying: 'Verifying',
  waiting_navidrome: 'Waiting for Navidrome',
  completed: 'Complete',
  incomplete: 'Incomplete in Navidrome',
  unverified: 'Not verified',
  partial: 'Partial',
  failed: 'Failed',
  cancelled: 'Cancelled',
  removed: 'Removed',
};

type SearchTab = 'albums' | 'artists' | 'tracks';
type JobAction = 'retry' | 'cancel' | 'remove';

function statusTone(status: string): string {
  if (status === 'completed') return 'ok';
  if (status === 'failed' || status === 'partial' || status === 'incomplete') return 'bad';
  if (status === 'unverified') return 'quiet';
  if (status === 'cancelled' || status === 'removed') return 'quiet';
  return 'active';
}

function releaseKind(album: Pick<DownloadAlbumResult, 'name' | 'trackCount'>): 'Single' | 'EP' | 'Album' {
  const name = album.name.toLowerCase();
  if (album.trackCount === 1 || /(^|\s)-\s*single\b|\bsingle\b/.test(name)) return 'Single';
  if (album.trackCount !== undefined && album.trackCount > 1 && album.trackCount <= 6 && /\bEP\b/.test(album.name)) return 'EP';
  return 'Album';
}

function ExternalArt({
  url,
  name,
  className = '',
}: {
  url?: string;
  name: string;
  className?: string;
}) {
  const [failed, setFailed] = useState(false);
  useEffect(() => setFailed(false), [url]);
  if (!url || failed) {
    return (
      <span class={`download-art download-art--fallback tone-${toneFor(name)} ${className}`} aria-hidden="true">
        <span>{initials(name)}</span>
      </span>
    );
  }
  return (
    <img
      class={`download-art ${className}`}
      src={url}
      alt=""
      loading="lazy"
      decoding="async"
      referrerpolicy="no-referrer"
      onError={() => setFailed(true)}
    />
  );
}

export function DownloadsPage() {
  usePageTitle('Downloads');
  const [query, setQuery] = useState('');
  const [tab, setTab] = useState<SearchTab>('albums');
  const [searching, setSearching] = useState(false);
  const [results, setResults] = useState<DownloadSearchResults | null>(null);
  const [searchError, setSearchError] = useState<string | null>(null);
  const [queuedIds, setQueuedIds] = useState<Record<string, string>>({});
  const [enqueuingId, setEnqueuingId] = useState<string | null>(null);
  const [actionErrors, setActionErrors] = useState<Record<string, string>>({});
  const inputRef = useRef<HTMLInputElement>(null);

  const [artistView, setArtistView] = useState<{ artist: DownloadArtistResult; albums: DownloadAlbumResult[] } | null>(null);
  const [artistLoading, setArtistLoading] = useState<string | null>(null);

  const [preview, setPreview] = useState<DownloadAlbumDetail | null>(null);
  const [previewSeed, setPreviewSeed] = useState<DownloadAlbumResult | null>(null);
  const [previewLoading, setPreviewLoading] = useState(false);
  const [previewError, setPreviewError] = useState<string | null>(null);

  const [jobs, setJobs] = useState<DownloadJob[]>([]);
  const [jobsError, setJobsError] = useState<string | null>(null);
  const [jobsLoaded, setJobsLoaded] = useState(false);
  const [busyJob, setBusyJob] = useState<string | null>(null);
  const [removeConfirm, setRemoveConfirm] = useState<string | null>(null);

  const [auth, setAuth] = useState<YouTubeAuthSettings | null>(null);
  const [authMode, setAuthMode] = useState<YouTubeAuthMode>('none');
  const [authBrowser, setAuthBrowser] = useState('chrome');
  const [cookiesText, setCookiesText] = useState('');
  const [cookiesFileName, setCookiesFileName] = useState('');
  const [authBusy, setAuthBusy] = useState(false);
  const [authMessage, setAuthMessage] = useState<{ ok: boolean; text: string } | null>(null);

  useEffect(() => {
    let active = true;
    apiGet<YouTubeAuthSettings>('/api/settings/youtube')
      .then((data) => {
        if (!active) return;
        setAuth(data);
        setAuthMode(data.mode);
        setAuthBrowser(data.browser ?? 'chrome');
      })
      .catch((error) => {
        if (active) setAuthMessage({ ok: false, text: errorMessage(error) });
      });
    return () => {
      active = false;
    };
  }, []);

  useEffect(() => {
    let active = true;
    const load = async () => {
      try {
        const data = await apiGet<DownloadJob[]>('/api/downloads/jobs');
        if (!active) return;
        setJobs(data);
        setJobsError(null);
      } catch (error) {
        if (!active) return;
        setJobsError(errorMessage(error));
      } finally {
        if (active) setJobsLoaded(true);
      }
    };
    void load();
    const timer = window.setInterval(() => void load(), 2000);
    return () => {
      active = false;
      window.clearInterval(timer);
    };
  }, []);

  const previewOpen = previewLoading || previewError !== null || preview !== null || previewSeed !== null;
  const seed = preview ?? previewSeed;

  function closePreview() {
    setPreview(null);
    setPreviewSeed(null);
    setPreviewError(null);
    setPreviewLoading(false);
  }

  async function openAlbum(album: DownloadAlbumResult) {
    setPreviewSeed(album);
    setPreview(null);
    setPreviewError(null);
    setPreviewLoading(true);
    try {
      const detail = await apiGet<DownloadAlbumDetail>(`/api/downloads/albums/${encodeURIComponent(album.collectionId)}`);
      setPreview(detail);
      setPreviewSeed(null);
    } catch (error) {
      setPreviewError(errorMessage(error));
    } finally {
      setPreviewLoading(false);
    }
  }

  async function openArtist(artist: DownloadArtistResult) {
    setArtistLoading(artist.artistId);
    setSearchError(null);
    setActionErrors({});
    try {
      const albums = await apiGet<DownloadAlbumResult[]>(`/api/downloads/artists/${encodeURIComponent(artist.artistId)}`);
      setArtistView({ artist, albums });
      closePreview();
    } catch (error) {
      setSearchError(errorMessage(error));
    } finally {
      setArtistLoading(null);
    }
  }

  async function handleSearch(event: Event) {
    event.preventDefault();
    const term = query.trim();
    if (!term || searching) return;
    setSearching(true);
    setSearchError(null);
    setActionErrors({});
    setArtistView(null);
    closePreview();
    try {
      const data = await apiGet<DownloadSearchResults>(
        `/api/downloads/search?q=${encodeURIComponent(term)}&type=${tab}`,
      );
      setResults(data);
    } catch (error) {
      setSearchError(errorMessage(error));
      setResults(null);
    } finally {
      setSearching(false);
    }
  }

  function changeTab(nextTab: SearchTab) {
    setTab(nextTab);
    setResults(null);
    setArtistView(null);
    setActionErrors({});
    setSearchError(null);
    closePreview();
  }

  async function handleDownload(album: DownloadAlbumResult) {
    if (enqueuingId) return;
    setEnqueuingId(album.collectionId);
    setActionErrors((current) => {
      const next = { ...current };
      delete next[album.collectionId];
      return next;
    });
    try {
      const job = await apiSend<DownloadJob>('POST', '/api/downloads/album', album);
      setQueuedIds((current) => ({ ...current, [album.collectionId]: job.id }));
      setJobs((current) => [job, ...current.filter((existing) => existing.id !== job.id)]);
    } catch (error) {
      setActionErrors((current) => ({ ...current, [album.collectionId]: errorMessage(error) }));
    } finally {
      setEnqueuingId(null);
    }
  }

  async function handleJobAction(job: DownloadJob, action: JobAction) {
    if (busyJob) return;
    setBusyJob(job.id);
    setJobsError(null);
    try {
      const updated = await apiSend<DownloadJob>(
        'POST',
        `/api/downloads/jobs/${encodeURIComponent(job.id)}/${action}`,
      );
      setJobs((current) => current.map((item) => (item.id === updated.id ? updated : item)));
      setRemoveConfirm(null);
    } catch (error) {
      setJobsError(errorMessage(error));
    } finally {
      setBusyJob(null);
    }
  }

  async function handleCookiesFile(event: Event) {
    const input = event.currentTarget as HTMLInputElement;
    const file = input.files?.[0];
    setAuthMessage(null);
    if (!file) {
      setCookiesText('');
      setCookiesFileName('');
      return;
    }
    if (file.size > 2 * 1024 * 1024) {
      setAuthMessage({ ok: false, text: 'That cookies file is larger than 2 MB.' });
      setCookiesText('');
      setCookiesFileName('');
      return;
    }
    const text = await file.text();
    setCookiesText(text);
    setCookiesFileName(file.name);
  }

  async function handleSaveAuth(event: Event) {
    event.preventDefault();
    if (authBusy) return;
    setAuthMessage(null);
    if (authMode === 'cookies' && !cookiesText && !auth?.cookiesConfigured) {
      setAuthMessage({ ok: false, text: 'Choose a cookies.txt file exported from a signed-in browser.' });
      return;
    }
    setAuthBusy(true);
    try {
      const updated = await apiSend<YouTubeAuthSettings>('PUT', '/api/settings/youtube', {
        mode: authMode,
        ...(authMode === 'browser' ? { browser: authBrowser } : {}),
        ...(authMode === 'cookies' && cookiesText ? { cookiesText } : {}),
      });
      setAuth(updated);
      setAuthMode(updated.mode);
      setAuthBrowser(updated.browser ?? 'chrome');
      setCookiesText('');
      setCookiesFileName('');
      setAuthMessage({ ok: true, text: 'YouTube access saved. Retry the failed download.' });
    } catch (error) {
      setAuthMessage({ ok: false, text: errorMessage(error) });
    } finally {
      setAuthBusy(false);
    }
  }

  async function handleRemoveCookies() {
    if (authBusy) return;
    setAuthBusy(true);
    setAuthMessage(null);
    try {
      const updated = await apiSend<YouTubeAuthSettings>('DELETE', '/api/settings/youtube/cookies');
      setAuth(updated);
      setAuthMode(updated.mode);
      setCookiesText('');
      setCookiesFileName('');
      setAuthMessage({ ok: true, text: 'Saved YouTube cookies were removed from Keychain.' });
    } catch (error) {
      setAuthMessage({ ok: false, text: errorMessage(error) });
    } finally {
      setAuthBusy(false);
    }
  }

  const authSummary =
    !auth
      ? 'Loading access settings…'
      : auth.mode === 'browser'
        ? `Using cookies from ${auth.browser ?? 'browser'}`
        : auth.mode === 'cookies'
          ? auth.cookiesConfigured
            ? 'Using a cookies.txt file stored in Keychain'
            : 'Cookies file needed'
          : 'Not configured — age-restricted videos are skipped automatically';

  const activeJobs = jobs.filter((job) => ACTIVE.has(job.status)).length;
  const currentArtistLoading = artistLoading !== null;

  return (
    <div class="page page--downloads">
      <PageIntro
        eyebrow="Bring it home"
        title="Downloads"
        note="Find an album, check its track list, then download and process it on this Mac. Only a complete, verified album is published into Navidrome."
      >
        <span class="count-pill">
          {activeJobs > 0 ? `${pluralize(activeJobs, 'download')} active` : 'Queue idle'}
        </span>
      </PageIntro>

      <section class="download-search" aria-label="Search for albums to download">
        <div class="download-tabs" role="tablist" aria-label="Search type">
          {(['albums', 'artists', 'tracks'] as SearchTab[]).map((value) => (
            <button
              key={value}
              type="button"
              role="tab"
              aria-selected={tab === value}
              class={`download-tab${tab === value ? ' is-active' : ''}`}
              onClick={() => changeTab(value)}
            >
              {value === 'albums' ? <Disc3 size={15} strokeWidth={1.8} aria-hidden="true" /> : value === 'artists' ? <UserRound size={15} strokeWidth={1.8} aria-hidden="true" /> : <Music2 size={15} strokeWidth={1.8} aria-hidden="true" />}
              {value === 'albums' ? 'Albums' : value === 'artists' ? 'Artists' : 'Tracks'}
            </button>
          ))}
        </div>
        <form class="download-search__form" role="search" onSubmit={handleSearch}>
          <div class="download-search__field">
            <span class="download-search__icon" aria-hidden="true">
              {searching ? <Loader2 class="spin" size={20} /> : <Search size={20} strokeWidth={1.9} />}
            </span>
            <input
              id="download-query"
              ref={inputRef}
              type="search"
              placeholder={tab === 'artists' ? 'Search for an artist' : tab === 'tracks' ? 'Search for a track or artist' : 'Search for an album or artist'}
              value={query}
              onInput={(event) => setQuery((event.currentTarget as HTMLInputElement).value)}
              autoComplete="off"
              spellcheck={false}
            />
            {query ? (
              <button
                type="button"
                class="search-field__clear"
                aria-label="Clear album search"
                onClick={() => {
                  setQuery('');
                  setResults(null);
                  setArtistView(null);
                  closePreview();
                  inputRef.current?.focus();
                }}
              >
                <X size={17} strokeWidth={2} aria-hidden="true" />
              </button>
            ) : null}
          </div>
          <button class="btn btn--primary download-search__submit" type="submit" disabled={searching || !query.trim()}>
            {searching ? 'Searching…' : 'Search'}
          </button>
        </form>
        <p class="download-search__hint">
          You always see the release type and full track list before starting a download. Audio becomes MP3 320 kbps
          with tags and embedded artwork, then goes through staging and checksum verification.
        </p>
      </section>

      <details class="youtube-auth">
        <summary class="youtube-auth__summary">
          <span class="youtube-auth__icon" aria-hidden="true">
            <KeyRound size={17} strokeWidth={1.8} />
          </span>
          <span class="youtube-auth__summary-copy">
            <strong>YouTube access</strong>
            <small>{authSummary}</small>
          </span>
          <ChevronDown class="youtube-auth__chevron" size={18} strokeWidth={1.8} aria-hidden="true" />
        </summary>
        <form class="youtube-auth__body" onSubmit={handleSaveAuth}>
          <p class="youtube-auth__intro">
            YouTube sometimes asks for a signed-in session or age verification. Use cookies from a browser already
            signed in to YouTube, or import a Netscape <code>cookies.txt</code> export. With authentication saved,
            age-restricted results are allowed; without it, the worker skips them and tries the next result
            automatically.
          </p>
          <div class="field-row youtube-auth__row">
            <div class="field">
              <label for="yt-mode">How should yt-dlp authenticate?</label>
              <select
                id="yt-mode"
                value={authMode}
                onChange={(event) => {
                  setAuthMode((event.currentTarget as HTMLSelectElement).value as YouTubeAuthMode);
                  setAuthMessage(null);
                }}
                disabled={authBusy}
              >
                <option value="none">No authentication (skip restricted videos)</option>
                <option value="browser">Cookies from a browser</option>
                <option value="cookies">cookies.txt file</option>
              </select>
            </div>
            {authMode === 'browser' ? (
              <div class="field">
                <label for="yt-browser">Browser</label>
                <select
                  id="yt-browser"
                  value={authBrowser}
                  onChange={(event) => {
                    setAuthBrowser((event.currentTarget as HTMLSelectElement).value);
                    setAuthMessage(null);
                  }}
                  disabled={authBusy}
                >
                  {YOUTUBE_BROWSERS.map((browser) => (
                    <option value={browser} key={browser}>
                      {browser[0].toUpperCase() + browser.slice(1)}
                    </option>
                  ))}
                </select>
              </div>
            ) : null}
          </div>
          {authMode === 'cookies' ? (
            <div class="youtube-auth__cookies">
              <label class="youtube-auth__file">
                <FileText size={16} strokeWidth={1.8} aria-hidden="true" />
                <span>{cookiesFileName || 'Choose cookies.txt'}</span>
                <input type="file" accept=".txt,text/plain" onChange={(event) => void handleCookiesFile(event)} disabled={authBusy} />
              </label>
              <p class="field__help">
                Export only <code>youtube.com</code> cookies with a “Get cookies.txt LOCALLY” extension. The file is
                stored in macOS Keychain, never in SQLite or logs.
                {auth?.cookiesConfigured ? ' Cookies are already saved; choose a new file only to replace them.' : ''}
              </p>
            </div>
          ) : null}
          {authMessage ? (
            <div class={`form-feedback${authMessage.ok ? ' form-feedback--ok' : ' form-feedback--error'}`} role={authMessage.ok ? 'status' : 'alert'}>
              {authMessage.ok ? (
                <CheckCircle2 size={18} strokeWidth={1.9} aria-hidden="true" />
              ) : (
                <CircleAlert size={18} strokeWidth={1.9} aria-hidden="true" />
              )}
              <div><span>{authMessage.text}</span></div>
            </div>
          ) : null}
          <div class="form-actions youtube-auth__actions">
            <button class="btn btn--ghost btn--small" type="submit" disabled={authBusy}>
              {authBusy ? <Loader2 class="spin" size={15} aria-hidden="true" /> : <KeyRound size={15} aria-hidden="true" />}
              {authBusy ? 'Saving…' : 'Save YouTube access'}
            </button>
            {auth?.cookiesConfigured ? (
              <button class="btn btn--ghost btn--small" type="button" disabled={authBusy} onClick={() => void handleRemoveCookies()}>
                <Trash2 size={14} aria-hidden="true" />
                Remove saved cookies
              </button>
            ) : null}
          </div>
        </form>
      </details>

      {searchError ? (
        <div class="form-feedback form-feedback--error" role="alert">
          <CircleAlert size={19} strokeWidth={1.9} aria-hidden="true" />
          <div>
            <strong>Album search failed</strong>
            <span>{searchError}</span>
          </div>
        </div>
      ) : null}

      {previewOpen ? (
        <section class="download-preview" aria-label="Album details">
          <button type="button" class="back-link download-preview__back" onClick={closePreview}>
            <ArrowLeft size={16} strokeWidth={1.8} aria-hidden="true" />
            Back to results
          </button>
          {previewLoading && seed ? (
            <div class="download-preview__loading" role="status" aria-live="polite">
              <div class="download-preview__art"><ExternalArt url={seed.artworkUrl} name={seed.name} /></div>
              <div>
                <p class="eyebrow">Loading track list</p>
                <h2>{seed.name}</h2>
                <p class="download-preview__artist">{seed.artist}</p>
                <span class="skeleton skeleton--line" />
              </div>
            </div>
          ) : previewError ? (
            <div class="form-feedback form-feedback--error" role="alert">
              <CircleAlert size={19} strokeWidth={1.9} aria-hidden="true" />
              <div>
                <strong>Could not load this album</strong>
                <span>{previewError}</span>
              </div>
            </div>
          ) : preview ? (
            <>
              <header class="download-preview__head">
                <div class="download-preview__art">
                  <ExternalArt url={preview.artworkUrl} name={preview.name} />
                </div>
                <div class="download-preview__copy">
                  <p class="eyebrow">{releaseKind(preview)}</p>
                  <h2>{preview.name}</h2>
                  <p class="download-preview__artist">{preview.artist}</p>
                  <div class="meta-chips">
                    <span>{releaseKind(preview)}</span>
                    {preview.year ? <span>{preview.year}</span> : null}
                    <span>{pluralize(preview.tracks.length, 'track')}</span>
                    <span>{formatRuntime(preview.totalDuration)}</span>
                  </div>
                  <div class="collection-actions">
                    <button
                      type="button"
                      class={`btn btn--primary${queuedIds[preview.collectionId] ? ' is-queued' : ''}`}
                      disabled={enqueuingId === preview.collectionId || Boolean(queuedIds[preview.collectionId])}
                      onClick={() => void handleDownload(preview)}
                    >
                      {enqueuingId === preview.collectionId ? (
                        <Loader2 class="spin" size={16} aria-hidden="true" />
                      ) : queuedIds[preview.collectionId] ? (
                        <CheckCircle2 size={16} strokeWidth={2} aria-hidden="true" />
                      ) : (
                        <Download size={16} strokeWidth={1.9} aria-hidden="true" />
                      )}
                      {enqueuingId === preview.collectionId ? 'Adding…' : queuedIds[preview.collectionId] ? 'In queue' : `Download ${releaseKind(preview).toLowerCase()}`}
                    </button>
                  </div>
                  {actionErrors[preview.collectionId] ? (
                    <p class="download-preview__error" role="alert">{actionErrors[preview.collectionId]}</p>
                  ) : null}
                </div>
              </header>
              <div class="download-preview__tracks">
                <h3>Track list</h3>
                <ol class="preview-tracks">
                  {preview.tracks.map((track, index) => (
                    <li key={`${track.discNumber}-${track.trackNumber}-${index}`}>
                      <span class="preview-tracks__number">{String(track.trackNumber).padStart(2, '0')}</span>
                      <span class="preview-tracks__title">
                        <strong>{track.title}</strong>
                        <small>
                          {track.artist}
                          {track.discNumber > 1 ? ` · Disc ${track.discNumber}` : ''}
                        </small>
                      </span>
                      <span class="preview-tracks__time">{formatDuration(track.duration)}</span>
                    </li>
                  ))}
                </ol>
                <p class="download-preview__note">
                  Nothing is downloaded until you press the button above. The worker processes every track and
                  publishes only the complete, verified album.
                </p>
              </div>
            </>
          ) : null}
        </section>
      ) : artistView ? (
        <section class="download-results" aria-label="Artist releases">
          <button type="button" class="back-link download-preview__back" onClick={() => setArtistView(null)}>
            <ArrowLeft size={16} strokeWidth={1.8} aria-hidden="true" />
            Back to artists
          </button>
          <SectionHeading eyebrow={artistView.artist.genre || 'Artist'} title={artistView.artist.name}>
            {artistView.albums.length > 0 ? `${pluralize(artistView.albums.length, 'release')} · choose one to see its track list` : 'No releases found'}
          </SectionHeading>
          {artistView.albums.length > 0 ? (
            <div class="download-grid">
              {artistView.albums.map((album) => (
                <DownloadAlbumCard key={album.collectionId} album={album} onOpen={() => void openAlbum(album)} />
              ))}
            </div>
          ) : (
            <EmptyState title="No albums listed for this artist." />
          )}
        </section>
      ) : results ? (
        <section class="download-results" aria-label="Search results">
          {tab === 'albums' ? (
            <>
              <SectionHeading eyebrow="Catalogue" title={results.albums.length > 0 ? `${results.albums.length} releases found` : 'No releases found'} />
              {results.albums.length === 0 ? (
                <EmptyState title="Nothing matched that search.">Try the artist and album name together, or check the spelling.</EmptyState>
              ) : (
                <div class="download-grid">
                  {results.albums.map((album) => (
                    <DownloadAlbumCard key={album.collectionId} album={album} onOpen={() => void openAlbum(album)} />
                  ))}
                </div>
              )}
            </>
          ) : null}
          {tab === 'artists' ? (
            <>
              <SectionHeading eyebrow="Catalogue" title={results.artists.length > 0 ? `${results.artists.length} artists found` : 'No artists found'} />
              {results.artists.length === 0 ? (
                <EmptyState title="Nothing matched that artist.">Try another spelling or search by album instead.</EmptyState>
              ) : (
                <div class="download-artist-grid">
                  {results.artists.map((artist) => (
                    <button
                      key={artist.artistId}
                      type="button"
                      class="download-artist-card"
                      disabled={currentArtistLoading}
                      onClick={() => void openArtist(artist)}
                    >
                      <span class={`download-artist-card__portrait tone-${toneFor(artist.name)}`} aria-hidden="true">
                        <span>{artistLoading === artist.artistId ? <Loader2 class="spin" size={28} /> : initials(artist.name)}</span>
                      </span>
                      <strong>{artist.name}</strong>
                      <small>{artist.genre || 'Artist'}</small>
                    </button>
                  ))}
                </div>
              )}
            </>
          ) : null}
          {tab === 'tracks' ? (
            <>
              <SectionHeading eyebrow="Catalogue" title={results.tracks.length > 0 ? `${results.tracks.length} tracks found` : 'No tracks found'}>
                Choose a track to open its album and see the full track list.
              </SectionHeading>
              {results.tracks.length === 0 ? (
                <EmptyState title="Nothing matched that track.">Try another spelling or search by album instead.</EmptyState>
              ) : (
                <div class="download-track-list">
                  {results.tracks.map((track) => (
                    <button
                      key={`${track.trackId}-${track.collectionId}`}
                      type="button"
                      class="download-track-row"
                      onClick={() =>
                        void openAlbum({
                          collectionId: track.collectionId,
                          name: track.album,
                          artist: track.artist,
                          artworkUrl: track.artworkUrl,
                          year: track.year,
                        })
                      }
                    >
                      <span class="download-track-row__art"><ExternalArt url={track.artworkUrl} name={track.album} /></span>
                      <span class="download-track-row__copy">
                        <strong>{track.title}</strong>
                        <small>{track.artist} · {track.album}</small>
                      </span>
                      <span class="download-track-row__time">{formatDuration(track.duration)}</span>
                      <span class="download-track-row__arrow" aria-hidden="true">View album</span>
                    </button>
                  ))}
                </div>
              )}
            </>
          ) : null}
        </section>
      ) : null}

      <section class="download-activity" aria-label="Download queue">
        <SectionHeading eyebrow="Pipeline" title="Queue & activity">
          Processing, upload, verification and Navidrome indexing all appear here.
        </SectionHeading>
        {jobsError ? (
          <div class="form-feedback form-feedback--error" role="alert">
            <CircleAlert size={19} strokeWidth={1.9} aria-hidden="true" />
            <div><strong>Could not refresh the queue</strong><span>{jobsError}</span></div>
          </div>
        ) : null}
        {!jobsLoaded ? (
          <div class="download-jobs">
            {Array.from({ length: 2 }).map((_, index) => (
              <div class="download-job download-job--skeleton" key={index}>
                <span class="skeleton download-job__art" />
                <div class="download-job__skeleton-lines">
                  <span class="skeleton skeleton--line skeleton--line-title" />
                  <span class="skeleton skeleton--line skeleton--line-short" />
                </div>
              </div>
            ))}
          </div>
        ) : jobs.length === 0 ? (
          <EmptyState title="Nothing downloading yet." icon="music">
            Search for an album above and open it to see its track list. You can leave the app open while the queue works.
          </EmptyState>
        ) : (
          <div class="download-jobs">
            {jobs.map((job) => {
              const active = ACTIVE.has(job.status);
              const busy = busyJob === job.id;
              const confirming = removeConfirm === job.id;
              return (
                <article class={`download-job download-job--${statusTone(job.status)}`} key={job.id}>
                  <div class="download-job__art"><ExternalArt url={job.coverUrl} name={job.album} /></div>
                  <div class="download-job__body">
                    <div class="download-job__head">
                      <div class="download-job__title">
                        <h3>{job.album}</h3>
                        <p>{job.artist}<span> · {pluralize(job.tracks.length, 'track')}</span></p>
                      </div>
                      <span class={`job-status job-status--${statusTone(job.status)}`}>
                        {active ? <span class="status-dot status-dot--warn" aria-hidden="true" /> : null}
                        {STATUS_LABEL[job.status] ?? job.status}
                      </span>
                    </div>
                    <div class="download-job__progress" aria-hidden="true">
                      <span style={{ width: `${Math.min(100, Math.max(0, job.progress))}%` }} />
                    </div>
                    <p class="download-job__step">{job.step}</p>
                    {job.error ? <p class="download-job__error">{job.error}</p> : null}
                    {job.publishedPath && job.status === 'completed' ? (
                      <p class="download-job__published">
                        <CheckCircle2 size={13} strokeWidth={2} aria-hidden="true" />
                        Published to <code>{job.publishedPath}</code>
                      </p>
                    ) : null}
                    {confirming ? (
                      <div class="download-job__confirm" role="alertdialog" aria-label="Remove downloaded album">
                        <p>Remove “{job.album}” from the Navidrome library? This deletes the album folder published by this download and triggers a rescan. It cannot be undone.</p>
                        <div class="confirm-remove__actions">
                          <button type="button" class="btn btn--danger btn--small" disabled={busy} onClick={() => void handleJobAction(job, 'remove')}>
                            {busy ? <Loader2 class="spin" size={14} aria-hidden="true" /> : <Trash2 size={14} aria-hidden="true" />}
                            {busy ? 'Removing…' : 'Remove from library'}
                          </button>
                          <button type="button" class="btn btn--ghost btn--small" disabled={busy} onClick={() => setRemoveConfirm(null)}>Cancel</button>
                        </div>
                      </div>
                    ) : null}
                  </div>
                  <div class="download-job__actions">
                    {active ? (
                      <button type="button" class="btn btn--ghost btn--small" disabled={busy} onClick={() => void handleJobAction(job, 'cancel')}>
                        {busy ? <Loader2 class="spin" size={14} aria-hidden="true" /> : <X size={14} aria-hidden="true" />}Cancel
                      </button>
                    ) : job.status === 'failed' || job.status === 'cancelled' || job.status === 'partial' ? (
                      <button type="button" class="btn btn--ghost btn--small" disabled={busy} onClick={() => void handleJobAction(job, 'retry')}>
                        {busy ? <Loader2 class="spin" size={14} aria-hidden="true" /> : <RefreshCw size={14} aria-hidden="true" />}Retry
                      </button>
                    ) : job.status === 'completed' && !confirming ? (
                      <button type="button" class="btn btn--ghost btn--small" onClick={() => setRemoveConfirm(job.id)}>
                        <Trash2 size={14} aria-hidden="true" />Remove album
                      </button>
                    ) : null}
                  </div>
                </article>
              );
            })}
          </div>
        )}
      </section>
    </div>
  );
}

function DownloadAlbumCard({ album, onOpen }: { album: DownloadAlbumResult; onOpen: () => void }) {
  const kind = releaseKind(album);
  return (
    <button type="button" class="download-card download-card--select" onClick={onOpen} aria-label={`Open ${album.name} by ${album.artist}`}>
      <span class="download-card__art">
        <ExternalArt url={album.artworkUrl} name={album.name} />
        <span class={`release-badge release-badge--${kind.toLowerCase()}`}>{kind}</span>
      </span>
      <span class="download-card__copy">
        <strong title={album.name}>{album.name}</strong>
        <span class="download-card__artist">{album.artist}</span>
        <span class="meta-line">{[album.year ? String(album.year) : null, album.trackCount ? pluralize(album.trackCount, 'track') : null].filter(Boolean).join(' · ')}</span>
      </span>
      <span class="download-card__open">View tracks</span>
    </button>
  );
}
