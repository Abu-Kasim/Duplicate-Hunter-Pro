//! Hashing and duplicate detection.
//!
//! `hash_engine` provides streaming BLAKE3 hashing with stability checks.
//! Duplicate detection itself is orchestrated by the scan runner, which
//! groups candidates by size and hash.

pub mod hash_engine;
