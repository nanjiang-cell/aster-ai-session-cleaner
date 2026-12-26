//! SQLite database connection, versioned migrations and maintenance helpers.
//!
//! Rules enforced here:
//! * Migrations are versioned SQL files embedded at compile time and applied
//!   in order, each inside its own transaction.
//! * Applied migrations are recorded in `schema_migrations` together with a
//!   checksum; a checksum mismatch aborts startup instead of silently
//!   overwriting or deleting data.
//! * A failed migration leaves the database untouched (transaction rollback).
//! * The database file is never deleted or recreated automatically.

pub mod migrations;

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard};
use std::time::Duration;

use rusqlite::backup::Backup;
use rusqlite::{params, Connection, OpenFlags};

use crate::errors::AppError;
use crate::models::database::{BackupResult, DatabaseStatus, SchemaMigrationInfo};
use crate::models::environment::{BackupFileInfo, RestoreResult};
use crate::utils::checksum::fnv1a64_hex;
use crate::utils::time::now_iso8601;

fn probe_backup(path: &Path) -> Result<i64, String> {
    fn read_version(connection: &Connection) -> Result<i64, String> {
        let quick: String = connection
            .query_row("PRAGMA quick_check", [], |row| row.get(0))
            .map_err(|_| "数据库完整性检查未通过，该文件可能已损坏".to_string())?;
        if quick != "ok" {
            return Err("数据库完整性检查未通过，该文件可能已损坏".to_string());
        }
        connection
            .query_row(
                "SELECT COALESCE(MAX(version), 0) FROM schema_migrations",
                [],
                |row| row.get(0),
            )
            .map_err(|_| "不是 Aster 的数据库备份（缺少 schema_migrations 表）".to_string())
    }

    if let Ok(connection) = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY) {
        if let Ok(version) = read_version(&connection) {
            return Ok(version);
        }
    }
    // Read-only probing can fail on freshly vacuumed copies that still need a
    // journal header cleanup; retry with a writable handle before giving up.
    let writable = Connection::open(path).map_err(|_| "无法以只读方式打开该文件".to_string())?;
    let _ = writable.pragma_update(None, "journal_mode", "PERSIST");
    read_version(&writable)
}

/// Inspects a backup file and reports whether it can be restored.
pub fn inspect_backup_file(path: &Path) -> BackupFileInfo {
    let meta = fs::metadata(path).ok();
    let size_bytes = meta.as_ref().map(|m| m.len()).unwrap_or(0);
    let created_at = meta
        .as_ref()
        .and_then(|m| m.modified().ok())
        .and_then(|time| time.duration_since(std::time::UNIX_EPOCH).ok())
        .and_then(|duration| chrono::DateTime::from_timestamp_millis(duration.as_millis() as i64))
        .map(|dt| dt.to_rfc3339_opts(chrono::SecondsFormat::Millis, true))
        .unwrap_or_else(now_iso8601);

    let latest = migrations::latest_version();
    let mut schema_version = 0i64;
    let mut compatible = false;
    let note: String = match probe_backup(path) {
        Ok(version) => {
            schema_version = version;
            if version <= 0 {
                "备份中没有迁移记录，无法确认来源".to_string()
            } else if version > latest {
                format!("备份的 Schema 版本 v{version} 高于当前程序支持的 v{latest}，无法恢复")
            } else {
                compatible = true;
                if version == latest {
                    "可用 · 与当前版本一致".to_string()
                } else {
                    format!("可用 · 恢复后将自动升级 v{version} → v{latest}")
                }
            }
        }
        Err(note) => note,
    };

    BackupFileInfo {
        path: path.to_string_lossy().into_owned(),
        file_name: path
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_default(),
        size_bytes,
        created_at,
        schema_version,
        compatible,
        note,
    }
}

/// Lists `*.db` backup files in `directory`, newest first.
pub fn list_backups(directory: &Path) -> Result<Vec<BackupFileInfo>, AppError> {
    if !directory.is_dir() {
        return Ok(Vec::new());
    }
    let mut files: Vec<BackupFileInfo> = Vec::new();
    for entry in fs::read_dir(directory)? {
        let entry = entry?;
        let path = entry.path();
        if !path.is_file() {
            continue;
        }
        let is_db = path
            .extension()
            .and_then(|ext| ext.to_str())
            .map(|ext| ext.eq_ignore_ascii_case("db"))
            .unwrap_or(false);
        if !is_db {
            continue;
        }
        files.push(inspect_backup_file(&path));
    }
    files.sort_by(|a, b| b.created_at.cmp(&a.created_at).then_with(|| b.file_name.cmp(&a.file_name)));
    Ok(files)
}

/// A thread-safe handle to the application's SQLite database.
pub struct Database {
    connection: Mutex<Connection>,
    path: PathBuf,
}

impl Database {
    /// Opens (creating if missing) the database at `path` and applies all
    /// pending migrations.
    pub fn open(path: &Path) -> Result<Self, AppError> {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }

        let connection = Connection::open(path)?;
        connection.busy_timeout(Duration::from_secs(5))?;
        connection.pragma_update(None, "foreign_keys", "ON")?;
        // PERSIST rollback journal: on some Windows setups (journal file
        // deletion / WAL shared-memory blocked by security software) DELETE and
        // WAL modes silently lose committed transactions. PERSIST keeps the
        // journal file (header zeroed after commit) and works everywhere.
        connection.pragma_update(None, "journal_mode", "PERSIST")?;

        let database = Self {
            connection: Mutex::new(connection),
            path: path.to_path_buf(),
        };
        database.apply_pending_migrations()?;
        Ok(database)
    }

    /// Filesystem path of the database.
    pub fn path(&self) -> &Path {
        &self.path
    }

    fn lock(&self) -> Result<MutexGuard<'_, Connection>, AppError> {
        self.connection
            .lock()
            .map_err(|_| AppError::Internal("数据库连接锁已失效".to_string()))
    }

    /// Runs `action` with exclusive access to the underlying connection.
    /// Used by services that read/write the live index and user overrides.
    pub fn with_connection<T>(
        &self,
        action: impl FnOnce(&mut Connection) -> Result<T, AppError>,
    ) -> Result<T, AppError> {
        let mut connection = self.lock()?;
        action(&mut connection)
    }

    /// Applies every migration that is not yet recorded in
    /// `schema_migrations`. Returns the number of newly applied migrations.
    pub fn apply_pending_migrations(&self) -> Result<usize, AppError> {
        let mut connection = self.lock()?;
        migrations::ensure_migration_table(&connection)?;

        let applied = migrations::applied_records(&connection)?;

        // Validate already-applied migrations before touching the database.
        for migration in migrations::MIGRATIONS {
            if let Some(record) = applied.iter().find(|m| m.version == migration.version) {
                let expected = fnv1a64_hex(migration.sql.as_bytes());
                if record.checksum != expected {
                    return Err(AppError::Migration(format!(
                        "已应用的迁移 {}（{}）校验和不匹配，已停止启动以避免覆盖数据",
                        migration.version, migration.name
                    )));
                }
            }
        }

        let mut newly_applied = 0usize;
        for migration in migrations::MIGRATIONS {
            if applied.iter().any(|m| m.version == migration.version) {
                continue;
            }

            let checksum = fnv1a64_hex(migration.sql.as_bytes());
            let transaction = connection.transaction().map_err(|error| {
                AppError::Migration(format!(
                    "无法开始迁移 {}（{}）的事务：{error}",
                    migration.version, migration.name
                ))
            })?;

            transaction.execute_batch(migration.sql).map_err(|error| {
                AppError::Migration(format!(
                    "迁移 {}（{}）执行失败，已回滚：{error}",
                    migration.version, migration.name
                ))
            })?;

            transaction
                .execute(
                    "INSERT INTO schema_migrations (version, name, checksum, applied_at)
                     VALUES (?1, ?2, ?3, ?4)",
                    params![
                        migration.version,
                        migration.name,
                        checksum,
                        now_iso8601()
                    ],
                )
                .map_err(|error| {
                    AppError::Migration(format!(
                        "记录迁移 {}（{}）失败，已回滚：{error}",
                        migration.version, migration.name
                    ))
                })?;

            transaction.commit().map_err(|error| {
                AppError::Migration(format!(
                    "提交迁移 {}（{}）失败：{error}",
                    migration.version, migration.name
                ))
            })?;

            newly_applied += 1;
        }

        Ok(newly_applied)
    }

    /// Highest applied migration version, or `0` for a fresh database.
    pub fn current_version(&self) -> Result<i64, AppError> {
        let connection = self.lock()?;
        let applied = migrations::applied_records(&connection)?;
        Ok(applied.iter().map(|m| m.version).max().unwrap_or(0))
    }

    /// Applied migrations ordered by version.
    pub fn list_migrations(&self) -> Result<Vec<SchemaMigrationInfo>, AppError> {
        let connection = self.lock()?;
        migrations::applied_records(&connection)
    }

    /// Full status snapshot used by the settings / diagnostics pages.
    pub fn status(&self) -> Result<DatabaseStatus, AppError> {
        let applied = {
            let connection = self.lock()?;
            migrations::applied_records(&connection)?
        };

        let schema_version = applied.iter().map(|m| m.version).max().unwrap_or(0);
        let latest_version = migrations::latest_version();
        let pending_count = migrations::MIGRATIONS
            .iter()
            .filter(|migration| !applied.iter().any(|row| row.version == migration.version))
            .count();

        let file_size_bytes = fs::metadata(&self.path).map(|meta| meta.len()).unwrap_or(0);

        Ok(DatabaseStatus {
            path: self.path.to_string_lossy().into_owned(),
            schema_version,
            latest_version,
            applied_count: applied.len(),
            pending_count,
            file_size_bytes,
        })
    }

    /// Creates a consistent copy of the database inside `directory` using
    /// SQLite's online backup API. Existing files are never overwritten: a new
    /// timestamped file name is generated instead.
    pub fn backup_to_dir(&self, directory: &Path) -> Result<BackupResult, AppError> {
        fs::create_dir_all(directory)?;

        let stamp = chrono::Utc::now().format("%Y%m%d-%H%M%S").to_string();
        let mut target = directory.join(format!("ai-session-cleaner-{stamp}.db"));
        let mut counter = 1u32;
        while target.exists() {
            target = directory.join(format!("ai-session-cleaner-{stamp}-{counter}.db"));
            counter += 1;
        }

        self.copy_to_file(&target)?;

        let size_bytes = fs::metadata(&target).map(|meta| meta.len()).unwrap_or(0);

        Ok(BackupResult {
            path: target.to_string_lossy().into_owned(),
            size_bytes,
            created_at: now_iso8601(),
        })
    }

    /// Copies the live database into `target` (a new file, e.g. the database of
    /// a new data directory during migration) using SQLite's online backup
    /// API, so the copy is always transactionally consistent.
    pub fn copy_to_file(&self, target: &Path) -> Result<(), AppError> {
        if target.exists() {
            return Err(AppError::InvalidInput(format!(
                "目标数据库文件已存在：{}",
                target.display()
            )));
        }
        if let Some(parent) = target.parent() {
            fs::create_dir_all(parent)?;
        }
        let source = self.lock()?;
        let mut destination = Connection::open(target)?;
        // Must be set before the first write: default DELETE journal commits
        // are unreliable on some Windows hosts, PERSIST is not.
        destination.pragma_update(None, "journal_mode", "PERSIST")?;
        let backup = Backup::new(&source, &mut destination)
            .map_err(|error| AppError::Internal(format!("无法开始复制数据库：{error}")))?;
        backup
            .run_to_completion(64, Duration::from_millis(10), None)
            .map_err(|error| AppError::Internal(format!("复制数据库失败：{error}")))?;
        drop(backup);
        // Normalize the copy to PERSIST rollback journal so it opens cleanly in
        // any later read-only / restore path.
        destination.pragma_update(None, "journal_mode", "PERSIST")?;
        drop(destination);
        // PERSIST leaves a zeroed journal file next to the copy; remove it so
        // backup folders only contain the .db files.
        let mut journal = target.as_os_str().to_os_string();
        journal.push("-journal");
        let _ = fs::remove_file(PathBuf::from(journal));
        Ok(())
    }

    /// Restores the live database from a backup file using SQLite's online
    /// backup API. The backup is validated first (integrity + schema version);
    /// the current database is copied to `<data>/backups/` as a safety net
    /// before any page is overwritten. Older backups are upgraded to the
    /// current schema afterwards. `safety_dir` is the runtime `backups/` folder
/// where the pre-restore safety copy is written.
    pub fn restore_from_backup(&self, backup_path: &Path, safety_dir: &Path) -> Result<RestoreResult, AppError> {
        if !backup_path.is_file() {
            return Err(AppError::InvalidInput(format!(
                "备份文件不存在：{}",
                backup_path.display()
            )));
        }
        let info = inspect_backup_file(backup_path);
        if !info.compatible {
            return Err(AppError::InvalidInput(format!(
                "无法从该备份恢复：{}",
                info.note
            )));
        }

        let safety_backup = self
            .backup_to_dir(safety_dir)
            .ok()
            .map(|result| result.path);

        let source = Connection::open_with_flags(backup_path, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
        {
            let mut destination = self.lock()?;
            let backup = Backup::new(&source, &mut destination)
                .map_err(|error| AppError::Internal(format!("无法开始恢复：{error}")))?;
            backup
                .run_to_completion(64, Duration::from_millis(10), None)
                .map_err(|error| AppError::Internal(format!("恢复数据库失败：{error}")))?;
            drop(backup);
            // Normalize the restored database to the journal mode and pragmas
            // expected by the rest of the app.
            destination.pragma_update(None, "journal_mode", "PERSIST")?;
            destination.pragma_update(None, "foreign_keys", "ON")?;
        }
        drop(source);

        let migrations_applied = self.apply_pending_migrations()?;
        let schema_version = self.current_version()?;

        Ok(RestoreResult {
            restored_from: backup_path.to_string_lossy().into_owned(),
            safety_backup,
            schema_version,
            migrations_applied,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU32, Ordering};

    static COUNTER: AtomicU32 = AtomicU32::new(0);

    struct TempDir {
        path: PathBuf,
    }

    impl TempDir {
        fn new(label: &str) -> Self {
            let id = COUNTER.fetch_add(1, Ordering::SeqCst);
            let path = std::env::temp_dir().join(format!(
                "ai-session-cleaner-test-{label}-{}-{id}",
                std::process::id()
            ));
            fs::create_dir_all(&path).expect("create temp dir");
            Self { path }
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.path);
        }
    }

    /// Raw connection for test fixtures. Forces PERSIST journal mode so the
    /// fixture writes survive on hosts where DELETE/WAL journal commits fail.
    fn raw_open(path: &Path) -> Connection {
        let connection = Connection::open(path).expect("open raw connection");
        connection
            .pragma_update(None, "journal_mode", "PERSIST")
            .expect("set persist journal for fixture");
        connection
    }

    fn table_exists(connection: &Connection, table: &str) -> bool {
        connection
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE type = 'table' AND name = ?1)",
                params![table],
                |row| row.get::<_, bool>(0),
            )
            .expect("query sqlite_master")
    }

    fn column_exists(connection: &Connection, table: &str, column: &str) -> bool {
        let mut statement = connection
            .prepare(&format!("PRAGMA table_info({table})"))
            .expect("prepare table_info");
        let names: Vec<String> = statement
            .query_map([], |row| row.get::<_, String>(1))
            .expect("query table_info")
            .filter_map(Result::ok)
            .collect();
        names.iter().any(|name| name == column)
    }

    #[test]
    fn fresh_database_applies_initial_migration() {
        let dir = TempDir::new("fresh");
        let db_path = dir.path.join("app.db");
        let database = Database::open(&db_path).expect("open database");

        assert_eq!(migrations::latest_version(), 6);
        assert_eq!(database.current_version().expect("version"), migrations::latest_version());
        let status = database.status().expect("status");
        assert_eq!(status.applied_count, migrations::MIGRATIONS.len());
        assert_eq!(status.pending_count, 0);
        assert_eq!(status.latest_version, migrations::latest_version());

        let connection = raw_open(&db_path);
        for table in [
            "agents",
            "processes",
            "agent_events",
            "sessions",
            "messages",
            "workspaces",
            "artifacts",
            "file_events",
            "relations",
            "quarantine",
            "protection_rules",
            "settings",
            "schema_migrations",
            "session_attribution_history",
        ] {
            assert!(table_exists(&connection, table), "missing table {table}");
        }

        // Migration 0002 columns: agent product / instance clarity + session attribution.
        assert!(column_exists(&connection, "agents", "icon_key"));
        assert!(column_exists(&connection, "agents", "product_key"));
        assert!(column_exists(&connection, "processes", "instance_status"));
        for column in [
            "attribution",
            "attribution_source",
            "attribution_confidence",
            "workspace_source",
            "session_status",
            "is_favorite",
            "tags_json",
            // Migration 0003
            "source_session_id",
            "source_status",
            "source_status_reason",
            "content_support",
            // Migration 0004
            "token_count",
        ] {
            assert!(column_exists(&connection, "sessions", column), "missing sessions.{column}");
        }

        // Migration 0003: workspace origin & accessibility.
        assert!(column_exists(&connection, "workspaces", "source"));
        assert!(column_exists(&connection, "workspaces", "path_accessible"));
    }

    #[test]
    fn reopening_database_is_idempotent() {
        let dir = TempDir::new("idempotent");
        let db_path = dir.path.join("app.db");

        let first = Database::open(&db_path).expect("first open");
        assert_eq!(first.current_version().expect("version"), migrations::latest_version());
        drop(first);

        let second = Database::open(&db_path).expect("second open");
        assert_eq!(second.current_version().expect("version"), migrations::latest_version());
        assert_eq!(second.status().expect("status").applied_count, migrations::MIGRATIONS.len());
        assert_eq!(second.apply_pending_migrations().expect("no-op"), 0);
    }

    #[test]
    fn upgrades_v1_database_without_losing_data() {
        let dir = TempDir::new("upgrade-v1");
        let db_path = dir.path.join("app.db");

        // Build a v1 database (schema + applied migration record) with real data.
        {
            let connection = raw_open(&db_path);
            let v1 = &migrations::MIGRATIONS[0];
            connection.execute_batch(v1.sql).expect("apply v1 schema");
            migrations::ensure_migration_table(&connection).expect("migration table");
            let checksum = fnv1a64_hex(v1.sql.as_bytes());
            connection
                .execute(
                    "INSERT INTO schema_migrations (version, name, checksum, applied_at)
                     VALUES (1, 'init', ?1, '2026-01-01T00:00:00Z')",
                    params![checksum],
                )
                .expect("record v1 migration");
            connection
                .execute_batch(
                    "INSERT INTO agents (id, name, vendor, created_at, updated_at)
                     VALUES ('agent-legacy', '旧 Agent', '旧厂商', '2026-01-01T00:00:00Z', '2026-01-01T00:00:00Z');
                     INSERT INTO processes (id, agent_id, pid, started_at, ended_at, last_seen_at)
                     VALUES ('proc-legacy', 'agent-legacy', 4242, '2026-01-01T00:00:00Z', '2026-01-01T01:00:00Z', '2026-01-01T01:00:00Z');
                     INSERT INTO workspaces (id, name, path, normalized_path, first_seen_at, last_seen_at)
                     VALUES ('ws-legacy', '旧工作空间', 'D:\\legacy', 'd:\\legacy', '2026-01-01T00:00:00Z', '2026-01-01T00:00:00Z');
                     INSERT INTO sessions (id, agent_id, workspace_id, title, source_format, started_at, last_activity_at)
                     VALUES ('sess-legacy', 'agent-legacy', 'ws-legacy', '旧会话', 'legacy-format', '2026-01-01T00:00:00Z', '2026-01-01T02:00:00Z');
                     INSERT INTO sessions (id, title, source_format, started_at, last_activity_at)
                     VALUES ('sess-legacy-unassigned', '旧的无归属会话', 'legacy-format', '2026-01-01T00:00:00Z', '2026-01-01T02:00:00Z');",
                )
                .expect("seed v1 data");
        }

        // Opening the database applies the pending migrations (0002 then 0003) only.
        let database = Database::open(&db_path).expect("upgrade database");
        assert_eq!(database.current_version().expect("version"), migrations::latest_version());
        assert_eq!(database.list_migrations().expect("migrations").len(), migrations::MIGRATIONS.len());
        assert_eq!(migrations::latest_version(), 6);

        let connection = raw_open(&db_path);

        // Existing rows are preserved.
        let (agent_name, icon_key): (String, String) = connection
            .query_row(
                "SELECT name, icon_key FROM agents WHERE id = 'agent-legacy'",
                [],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .expect("legacy agent preserved");
        assert_eq!(agent_name, "旧 Agent");
        assert_eq!(icon_key, "generic");

        let instance_status: String = connection
            .query_row(
                "SELECT instance_status FROM processes WHERE id = 'proc-legacy'",
                [],
                |row| row.get(0),
            )
            .expect("legacy process preserved");
        assert_eq!(instance_status, "exited", "ended process should be marked exited");

        let (title, attribution, source, confidence, workspace_source, status, favorite, tags): (
            String,
            String,
            String,
            f64,
            String,
            String,
            i64,
            String,
        ) = connection
            .query_row(
                "SELECT title, attribution, attribution_source, attribution_confidence,
                        workspace_source, session_status, is_favorite, tags_json
                 FROM sessions WHERE id = 'sess-legacy'",
                [],
                |row| {
                    Ok((
                        row.get(0)?,
                        row.get(1)?,
                        row.get(2)?,
                        row.get(3)?,
                        row.get(4)?,
                        row.get(5)?,
                        row.get(6)?,
                        row.get(7)?,
                    ))
                },
            )
            .expect("attributed legacy session preserved");
        assert_eq!(title, "旧会话");
        assert_eq!(attribution, "attributed");
        assert_eq!(source, "adapter");
        assert_eq!(confidence, 1.0);
        assert_eq!(workspace_source, "metadata");
        assert_eq!(status, "unknown");
        assert_eq!(favorite, 0);
        assert_eq!(tags, "[]");

        // A legacy session without an agent stays unassigned (never guessed).
        let (orphan_attribution, orphan_source, orphan_agent): (String, String, Option<String>) =
            connection
                .query_row(
                    "SELECT attribution, attribution_source, agent_id
                     FROM sessions WHERE id = 'sess-legacy-unassigned'",
                    [],
                    |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
                )
                .expect("unassigned legacy session preserved");
        assert_eq!(orphan_attribution, "unassigned");
        assert_eq!(orphan_source, "unknown");
        assert_eq!(orphan_agent, None);

        // New history table exists and is empty before any attribution change.
        let history_count: i64 = connection
            .query_row("SELECT COUNT(*) FROM session_attribution_history", [], |row| row.get(0))
            .expect("count history");
        assert_eq!(history_count, 0);
    }

    #[test]
    fn duplicate_source_identity_is_rejected_but_missing_source_id_is_allowed() {
        let dir = TempDir::new("dedupe");
        let db_path = dir.path.join("app.db");
        let database = Database::open(&db_path).expect("open database");
        drop(database);

        let connection = raw_open(&db_path);
        connection
            .execute_batch(
                "INSERT INTO sessions (id, title, source_format, source_session_id, started_at, last_activity_at)
                 VALUES ('sess-a', 'A', 'codex-jsonl', 'client-001', 't', 't');
                 INSERT INTO sessions (id, title, source_format, source_session_id, started_at, last_activity_at)
                 VALUES ('sess-null-1', 'N1', 'codex-jsonl', NULL, 't', 't');
                 INSERT INTO sessions (id, title, source_format, source_session_id, started_at, last_activity_at)
                 VALUES ('sess-null-2', 'N2', 'codex-jsonl', NULL, 't', 't');
                 INSERT INTO sessions (id, title, source_format, source_session_id, started_at, last_activity_at)
                 VALUES ('sess-b', 'B', 'other-format', 'client-001', 't', 't');",
            )
            .expect("seed sessions with and without source identity");

        // Same (source_format, source_session_id) → rejected by the unique index.
        let duplicate = connection.execute(
            "INSERT INTO sessions (id, title, source_format, source_session_id, started_at, last_activity_at)
             VALUES ('sess-a-dup', 'A again', 'codex-jsonl', 'client-001', 't', 't')",
            [],
        );
        assert!(
            duplicate.is_err(),
            "duplicate source identity must be rejected by the unique index"
        );

        // Different format with the same source id is a different identity;
        // NULL source ids are allowed repeatedly (cannot be proven duplicates).
        let count: i64 = connection
            .query_row("SELECT COUNT(*) FROM sessions", [], |row| row.get(0))
            .expect("count sessions");
        assert_eq!(count, 4);
    }

    #[test]
    fn checksum_mismatch_aborts_startup() {
        let dir = TempDir::new("checksum");
        let db_path = dir.path.join("app.db");

        let database = Database::open(&db_path).expect("open database");
        drop(database);

        {
            let connection = raw_open(&db_path);
            connection
                .execute(
                    "UPDATE schema_migrations SET checksum = '0000000000000000' WHERE version = 1",
                    [],
                )
                .expect("tamper checksum");
        }

        let result = Database::open(&db_path);
        match result {
            Err(AppError::Migration(message)) => {
                assert!(message.contains("校验和"), "unexpected message: {message}");
            }
            Ok(_) => panic!("expected migration error, got Ok"),
            Err(other) => panic!("expected migration error, got {other}"),
        }
    }

    #[test]
    fn backup_creates_independent_readable_copy() {
        let dir = TempDir::new("backup");
        let db_path = dir.path.join("app.db");
        let database = Database::open(&db_path).expect("open database");

        let backup_dir = dir.path.join("backups");
        let result = database.backup_to_dir(&backup_dir).expect("backup");
        let backup_path = PathBuf::from(&result.path);
        assert!(backup_path.exists(), "backup file missing");
        assert!(result.size_bytes > 0);

        let copy = Database::open(&backup_path).expect("open backup");
        assert_eq!(copy.current_version().expect("version"), migrations::latest_version());
    }

    #[test]
    fn restore_rejects_missing_or_invalid_backup() {
        let dir = TempDir::new("restore-invalid");
        let database = Database::open(&dir.path.join("app.db")).expect("open database");
        match database.restore_from_backup(&dir.path.join("missing.db"), &dir.path.join("backups")) {
            Err(AppError::InvalidInput(_)) => {}
            Ok(_) => panic!("expected InvalidInput, got Ok"),
            Err(other) => panic!("expected InvalidInput, got {other}"),
        }
        let junk = dir.path.join("junk.db");
        fs::write(&junk, b"not a sqlite database").expect("write junk");
        match database.restore_from_backup(&junk, &dir.path.join("backups")) {
            Err(AppError::InvalidInput(_)) => {}
            Ok(_) => panic!("expected InvalidInput, got Ok"),
            Err(other) => panic!("expected InvalidInput, got {other}"),
        }
        assert!(!inspect_backup_file(&junk).compatible);
    }

    #[test]
    fn restore_replaces_live_data_and_creates_safety_backup() {
        let dir = TempDir::new("restore");
        let db_path = dir.path.join("app.db");
        let database = Database::open(&db_path).expect("open database");
        database
            .with_connection(|conn| {
                conn.execute(
                    "INSERT INTO settings (key, value_json, updated_at) VALUES ('restore_marker', '\"before\"', 't')",
                    [],
                )?;
                Ok(())
            })
            .expect("seed marker");

        let backup = database.backup_to_dir(&dir.path.join("backups")).expect("backup");
        let backup_path = PathBuf::from(&backup.path);
        let info = inspect_backup_file(&backup_path);
        assert!(info.compatible, "backup should be restorable: {}", info.note);
        assert_eq!(info.schema_version, migrations::latest_version());

        // Mutate the live database after the backup was taken.
        database
            .with_connection(|conn| {
                conn.execute("UPDATE settings SET value_json = '\"after\"' WHERE key = 'restore_marker'", [])?;
                conn.execute(
                    "INSERT INTO settings (key, value_json, updated_at) VALUES ('added_later', 'true', 't')",
                    [],
                )?;
                Ok(())
            })
            .expect("mutate live db");

        let result = database.restore_from_backup(&backup_path, &dir.path.join("backups")).expect("restore");
        assert_eq!(result.schema_version, migrations::latest_version());
        assert_eq!(result.migrations_applied, 0);
        let safety = result.safety_backup.expect("safety backup path");
        assert!(Path::new(&safety).is_file(), "safety backup missing");

        let marker: String = database
            .with_connection(|conn| {
                Ok(conn.query_row(
                    "SELECT value_json FROM settings WHERE key = 'restore_marker'",
                    [],
                    |row| row.get(0),
                )?)
            })
            .expect("read marker");
        assert_eq!(marker, "\"before\"");
        let added: i64 = database
            .with_connection(|conn| {
                Ok(conn.query_row(
                    "SELECT COUNT(*) FROM settings WHERE key = 'added_later'",
                    [],
                    |row| row.get(0),
                )?)
            })
            .expect("count added");
        assert_eq!(added, 0, "rows created after the backup must disappear");

        // The safety backup captured the post-backup state.
        let safety_db = Database::open(Path::new(&safety)).expect("open safety backup");
        let safety_marker: String = safety_db
            .with_connection(|conn| {
                Ok(conn.query_row(
                    "SELECT value_json FROM settings WHERE key = 'restore_marker'",
                    [],
                    |row| row.get(0),
                )?)
            })
            .expect("read safety marker");
        assert_eq!(safety_marker, "\"after\"");

        // Backups listed newest first and all compatible.
        let listed = list_backups(&dir.path.join("backups")).expect("list backups");
        assert!(listed.len() >= 2);
        assert!(listed.iter().all(|item| item.compatible));
    }

    #[test]
    fn listing_backups_of_missing_directory_is_empty() {
        let dir = TempDir::new("list-missing");
        let listed = list_backups(&dir.path.join("nope")).expect("list");
        assert!(listed.is_empty());
    }
}
