//! Handle-based file operations that close path-swap (TOCTOU) races.
//!
//! A path verified once and used again is racy: the file behind it can be
//! replaced between the check and the destructive call. Here a file is opened
//! ONCE, verified through that handle, and renamed or deleted through the same
//! handle (`SetFileInformationByHandle`). The path is never trusted again.
//!
//! Containment checks use `GetFinalPathNameByHandleW`: the real path of the
//! open file, not the path that was requested.
//!
//! The application targets Windows; other platforms get a compiling fallback.

use std::fs::File;
use std::path::{Path, PathBuf};

use crate::engine::hash_engine::FileSnapshot;
use crate::models::hash::Blake3Hash;

use super::transfer::TransferError;

/// A file opened for a verified operation.
pub struct OpenedFile {
    file: File,
    display_path: PathBuf,
}

impl OpenedFile {
    /// The underlying handle, kept open across the operation.
    pub fn file(&mut self) -> &mut File {
        &mut self.file
    }

    /// Path the file was opened with (messages only).
    pub fn path(&self) -> &Path {
        &self.display_path
    }
}

fn io_error(path: &Path, source: std::io::Error) -> TransferError {
    TransferError::Io {
        path: path.display().to_string(),
        source,
    }
}

// -------------------------------------------------------------------------
// Windows implementation
// -------------------------------------------------------------------------

#[cfg(windows)]
mod platform {
    use super::*;
    use std::fs::OpenOptions;
    use std::io::{Read, Seek, SeekFrom, Write};
    use std::os::windows::ffi::OsStrExt;
    use std::os::windows::io::{AsRawHandle, FromRawHandle};

    impl OpenedFile {
        /// Real path of the open file, resolved by the OS from the handle.
        pub fn final_path(&self) -> Result<PathBuf, TransferError> {
            use windows_sys::Win32::Storage::FileSystem::GetFinalPathNameByHandleW;

            let handle = self.file.as_raw_handle();
            let mut buffer = vec![0u16; 512];
            loop {
                // SAFETY: the buffer is valid for its length and the handle is open.
                let length = unsafe {
                    GetFinalPathNameByHandleW(
                        handle as _,
                        buffer.as_mut_ptr(),
                        buffer.len() as u32,
                        0,
                    )
                };
                if length == 0 {
                    return Err(io_error(
                        &self.display_path,
                        std::io::Error::last_os_error(),
                    ));
                }
                if (length as usize) < buffer.len() {
                    let text = String::from_utf16_lossy(&buffer[..length as usize]);
                    return Ok(PathBuf::from(text));
                }
                buffer.resize(length as usize + 1, 0);
            }
        }

        /// Renames the open file through its handle. Never replaces an
        /// existing destination. Returns `Ok(false)` when the destination is
        /// on another volume (the caller then copies instead).
        pub fn try_rename_to(&mut self, destination: &Path) -> Result<bool, TransferError> {
            use windows_sys::Win32::Storage::FileSystem::SetFileInformationByHandle;

            // FILE_INFO_BY_HANDLE_CLASS::FileRenameInfo (stable Win32 ABI).
            const FILE_RENAME_INFO_CLASS: i32 = 3;

            // FILE_RENAME_INFORMATION is declared in unbound WDK metadata;
            // its layout is a stable Win32 ABI, redeclared here.
            #[repr(C)]
            struct FileRenameInformation {
                replace_if_exists: u8,
                root_directory: *mut core::ffi::c_void,
                file_name_length: u32,
                file_name: [u16; 1],
            }

            // Short paths work with the plain name; the extended-length form
            // is retried for long paths (some contexts reject `\\?\`).
            let plain = destination.to_path_buf();
            let extended = crate::scanner::paths::to_extended_length_path(destination);
            let mut candidates = vec![plain];
            if candidates[0] != extended {
                candidates.push(extended);
            }

            let mut last_error: Option<std::io::Error> = None;
            for candidate in candidates {
                let wide: Vec<u16> = candidate.as_os_str().encode_wide().collect();
                let name_offset = std::mem::offset_of!(FileRenameInformation, file_name);
                let length_offset = std::mem::offset_of!(FileRenameInformation, file_name_length);
                let root_offset = std::mem::offset_of!(FileRenameInformation, root_directory);
                // One extra NUL unit: some filesystem filters read the name as a
                // C string. The declared FileNameLength excludes it.
                let total = name_offset + wide.len() * 2 + 2;

                // Fill the buffer byte-wise: no unaligned pointer writes
                // (undefined behaviour once produced corrupted rename targets).
                let mut buffer = vec![0u8; total];
                buffer[length_offset..length_offset + 4].copy_from_slice(
                    &u32::try_from(wide.len() * 2)
                        .unwrap_or(u32::MAX)
                        .to_ne_bytes(),
                );
                buffer[root_offset..root_offset + 8].copy_from_slice(&0usize.to_ne_bytes());
                for (index, unit) in wide.iter().enumerate() {
                    let start = name_offset + index * 2;
                    buffer[start..start + 2].copy_from_slice(&unit.to_ne_bytes());
                }

                // SAFETY: valid handle; buffer is correctly sized and initialized.
                let succeeded = unsafe {
                    SetFileInformationByHandle(
                        self.file.as_raw_handle() as _,
                        FILE_RENAME_INFO_CLASS,
                        buffer.as_ptr() as _,
                        u32::try_from(total).unwrap_or(u32::MAX),
                    )
                };
                if succeeded != 0 {
                    return Ok(true);
                }

                let error = std::io::Error::last_os_error();
                match error.raw_os_error() {
                    // ERROR_NOT_SAME_DEVICE: the caller switches to copying.
                    Some(17) => return Ok(false),
                    // ERROR_ALREADY_EXISTS / ERROR_FILE_EXISTS
                    Some(183) | Some(80) => {
                        return Err(TransferError::DestinationExists(
                            destination.display().to_string(),
                        ));
                    }
                    // Name/path form rejected: retry with the other form.
                    Some(123) | Some(3) | Some(2) | Some(206) => {
                        last_error = Some(error);
                        continue;
                    }
                    _ => return Err(io_error(destination, error)),
                }
            }

            Err(io_error(
                destination,
                last_error.unwrap_or_else(|| std::io::Error::from_raw_os_error(123)),
            ))
        }

        /// Copies the open file to a new destination, verifies the copy
        /// through the destination handle, and leaves the source untouched.
        /// Returns the BLAKE3 hash of the copied bytes. The source must not
        /// change during the copy.
        pub fn copy_to_new_file(
            &mut self,
            destination: &Path,
            buffer: &mut [u8],
        ) -> Result<Blake3Hash, TransferError> {
            if buffer.is_empty() {
                return Err(io_error(
                    destination,
                    std::io::Error::new(std::io::ErrorKind::InvalidInput, "empty copy buffer"),
                ));
            }
            self.file
                .seek(SeekFrom::Start(0))
                .map_err(|error| io_error(&self.display_path, error))?;
            let source_before = FileSnapshot::from_handle(&self.file)
                .map_err(|error| io_error(&self.display_path, error))?;

            let mut destination_file = OpenOptions::new()
                .read(true)
                .write(true)
                .create_new(true)
                .open(destination)
                .map_err(|error| match error.kind() {
                    std::io::ErrorKind::AlreadyExists => {
                        TransferError::DestinationExists(destination.display().to_string())
                    }
                    _ => io_error(destination, error),
                })?;

            let mut hasher = blake3::Hasher::new();
            let copy_result = (|| -> std::io::Result<u64> {
                let mut copied = 0u64;
                loop {
                    let read = self.file.read(buffer)?;
                    if read == 0 {
                        break;
                    }
                    destination_file.write_all(&buffer[..read])?;
                    hasher.update(&buffer[..read]);
                    copied += read as u64;
                }
                destination_file.sync_all()?;
                Ok(copied)
            })();

            let copied = match copy_result {
                Ok(copied) => copied,
                Err(source) => {
                    drop(destination_file);
                    // Remove only the incomplete artifact created above.
                    let _ = std::fs::remove_file(destination);
                    return Err(io_error(destination, source));
                }
            };

            // The source must not have changed while it was copied.
            let source_after = FileSnapshot::from_handle(&self.file)
                .map_err(|error| io_error(&self.display_path, error))?;
            if source_before.changed_since(&source_after).is_some() {
                drop(destination_file);
                let _ = std::fs::remove_file(destination);
                return Err(TransferError::SourceChanged);
            }

            // Verify the bytes actually on disk through the destination handle.
            let verification = (|| -> std::io::Result<[u8; 32]> {
                destination_file.seek(SeekFrom::Start(0))?;
                let mut verify_hasher = blake3::Hasher::new();
                let mut total = 0u64;
                loop {
                    let read = destination_file.read(buffer)?;
                    if read == 0 {
                        break;
                    }
                    verify_hasher.update(&buffer[..read]);
                    total += read as u64;
                }
                if total != copied {
                    return Err(std::io::Error::new(
                        std::io::ErrorKind::InvalidData,
                        "copy size mismatch",
                    ));
                }
                Ok(*verify_hasher.finalize().as_bytes())
            })();
            let expected = *hasher.finalize().as_bytes();

            match verification {
                Ok(verified) if verified == expected => Ok(Blake3Hash::from_bytes(expected)),
                Ok(_) => {
                    drop(destination_file);
                    let _ = std::fs::remove_file(destination);
                    Err(TransferError::VerificationFailed(
                        destination.display().to_string(),
                    ))
                }
                Err(source) => {
                    drop(destination_file);
                    let _ = std::fs::remove_file(destination);
                    Err(io_error(destination, source))
                }
            }
        }

        /// Marks the open file for deletion and closes the handle.
        /// The file object itself is deleted, never a path.
        pub fn delete(self) -> Result<(), TransferError> {
            use windows_sys::Win32::Storage::FileSystem::SetFileInformationByHandle;

            // FILE_INFO_BY_HANDLE_CLASS values and disposition flags are a
            // stable Win32 ABI; the structs live in unbound WDK metadata.
            const FILE_DISPOSITION_INFO_CLASS: i32 = 4;
            const FILE_DISPOSITION_INFO_EX_CLASS: i32 = 21;
            const FILE_DISPOSITION_DELETE: u32 = 1;
            const FILE_DISPOSITION_POSIX_SEMANTICS: u32 = 2;

            #[repr(C)]
            struct FileDispositionInformation {
                delete_file: u8,
            }
            #[repr(C)]
            struct FileDispositionInformationEx {
                flags: u32,
            }

            let handle = self.file.as_raw_handle();
            let extended = FileDispositionInformationEx {
                flags: FILE_DISPOSITION_DELETE | FILE_DISPOSITION_POSIX_SEMANTICS,
            };
            // SAFETY: valid handle; the struct is correctly sized.
            let succeeded = unsafe {
                SetFileInformationByHandle(
                    handle as _,
                    FILE_DISPOSITION_INFO_EX_CLASS,
                    &extended as *const _ as _,
                    std::mem::size_of::<FileDispositionInformationEx>() as u32,
                )
            };
            if succeeded != 0 {
                return Ok(());
            }

            // Fallback for filesystems without POSIX delete semantics: mark
            // for deletion on close (completes when the last handle closes).
            let classic = FileDispositionInformation { delete_file: 1 };
            // SAFETY: as above.
            let fallback = unsafe {
                SetFileInformationByHandle(
                    handle as _,
                    FILE_DISPOSITION_INFO_CLASS,
                    &classic as *const _ as _,
                    std::mem::size_of::<FileDispositionInformation>() as u32,
                )
            };
            if fallback == 0 {
                return Err(io_error(
                    &self.display_path,
                    std::io::Error::last_os_error(),
                ));
            }
            Ok(())
            // The handle closes here, completing the fallback deletion.
        }
    }

    /// Opens a file for verified, handle-based operations:
    /// read + attributes + delete access, all sharing modes.
    pub fn open_for_operation(path: &Path) -> Result<OpenedFile, TransferError> {
        use windows_sys::Win32::Foundation::{GENERIC_READ, INVALID_HANDLE_VALUE};
        use windows_sys::Win32::Storage::FileSystem::{
            CreateFileW, DELETE, FILE_SHARE_DELETE, FILE_SHARE_READ, FILE_SHARE_WRITE,
            OPEN_EXISTING,
        };

        let open_path = crate::scanner::paths::to_extended_length_path(path);
        let mut wide: Vec<u16> = open_path.as_os_str().encode_wide().collect();
        wide.push(0);

        // SAFETY: `wide` is a null-terminated UTF-16 path. The returned handle
        // is checked and then owned by `File`.
        let handle = unsafe {
            CreateFileW(
                wide.as_ptr(),
                GENERIC_READ | DELETE,
                FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE,
                std::ptr::null(),
                OPEN_EXISTING,
                0,
                std::ptr::null_mut(),
            )
        };
        if handle == INVALID_HANDLE_VALUE {
            return Err(io_error(path, std::io::Error::last_os_error()));
        }
        // SAFETY: the handle is valid and unique; `File` takes ownership.
        let file = unsafe { File::from_raw_handle(handle as _) };
        Ok(OpenedFile {
            file,
            display_path: path.to_path_buf(),
        })
    }
}

// -------------------------------------------------------------------------
// Portable fallback (the application targets Windows)
// -------------------------------------------------------------------------

#[cfg(not(windows))]
mod platform {
    use super::*;
    use std::io::{Read, Seek, SeekFrom, Write};

    impl OpenedFile {
        pub fn final_path(&self) -> Result<PathBuf, TransferError> {
            std::fs::canonicalize(&self.display_path)
                .map_err(|error| io_error(&self.display_path, error))
        }

        pub fn try_rename_to(&mut self, destination: &Path) -> Result<bool, TransferError> {
            if destination.exists() {
                return Err(TransferError::DestinationExists(
                    destination.display().to_string(),
                ));
            }
            std::fs::rename(&self.display_path, destination)
                .map_err(|error| io_error(destination, error))?;
            Ok(true)
        }

        pub fn copy_to_new_file(
            &mut self,
            destination: &Path,
            buffer: &mut [u8],
        ) -> Result<(), TransferError> {
            self.file
                .seek(SeekFrom::Start(0))
                .map_err(|error| io_error(&self.display_path, error))?;
            let mut destination_file = std::fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(destination)
                .map_err(|error| match error.kind() {
                    std::io::ErrorKind::AlreadyExists => {
                        TransferError::DestinationExists(destination.display().to_string())
                    }
                    _ => io_error(destination, error),
                })?;
            let mut hasher = blake3::Hasher::new();
            loop {
                let read = self
                    .file
                    .read(buffer)
                    .map_err(|error| io_error(&self.display_path, error))?;
                if read == 0 {
                    break;
                }
                destination_file
                    .write_all(&buffer[..read])
                    .map_err(|error| io_error(destination, error))?;
                hasher.update(&buffer[..read]);
            }
            destination_file
                .sync_all()
                .map_err(|error| io_error(destination, error))?;
            let expected = *hasher.finalize().as_bytes();
            let actual =
                std::fs::read(destination).map_err(|error| io_error(destination, error))?;
            if blake3::hash(&actual).as_bytes() != &expected {
                let _ = std::fs::remove_file(destination);
                return Err(TransferError::VerificationFailed(
                    destination.display().to_string(),
                ));
            }
            Ok(())
        }

        pub fn delete(self) -> Result<(), TransferError> {
            std::fs::remove_file(&self.display_path)
                .map_err(|error| io_error(&self.display_path, error))
        }
    }

    pub fn open_for_operation(path: &Path) -> Result<OpenedFile, TransferError> {
        let file = File::open(path).map_err(|error| io_error(path, error))?;
        Ok(OpenedFile {
            file,
            display_path: path.to_path_buf(),
        })
    }
}

pub use platform::open_for_operation;

/// Moves an already opened (and verified) file without trusting its path.
///
/// Same volume: handle-based rename with no overwrite.
/// Cross volume: handle-based copy + verification, then handle-based delete
/// of the source. The source is never removed before the copy is verified,
/// and when `expected_hash` is given the copied bytes must match it (the hash
/// verified before the move) or the copy is discarded.
pub fn move_open_file(
    mut source: OpenedFile,
    destination: &Path,
    buffer: &mut [u8],
    expected_hash: Option<Blake3Hash>,
) -> Result<(), TransferError> {
    if source.try_rename_to(destination)? {
        return Ok(());
    }

    let copied_hash = source.copy_to_new_file(destination, buffer)?;
    if let Some(expected) = expected_hash {
        if copied_hash != expected {
            // The file changed after verification: keep the source and drop
            // the copy we just made.
            let _ = std::fs::remove_file(destination);
            return Err(TransferError::SourceChanged);
        }
    }

    source
        .delete()
        .map_err(|error| TransferError::SourceRemovalFailed {
            destination: destination.display().to_string(),
            message: error.to_string(),
        })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn repeated_unicode_renames_keep_exact_names() {
        let directory = tempfile::tempdir().expect("temp dir");
        let source_dir = directory.path().join("source");
        let destination_dir = directory.path().join("destination");
        fs::create_dir_all(&source_dir).expect("source dir");
        fs::create_dir_all(&destination_dir).expect("destination dir");

        for index in 0..100 {
            let source = source_dir.join(format!("s-{index}.bin"));
            fs::write(&source, b"payload").expect("write");
            let destination = destination_dir.join(format!("000001-{index:04}-ملف أول.bin"));

            let mut opened = open_for_operation(&source).expect("open");
            assert!(opened.try_rename_to(&destination).expect("rename"));

            let entries: Vec<String> = fs::read_dir(&destination_dir)
                .expect("read destination")
                .filter_map(|entry| entry.ok())
                .map(|entry| entry.file_name().to_string_lossy().to_string())
                .collect();
            assert!(
                entries.contains(&format!("000001-{index:04}-ملف أول.bin")),
                "iteration {index}: exact name missing, on disk: {entries:?}"
            );
            fs::remove_file(&destination).expect("cleanup");
        }
    }

    #[cfg(windows)]
    #[test]
    fn a_file_locked_without_delete_sharing_cannot_be_opened_for_deletion() {
        use std::os::windows::ffi::OsStrExt;
        use windows_sys::Win32::Foundation::{CloseHandle, GENERIC_READ, INVALID_HANDLE_VALUE};
        use windows_sys::Win32::Storage::FileSystem::{
            CreateFileW, FILE_SHARE_READ, OPEN_EXISTING,
        };

        let directory = tempfile::tempdir().expect("temp dir");
        let target = directory.path().join("locked.bin");
        fs::write(&target, b"payload").expect("write");

        let mut wide: Vec<u16> = target.as_os_str().encode_wide().collect();
        wide.push(0);
        // SAFETY: null-terminated path; the handle is closed below.
        let locker = unsafe {
            CreateFileW(
                wide.as_ptr(),
                GENERIC_READ,
                FILE_SHARE_READ,
                std::ptr::null(),
                OPEN_EXISTING,
                0,
                std::ptr::null_mut(),
            )
        };
        assert_ne!(locker, INVALID_HANDLE_VALUE);

        let opened = open_for_operation(&target);
        assert!(
            opened.is_err(),
            "a locked file cannot be opened with delete access"
        );
        assert!(target.exists());

        // SAFETY: the handle was created above and is closed exactly once.
        unsafe { CloseHandle(locker) };
    }
    #[test]
    fn rename_open_file_works() {
        let directory = tempfile::tempdir().expect("temp dir");
        let source = directory.path().join("source.bin");
        fs::write(&source, b"payload").expect("write");
        let destination = directory.path().join("destination.bin");

        let mut opened = open_for_operation(&source).expect("open");
        assert!(opened.try_rename_to(&destination).expect("rename"));
        assert!(!source.exists());
        assert_eq!(fs::read(&destination).expect("read"), b"payload");
    }

    #[test]
    fn delete_open_file_works() {
        let directory = tempfile::tempdir().expect("temp dir");
        let target = directory.path().join("target.bin");
        fs::write(&target, b"payload").expect("write");

        let opened = open_for_operation(&target).expect("open");
        opened.delete().expect("delete");
        assert!(!target.exists());
    }

    #[test]
    fn operation_follows_the_handle_after_a_path_swap() {
        let directory = tempfile::tempdir().expect("temp dir");
        let target = directory.path().join("target.bin");
        fs::write(&target, b"original").expect("write");

        let mut opened = open_for_operation(&target).expect("open");

        // Swap the path behind the handle: move the original away and put a
        // different file at the same path.
        let moved_away = directory.path().join("moved-away.bin");
        fs::rename(&target, &moved_away).expect("move original away");
        fs::write(&target, b"impostor").expect("write impostor");

        let destination = directory.path().join("destination.bin");
        assert!(opened.try_rename_to(&destination).expect("rename"));

        assert_eq!(
            fs::read(&destination).expect("read"),
            b"original",
            "the handle's file is moved"
        );
        assert_eq!(
            fs::read(&target).expect("read"),
            b"impostor",
            "the swapped-in file is untouched"
        );
    }

    #[test]
    fn delete_follows_the_handle_after_a_path_swap() {
        let directory = tempfile::tempdir().expect("temp dir");
        let target = directory.path().join("target.bin");
        fs::write(&target, b"original").expect("write");
        let opened = open_for_operation(&target).expect("open");

        let moved_away = directory.path().join("moved-away.bin");
        fs::rename(&target, &moved_away).expect("move original away");
        fs::write(&target, b"impostor").expect("write impostor");

        opened.delete().expect("delete");

        assert!(!moved_away.exists(), "the handle's file is deleted");
        assert_eq!(
            fs::read(&target).expect("read"),
            b"impostor",
            "the swapped-in file is untouched"
        );
    }

    #[test]
    fn rename_after_hashing_into_another_directory() {
        let source_dir = tempfile::tempdir().expect("source dir");
        let destination_dir = tempfile::tempdir().expect("destination dir");
        let source = source_dir.path().join("source.bin");
        fs::write(&source, vec![7u8; 4096]).expect("write");
        let destination = destination_dir.path().join("destination.bin");

        let mut opened = open_for_operation(&source).expect("open");
        let mut buffer = vec![0u8; 1024];
        let outcome = crate::engine::hash_engine::hash_open_file_verified(
            opened.file(),
            &source.display().to_string(),
            &crate::engine::hash_engine::FileSnapshot {
                size: 4096,
                modified_at: None,
                identity: None,
            },
            &mut buffer,
        )
        .expect("hash");
        assert!(matches!(
            outcome,
            crate::engine::hash_engine::VerifiedHash::Hashed { .. }
        ));

        assert!(opened.try_rename_to(&destination).expect("rename"));
        assert!(!source.exists());
        assert_eq!(fs::read(&destination).expect("read"), vec![7u8; 4096]);
    }
}
