use serde::ser::{Serialize, SerializeStruct, Serializer};

/// Errors produced by the database layer.
///
/// The enum is serializable for Tauri commands as `{ code, message }` without
/// leaking SQL or filesystem internals beyond what the message contains.
#[derive(Debug, thiserror::Error)]
pub enum DatabaseError {
    #[error("SQLite error: {0}")]
    Sqlite(#[from] rusqlite::Error),

    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),

    #[error("JSON error: {0}")]
    Json(#[from] serde_json::Error),

    #[error("database schema version {database} is newer than supported version {supported}")]
    SchemaTooNew { database: i64, supported: i64 },

    #[error("SQLite did not enable WAL mode (reported journal mode: {0})")]
    WalUnavailable(String),

    #[error("database integrity check failed: {0}")]
    IntegrityCheckFailed(String),

    #[error("value for {field} does not fit in SQLite INTEGER: {value}")]
    ValueOutOfRange { field: &'static str, value: u64 },

    #[error("invalid pagination request: page={page}, page_size={page_size}")]
    InvalidPagination { page: u32, page_size: u32 },

    #[error("invalid batch size: {0} (must be greater than zero)")]
    InvalidBatchSize(usize),

    #[error("invalid stored setting '{key}'")]
    InvalidSetting { key: String },

    #[error("invalid stored value in {column}: '{value}'")]
    InvalidStoredValue { column: &'static str, value: String },

    #[error("row {id} not found in {table}")]
    MissingRow { table: &'static str, id: i64 },

    #[error("database lock poisoned")]
    LockPoisoned,

    #[error("background database task failed: {0}")]
    TaskJoin(String),
}

/// Convenient result alias for the database layer.
pub type DbResult<T> = Result<T, DatabaseError>;

impl DatabaseError {
    /// Stable machine-readable code exposed to the frontend.
    pub fn code(&self) -> &'static str {
        match self {
            Self::Sqlite(_) => "sqlite",
            Self::Io(_) => "io",
            Self::Json(_) => "json",
            Self::SchemaTooNew { .. } => "schema_too_new",
            Self::WalUnavailable(_) => "wal_unavailable",
            Self::IntegrityCheckFailed(_) => "integrity_check_failed",
            Self::ValueOutOfRange { .. } => "value_out_of_range",
            Self::InvalidPagination { .. } => "invalid_pagination",
            Self::InvalidBatchSize(_) => "invalid_batch_size",
            Self::InvalidSetting { .. } => "invalid_setting",
            Self::InvalidStoredValue { .. } => "invalid_stored_value",
            Self::MissingRow { .. } => "missing_row",
            Self::LockPoisoned => "lock_poisoned",
            Self::TaskJoin(_) => "task_join",
        }
    }
}

impl Serialize for DatabaseError {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let mut state = serializer.serialize_struct("DatabaseError", 2)?;
        state.serialize_field("code", self.code())?;
        state.serialize_field("message", &self.to_string())?;
        state.end()
    }
}
