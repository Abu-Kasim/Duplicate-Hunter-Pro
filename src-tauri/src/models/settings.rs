use serde::{Deserialize, Serialize};

/// Policy controlling reuse of hashes from previous scans.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum HashReusePolicy {
    /// Always rehash. Metadata equality is never treated as proof that file
    /// contents are unchanged.
    #[default]
    Conservative,
    /// Reuse a stored hash only when size, modification time and file
    /// identity all match. Documented limitation: a modification that
    /// preserves all three values is not detected.
    Fast,
}

/// Typed application settings persisted in the `settings` key/value table.
///
/// Each field is stored under its own key as JSON text, so individual settings
/// can be read or updated without rewriting the whole set.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ApplicationSettings {
    /// UI language code, e.g. `en` or `ar`.
    pub language: String,
    /// UI theme, e.g. `dark` or `light`.
    pub theme: String,
    /// Upper bound for scanner worker threads. `0` means automatic.
    pub max_scan_threads: u32,
    /// Reuse hashes for files whose path, size and mtime are unchanged.
    pub hash_cache_enabled: bool,
    /// Rows per transaction when inserting files in batches.
    pub batch_size: u32,
    /// Hash reuse policy for incremental scans.
    pub hash_reuse_policy: HashReusePolicy,
    /// Hashing worker threads (1..=8). Each worker owns a hash buffer, so more
    /// workers mean more disk activity and memory.
    pub hash_workers: u32,
}

impl Default for ApplicationSettings {
    fn default() -> Self {
        Self {
            language: "en".to_string(),
            theme: "dark".to_string(),
            max_scan_threads: 0,
            hash_cache_enabled: true,
            batch_size: 1_000,
            hash_reuse_policy: HashReusePolicy::Conservative,
            hash_workers: 1,
        }
    }
}
