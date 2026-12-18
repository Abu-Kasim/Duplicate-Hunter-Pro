//! Windows file identity: volume serial number + file index.
//!
//! Two paths with the same identity point to the same physical file (NTFS
//! hardlinks). The identity is formatted as `{volume:08x}:{index:016x}`.
//! On non-Windows platforms it is unavailable (`None`).

use std::path::Path;

/// Identity of the file behind `path`, or `None` when unavailable.
#[cfg(windows)]
pub fn file_identity(path: &Path) -> Option<String> {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Foundation::{CloseHandle, INVALID_HANDLE_VALUE};
    use windows_sys::Win32::Storage::FileSystem::{
        CreateFileW, FILE_READ_ATTRIBUTES, FILE_SHARE_DELETE, FILE_SHARE_READ, FILE_SHARE_WRITE,
        GetFileInformationByHandle, OPEN_EXISTING,
    };

    let mut wide: Vec<u16> = path.as_os_str().encode_wide().collect();
    wide.push(0);

    // SAFETY: `wide` is a null-terminated UTF-16 path. The handle is checked
    // against INVALID_HANDLE_VALUE and closed exactly once below.
    let handle = unsafe {
        CreateFileW(
            wide.as_ptr(),
            FILE_READ_ATTRIBUTES,
            FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE,
            std::ptr::null(),
            OPEN_EXISTING,
            0,
            std::ptr::null_mut(),
        )
    };
    if handle == INVALID_HANDLE_VALUE {
        return None;
    }

    let mut info = windows_sys::Win32::Storage::FileSystem::BY_HANDLE_FILE_INFORMATION::default();
    // SAFETY: the handle is valid and `info` is a correctly sized out-struct.
    let succeeded = unsafe { GetFileInformationByHandle(handle, &mut info) };
    // SAFETY: the handle was created above and is not used afterwards.
    unsafe { CloseHandle(handle) };
    if succeeded == 0 {
        return None;
    }

    Some(format_identity(&info))
}

/// Identity of an already opened file handle.
#[cfg(windows)]
pub fn identity_from_handle(file: &std::fs::File) -> Option<String> {
    use std::os::windows::io::AsRawHandle;
    use windows_sys::Win32::Storage::FileSystem::{
        BY_HANDLE_FILE_INFORMATION, GetFileInformationByHandle,
    };

    let mut info = BY_HANDLE_FILE_INFORMATION::default();
    // SAFETY: the file owns a valid handle and `info` is a correctly sized
    // out-struct.
    let succeeded = unsafe { GetFileInformationByHandle(file.as_raw_handle() as _, &mut info) };
    if succeeded == 0 {
        return None;
    }
    Some(format_identity(&info))
}

#[cfg(windows)]
fn format_identity(
    info: &windows_sys::Win32::Storage::FileSystem::BY_HANDLE_FILE_INFORMATION,
) -> String {
    let index = (u64::from(info.nFileIndexHigh) << 32) | u64::from(info.nFileIndexLow);
    format!("{:08x}:{index:016x}", info.dwVolumeSerialNumber)
}

/// Non-Windows fallback (the application targets Windows).
#[cfg(not(windows))]
pub fn file_identity(_path: &Path) -> Option<String> {
    None
}

/// Non-Windows fallback (the application targets Windows).
#[cfg(not(windows))]
pub fn identity_from_handle(_file: &std::fs::File) -> Option<String> {
    None
}
