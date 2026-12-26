import { createContext, useContext, useMemo } from 'react';

import { liveDataServices } from '@/services';
import type { DataServices } from '@/services';

const DataServicesContext = createContext<DataServices>(liveDataServices);

/**
 * Provides the active data services. The app uses the live provider (Rust
 * backend scanning the local environment read-only); tests can inject a
 * custom provider.
 */
export function DataProvider({
  services = liveDataServices,
  children,
}: {
  services?: DataServices;
  children: React.ReactNode;
}) {
  const value = useMemo(() => services, [services]);
  return <DataServicesContext.Provider value={value}>{children}</DataServicesContext.Provider>;
}

/** Access the active data services. */
export function useDataServices(): DataServices {
  return useContext(DataServicesContext);
}
