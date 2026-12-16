import { invoke } from '@tauri-apps/api/core';
import { ApiError } from './errors';

export function isTauriRuntime(): boolean {
  return typeof window !== 'undefined' && '__TAURI_INTERNALS__' in window;
}

interface InvokeError {
  status?: number;
  code?: string;
  message?: string;
}

function aborted(): DOMException {
  return new DOMException('The operation was aborted.', 'AbortError');
}

function decodeSegment(value: string): string {
  try {
    return decodeURIComponent(value);
  } catch {
    return value;
  }
}

/**
 * Translate the existing REST-shaped frontend calls into Tauri commands. This
 * keeps every page unchanged while the desktop app avoids a localhost server.
 */
export async function invokeApi<T>(
  method: string,
  path: string,
  body: unknown,
  signal?: AbortSignal,
): Promise<T> {
  if (signal?.aborted) throw aborted();
  const url = new URL(path, 'http://shhhhify.local');
  const route = url.pathname;
  const verb = method.toUpperCase();

  let command: string;
  let args: Record<string, unknown> = {};

  if (route === '/api/settings/navidrome') {
    if (verb === 'GET') command = 'get_navidrome_settings';
    else if (verb === 'PUT') {
      command = 'save_navidrome_settings';
      args = { input: body };
    } else if (verb === 'DELETE') command = 'delete_navidrome_settings';
    else throw new ApiError(405, 'method_not_allowed', 'Method not allowed.');
  } else if (route === '/api/settings/navidrome/test' && verb === 'POST') {
    command = 'test_navidrome_settings';
    args = { input: body };
  } else if (route === '/api/navidrome/status' && verb === 'GET') {
    command = 'navidrome_status';
  } else if (route === '/api/settings/preferences') {
    if (verb === 'GET') command = 'get_preferences';
    else if (verb === 'PUT') {
      command = 'save_preferences';
      args = { input: body };
    } else throw new ApiError(405, 'method_not_allowed', 'Method not allowed.');
  } else if (route === '/api/settings/artist-photos/spotify') {
    if (verb === 'GET') command = 'get_spotify_photo_settings';
    else if (verb === 'PUT') {
      command = 'save_spotify_photo_settings';
      args = { input: body };
    } else if (verb === 'DELETE') command = 'delete_spotify_photo_settings';
    else throw new ApiError(405, 'method_not_allowed', 'Method not allowed.');
  } else if (route === '/api/settings/artist-photos/spotify/test' && verb === 'POST') {
    command = 'test_spotify_photo_settings';
  } else if (route === '/api/library/overview' && verb === 'GET') {
    command = 'library_overview';
  } else if (route === '/api/library/artists' && verb === 'GET') {
    command = 'library_artists';
  } else if (route.startsWith('/api/library/artists/') && route.endsWith('/photo-options') && verb === 'GET') {
    command = 'library_artist_photo_options';
    args = {
      id: decodeSegment(route.slice('/api/library/artists/'.length, -'/photo-options'.length)),
    };
  } else if (route.startsWith('/api/library/artists/') && route.endsWith('/photo')) {
    const id = decodeSegment(route.slice('/api/library/artists/'.length, -'/photo'.length));
    if (verb === 'PUT') {
      command = 'library_artist_save_photo';
      args = { id, input: body };
    } else if (verb === 'DELETE') {
      command = 'library_artist_clear_photo';
      args = { id };
    } else {
      throw new ApiError(405, 'method_not_allowed', 'Method not allowed.');
    }
  } else if (route.startsWith('/api/library/artists/') && verb === 'GET') {
    command = 'library_artist';
    args = { id: decodeSegment(route.slice('/api/library/artists/'.length)) };
  } else if (route === '/api/library/albums' && verb === 'GET') {
    command = 'library_albums';
    args = { sort: url.searchParams.get('sort') };
  } else if (route.startsWith('/api/library/albums/') && verb === 'GET') {
    command = 'library_album';
    args = { id: decodeSegment(route.slice('/api/library/albums/'.length)) };
  } else if (route === '/api/library/playlists' && verb === 'GET') {
    command = 'library_playlists';
  } else if (route.startsWith('/api/library/playlists/') && verb === 'GET') {
    command = 'library_playlist';
    args = { id: decodeSegment(route.slice('/api/library/playlists/'.length)) };
  } else if (route === '/api/library/search' && verb === 'GET') {
    command = 'library_search';
    args = { q: url.searchParams.get('q') ?? '' };
  } else if (route === '/api/settings/sftp') {
    if (verb === 'GET') command = 'get_sftp_settings';
    else if (verb === 'PUT') {
      command = 'save_sftp_settings';
      args = { input: body };
    } else if (verb === 'DELETE') command = 'delete_sftp_settings';
    else throw new ApiError(405, 'method_not_allowed', 'Method not allowed.');
  } else if (route === '/api/settings/sftp/key' && verb === 'POST') {
    command = 'generate_sftp_key';
  } else if (route === '/api/settings/sftp/test' && verb === 'POST') {
    command = 'test_sftp_settings';
    args = { input: body };
  } else if (route === '/api/playback/state') {
    if (verb === 'GET') command = 'playback_get_state';
    else if (verb === 'PUT') {
      command = 'playback_save_state';
      args = { input: body };
    } else throw new ApiError(405, 'method_not_allowed', 'Method not allowed.');
  } else if (route === '/api/playback/events' && verb === 'POST') {
    command = 'playback_record_event';
    args = { input: body };
  } else if (route === '/api/settings/youtube') {
    if (verb === 'GET') command = 'get_youtube_auth';
    else if (verb === 'PUT') {
      command = 'save_youtube_auth';
      args = { input: body };
    } else throw new ApiError(405, 'method_not_allowed', 'Method not allowed.');
  } else if (route === '/api/settings/youtube/cookies' && verb === 'DELETE') {
    command = 'delete_youtube_cookies';
  } else if (route === '/api/discover' && verb === 'GET') {
    command = 'discover_recommendations';
  } else if (route === '/api/downloads/search' && verb === 'GET') {
    command = 'downloads_search';
    args = { q: url.searchParams.get('q') ?? '', kind: url.searchParams.get('type') ?? 'albums' };
  } else if (route.startsWith('/api/downloads/artists/') && verb === 'GET') {
    command = 'downloads_artist';
    args = { id: decodeSegment(route.slice('/api/downloads/artists/'.length)) };
  } else if (route.startsWith('/api/downloads/albums/') && verb === 'GET') {
    command = 'downloads_album';
    args = { id: decodeSegment(route.slice('/api/downloads/albums/'.length)) };
  } else if (route.startsWith('/api/downloads/jobs/') && route.endsWith('/remove') && verb === 'POST') {
    command = 'downloads_remove';
    args = { id: decodeSegment(route.slice('/api/downloads/jobs/'.length, -'/remove'.length)) };
  } else if (route === '/api/downloads/album' && verb === 'POST') {
    command = 'downloads_enqueue_album';
    args = { input: body };
  } else if (route === '/api/downloads/jobs' && verb === 'GET') {
    command = 'downloads_jobs';
  } else if (route === '/api/downloads/integrity' && verb === 'GET') {
    command = 'downloads_integrity';
    args = { refresh: url.searchParams.get('refresh') };
  } else if (route.startsWith('/api/downloads/jobs/') && route.endsWith('/retry') && verb === 'POST') {
    command = 'downloads_retry';
    args = { id: decodeSegment(route.slice('/api/downloads/jobs/'.length, -'/retry'.length)) };
  } else if (route.startsWith('/api/downloads/jobs/') && route.endsWith('/cancel') && verb === 'POST') {
    command = 'downloads_cancel';
    args = { id: decodeSegment(route.slice('/api/downloads/jobs/'.length, -'/cancel'.length)) };
  } else {
    throw new ApiError(404, 'not_found', `No desktop command is mapped for ${verb} ${route}.`);
  }

  try {
    const result = await invoke<T>(command, args);
    if (signal?.aborted) throw aborted();
    return result;
  } catch (error) {
    if (error instanceof DOMException && error.name === 'AbortError') throw error;
    if (error && typeof error === 'object') {
      const failure = error as InvokeError;
      if (typeof failure.message === 'string') {
        throw new ApiError(
          typeof failure.status === 'number' ? failure.status : 0,
          typeof failure.code === 'string' ? failure.code : 'desktop_command_failed',
          failure.message,
        );
      }
    }
    throw new ApiError(
      0,
      'desktop_command_failed',
      typeof error === 'string' ? error : 'The desktop command failed.',
    );
  }
}
