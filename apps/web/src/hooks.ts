import { useEffect, useRef, useState } from 'preact/hooks';
import { ApiError, apiGet, isAbort } from './api';

export interface Resource<T> {
  status: 'idle' | 'loading' | 'success' | 'error';
  data: T | null;
  error: ApiError | null;
  reload: () => void;
}

/**
 * Load a resource identified by `key`. Changing the key starts a new request and
 * aborts the previous one. `reload` retries the same key.
 */
export function useResource<T>(
  key: string | null,
  fetcher: (signal: AbortSignal) => Promise<T>,
): Resource<T> {
  const [nonce, setNonce] = useState(0);
  const fetcherRef = useRef(fetcher);
  fetcherRef.current = fetcher;

  const [state, setState] = useState<{
    key: string | null;
    status: Resource<T>['status'];
    data: T | null;
    error: ApiError | null;
  }>({ key: null, status: 'idle', data: null, error: null });

  useEffect(() => {
    if (key === null) {
      setState({ key: null, status: 'idle', data: null, error: null });
      return;
    }
    const controller = new AbortController();
    setState((previous) => ({
      key,
      status: 'loading',
      data: previous.key === key ? previous.data : null,
      error: null,
    }));

    fetcherRef
      .current(controller.signal)
      .then((data) => {
        if (controller.signal.aborted) return;
        setState({ key, status: 'success', data, error: null });
      })
      .catch((error: unknown) => {
        if (controller.signal.aborted || isAbort(error)) return;
        const apiError =
          error instanceof ApiError
            ? error
            : new ApiError(0, 'unknown', 'Something went wrong while loading this view.');
        setState({ key, status: 'error', data: null, error: apiError });
      });

    return () => controller.abort();
  }, [key, nonce]);

  const effectiveStatus: Resource<T>['status'] =
    key === null ? 'idle' : state.key === key ? state.status : 'loading';
  const effectiveData = state.key === key ? state.data : null;
  const effectiveError = state.key === key ? state.error : null;

  return {
    status: effectiveStatus,
    data: effectiveData,
    error: effectiveError,
    reload: () => setNonce((value) => value + 1),
  };
}

export function useDebouncedValue<T>(value: T, delayMs: number): T {
  const [debounced, setDebounced] = useState(value);
  useEffect(() => {
    const timer = window.setTimeout(() => setDebounced(value), delayMs);
    return () => window.clearTimeout(timer);
  }, [value, delayMs]);
  return debounced;
}

export function usePageTitle(title: string): void {
  useEffect(() => {
    document.title = title ? `${title} — Shhhhify` : 'Shhhhify';
  }, [title]);
}

export { apiGet };
