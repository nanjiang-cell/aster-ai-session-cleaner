//! Embedded, versioned SQL migrations.
//!
//! To add a migration:
//! 1. Create `migrations/000N_description.sql` (never edit an existing file).
//! 2. Append a [`Migration`] entry with the next version number.
//! 3. Add a unit test covering the new schema.

use rusqlite::Connection;

use crate::errors::AppError;
use crate::models::database::SchemaMigrationInfo;

/// A single embedded migration.
pub struct Migration {
    pub version: i64,
    pub name: &'static str,
    pub sql: &'static str,
}

/// Ordered list of all migrations known to this build.
///
/// Never edit an existing migration: checksums of applied migrations are
/// verified at startup and a mismatch aborts startup. Append a new entry.
pub const MIGRATIONS: &[Migration] = &[
    Migration {
        version: 1,
        name: "init",
        sql: include_str!("../../migrations/0001_init.sql"),
    },
    Migration {
        version: 2,
        name: "session_attribution",
        sql: include_str!("../../migrations/0002_session_attribution.sql"),
    },
    Migration {
        version: 3,
        name: "session_source_identity",
        sql: include_str!("../../migrations/0003_session_source_identity.sql"),
    },
    Migration {
        version: 4,
        name: "session_token_count",
        sql: include_str!("../../migrations/0004_session_token_count.sql"),
    },
    Migration {
        version: 5,
        name: "deletion_tasks",
        sql: include_str!("../../migrations/0005_deletion_tasks.sql"),
    },
    Migration {
        version: 6,
        name: "custom_agents",
        sql: include_str!("../../migrations/0006_custom_agents.sql"),
    },
];

/// Highest migration version known to this build.
pub fn latest_version() -> i64 {
    MIGRATIONS.iter().map(|m| m.version).max().unwrap_or(0)
}

/// Creates the `schema_migrations` bookkeeping table if it does not exist.
pub fn ensure_migration_table(connection: &Connection) -> Result<(), AppError> {
    connection.execute_batch(
        "CREATE TABLE IF NOT EXISTS schema_migrations (
            version    INTEGER PRIMARY KEY,
            name       TEXT NOT NULL,
            checksum   TEXT NOT NULL,
            applied_at TEXT NOT NULL
        );",
    )?;
    Ok(())
}

/// Reads applied migrations ordered by version. Returns an empty list when the
/// bookkeeping table does not exist yet.
pub fn applied_records(connection: &Connection) -> Result<Vec<SchemaMigrationInfo>, AppError> {
    let table_exists: bool = connection.query_row(
        "SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE type = 'table' AND name = 'schema_migrations')",
        [],
        |row| row.get(0),
    )?;

    if !table_exists {
        return Ok(Vec::new());
    }

    let mut statement = connection.prepare(
        "SELECT version, name, checksum, applied_at FROM schema_migrations ORDER BY version ASC",
    )?;
    let rows = statement.query_map([], |row| {
        Ok(SchemaMigrationInfo {
            version: row.get(0)?,
            name: row.get(1)?,
            checksum: row.get(2)?,
            applied_at: row.get(3)?,
        })
    })?;

    let mut records = Vec::new();
    for row in rows {
        records.push(row?);
    }
    Ok(records)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn migrations_are_strictly_increasing() {
        let mut previous = 0;
        for migration in MIGRATIONS {
            assert!(
                migration.version > previous,
                "migration versions must increase"
            );
            previous = migration.version;
        }
        assert_eq!(latest_version(), previous);
    }

    #[test]
    fn migration_sql_is_not_empty() {
        for migration in MIGRATIONS {
            assert!(!migration.sql.trim().is_empty());
            assert!(!migration.name.trim().is_empty());
        }
    }
}
