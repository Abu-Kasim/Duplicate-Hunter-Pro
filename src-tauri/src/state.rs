use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use crate::database::Database;
use crate::scanner::runner::ScanEngineError;

/// Shared application state managed by Tauri.
pub struct AppState {
    pub database: Arc<Database>,
    pub scans: Arc<ScanManager>,
    /// Folder holding quarantined files (inside the app data directory).
    pub quarantine_dir: PathBuf,
}

/// Tracks the single active scan and its cooperative cancellation token.
#[derive(Default)]
pub struct ScanManager {
    active: Mutex<Option<ActiveScan>>,
}

struct ActiveScan {
    scan_id: i64,
    cancel: Arc<AtomicBool>,
}

impl ScanManager {
    pub fn new() -> Self {
        Self::default()
    }

    /// Id of the scan currently running, if any.
    pub fn active_scan_id(&self) -> Option<i64> {
        self.active
            .lock()
            .ok()
            .and_then(|guard| guard.as_ref().map(|active| active.scan_id))
    }

    /// Reserves the single scan slot and returns its cancellation token.
    /// Only one scan runs at a time, keeping SQLite writes and disk load
    /// predictable.
    pub fn try_start(&self, scan_id: i64) -> Result<Arc<AtomicBool>, ScanEngineError> {
        let mut guard = self
            .active
            .lock()
            .map_err(|_| ScanEngineError::LockPoisoned)?;
        if let Some(active) = guard.as_ref() {
            return Err(ScanEngineError::AlreadyRunning(active.scan_id));
        }
        let cancel = Arc::new(AtomicBool::new(false));
        *guard = Some(ActiveScan {
            scan_id,
            cancel: Arc::clone(&cancel),
        });
        Ok(cancel)
    }

    /// Requests cooperative cancellation of the given scan.
    pub fn request_cancel(&self, scan_id: i64) -> Result<(), ScanEngineError> {
        let guard = self
            .active
            .lock()
            .map_err(|_| ScanEngineError::LockPoisoned)?;
        match guard.as_ref() {
            Some(active) if active.scan_id == scan_id => {
                active.cancel.store(true, Ordering::SeqCst);
                Ok(())
            }
            _ => Err(ScanEngineError::NotRunning(scan_id)),
        }
    }

    /// Releases the slot once the worker has finished.
    pub fn finish(&self, scan_id: i64) {
        if let Ok(mut guard) = self.active.lock() {
            if guard
                .as_ref()
                .is_some_and(|active| active.scan_id == scan_id)
            {
                *guard = None;
            }
        }
    }
}
