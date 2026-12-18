//! Tauri command handlers: the only bridge between Rust and the frontend.
//! Commands stay thin; business logic lives in the owning modules.

pub mod app;
pub mod database;
pub mod export;
pub mod file_operations;
pub mod preview;
pub mod scan;
