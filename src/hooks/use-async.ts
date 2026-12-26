import { useCallback, useEffect, useRef, useState } from 'react';

export interface AsyncState<T> {
  data: T | null;
  loading: boolean;
  error: string | null;
  reload: () => void;
}

/**
 * Runs an async loader on mount (and whenever `deps` change), exposing
 * loading / error / data so pages never assume success.
 */
export function useAsync<T>(loader: () => Promise<T>, deps: readonly unknown[]): AsyncState<T> {
  const [data, setData] = useState<T | null>(null);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<string | null>(null);
  const [nonce, setNonce] = useState(0);
  const requestId = useRef(0);

  // eslint-disable-next-line react-hooks/exhaustive-deps
  const stableLoader = useCallback(loader, deps);

  useEffect(() => {
    const current = requestId.current + 1;
    requestId.current = current;
    let cancelled = false;
    setLoading(true);
    setError(null);

    stableLoader()
      .then((result) => {
        if (cancelled || requestId.current !== current) return;
        setData(result);
        setLoading(false);
      })
      .catch((reason: unknown) => {
        if (cancelled || requestId.current !== current) return;
        setError(reason instanceof Error ? reason.message : String(reason));
        setLoading(false);
      });

    return () => {
      cancelled = true;
    };
  }, [stableLoader, nonce]);

  const reload = useCallback(() => setNonce((value) => value + 1), []);

  return { data, loading, error, reload };
}
