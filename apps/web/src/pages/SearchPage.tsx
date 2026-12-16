import { useEffect, useRef, useState } from 'preact/hooks';
import { Loader2, Search, X } from 'lucide-preact';
import { apiGet } from '../api';
import {
  AlbumGrid,
  AlbumGridSkeleton,
  ArtistChip,
  EmptyState,
  ErrorState,
  SectionHeading,
  TrackList,
} from '../components';
import { pluralize } from '../format';
import { useDebouncedValue, usePageTitle, useResource } from '../hooks';
import type { SearchResults } from '../types';

export function SearchPage() {
  usePageTitle('Search');
  const [query, setQuery] = useState(() => new URLSearchParams(window.location.search).get('q') ?? '');
  const debounced = useDebouncedValue(query, 320);
  const settled = debounced.trim();
  const waiting = query.trim() !== settled;

  const resource = useResource(settled ? `search:${settled}` : null, (signal) =>
    apiGet<SearchResults>(`/api/library/search?q=${encodeURIComponent(settled)}`, signal),
  );

  const inputRef = useRef<HTMLInputElement>(null);

  useEffect(() => {
    const next = settled ? `/search?q=${encodeURIComponent(settled)}` : '/search';
    if (`${window.location.pathname}${window.location.search}` !== next) {
      window.history.replaceState({}, '', next);
    }
  }, [settled]);

  const clear = () => {
    setQuery('');
    inputRef.current?.focus();
  };

  const results = resource.data;
  const hasAny = results
    ? results.artists.length + results.albums.length + results.tracks.length > 0
    : false;

  return (
    <div class="page page--search">
      <header class="search-hero">
        <h1>Search</h1>
        <form class="search-field" role="search" onSubmit={(event) => event.preventDefault()}>
          <label class="sr-only" for="library-search">
            Search artists, albums and tracks
          </label>
          <span class="search-field__icon" aria-hidden="true">
            {waiting || resource.status === 'loading' ? (
              <Loader2 class="spin" size={21} strokeWidth={1.9} />
            ) : (
              <Search size={21} strokeWidth={1.9} />
            )}
          </span>
          <input
            id="library-search"
            ref={inputRef}
            type="search"
            name="q"
            value={query}
            onInput={(event) => setQuery((event.currentTarget as HTMLInputElement).value)}
            placeholder="Artist, album or track title"
            autoComplete="off"
            spellcheck={false}
            enterkeyhint="search"
          />
          {query ? (
            <button class="search-field__clear" type="button" onClick={clear} aria-label="Clear search">
              <X size={17} strokeWidth={2} aria-hidden="true" />
            </button>
          ) : null}
        </form>
      </header>

      {resource.status === 'error' && resource.error ? (
        <ErrorState error={resource.error} onRetry={resource.reload} />
      ) : !settled ? (
        <div class="search-empty">
          <span class="search-empty__mark" aria-hidden="true">
            <Search size={30} strokeWidth={1.4} />
          </span>
          <h2>Find something to play</h2>
          <p>Search artists, albums and tracks in your Navidrome library.</p>
        </div>
      ) : waiting || resource.status === 'loading' ? (
        <div class="search-loading" role="status" aria-live="polite">
          <AlbumGridSkeleton count={4} />
          <span class="sr-only">Searching your library</span>
        </div>
      ) : results && !hasAny ? (
        <EmptyState title={`Nothing matches “${settled}”.`}>
          Try a different spelling, or search for an artist or album you already have in Navidrome.
        </EmptyState>
      ) : results ? (
        <div class="search-results">
          {results.artists.length > 0 ? (
            <section class="search-section">
              <SectionHeading eyebrow="People" title={`Artists · ${results.artists.length}`} />
              <div class="artist-chip-grid">
                {results.artists.map((artist) => (
                  <ArtistChip key={artist.id} artist={artist} />
                ))}
              </div>
            </section>
          ) : null}

          {results.albums.length > 0 ? (
            <section class="search-section">
              <SectionHeading eyebrow="Records" title={`Albums · ${results.albums.length}`} />
              <AlbumGrid albums={results.albums} priorityCount={4} />
            </section>
          ) : null}

          {results.tracks.length > 0 ? (
            <section class="search-section">
              <SectionHeading
                eyebrow="Tracks"
                title={`${pluralize(results.tracks.length, 'track')} found`}
              />
              <TrackList tracks={results.tracks} numbering="sequence" showAlbum showArtwork />
            </section>
          ) : null}
        </div>
      ) : null}
    </div>
  );
}
