use std::collections::HashSet;

use rusqlite::{Connection, params};

use super::error::{DatabaseError, DbResult};
use crate::models::scan::now_unix_timestamp;

/// One embedded, versioned schema migration.
pub struct Migration {
    pub version: i64,
    pub name: &'static str,
    pub sql: &'static str,
}

/// All migrations known to this binary, in ascending version order.
pub const MIGRATIONS: &[Migration] = &[
    Migration {
        version: 1,
        name: "initial_schema",
        sql: include_str!("../../migrations/0001_initial_schema.sql"),
    },
    Migration {
        version: 2,
        name: "performance_indexes",
        sql: include_str!("../../migrations/0002_performance_indexes.sql"),
    },
];

/// Highest migration version supported by this binary.
pub fn latest_version() -> i64 {
    MIGRATIONS
        .iter()
        .map(|migration| migration.version)
        .max()
        .unwrap_or(0)
}

/// Applies all pending migrations inside individual transactions.
///
/// Running this twice is a no-op: applied versions are recorded in
/// `schema_migrations`. A database created by a newer binary is rejected
/// instead of being silently used.
pub fn migrate(connection: &mut Connection) -> DbResult<()> {
    connection.execute_batch(
        "CREATE TABLE IF NOT EXISTS schema_migrations (
            version    INTEGER PRIMARY KEY,
            applied_at INTEGER NOT NULL
        );",
    )?;

    let applied: HashSet<i64> = {
        let mut statement = connection.prepare("SELECT version FROM schema_migrations")?;
        let rows = statement.query_map([], |row| row.get::<_, i64>(0))?;
        rows.collect::<Result<HashSet<_>, _>>()?
    };

    if let Some(highest) = applied.iter().copied().max() {
        if highest > latest_version() {
            return Err(DatabaseError::SchemaTooNew {
                database: highest,
                supported: latest_version(),
            });
        }
    }

    for migration in MIGRATIONS {
        if applied.contains(&migration.version) {
            continue;
        }
        let transaction = connection.transaction()?;
        transaction.execute_batch(migration.sql)?;
        transaction.execute(
            "INSERT INTO schema_migrations (version, applied_at) VALUES (?1, ?2)",
            params![migration.version, now_unix_timestamp()],
        )?;
        transaction.commit()?;
        let _ = migration.name;
    }
    Ok(())
}
