//! Errors of file operations exposed to the frontend as `{ code, message }`.

use serde::ser::{Serialize, SerializeStruct, Serializer};

use crate::database::DatabaseError;

use super::transfer::TransferError;

#[derive(Debug, thiserror::Error)]
pub enum FileOperationError {
    #[error(transparent)]
    Database(#[from] DatabaseError),

    #[error(transparent)]
    Transfer(#[from] TransferError),

    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),

    #[error("verification failed: {0}")]
    Verification(String),

    #[error("background file task failed: {0}")]
    TaskJoin(String),
}

impl FileOperationError {
    /// Stable machine-readable code exposed to the frontend.
    pub fn code(&self) -> &'static str {
        match self {
            Self::Database(_) => "database",
            Self::Transfer(_) => "transfer",
            Self::Io(_) => "io",
            Self::Verification(_) => "verification",
            Self::TaskJoin(_) => "task_join",
        }
    }
}

impl Serialize for FileOperationError {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let mut state = serializer.serialize_struct("FileOperationError", 2)?;
        state.serialize_field("code", self.code())?;
        state.serialize_field("message", &self.to_string())?;
        state.end()
    }
}
