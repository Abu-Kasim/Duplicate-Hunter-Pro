//! Transfer support shared by the handle-based file operations.
//!
//! Every file move now goes through `handle_ops` (open once, act on the
//! handle). This module keeps the bounded transfer buffer size and the error
//! type used by those operations; it performs no file mutations itself.

/// Copy buffer for cross-volume moves (bounded memory).
pub const TRANSFER_BUFFER_SIZE: usize = 1024 * 1024;

#[derive(Debug, thiserror::Error)]
pub enum TransferError {
    #[error("destination already exists: {0}")]
    DestinationExists(String),

    #[error("the copy at '{0}' did not verify against the source")]
    VerificationFailed(String),

    #[error("the source changed after it was verified")]
    SourceChanged,

    #[error("I/O error on '{path}': {source}")]
    Io {
        path: String,
        #[source]
        source: std::io::Error,
    },

    #[error("file was copied to '{destination}' but the source could not be removed: {message}")]
    SourceRemovalFailed {
        destination: String,
        message: String,
    },
}
