//! Path helpers shared by validation and scanning.
//!
//! Windows paths are UTF-16 and case-insensitive. Internally the scanner works
//! on UTF-8 `String`s; paths that cannot be represented are reported (never
//! silently dropped) by the scanner.
//!
//! Long paths: `\\?\` (or `\\?\UNC\`) extended-length prefixes lift the
//! MAX_PATH limit. Traversal uses the prefixed form while storage and display
//! keep the user-visible path.

use std::path::{Path, PathBuf};

/// Adds the extended-length prefix so paths longer than MAX_PATH work.
/// Non-absolute paths are returned unchanged.
pub fn to_extended_length_path(path: &Path) -> PathBuf {
    if !path.is_absolute() {
        return path.to_path_buf();
    }
    let text = path.to_string_lossy();
    if text.starts_with(r"\\?\") {
        return path.to_path_buf();
    }
    if let Some(rest) = text.strip_prefix(r"\\") {
        return PathBuf::from(format!(r"\\?\UNC\{rest}"));
    }
    PathBuf::from(format!(r"\\?\{text}"))
}

/// Removes the extended-length prefix for display and storage.
pub fn strip_extended_length_prefix(path: &Path) -> PathBuf {
    let text = path.to_string_lossy();
    if let Some(rest) = text.strip_prefix(r"\\?\UNC\") {
        PathBuf::from(format!(r"\\{rest}"))
    } else if let Some(rest) = text.strip_prefix(r"\\?\") {
        PathBuf::from(rest)
    } else {
        path.to_path_buf()
    }
}

/// Normalizes a path for comparisons: drops the `\\?\` prefix, unifies
/// separators, trims trailing separators and lowercases (Windows paths are
/// case-insensitive).
pub fn comparison_key(path: &str) -> String {
    let without_prefix = if let Some(rest) = path.strip_prefix(r"\\?\UNC\") {
        format!(r"\\{rest}")
    } else if let Some(rest) = path.strip_prefix(r"\\?\") {
        rest.to_string()
    } else {
        path.to_string()
    };

    without_prefix
        .trim_end_matches(['\\', '/'])
        .replace('/', "\\")
        .to_lowercase()
}

/// True when `ancestor` equals `candidate` or is one of its parent folders.
pub fn is_ancestor_or_same(ancestor: &str, candidate: &str) -> bool {
    if candidate == ancestor {
        return true;
    }
    match candidate.strip_prefix(ancestor) {
        Some(rest) => rest.starts_with('\\'),
        None => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extended_prefix_roundtrip() {
        let local = Path::new(r"C:\Users\Test\مجلد");
        let extended = to_extended_length_path(local);
        assert_eq!(extended, PathBuf::from(r"\\?\C:\Users\Test\مجلد"));
        assert_eq!(strip_extended_length_prefix(&extended), local);

        let unc = Path::new(r"\\server\share\data");
        let extended_unc = to_extended_length_path(unc);
        assert_eq!(extended_unc, PathBuf::from(r"\\?\UNC\server\share\data"));
        assert_eq!(strip_extended_length_prefix(&extended_unc), unc);

        // Already extended: unchanged, no double prefix.
        assert_eq!(to_extended_length_path(&extended), extended);
        // Relative paths are not prefixed.
        assert_eq!(
            to_extended_length_path(Path::new("relative")),
            PathBuf::from("relative")
        );
    }

    #[test]
    fn comparison_key_handles_prefixes_and_case() {
        assert_eq!(comparison_key(r"\\?\C:\Data\"), comparison_key(r"c:\data"));
        assert_eq!(
            comparison_key(r"\\?\UNC\server\share"),
            comparison_key(r"\\SERVER\Share")
        );
        assert!(is_ancestor_or_same(r"c:\data", r"c:\data\sub"));
        assert!(is_ancestor_or_same(r"c:\data", r"c:\data"));
        assert!(!is_ancestor_or_same(r"c:\data", r"c:\database"));
    }
}
