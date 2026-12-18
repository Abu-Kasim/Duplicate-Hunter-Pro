//! Scan-root validation.
//!
//! Every candidate is checked for existence, directory-ness and readability
//! before it is accepted. Duplicates (case-insensitive on Windows) and
//! overlapping directories are rejected with an explicit reason; nothing is
//! silently discarded, and the original display path is preserved.

use std::fs;
use std::io::ErrorKind;
use std::path::Path;

use crate::models::filesystem::{
    RootPathIssue, RootPathIssueKind, RootValidationReport, ValidatedRoot,
};
use crate::scanner::paths::{comparison_key, is_ancestor_or_same};

/// Validates candidate scan roots in order.
///
/// The first path of an overlapping pair is accepted, the later one is
/// rejected with `OverlapsWith` (in either direction: parent after child or
/// child after parent). Paths are compared by their canonical form, so
/// `C:\Data` and `c:\data\` are the same root.
pub fn validate_scan_roots(candidates: &[String]) -> RootValidationReport {
    let mut accepted: Vec<ValidatedRoot> = Vec::new();
    let mut rejected: Vec<RootPathIssue> = Vec::new();

    for candidate in candidates {
        let trimmed = candidate.trim();
        if trimmed.is_empty() {
            rejected.push(issue(
                candidate,
                RootPathIssueKind::InvalidPath,
                "path is empty",
                None,
            ));
            continue;
        }

        let path = Path::new(trimmed);
        let metadata = match fs::metadata(path) {
            Ok(metadata) => metadata,
            Err(error) => {
                let kind = match error.kind() {
                    ErrorKind::NotFound => RootPathIssueKind::NotFound,
                    ErrorKind::PermissionDenied => RootPathIssueKind::AccessDenied,
                    _ => RootPathIssueKind::InvalidPath,
                };
                rejected.push(issue(
                    candidate,
                    kind,
                    &format!("cannot read path metadata: {error}"),
                    None,
                ));
                continue;
            }
        };

        if !metadata.is_dir() {
            rejected.push(issue(
                candidate,
                RootPathIssueKind::NotADirectory,
                "path is not a directory",
                None,
            ));
            continue;
        }

        // Accessibility probe: opening the directory handle is enough to know
        // whether a scan could start there at all.
        if let Err(error) = fs::read_dir(path) {
            let kind = match error.kind() {
                ErrorKind::PermissionDenied => RootPathIssueKind::AccessDenied,
                _ => RootPathIssueKind::InvalidPath,
            };
            rejected.push(issue(
                candidate,
                kind,
                &format!("directory is not readable: {error}"),
                None,
            ));
            continue;
        }

        let canonical = match fs::canonicalize(path) {
            Ok(canonical) => canonical,
            Err(error) => {
                rejected.push(issue(
                    candidate,
                    RootPathIssueKind::InvalidPath,
                    &format!("cannot resolve path: {error}"),
                    None,
                ));
                continue;
            }
        };
        let canonical_display = canonical.to_string_lossy().to_string();
        let key = comparison_key(&canonical_display);

        if let Some(existing) = accepted
            .iter()
            .find(|root| comparison_key(&root.canonical_path) == key)
        {
            rejected.push(issue(
                candidate,
                RootPathIssueKind::Duplicate,
                "path is already selected",
                Some(existing.path.clone()),
            ));
            continue;
        }

        if let Some(existing) = accepted.iter().find(|root| {
            let existing_key = comparison_key(&root.canonical_path);
            is_ancestor_or_same(&existing_key, &key) || is_ancestor_or_same(&key, &existing_key)
        }) {
            rejected.push(issue(
                candidate,
                RootPathIssueKind::OverlapsWith,
                "path overlaps with an already selected folder",
                Some(existing.path.clone()),
            ));
            continue;
        }

        accepted.push(ValidatedRoot {
            path: candidate.clone(),
            canonical_path: canonical_display,
        });
    }

    RootValidationReport { accepted, rejected }
}

fn issue(
    path: &str,
    kind: RootPathIssueKind,
    message: &str,
    conflicts_with: Option<String>,
) -> RootPathIssue {
    RootPathIssue {
        path: path.to_string(),
        kind,
        message: message.to_string(),
        conflicts_with,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use tempfile::tempdir;

    #[test]
    fn accepts_multiple_directories() {
        let root = tempdir().expect("temp dir");
        let first = root.path().join("first");
        let second = root.path().join("second");
        fs::create_dir_all(&first).expect("create first");
        fs::create_dir_all(&second).expect("create second");

        let report =
            validate_scan_roots(&[first.display().to_string(), second.display().to_string()]);

        assert_eq!(report.accepted.len(), 2);
        assert!(report.rejected.is_empty());
        assert_eq!(report.accepted[0].path, first.display().to_string());
    }

    #[test]
    fn rejects_duplicate_directories_case_insensitively() {
        let root = tempdir().expect("temp dir");
        let directory = root.path().join("Data");
        fs::create_dir_all(&directory).expect("create dir");

        let original = directory.display().to_string();
        let uppercase = original.to_uppercase();
        let report = validate_scan_roots(&[original.clone(), uppercase]);

        assert_eq!(report.accepted.len(), 1);
        assert_eq!(report.rejected.len(), 1);
        assert_eq!(report.rejected[0].kind, RootPathIssueKind::Duplicate);
        assert_eq!(
            report.rejected[0].conflicts_with.as_deref(),
            Some(original.as_str())
        );
    }

    #[test]
    fn rejects_overlapping_directories_in_both_orders() {
        let root = tempdir().expect("temp dir");
        let parent = root.path().join("parent");
        let child = parent.join("child");
        fs::create_dir_all(&child).expect("create child");

        let parent_text = parent.display().to_string();
        let child_text = child.display().to_string();

        let parent_first = validate_scan_roots(&[parent_text.clone(), child_text.clone()]);
        assert_eq!(parent_first.accepted.len(), 1);
        assert_eq!(
            parent_first.rejected[0].kind,
            RootPathIssueKind::OverlapsWith
        );
        assert_eq!(
            parent_first.rejected[0].conflicts_with.as_deref(),
            Some(parent_text.as_str())
        );

        let child_first = validate_scan_roots(&[child_text, parent_text]);
        assert_eq!(child_first.accepted.len(), 1);
        assert_eq!(
            child_first.rejected[0].kind,
            RootPathIssueKind::OverlapsWith
        );
    }

    #[test]
    fn reports_invalid_and_non_directory_paths() {
        let root = tempdir().expect("temp dir");
        let file = root.path().join("file.txt");
        fs::write(&file, b"content").expect("write file");
        let missing = root.path().join("does-not-exist");

        let report = validate_scan_roots(&[
            missing.display().to_string(),
            file.display().to_string(),
            String::new(),
        ]);

        assert!(report.accepted.is_empty());
        assert_eq!(report.rejected.len(), 3);
        assert_eq!(report.rejected[0].kind, RootPathIssueKind::NotFound);
        assert_eq!(report.rejected[1].kind, RootPathIssueKind::NotADirectory);
        assert_eq!(report.rejected[2].kind, RootPathIssueKind::InvalidPath);
    }

    #[test]
    fn accepts_unicode_paths() {
        let root = tempdir().expect("temp dir");
        let unicode = root.path().join("مجلد الاختبار").join("子文件夹");
        fs::create_dir_all(&unicode).expect("create unicode dir");

        let text = unicode.display().to_string();
        let report = validate_scan_roots(std::slice::from_ref(&text));

        assert_eq!(report.accepted.len(), 1);
        assert_eq!(report.accepted[0].path, text);
        assert!(report.rejected.is_empty());
    }

    #[test]
    fn preserves_the_original_display_path() {
        let root = tempdir().expect("temp dir");
        let directory = root.path().join("keep");
        fs::create_dir_all(&directory).expect("create dir");

        let with_trailing_separator = format!("{}\\", directory.display());
        let report = validate_scan_roots(std::slice::from_ref(&with_trailing_separator));

        assert_eq!(report.accepted.len(), 1);
        assert_eq!(report.accepted[0].path, with_trailing_separator);
    }
}
