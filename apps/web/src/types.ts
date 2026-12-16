export interface ServerInfo {
  serverVersion?: string;
  apiVersion?: string;
  kind?: string;
  openSubsonic: boolean;
}

export interface ArtistSummary {
  id: string;
  name: string;
  albumCount?: number;
  coverArt?: string;
  starred?: boolean;
}

export interface AlbumSummary {
  id: string;
  name: string;
  artist?: string;
  artistId?: string;
  coverArt?: string;
  year?: number;
  songCount?: number;
  duration?: number;
  genre?: string;
  created?: string;
  playCount?: number;
  starred?: boolean;
}

export interface Track {
  id: string;
  title: string;
  artist?: string;
  artistId?: string;
  album?: string;
  albumId?: string;
  coverArt?: string;
  duration?: number;
  track?: number;
  discNumber?: number;
  year?: number;
  genre?: string;
  bitRate?: number;
  suffix?: string;
  contentType?: string;
  playCount?: number;
  starred?: boolean;
}

export interface ArtistDetail extends ArtistSummary {
  albums: AlbumSummary[];
  topTracks?: Track[];
  biography?: string;
  similarArtists?: ArtistSummary[];
}

export interface ArtistPhotoCandidate {
  source: string;
  label: string;
}

export interface ArtistPhotoOptions {
  selected: 'automatic' | 'spotify' | 'deezer' | 'wikipedia' | 'custom' | string;
  customUrl?: string;
  candidates: ArtistPhotoCandidate[];
  spotifyConfigured: boolean;
  onlineEnabled: boolean;
}

export interface AlbumDetail extends AlbumSummary {
  tracks: Track[];
  completeness?: AlbumCompleteness;
}

export interface AlbumCompleteness {
  status: 'complete' | 'incomplete' | 'unverified' | string;
  reason: string;
  canonicalCollectionId?: string | null;
  catalogAlbum?: DownloadAlbumResult | null;
  ownedTrackCount: number;
  expectedTrackCount: number;
  missingTracks: DownloadTrack[];
  checkedAt?: string | null;
}

export interface IntegrityAlbum extends AlbumSummary {
  completeness: AlbumCompleteness;
}

export interface LibraryIntegrity {
  total: number;
  complete: number;
  incomplete: number;
  unverified: number;
  albums: IntegrityAlbum[];
}

export interface PlaylistSummary {
  id: string;
  name: string;
  comment?: string;
  owner?: string;
  songCount?: number;
  duration?: number;
  public?: boolean;
  coverArt?: string;
  changed?: string;
}

export interface PlaylistDetail extends PlaylistSummary {
  tracks: Track[];
}

export interface SearchResults {
  query: string;
  artists: ArtistSummary[];
  albums: AlbumSummary[];
  tracks: Track[];
}

export interface LibraryOverview {
  newest: AlbumSummary[];
  frequent: AlbumSummary[];
  recent: AlbumSummary[];
  artists: ArtistSummary[];
}

export interface ConnectionErrorInfo {
  code: string;
  message: string;
}

export interface ConnectionStatus {
  configured: boolean;
  connected: boolean;
  baseUrl?: string | null;
  username?: string | null;
  passwordConfigured: boolean;
  server?: ServerInfo;
  error?: ConnectionErrorInfo;
}

export interface TestResponse {
  ok: boolean;
  server?: ServerInfo;
  error?: ConnectionErrorInfo;
}

export interface Preferences {
  externalArtistImages: boolean;
}

export interface SpotifyPhotoSettings {
  configured: boolean;
}

export interface PhotoProviderTestResponse {
  ok: boolean;
  message?: string;
}

export interface NavidromeSettings {
  baseUrl?: string | null;
  username?: string | null;
  passwordConfigured: boolean;
}

export interface SftpConfig {
  host: string;
  port: number;
  username: string;
  libraryPath: string;
  stagingPath: string;
}

export interface SftpKeyInfo {
  publicKey: string;
  fingerprint: string;
}

export interface SftpSettings {
  config?: SftpConfig | null;
  key?: SftpKeyInfo | null;
  hostKeyFingerprint?: string;
}

export interface SftpTestInfo {
  hostKeyFingerprint: string;
  hostKeyNewlyPinned: boolean;
  libraryPath: string;
  libraryPathResolved: string;
  stagingPath: string;
  stagingPathResolved: string;
  libraryEntries: number;
}

export interface SftpTestResponse {
  ok: boolean;
  info?: SftpTestInfo;
  error?: ConnectionErrorInfo;
}

export type RepeatMode = 'off' | 'all' | 'one';

export interface PlayerSnapshot {
  queue: Track[];
  index: number;
  position: number;
  volume: number;
  shuffle: boolean;
  repeat: RepeatMode;
}

export type PlaybackEventName = 'play' | 'complete' | 'skip';

export interface DiscoverSuggestion extends DownloadAlbumResult {
  status: 'missing' | 'incomplete' | 'downloading' | string;
  reason: string;
  libraryAlbumId?: string | null;
  missingTrackCount?: number;
}

export interface DiscoverSection {
  id: string;
  eyebrow: string;
  title: string;
  note: string;
  albums: AlbumSummary[];
  artists: ArtistSummary[];
  tracks: Track[];
  suggestions?: DiscoverSuggestion[];
}

export interface DiscoverResult {
  personalized: boolean;
  topGenres: string[];
  sections: DiscoverSection[];
}

export type YouTubeAuthMode = 'none' | 'browser' | 'cookies';

export interface YouTubeAuthSettings {
  mode: YouTubeAuthMode;
  browser?: string;
  cookiesConfigured: boolean;
}

export interface DownloadAlbumResult {
  collectionId: string;
  name: string;
  artist: string;
  artworkUrl: string;
  year?: number;
  trackCount?: number;
  genre?: string;
}

export interface DownloadArtistResult {
  artistId: string;
  name: string;
  genre: string;
}

export interface DownloadTrackResult {
  trackId: string;
  title: string;
  artist: string;
  album: string;
  collectionId: string;
  artworkUrl: string;
  year?: number;
  duration: number;
}

export interface DownloadSearchResults {
  albums: DownloadAlbumResult[];
  artists: DownloadArtistResult[];
  tracks: DownloadTrackResult[];
}

export interface DownloadTrack {
  title: string;
  artist: string;
  trackNumber: number;
  discNumber: number;
  duration: number;
}

export interface DownloadAlbumDetail extends DownloadAlbumResult {
  tracks: DownloadTrack[];
  totalDuration: number;
}

export type DownloadStatus =
  | 'queued'
  | 'downloading'
  | 'processing'
  | 'transferring'
  | 'verifying'
  | 'waiting_navidrome'
  | 'completed'
  | 'incomplete'
  | 'unverified'
  | 'partial'
  | 'failed'
  | 'cancelled'
  | 'removed';

export interface DownloadJob {
  id: string;
  artist: string;
  album: string;
  year?: number;
  coverUrl: string;
  tracks: DownloadTrack[];
  collectionId?: string | null;
  replacesAlbumId?: string | null;
  status: DownloadStatus;
  progress: number;
  step: string;
  error?: string;
  publishedPath?: string;
  createdAt: string;
  updatedAt: string;
}
