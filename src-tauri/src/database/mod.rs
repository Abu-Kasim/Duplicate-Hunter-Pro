//! SQLite persistence: connection, migrations and typed repositories.
//!
//! The full schema lives in `src-tauri/migrations/` and is summarized in
//! `docs/DATABASE.md`. Design rules:
//!   * one guarded write connection (SQLite has a single writer)
//!   * parameterized SQL only
//!   * audit records are never cascaded away
//!   * long work runs outside the UI thread via `commands::database`

pub mod connection;
pub mod error;
pub mod migrations;
pub mod repository;

pub use connection::Database;
pub use error::{DatabaseError, DbResult};
