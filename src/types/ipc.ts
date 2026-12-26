/**
 * Tauri IPC contracts. These mirror the Rust command signatures and structs
 * in `src-tauri/src/models` and `src-tauri/src/commands`.
 */

export interface AppInfo {
  name: string;
  version: string;
  tauriVersion: string;
  /** `portable` | `development` | `executable` | `override` */
  dataMode: string;
  schemaVersion: number;
  liveMonitoringAvailable: boolean;
}

export interface RuntimePathsInfo {
  mode: string;
  executableDir: string;
  dataDir: string;
  databaseDir: string;
  databaseFile: string;
  configDir: string;
  historyDir: string;
  cacheDir: string;
  logsDir: string;
  quarantineDir: string;
  backupsDir: string;
  portableFlagPresent: boolean;
}

export interface DatabaseStatus {
  path: string;
  schemaVersion: number;
  latestVersion: number;
  appliedCount: number;
  pendingCount: number;
  fileSizeBytes: number;
}

export interface SchemaMigrationInfo {
  version: number;
  name: string;
  checksum: string;
  appliedAt: string;
}

export interface BackupResult {
  path: string;
  sizeBytes: number;
  createdAt: string;
}

/** Error shape serialized by `AppError` in Rust. */
export interface IpcErrorPayload {
  code: string;
  message: string;
}

/** Payload of the `app://ready` event. */
export interface AppReadyPayload {
  dataMode: string;
  schemaVersion: number;
}

/** Background monitoring switches (persisted in the settings table). */
export interface MonitoringSettings {
  processDiscovery: boolean;
  sessionIndex: boolean;
  fileActivity: boolean;
  refreshIntervalSecs: number;
}

export interface AppSettings {
  monitoring: MonitoringSettings;
}

/** One recorded file activity of a session-related file (`file_events`). */
export interface FileEventInfo {
  id: number;
  sessionId: string | null;
  agentId: string | null;
  path: string;
  /** `modified` | `quarantined` | `purged` */
  eventType: string;
  occurredAt: string;
  evidence: string[];
}

/** Payload of the `monitoring://tick` event emitted after each background refresh. */
export interface MonitoringTick {
  scannedAt: string;
  sessions: number;
  artifacts: number;
  instances: number;
  fileEventsRecorded: number;
}

/** A database backup file available for restore. */
export interface BackupFileInfo {
  path: string;
  fileName: string;
  sizeBytes: number;
  createdAt: string;
  schemaVersion: number;
  compatible: boolean;
  note: string;
}

/** Result of restoring the database from a backup file. */
export interface RestoreResult {
  restoredFrom: string;
  safetyBackup: string | null;
  schemaVersion: number;
  migrationsApplied: number;
}

/** Result of changing the data directory. */
export interface DataDirectoryChange {
  dataDir: string;
  locationFile: string;
  migrated: boolean;
}
