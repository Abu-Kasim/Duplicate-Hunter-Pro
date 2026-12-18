use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard};
use std::time::Duration;

use rusqlite::Connection;

use super::error::DatabaseError;
use super::error::DbResult;
use super::migrations;

/// How long SQLite waits for a competing lock before failing.
const BUSY_TIMEOUT: Duration = Duration::from_millis(5_000);

/// Owns the single write connection to the SQLite database.
///
/// SQLite allows one writer at a time. A single connection guarded by a mutex
/// keeps the model simple and predictable; no connection pool is needed.
/// Callers must run long operations off the UI thread (see
/// `commands::database`).
pub struct Database {
    connection: Mutex<Connection>,
    path: PathBuf,
}

impl Database {
    /// Opens (or creates) the database, applies pragmas and runs migrations.
    pub fn open(path: impl AsRef<Path>) -> DbResult<Self> {
        let path = path.as_ref().to_path_buf();
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }

        let connection = Connection::open(&path)?;
        Self::configure(&connection)?;

        let database = Self {
            connection: Mutex::new(connection),
            path,
        };
        {
            let mut guard = database.connection()?;
            migrations::migrate(&mut guard)?;
        }
        Ok(database)
    }

    fn configure(connection: &Connection) -> DbResult<()> {
        // WAL is required for this file database. SQLite reports the actual
        // mode back, so it is validated instead of assumed.
        let journal_mode: String =
            connection.query_row("PRAGMA journal_mode = WAL", [], |row| row.get(0))?;
        if !journal_mode.eq_ignore_ascii_case("wal") {
            return Err(DatabaseError::WalUnavailable(journal_mode));
        }
        connection.pragma_update(None, "foreign_keys", true)?;
        connection.pragma_update(None, "synchronous", "NORMAL")?;
        connection.busy_timeout(BUSY_TIMEOUT)?;
        Ok(())
    }

    /// Locks and returns the shared connection.
    pub fn connection(&self) -> DbResult<MutexGuard<'_, Connection>> {
        self.connection
            .lock()
            .map_err(|_| DatabaseError::LockPoisoned)
    }

    /// Filesystem path of the database file.
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Runs `PRAGMA integrity_check` and fails unless SQLite reports `ok`.
    pub fn integrity_check(&self) -> DbResult<()> {
        let connection = self.connection()?;
        let result: String =
            connection.query_row("PRAGMA integrity_check", [], |row| row.get(0))?;
        if result.eq_ignore_ascii_case("ok") {
            Ok(())
        } else {
            Err(DatabaseError::IntegrityCheckFailed(result))
        }
    }
}
