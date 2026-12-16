import { apiGet } from '../api';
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
import { usePageTitle, useResource } from '../hooks';
import type { DiscoverResult } from '../types';

export function DiscoverPage() {
  usePageTitle('Discover');
  const resource = useResource('discover', (signal) => apiGet<DiscoverResult>('/api/discover', signal));

  return (
    <div class="page page--discover">
      <PageIntro
        eyebrow=""
        title="Discover"
        note={
          resource.data?.personalized
            ? 'Recommendations shaped by what you listen to.'
            : 'Recommendations from your library. Play a few tracks to personalise them.'
        }
      >
        {resource.data?.personalized ? <span class="count-pill">Personalised</span> : null}
      </PageIntro>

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
          {resource.data.sections.map((section) => (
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
          ))}
        </div>
      )}
    </div>
  );
}
