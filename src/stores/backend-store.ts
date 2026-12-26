import { create } from 'zustand';

import type { AppInfo, DatabaseStatus, RuntimePathsInfo, SchemaMigrationInfo } from '@/types';
import {
  getAppInfo,
  getDatabaseStatus,
  getRuntimePaths,
  isTauriRuntime,
  listSchemaMigrations,
} from '@/services/tauri';
import { IpcError } from '@/services/tauri/ipc';

export interface BackendState {
  available: boolean;
  loading: boolean;
  error: string | null;
  appInfo: AppInfo | null;
  paths: RuntimePathsInfo | null;
  database: DatabaseStatus | null;
  migrations: SchemaMigrationInfo[];
  refresh: () => Promise<void>;
}

/**
 * Backend status store. P1 only reads metadata (app info, paths, database
 * status). It never triggers file operations.
 */
export const useBackendStore = create<BackendState>((set) => ({
  available: isTauriRuntime(),
  loading: false,
  error: null,
  appInfo: null,
  paths: null,
  database: null,
  migrations: [],
  refresh: async () => {
    if (!isTauriRuntime()) {
      set({
        available: false,
        loading: false,
        error: '当前不在 Tauri 运行环境中（浏览器预览模式），后端信息不可用。',
      });
      return;
    }
    set({ loading: true, error: null });
    try {
      const [appInfo, paths, database, migrations] = await Promise.all([
        getAppInfo(),
        getRuntimePaths(),
        getDatabaseStatus(),
        listSchemaMigrations(),
      ]);
      set({ available: true, loading: false, appInfo, paths, database, migrations });
    } catch (error) {
      const message = error instanceof IpcError ? `${error.code}: ${error.message}` : String(error);
      set({ available: false, loading: false, error: message });
    }
  },
}));
