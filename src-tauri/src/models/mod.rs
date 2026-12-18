//! Domain models shared across modules and exposed to the frontend.
//! These are the single source of truth mirrored by `src/types/*.ts`.

pub mod app;
pub mod filesystem;
pub mod hash;
pub mod operations;
pub mod scan;
pub mod settings;

use std::fmt;

/// Error returned when a stored or user-provided string does not match an
/// enum variant.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ModelError {
    /// A string could not be parsed into the given enum.
    UnknownVariant { kind: &'static str, value: String },
}

impl fmt::Display for ModelError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnknownVariant { kind, value } => {
                write!(formatter, "unknown {kind} value: '{value}'")
            }
        }
    }
}

impl std::error::Error for ModelError {}
