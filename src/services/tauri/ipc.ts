/**
 * Unified Tauri IPC wrapper.
 *
 * Rules:
 *  - Every command goes through `invokeCommand`, which normalizes failures
 *    into an `IpcError` with a stable `code` and a readable `message`.
 *  - The frontend never assumes a command succeeds.
 *  - Outside a Tauri runtime (plain browser / Vite dev without Tauri) the
 *    wrapper reports `ipc_unavailable` instead of throwing a raw TypeError.
 */

import { invoke } from '@tauri-apps/api/core';
import { listen } from '@tauri-apps/api/event';

import type {
  AppInfo,
  AppSettings,
  BackupFileInfo,
  BackupResult,
  DataDirectoryChange,
  DatabaseStatus,
  EnvironmentSnapshot,
  IpcErrorPayload,
  MonitoringSettings,
  MonitoringTick,
  RestoreResult,
  RuntimePathsInfo,
  SchemaMigrationInfo,
} from '@/types';
import type { ProtectionRuleInput } from '@/services/contracts';

/** Normalized IPC error thrown by every wrapper function. */
export class IpcError extends Error {
  readonly code: string;

  constructor(code: string, message: string) {
    super(message);
    this.name = 'IpcError';
    this.code = code;
  }
}

function isIpcErrorPayload(value: unknown): value is IpcErrorPayload {
  return (
    typeof value === 'object' &&
    value !== null &&
    'code' in value &&
    'message' in value &&
    typeof (value as { code: unknown }).code === 'string' &&
    typeof (value as { message: unknown }).message === 'string'
  );
}

function toIpcError(error: unknown): IpcError {
  if (error instanceof IpcError) return error;
  if (isIpcErrorPayload(error)) return new IpcError(error.code, error.message);
  if (error instanceof Error) {
    const message = error.message;
    if (message.includes('__TAURI_INTERNALS__') || message.includes('window.__TAURI')) {
      return new IpcError('ipc_unavailable', '当前不在 Tauri 运行环境中，无法调用本地后端。');
    }
    return new IpcError('unknown_error', message);
  }
  if (typeof error === 'string') return new IpcError('unknown_error', error);
  return new IpcError('unknown_error', '未知的 IPC 调用错误。');
}

/** Invokes a Tauri command and normalizes errors. */
export async function invokeCommand<TResult>(
  command: string,
  args?: Record<string, unknown>,
): Promise<TResult> {
  try {
    return await invoke<TResult>(command, args);
  } catch (error) {
    throw toIpcError(error);
  }
}

/** Returns true when running inside a Tauri webview. */
export function isTauriRuntime(): boolean {
  return typeof window !== 'undefined' && '__TAURI_INTERNALS__' in window;
}

/** Reads application information from the Rust backend. */
export function getAppInfo(): Promise<AppInfo> {
  return invokeCommand<AppInfo>('get_app_info');
}

/** Reads resolved runtime paths (portable / development / executable). */
export function getRuntimePaths(): Promise<RuntimePathsInfo> {
  return invokeCommand<RuntimePathsInfo>('get_runtime_paths');
}

/** Reads database status (schema version, migration counts, file size). */
export function getDatabaseStatus(): Promise<DatabaseStatus> {
  return invokeCommand<DatabaseStatus>('get_database_status');
}

/** Lists applied schema migrations. */
export function listSchemaMigrations(): Promise<SchemaMigrationInfo[]> {
  return invokeCommand<SchemaMigrationInfo[]>('list_schema_migrations');
}

/** Creates a timestamped database backup inside the runtime backups folder. */
export function backupDatabase(): Promise<BackupResult> {
  return invokeCommand<BackupResult>('backup_database');
}

/** Opens a folder in the system file manager, or reveals a file in its folder. */
export function openPath(path: string): Promise<void> {
  return invokeCommand<void>('open_path', { path });
}

/** Reads persisted application settings (monitoring switches + interval). */
export function getSettings(): Promise<AppSettings> {
  return invokeCommand<AppSettings>('get_settings');
}

/** Validates and persists the monitoring settings. */
export function updateMonitoringSettings(settings: MonitoringSettings): Promise<AppSettings> {
  return invokeCommand<AppSettings>('update_monitoring_settings', { settings });
}

/** Lists database backups in the runtime backups folder, newest first. */
export function listDatabaseBackups(): Promise<BackupFileInfo[]> {
  return invokeCommand<BackupFileInfo[]>('list_database_backups');
}

/** Restores the live database from a backup file (safety copy taken first). */
export function restoreDatabase(path: string): Promise<RestoreResult> {
  return invokeCommand<RestoreResult>('restore_database', { path });
}

/** Sets the data directory used on the next start; optionally migrates data. */
export function setDataDirectory(newDir: string, migrate: boolean): Promise<DataDirectoryChange> {
  return invokeCommand<DataDirectoryChange>('set_data_directory', { newDir, migrate });
}

/** Restarts the application process. */
export function restartApp(): Promise<void> {
  return invokeCommand<void>('restart_app');
}

/** Adds a custom protection rule and returns the refreshed snapshot. */
export function protectionAddRule(input: ProtectionRuleInput): Promise<EnvironmentSnapshot> {
  return invokeCommand<EnvironmentSnapshot>('protection_add_rule', {
    name: input.name,
    ruleType: input.ruleType,
    pattern: input.pattern,
    priority: input.priority ?? null,
    description: input.description ?? null,
  });
}

/** Enables or disables one protection rule. */
export function protectionSetRuleEnabled(id: string, enabled: boolean): Promise<EnvironmentSnapshot> {
  return invokeCommand<EnvironmentSnapshot>('protection_set_rule_enabled', { id, enabled });
}

/** Deletes a protection rule. */
export function protectionDeleteRule(id: string): Promise<EnvironmentSnapshot> {
  return invokeCommand<EnvironmentSnapshot>('protection_delete_rule', { id });
}

/**
 * Subscribes to the backend's `monitoring://tick` event (emitted after each
 * background refresh). Returns an unsubscribe function; outside Tauri it is a
 * no-op.
 */
export async function listenMonitoringTick(handler: (tick: MonitoringTick) => void): Promise<() => void> {
  if (!isTauriRuntime()) return () => {};
  const unlisten = await listen<MonitoringTick>('monitoring://tick', (event) => handler(event.payload));
  return () => {
    unlisten();
  };
}
