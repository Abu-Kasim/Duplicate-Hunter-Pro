//! Safe file management: quarantine, restore and the operation log.
//! No destructive operation may bypass this module.
//!
//! Phase 3B implements quarantine and restore. Permanent deletion ("purge")
//! is deliberately not implemented.

pub mod error;
pub mod handle_ops;
pub mod purge;
pub mod quarantine;
pub mod transfer;

pub use error::FileOperationError;
