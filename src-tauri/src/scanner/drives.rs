//! Safe Windows drive enumeration.
//!
//! Uses the Windows API directly (`GetLogicalDriveStringsW` +
//! `GetDriveTypeW`) instead of probing every letter with `fs::metadata`,
//! which can block or pop system dialogs for empty optical drives.
//! Enumeration never starts a scan by itself.

use crate::models::filesystem::{DriveInfo, DriveType};

/// Lists mounted drive roots with their type, sorted by root path.
#[cfg(windows)]
pub fn list_drives() -> Vec<DriveInfo> {
    use windows_sys::Win32::Storage::FileSystem::{GetDriveTypeW, GetLogicalDriveStringsW};
    use windows_sys::Win32::System::WindowsProgramming::{
        DRIVE_CDROM, DRIVE_FIXED, DRIVE_RAMDISK, DRIVE_REMOTE, DRIVE_REMOVABLE,
    };

    let mut drives = Vec::new();
    let mut buffer = vec![0u16; 512];

    // SAFETY: the buffer is valid for `buffer.len()` u16 elements and the API
    // writes at most that many. It returns the number of characters written.
    let mut length = unsafe { GetLogicalDriveStringsW(buffer.len() as u32, buffer.as_mut_ptr()) };
    if length == 0 {
        return drives;
    }
    if length as usize >= buffer.len() {
        buffer.resize(length as usize + 1, 0);
        // SAFETY: same contract as above with the resized buffer.
        length = unsafe { GetLogicalDriveStringsW(buffer.len() as u32, buffer.as_mut_ptr()) };
        if length == 0 {
            return drives;
        }
    }

    for chunk in buffer[..length as usize].split(|unit| *unit == 0) {
        if chunk.is_empty() {
            continue;
        }
        let root = String::from_utf16_lossy(chunk);
        let mut terminated: Vec<u16> = chunk.to_vec();
        terminated.push(0);

        // SAFETY: `terminated` is a null-terminated wide string ending with a
        // backslash, exactly what GetDriveTypeW requires.
        let raw_type = unsafe { GetDriveTypeW(terminated.as_ptr()) };
        let drive_type = match raw_type {
            DRIVE_FIXED => DriveType::Fixed,
            DRIVE_REMOVABLE => DriveType::Removable,
            DRIVE_REMOTE => DriveType::Network,
            DRIVE_CDROM => DriveType::CdRom,
            DRIVE_RAMDISK => DriveType::RamDisk,
            _ => DriveType::Unknown,
        };

        // `DRIVE_NO_ROOT_DIR` maps to Unknown together with truly unknown
        // types; a letter without a mounted volume has an empty root and is
        // skipped above.
        drives.push(DriveInfo { root, drive_type });
    }

    drives.sort_by(|left, right| left.root.cmp(&right.root));
    drives
}

/// Non-Windows fallback: the application targets Windows, but the crate must
/// still compile elsewhere for CI.
#[cfg(not(windows))]
pub fn list_drives() -> Vec<DriveInfo> {
    Vec::new()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lists_mounted_drives_with_trailing_separator() {
        let drives = list_drives();

        #[cfg(windows)]
        {
            assert!(!drives.is_empty(), "Windows must report at least one drive");
            for drive in &drives {
                assert!(
                    drive.root.ends_with('\\'),
                    "drive root must end with a separator: {}",
                    drive.root
                );
                let letter = drive.root.chars().next().expect("non-empty root");
                assert!(
                    letter.is_ascii_alphabetic(),
                    "unexpected root: {}",
                    drive.root
                );
            }

            let system_drive = std::env::var("SystemDrive").unwrap_or_else(|_| "C:".to_string());
            let expected = format!("{}\\", system_drive);
            assert!(
                drives
                    .iter()
                    .any(|drive| drive.root.eq_ignore_ascii_case(&expected)),
                "system drive {expected} must be listed"
            );
        }

        #[cfg(not(windows))]
        assert!(drives.is_empty());
    }
}
