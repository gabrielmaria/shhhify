import { ApiError } from './errors';
import { invokeApi, isTauriRuntime } from './tauri';

export { ApiError };

interface ErrorEnvelope {
  error?: {
    code?: string;
    message?: string;
  };
}

export async function apiRequest<T>(
  path: string,
  options: RequestInit = {},
  signal?: AbortSignal,
): Promise<T> {
  if (isTauriRuntime()) {
    let body: unknown;
    if (typeof options.body === 'string' && options.body.length > 0) {
      try {
        body = JSON.parse(options.body);
      } catch {
        body = undefined;
      }
    }
    return invokeApi<T>(options.method ?? 'GET', path, body, signal);
  }

  let response: Response;
  try {
    response = await fetch(path, {
      ...options,
      signal,
      credentials: 'same-origin',
      headers: {
        Accept: 'application/json',
        ...(options.body ? { 'Content-Type': 'application/json' } : {}),
        ...(options.headers ?? {}),
      },
    });
  } catch (error) {
    if (error instanceof DOMException && error.name === 'AbortError') throw error;
    throw new ApiError(
      0,
      'backend_unreachable',
      'The local Shhhhify service is not responding. Make sure it is still running.',
    );
  }

  const text = await response.text();
  let data: unknown = null;
  if (text) {
    try {
      data = JSON.parse(text);
    } catch {
      data = null;
    }
  }

  if (!response.ok) {
    const envelope = (data ?? {}) as ErrorEnvelope;
    throw new ApiError(
      response.status,
      envelope.error?.code ?? 'request_failed',
      envelope.error?.message ?? `The request failed (HTTP ${response.status}).`,
    );
  }
  return data as T;
}

export function apiGet<T>(path: string, signal?: AbortSignal): Promise<T> {
  return apiRequest<T>(path, {}, signal);
}

export function apiSend<T>(method: 'POST' | 'PUT' | 'DELETE', path: string, body?: unknown): Promise<T> {
  return apiRequest<T>(path, {
    method,
    body: body === undefined ? undefined : JSON.stringify(body),
  });
}

export function coverUrl(coverArt: string | undefined | null, size = 500): string | null {
  if (!coverArt) return null;
  const safeSize = Math.min(1200, Math.max(64, size));
  if (isTauriRuntime()) {
    return `cover://localhost/${encodeURIComponent(coverArt)}?size=${safeSize}`;
  }
  return `/api/covers/${encodeURIComponent(coverArt)}?size=${safeSize}`;
}

export function artistImageUrl(
  artistId: string,
  size = 600,
  options: { provider?: string; version?: string | number } = {},
): string | null {
  if (!artistId) return null;
  const safeSize = Math.min(1200, Math.max(64, size));
  const query = new URLSearchParams({ size: String(safeSize) });
  if (options.provider) query.set('provider', options.provider);
  if (options.version !== undefined) query.set('v', String(options.version));
  if (isTauriRuntime()) {
    return `artist://localhost/${encodeURIComponent(artistId)}?${query.toString()}`;
  }
  return `/api/library/artists/${encodeURIComponent(artistId)}/image?${query.toString()}`;
}

export function streamUrl(trackId: string): string {
  if (isTauriRuntime()) return `stream://localhost/${encodeURIComponent(trackId)}`;
  return `/api/stream/${encodeURIComponent(trackId)}`;
}

export function errorMessage(error: unknown): string {
  if (error instanceof ApiError) return error.message;
  if (error instanceof Error) return error.message;
  return 'Something went wrong.';
}

export function errorCode(error: unknown): string | null {
  return error instanceof ApiError ? error.code : null;
}

export function isAbort(error: unknown): boolean {
  return error instanceof DOMException && error.name === 'AbortError';
}
