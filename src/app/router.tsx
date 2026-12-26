import { createHashRouter, RouterProvider } from 'react-router-dom';

import { App } from '@/app/App';
import { ThemeProvider } from '@/app/providers/theme-provider';
import { DataProvider } from '@/app/providers/data-provider';

const router = createHashRouter([
  {
    path: '/',
    element: <App />,
  },
  {
    path: '/dashboard',
    element: <App />,
  },
  {
    path: '/agents',
    element: <App />,
  },
  {
    path: '/workspaces',
    element: <App />,
  },
  {
    path: '/artifacts',
    element: <App />,
  },
  {
    path: '/relations',
    element: <App />,
  },
  {
    path: '/storage-analysis',
    element: <App />,
  },
  {
    path: '/quarantine',
    element: <App />,
  },
  {
    path: '/protection',
    element: <App />,
  },
  {
    path: '/settings',
    element: <App />,
  },
]);

/** Application root: providers + hash router (hash routing works in Tauri and the browser). */
export function AppProviders() {
  return (
    <ThemeProvider>
      <DataProvider>
        <RouterProvider router={router} />
      </DataProvider>
    </ThemeProvider>
  );
}
