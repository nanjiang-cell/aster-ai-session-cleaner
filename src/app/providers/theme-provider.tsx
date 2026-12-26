import { useEffect } from 'react';

import { useUiStore } from '@/stores/ui-store';

/** Applies the theme preference to the document and follows OS changes. */
export function ThemeProvider({ children }: { children: React.ReactNode }) {
  const syncResolvedTheme = useUiStore((state) => state.syncResolvedTheme);

  useEffect(() => {
    syncResolvedTheme();
    if (typeof window.matchMedia !== 'function') return;
    const media = window.matchMedia('(prefers-color-scheme: dark)');
    const handler = () => syncResolvedTheme();
    media.addEventListener('change', handler);
    return () => media.removeEventListener('change', handler);
  }, [syncResolvedTheme]);

  return <>{children}</>;
}
