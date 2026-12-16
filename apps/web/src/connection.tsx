import { createContext } from 'preact';
import { useCallback, useContext, useEffect, useMemo, useState } from 'preact/hooks';
import type { ComponentChildren } from 'preact';
import { ApiError, apiGet, errorMessage } from './api';
import type { ConnectionStatus } from './types';

interface ConnectionValue {
  status: ConnectionStatus | null;
  loading: boolean;
  serviceError: string | null;
  refresh: () => Promise<void>;
}

const ConnectionContext = createContext<ConnectionValue | null>(null);

export function ConnectionProvider({ children }: { children: ComponentChildren }) {
  const [status, setStatus] = useState<ConnectionStatus | null>(null);
  const [loading, setLoading] = useState(true);
  const [serviceError, setServiceError] = useState<string | null>(null);

  const refresh = useCallback(async () => {
    try {
      const next = await apiGet<ConnectionStatus>('/api/navidrome/status');
      setStatus(next);
      setServiceError(null);
    } catch (error) {
      if (error instanceof ApiError && error.status === 0) {
        setServiceError(errorMessage(error));
      } else {
        setServiceError(errorMessage(error));
      }
      setStatus(null);
    } finally {
      setLoading(false);
    }
  }, []);

  useEffect(() => {
    void refresh();
  }, [refresh]);

  const value = useMemo(
    () => ({ status, loading, serviceError, refresh }),
    [status, loading, serviceError, refresh],
  );

  return <ConnectionContext.Provider value={value}>{children}</ConnectionContext.Provider>;
}

export function useConnection(): ConnectionValue {
  const context = useContext(ConnectionContext);
  if (!context) throw new Error('useConnection must be used inside ConnectionProvider');
  return context;
}
