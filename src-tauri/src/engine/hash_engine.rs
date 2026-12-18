//! Streaming BLAKE3 file hashing with stability verification.
//!
//! A file is hashed through a fixed, caller-provided buffer, so memory use is
//! independent of file size (files larger than 4 GiB are supported). The file
//! is opened once and its metadata is compared before and after hashing: a
//! file that changed while being read yields `Unstable` instead of a hash that
//! could poison duplicate detection.

use std::fs::File;
use std::io::Read;
use std::path::Path;

use crate::models::hash::Blake3Hash;
use crate::models::scan::{FileEntry, UnixTimestamp, system_time_to_unix};
use crate::scanner::identity::identity_from_handle;
use crate::scanner::paths::to_extended_length_path;

/// Default read buffer for hashing (1 MiB).
pub const DEFAULT_HASH_BUFFER_SIZE: usize = 1024 * 1024;

/// Metadata observed for one file at one moment.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileSnapshot {
    pub size: u64,
    pub modified_at: Option<UnixTimestamp>,
    pub identity: Option<String>,
}

impl FileSnapshot {
    /// Snapshot of the metadata stored when the file was discovered.
    pub fn from_entry(entry: &FileEntry) -> Self {
        Self {
            size: entry.size,
            modified_at: entry.modified_at,
            identity: entry.file_identity.clone(),
        }
    }

    /// Snapshot of an opened file (metadata read through the same handle).
    pub fn from_handle(file: &File) -> std::io::Result<Self> {
        let metadata = file.metadata()?;
        Ok(Self {
            size: metadata.len(),
            modified_at: metadata.modified().ok().and_then(system_time_to_unix),
            identity: identity_from_handle(file),
        })
    }

    /// Returns a human-readable reason when the two observations differ.
    /// Comparisons are skipped for fields one side could not observe.
    pub fn changed_since(&self, other: &Self) -> Option<&'static str> {
        if self.size != other.size {
            return Some("size changed");
        }
        if self.modified_at.is_some()
            && other.modified_at.is_some()
            && self.modified_at != other.modified_at
        {
            return Some("modification time changed");
        }
        if self.identity.is_some() && other.identity.is_some() && self.identity != other.identity {
            return Some("file identity changed");
        }
        None
    }
}

/// Outcome of a verified hash attempt.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum VerifiedHash {
    /// The file was stable and fully hashed.
    Hashed { hash: Blake3Hash, bytes_hashed: u64 },
    /// The file changed during or since discovery; no hash is returned.
    Unstable { reason: String },
}

/// Errors that prevent hashing entirely (the file is not returned as stable).
#[derive(Debug, thiserror::Error)]
pub enum HashError {
    #[error("cannot open '{path}': {source}")]
    Open {
        path: String,
        #[source]
        source: std::io::Error,
    },
    #[error("cannot read '{path}': {source}")]
    Read {
        path: String,
        #[source]
        source: std::io::Error,
    },
    #[error("hash buffer must not be empty")]
    EmptyBuffer,
}

/// Hashes `path` and verifies it did not change.
///
/// `expected` is the metadata captured when the file was discovered.
/// `buffer` is reused across files by the caller; its length is the read
/// size (e.g. 1 MiB). Long paths are opened through their extended-length form.
pub fn hash_file_verified(
    path: &Path,
    expected: &FileSnapshot,
    buffer: &mut [u8],
) -> Result<VerifiedHash, HashError> {
    if buffer.is_empty() {
        return Err(HashError::EmptyBuffer);
    }
    let display = path.display().to_string();
    let open_path = to_extended_length_path(path);
    let mut file = File::open(&open_path).map_err(|source| HashError::Open {
        path: display.clone(),
        source,
    })?;
    hash_open_file_verified(&mut file, &display, expected, buffer)
}

/// Hashes an already-open file from its current position to EOF, verifying
/// that it did not change around the read.
///
/// The caller keeps the handle open for the follow-up operation (rename,
/// delete), which is what closes the path-swap race: the handle identifies
/// the file, not the path.
pub fn hash_open_file_verified(
    file: &mut File,
    display_path: &str,
    expected: &FileSnapshot,
    buffer: &mut [u8],
) -> Result<VerifiedHash, HashError> {
    if buffer.is_empty() {
        return Err(HashError::EmptyBuffer);
    }
    let display = display_path.to_string();

    let before = FileSnapshot::from_handle(file).map_err(|source| HashError::Read {
        path: display.clone(),
        source,
    })?;
    if let Some(reason) = expected.changed_since(&before) {
        return Ok(VerifiedHash::Unstable {
            reason: format!("file changed since discovery: {reason}"),
        });
    }

    let mut hasher = blake3::Hasher::new();
    let mut bytes_hashed: u64 = 0;
    loop {
        let read = file.read(buffer).map_err(|source| HashError::Read {
            path: display.clone(),
            source,
        })?;
        if read == 0 {
            break;
        }
        hasher.update(&buffer[..read]);
        bytes_hashed += read as u64;
    }

    let after = FileSnapshot::from_handle(file).map_err(|source| HashError::Read {
        path: display.clone(),
        source,
    })?;
    if bytes_hashed != before.size {
        // Catches truncation/extension even if a timestamp was not updated.
        return Ok(VerifiedHash::Unstable {
            reason: format!(
                "bytes read ({bytes_hashed}) do not match the recorded size ({})",
                before.size
            ),
        });
    }
    if let Some(reason) = before.changed_since(&after) {
        return Ok(VerifiedHash::Unstable {
            reason: format!("file changed while hashing: {reason}"),
        });
    }

    Ok(VerifiedHash::Hashed {
        hash: Blake3Hash::from_bytes(*hasher.finalize().as_bytes()),
        bytes_hashed,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::io::Write;
    use tempfile::tempdir;

    fn snapshot_of(path: &Path) -> FileSnapshot {
        let file = File::open(path).expect("open for snapshot");
        FileSnapshot::from_handle(&file).expect("snapshot")
    }

    #[test]
    fn hashes_empty_file_with_known_vector() {
        let directory = tempdir().expect("temp dir");
        let path = directory.path().join("empty.bin");
        fs::write(&path, b"").expect("write empty");

        let expected = snapshot_of(&path);
        let mut buffer = [0u8; 16];
        let outcome = hash_file_verified(&path, &expected, &mut buffer).expect("hash");

        match outcome {
            VerifiedHash::Hashed { hash, bytes_hashed } => {
                assert_eq!(bytes_hashed, 0);
                assert_eq!(
                    hash.to_hex(),
                    "af1349b9f5f9a1a6a0404dea36dcc9499bcb25c9adc112b7cc9a93cae41f3262",
                    "BLAKE3 digest of the empty input"
                );
            }
            other => panic!("unexpected outcome: {other:?}"),
        }
    }

    #[test]
    fn streams_large_content_with_a_tiny_buffer() {
        let directory = tempdir().expect("temp dir");
        let path = directory.path().join("data.bin");
        let content: Vec<u8> = (0..200_000u32).map(|value| (value % 251) as u8).collect();
        fs::write(&path, &content).expect("write data");

        let expected = snapshot_of(&path);
        let mut buffer = [0u8; 7]; // forces many read iterations
        let outcome = hash_file_verified(&path, &expected, &mut buffer).expect("hash");

        match outcome {
            VerifiedHash::Hashed { hash, bytes_hashed } => {
                assert_eq!(bytes_hashed, content.len() as u64);
                assert_eq!(hash.to_hex(), blake3::hash(&content).to_hex().to_string());
            }
            other => panic!("unexpected outcome: {other:?}"),
        }
    }

    #[test]
    fn detects_file_changed_since_discovery() {
        let directory = tempdir().expect("temp dir");
        let path = directory.path().join("changing.bin");
        fs::write(&path, b"first version").expect("write");

        let expected = snapshot_of(&path);
        let mut handle = fs::OpenOptions::new()
            .append(true)
            .open(&path)
            .expect("open append");
        handle.write_all(b" extended").expect("append");
        drop(handle);

        let mut buffer = [0u8; 32];
        let outcome = hash_file_verified(&path, &expected, &mut buffer).expect("hash");
        assert!(matches!(outcome, VerifiedHash::Unstable { .. }));
    }

    #[test]
    fn rejects_empty_buffer() {
        let directory = tempdir().expect("temp dir");
        let path = directory.path().join("x.bin");
        fs::write(&path, b"x").expect("write");
        let expected = snapshot_of(&path);
        let mut buffer = [0u8; 0];
        assert!(matches!(
            hash_file_verified(&path, &expected, &mut buffer),
            Err(HashError::EmptyBuffer)
        ));
    }

    /// Sub-stage profile of one hashing pass. Values are nanoseconds.
    /// Run with: `cargo test --release --lib profile_hashing_stages -- --ignored --nocapture`
    #[test]
    #[ignore = "profiling: run with --ignored --nocapture"]
    fn profile_hashing_stages() {
        use std::io::Read;
        use std::time::Instant;

        fn nanos(started: Instant) -> u64 {
            u64::try_from(started.elapsed().as_nanos()).unwrap_or(u64::MAX)
        }

        fn print_stats(label: &str, samples: &mut [u64]) {
            if samples.is_empty() {
                return;
            }
            samples.sort_unstable();
            let length = samples.len();
            let average = samples.iter().map(|value| *value as f64).sum::<f64>() / length as f64;
            let percentile = |p: f64| -> f64 {
                let index = ((length as f64 * p).ceil() as usize)
                    .saturating_sub(1)
                    .min(length - 1);
                samples[index] as f64
            };
            println!(
                "{label:<18} avg={:>9.1}us min={:>9.1}us median={:>9.1}us p95={:>9.1}us p99={:>9.1}us max={:>9.1}us",
                average / 1000.0,
                samples[0] as f64 / 1000.0,
                percentile(0.5) / 1000.0,
                percentile(0.95) / 1000.0,
                percentile(0.99) / 1000.0,
                samples[length - 1] as f64 / 1000.0,
            );
        }

        let directory = tempdir().expect("temp dir");
        let mut paths = Vec::new();
        for index in 0..200u8 {
            let path = directory.path().join(format!("p-{index:03}.bin"));
            fs::write(&path, vec![index; 64 * 1024]).expect("write");
            paths.push(path);
        }

        let mut open_first = Vec::new();
        let mut open_second = Vec::new();
        let mut metadata_before = Vec::new();
        let mut identity_before = Vec::new();
        let mut read = Vec::new();
        let mut update = Vec::new();
        let mut verify = Vec::new();
        let mut close = Vec::new();
        let mut buffer = vec![0u8; 64 * 1024];

        for path in &paths {
            // First read-open of a freshly written file vs the next open.
            let started = Instant::now();
            let first = File::open(path).expect("open");
            open_first.push(nanos(started));
            drop(first);

            let started = Instant::now();
            let mut file = File::open(path).expect("reopen");
            open_second.push(nanos(started));

            let started = Instant::now();
            let metadata = file.metadata().expect("metadata");
            metadata_before.push(nanos(started));

            let started = Instant::now();
            let _identity = identity_from_handle(&file);
            identity_before.push(nanos(started));

            let _ = metadata.len();
            let mut hasher = blake3::Hasher::new();
            loop {
                let started = Instant::now();
                let bytes = file.read(&mut buffer).expect("read");
                read.push(nanos(started));
                if bytes == 0 {
                    break;
                }
                let started = Instant::now();
                hasher.update(&buffer[..bytes]);
                update.push(nanos(started));
            }

            let started = Instant::now();
            let _after = file.metadata().expect("metadata after");
            let _identity_after = identity_from_handle(&file);
            verify.push(nanos(started));

            let started = Instant::now();
            drop(file);
            close.push(nanos(started));
        }

        println!("--- hashing sub-stages (200 files x 64 KiB) ---");
        print_stats("open (first)", &mut open_first);
        print_stats("open (second)", &mut open_second);
        print_stats("metadata", &mut metadata_before);
        print_stats("identity", &mut identity_before);
        print_stats("read", &mut read);
        print_stats("blake3 update", &mut update);
        print_stats("verify+close-hash", &mut verify);
        print_stats("close", &mut close);
    }
}
