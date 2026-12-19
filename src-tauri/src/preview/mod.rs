//! Safe, bounded file previews.
//!
//! Security model:
//!   * the frontend can only preview a file that already exists in the
//!     database (`file_id`), never an arbitrary path;
//!   * files are opened read-only and never executed;
//!   * images are limited by byte size, pixel dimensions and allocation
//!     before decoding, and only PNG/JPEG/WebP/BMP are accepted;
//!   * text is capped and binary content is rejected;
//!   * every handle is closed when the function returns.
//!
//! Unsupported, missing, inaccessible, oversized and corrupted files are
//! reported as distinct states, never as a broken preview.

use std::fs::{self, File};
use std::io::{self, Read};
use std::path::Path;

use serde::ser::{Serialize, SerializeStruct, Serializer};
use serde::{Deserialize, Serialize as SerializeDerive};

use crate::database::repository::Repository;
use crate::database::{Database, DatabaseError};

pub mod media;

/// Hard limits applied to every preview.
#[derive(Debug, Clone, Copy)]
pub struct PreviewLimits {
    /// Largest image file that will be read, in bytes.
    pub max_image_bytes: u64,
    /// Largest text excerpt, in bytes.
    pub max_text_bytes: usize,
    /// Maximum image width or height, in pixels.
    pub max_image_dimension: u32,
    /// Maximum memory the decoder may allocate.
    pub max_image_alloc: u64,
}

impl Default for PreviewLimits {
    fn default() -> Self {
        Self {
            max_image_bytes: 20 * 1024 * 1024,
            max_text_bytes: 64 * 1024,
            max_image_dimension: 8192,
            max_image_alloc: 128 * 1024 * 1024,
        }
    }
}

/// Extensions treated as text (everything else is unsupported unless it is an
/// image detected by content).
const TEXT_EXTENSIONS: &[&str] = &[
    "txt", "md", "json", "csv", "log", "xml", "toml", "yaml", "yml", "ini", "rs", "ts", "tsx",
    "js", "jsx", "css", "html", "htm", "bat", "ps1", "sql",
];

/// What a preview contains. Mirrored in `src/types/preview.ts`.
#[derive(Debug, Clone, PartialEq, Eq, SerializeDerive, Deserialize)]
#[serde(
    tag = "kind",
    rename_all = "snake_case",
    rename_all_fields = "camelCase"
)]
pub enum PreviewContent {
    Image {
        mime: String,
        /// Base64 of the original (already validated) image bytes.
        data_base64: String,
    },
    Text {
        content: String,
        truncated: bool,
    },
    Media {
        /// Video or audio.
        media_kind: media::MediaKind,
        mime: String,
        /// Stream URL (custom Tauri protocol, carries only the file id).
        url: String,
        extension: String,
    },
    Pdf {
        /// Stream URL (custom Tauri protocol, carries only the file id).
        url: String,
        size: u64,
    },
    Unsupported {
        extension: Option<String>,
    },
    Missing,
    AccessDenied,
    TooLarge {
        size: u64,
        limit: u64,
    },
    Corrupted {
        message: String,
    },
}

/// One preview response.
#[derive(Debug, Clone, PartialEq, Eq, SerializeDerive, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FilePreview {
    pub file_id: i64,
    pub path: String,
    pub name: String,
    pub size: u64,
    pub content: PreviewContent,
}

#[derive(Debug, thiserror::Error)]
pub enum PreviewError {
    #[error(transparent)]
    Database(#[from] DatabaseError),

    #[error("file {0} does not exist in the database")]
    FileNotFound(i64),

    #[error("background preview task failed: {0}")]
    TaskJoin(String),
}

impl PreviewError {
    pub fn code(&self) -> &'static str {
        match self {
            Self::Database(_) => "database",
            Self::FileNotFound(_) => "file_not_found",
            Self::TaskJoin(_) => "task_join",
        }
    }
}

impl Serialize for PreviewError {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let mut state = serializer.serialize_struct("PreviewError", 2)?;
        state.serialize_field("code", self.code())?;
        state.serialize_field("message", &self.to_string())?;
        state.end()
    }
}

/// Builds a preview for one file row.
pub fn preview_file(database: &Database, file_id: i64) -> Result<FilePreview, PreviewError> {
    let file = {
        let connection = database.connection()?;
        let repository = Repository::new(&connection);
        repository.get_file(file_id)?
    };
    let Some(file) = file else {
        return Err(PreviewError::FileNotFound(file_id));
    };

    let path = Path::new(&file.path);

    // Media files are streamed through the dhpmedia protocol instead of being
    // loaded into memory.
    let extension = file
        .extension
        .as_deref()
        .map(str::to_ascii_lowercase)
        .unwrap_or_default();
    if let Some(kind) = media::media_kind(&extension) {
        let size = fs::metadata(path)
            .map(|metadata| metadata.len())
            .unwrap_or(file.size);
        let limit = match kind {
            media::MediaKind::Video => media::MAX_VIDEO_BYTES,
            media::MediaKind::Audio => media::MAX_AUDIO_BYTES,
        };
        let content = match fs::metadata(path) {
            Ok(metadata) if metadata.is_file() && metadata.len() <= limit => {
                PreviewContent::Media {
                    media_kind: kind,
                    mime: media::mime_for_extension(&extension).to_string(),
                    url: media_url(file.id),
                    extension: extension.clone(),
                }
            }
            Ok(metadata) if metadata.is_file() => PreviewContent::TooLarge {
                size: metadata.len(),
                limit,
            },
            Ok(_) => PreviewContent::Unsupported {
                extension: Some(extension),
            },
            Err(error) => classify_io_error(&error),
        };
        return Ok(FilePreview {
            file_id: file.id,
            path: file.path,
            name: file.name,
            size,
            content,
        });
    }

    // PDF documents stream through the same protocol and are rendered by pdf.js.
    if media::is_pdf_extension(&extension) {
        let size = fs::metadata(path)
            .map(|metadata| metadata.len())
            .unwrap_or(file.size);
        let content = match fs::metadata(path) {
            Ok(metadata) if metadata.is_file() && metadata.len() <= media::MAX_PDF_BYTES => {
                PreviewContent::Pdf {
                    url: media_url(file.id),
                    size: metadata.len(),
                }
            }
            Ok(metadata) if metadata.is_file() => PreviewContent::TooLarge {
                size: metadata.len(),
                limit: media::MAX_PDF_BYTES,
            },
            Ok(_) => PreviewContent::Unsupported {
                extension: Some(extension),
            },
            Err(error) => classify_io_error(&error),
        };
        return Ok(FilePreview {
            file_id: file.id,
            path: file.path,
            name: file.name,
            size,
            content,
        });
    }

    let content = preview_path(path, &PreviewLimits::default());
    let size = fs::metadata(path)
        .map(|metadata| metadata.len())
        .unwrap_or(file.size);

    Ok(FilePreview {
        file_id: file.id,
        path: file.path,
        name: file.name,
        size,
        content,
    })
}

/// Classifies and loads one path within the given limits.
pub fn preview_path(path: &Path, limits: &PreviewLimits) -> PreviewContent {
    let metadata = match fs::metadata(path) {
        Ok(metadata) => metadata,
        Err(error) => {
            return match error.kind() {
                io::ErrorKind::NotFound => PreviewContent::Missing,
                io::ErrorKind::PermissionDenied => PreviewContent::AccessDenied,
                _ => PreviewContent::Corrupted {
                    message: error.to_string(),
                },
            };
        }
    };
    if !metadata.is_file() {
        return PreviewContent::Unsupported { extension: None };
    }

    let extension = path
        .extension()
        .and_then(|extension| extension.to_str())
        .map(|extension| extension.to_ascii_lowercase());

    // Sniff the header: image formats are detected by content, not by name.
    let header = match read_prefix(path, 32) {
        Ok(header) => header,
        Err(error) => return classify_io_error(&error),
    };
    let guessed_format = image::guess_format(&header).ok();
    let looks_image = guessed_format.is_some() || is_image_extension(extension.as_deref());

    if looks_image {
        if metadata.len() > limits.max_image_bytes {
            return PreviewContent::TooLarge {
                size: metadata.len(),
                limit: limits.max_image_bytes,
            };
        }
        let bytes = match fs::read(path) {
            Ok(bytes) => bytes,
            Err(error) => return classify_io_error(&error),
        };
        return preview_image(&bytes, limits);
    }

    if extension
        .as_deref()
        .is_some_and(|extension| TEXT_EXTENSIONS.contains(&extension))
    {
        let truncated = metadata.len() > limits.max_text_bytes as u64;
        let mut file = match File::open(path) {
            Ok(file) => file,
            Err(error) => return classify_io_error(&error),
        };
        let mut buffer = vec![0u8; limits.max_text_bytes];
        let mut read_total = 0usize;
        loop {
            match file.read(&mut buffer[read_total..]) {
                Ok(0) => break,
                Ok(read) => {
                    read_total += read;
                    if read_total == buffer.len() {
                        break;
                    }
                }
                Err(error) => return classify_io_error(&error),
            }
        }
        buffer.truncate(read_total);
        // Binary content is rejected instead of being shown as mojibake.
        if buffer.contains(&0) {
            return PreviewContent::Unsupported { extension };
        }
        return match String::from_utf8(buffer) {
            Ok(content) => PreviewContent::Text { content, truncated },
            Err(error) => {
                let valid_up_to = error.utf8_error().valid_up_to();
                // An incomplete final character is exactly a truncation cut.
                if truncated && error.utf8_error().error_len().is_none() && valid_up_to > 0 {
                    let bytes = error.into_bytes();
                    PreviewContent::Text {
                        content: String::from_utf8_lossy(&bytes[..valid_up_to]).to_string(),
                        truncated: true,
                    }
                } else {
                    PreviewContent::Unsupported { extension }
                }
            }
        };
    }

    PreviewContent::Unsupported { extension }
}

fn preview_image(bytes: &[u8], limits: &PreviewLimits) -> PreviewContent {
    let format = match image::guess_format(bytes) {
        Ok(format) => format,
        Err(_) => {
            return PreviewContent::Corrupted {
                message: "the image header is not recognized".to_string(),
            };
        }
    };
    let (mime, accepted) = match format {
        image::ImageFormat::Png => ("image/png", true),
        image::ImageFormat::Jpeg => ("image/jpeg", true),
        image::ImageFormat::WebP => ("image/webp", true),
        image::ImageFormat::Bmp => ("image/bmp", true),
        image::ImageFormat::Gif => ("image/gif", true),
        _ => ("", false),
    };
    if !accepted {
        return PreviewContent::Unsupported {
            extension: Some(format.to_mime_type().to_string()),
        };
    }

    // Decode with hard limits: a small header can still claim a huge image.
    let mut reader = image::ImageReader::with_format(std::io::Cursor::new(bytes), format);
    let mut decoder_limits = image::Limits::default();
    decoder_limits.max_image_width = Some(limits.max_image_dimension);
    decoder_limits.max_image_height = Some(limits.max_image_dimension);
    decoder_limits.max_alloc = Some(limits.max_image_alloc);
    reader.limits(decoder_limits);

    match reader.decode() {
        Ok(_decoded) => PreviewContent::Image {
            mime: mime.to_string(),
            data_base64: base64_encode(bytes),
        },
        Err(error) => {
            let message = error.to_string();
            if message.to_lowercase().contains("limit") {
                PreviewContent::TooLarge {
                    size: bytes.len() as u64,
                    limit: limits.max_image_alloc,
                }
            } else {
                PreviewContent::Corrupted { message }
            }
        }
    }
}

fn classify_io_error(error: &io::Error) -> PreviewContent {
    match error.kind() {
        io::ErrorKind::NotFound => PreviewContent::Missing,
        io::ErrorKind::PermissionDenied => PreviewContent::AccessDenied,
        _ => match error.raw_os_error() {
            // ERROR_ACCESS_DENIED / ERROR_SHARING_VIOLATION
            Some(5) | Some(32) => PreviewContent::AccessDenied,
            _ => PreviewContent::Corrupted {
                message: error.to_string(),
            },
        },
    }
}

#[cfg(windows)]
fn media_url(file_id: i64) -> String {
    // Tauri maps custom schemes to http://<scheme>.localhost on Windows.
    format!("http://dhpmedia.localhost/{file_id}")
}

#[cfg(not(windows))]
fn media_url(file_id: i64) -> String {
    format!("dhpmedia://localhost/{file_id}")
}

fn is_image_extension(extension: Option<&str>) -> bool {
    matches!(
        extension,
        Some("png") | Some("jpg") | Some("jpeg") | Some("webp") | Some("bmp") | Some("gif")
    )
}

fn read_prefix(path: &Path, length: usize) -> io::Result<Vec<u8>> {
    let mut file = File::open(path)?;
    let mut buffer = vec![0u8; length];
    let read = file.read(&mut buffer)?;
    buffer.truncate(read);
    Ok(buffer)
}

/// Minimal standard base64 encoder (no dependency needed).
pub fn base64_encode(input: &[u8]) -> String {
    const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

    let mut output = String::with_capacity(input.len().div_ceil(3) * 4);
    for chunk in input.chunks(3) {
        let first = u32::from(chunk[0]);
        let second = u32::from(*chunk.get(1).unwrap_or(&0));
        let third = u32::from(*chunk.get(2).unwrap_or(&0));
        let combined = (first << 16) | (second << 8) | third;

        output.push(ALPHABET[((combined >> 18) & 63) as usize] as char);
        output.push(ALPHABET[((combined >> 12) & 63) as usize] as char);
        output.push(if chunk.len() > 1 {
            ALPHABET[((combined >> 6) & 63) as usize] as char
        } else {
            '='
        });
        output.push(if chunk.len() > 2 {
            ALPHABET[(combined & 63) as usize] as char
        } else {
            '='
        });
    }
    output
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use tempfile::tempdir;

    fn save_image(path: &Path, format: image::ImageFormat) {
        let image = image::RgbImage::from_fn(40, 30, |x, y| {
            image::Rgb([(x * 6) as u8, (y * 8) as u8, 128])
        });
        image.save_with_format(path, format).expect("save image");
    }

    #[test]
    fn base64_matches_known_vectors() {
        assert_eq!(base64_encode(b""), "");
        assert_eq!(base64_encode(b"f"), "Zg==");
        assert_eq!(base64_encode(b"fo"), "Zm8=");
        assert_eq!(base64_encode(b"foo"), "Zm9v");
        assert_eq!(base64_encode(b"foob"), "Zm9vYg==");
        assert_eq!(base64_encode(b"fooba"), "Zm9vYmE=");
        assert_eq!(base64_encode(b"foobar"), "Zm9vYmFy");
    }

    #[test]
    fn previews_every_supported_image_format() {
        let directory = tempdir().expect("temp dir");
        for (extension, format, mime) in [
            ("png", image::ImageFormat::Png, "image/png"),
            ("jpg", image::ImageFormat::Jpeg, "image/jpeg"),
            ("webp", image::ImageFormat::WebP, "image/webp"),
            ("bmp", image::ImageFormat::Bmp, "image/bmp"),
            ("gif", image::ImageFormat::Gif, "image/gif"),
        ] {
            let path = directory.path().join(format!("sample.{extension}"));
            save_image(&path, format);
            match preview_path(&path, &PreviewLimits::default()) {
                PreviewContent::Image {
                    mime: actual,
                    data_base64,
                } => {
                    assert_eq!(actual, mime, "{extension} mime");
                    assert!(!data_base64.is_empty());
                }
                other => panic!("{extension}: unexpected {other:?}"),
            }
        }
    }

    #[test]
    fn previews_unicode_named_images() {
        let directory = tempdir().expect("temp dir");
        let path = directory.path().join("صورة عربية.png");
        save_image(&path, image::ImageFormat::Png);
        assert!(matches!(
            preview_path(&path, &PreviewLimits::default()),
            PreviewContent::Image { .. }
        ));
    }

    #[test]
    fn reports_missing_unsupported_and_corrupted_files() {
        let directory = tempdir().expect("temp dir");

        let missing = directory.path().join("missing.png");
        assert_eq!(
            preview_path(&missing, &PreviewLimits::default()),
            PreviewContent::Missing
        );

        let unsupported = directory.path().join("archive.xyz");
        fs::write(&unsupported, b"not previewable").expect("write");
        assert!(matches!(
            preview_path(&unsupported, &PreviewLimits::default()),
            PreviewContent::Unsupported { .. }
        ));

        let corrupted = directory.path().join("broken.png");
        fs::write(&corrupted, b"this is not a png").expect("write");
        assert!(matches!(
            preview_path(&corrupted, &PreviewLimits::default()),
            PreviewContent::Corrupted { .. }
        ));
    }

    #[test]
    fn previews_text_with_truncation_and_rejects_binary() {
        let directory = tempdir().expect("temp dir");

        let text = directory.path().join("notes.txt");
        fs::write(&text, "مرحباً hello").expect("write");
        assert_eq!(
            preview_path(&text, &PreviewLimits::default()),
            PreviewContent::Text {
                content: "مرحباً hello".to_string(),
                truncated: false
            }
        );

        let limits = PreviewLimits {
            max_text_bytes: 5,
            ..Default::default()
        };
        // 5 bytes cut the third Arabic letter: the valid prefix is kept.
        assert_eq!(
            preview_path(&text, &limits),
            PreviewContent::Text {
                content: "مر".to_string(),
                truncated: true
            }
        );

        let binary = directory.path().join("binary.txt");
        fs::write(&binary, [0u8, 1, 2, 3]).expect("write");
        assert!(matches!(
            preview_path(&binary, &PreviewLimits::default()),
            PreviewContent::Unsupported { .. }
        ));
    }

    #[test]
    fn enforces_size_and_dimension_limits() {
        let directory = tempdir().expect("temp dir");
        let path = directory.path().join("big.png");
        save_image(&path, image::ImageFormat::Png);

        let byte_limit = PreviewLimits {
            max_image_bytes: 10,
            ..Default::default()
        };
        assert!(matches!(
            preview_path(&path, &byte_limit),
            PreviewContent::TooLarge { .. }
        ));

        let dimension_limit = PreviewLimits {
            max_image_dimension: 10,
            ..Default::default()
        };
        assert!(matches!(
            preview_path(&path, &dimension_limit),
            PreviewContent::TooLarge { .. }
        ));
    }

    #[cfg(windows)]
    #[test]
    fn reports_a_locked_file_as_inaccessible() {
        use std::os::windows::ffi::OsStrExt;
        use windows_sys::Win32::Foundation::{CloseHandle, GENERIC_READ, INVALID_HANDLE_VALUE};
        use windows_sys::Win32::Storage::FileSystem::{CreateFileW, OPEN_EXISTING};

        let directory = tempdir().expect("temp dir");
        let path = directory.path().join("locked.png");
        save_image(&path, image::ImageFormat::Png);

        let mut wide: Vec<u16> = path.as_os_str().encode_wide().collect();
        wide.push(0);
        // SAFETY: null-terminated path; the handle is closed below.
        let locker = unsafe {
            CreateFileW(
                wide.as_ptr(),
                GENERIC_READ,
                0,
                std::ptr::null(),
                OPEN_EXISTING,
                0,
                std::ptr::null_mut(),
            )
        };
        assert_ne!(locker, INVALID_HANDLE_VALUE);

        let result = preview_path(&path, &PreviewLimits::default());

        // SAFETY: the handle was created above and is closed exactly once.
        unsafe { CloseHandle(locker) };
        assert_eq!(result, PreviewContent::AccessDenied);
    }
}

#[cfg(test)]
mod benchmarks {
    use super::*;
    use std::time::Instant;
    use tempfile::tempdir;

    fn working_set_mib() -> Option<f64> {
        let process_id = std::process::id();
        let output = std::process::Command::new("powershell")
            .args([
                "-NoProfile",
                "-Command",
                &format!("(Get-Process -Id {process_id}).WorkingSet64"),
            ])
            .output()
            .ok()?;
        String::from_utf8(output.stdout)
            .ok()?
            .trim()
            .parse::<f64>()
            .ok()
            .map(|bytes| bytes / (1024.0 * 1024.0))
    }

    /// Run with:
    /// `cargo test --release --lib benchmark_preview_large_image -- --ignored --nocapture`
    #[test]
    #[ignore = "performance benchmark"]
    fn benchmark_preview_large_image() {
        let directory = tempdir().expect("temp dir");
        let path = directory.path().join("large.png");
        let image = image::RgbImage::from_fn(1800, 1800, |x, y| {
            image::Rgb([(x % 256) as u8, (y % 256) as u8, ((x * y) % 256) as u8])
        });
        image
            .save_with_format(&path, image::ImageFormat::Png)
            .expect("save");
        let file_size = std::fs::metadata(&path).expect("metadata").len();

        let working_set_before = working_set_mib();
        let started = Instant::now();
        let content = preview_path(&path, &PreviewLimits::default());
        let elapsed = started.elapsed();
        let working_set_after = working_set_mib();

        match content {
            PreviewContent::Image { data_base64, .. } => {
                let overhead = (data_base64.len() as f64 / file_size as f64 - 1.0) * 100.0;
                println!(
                    "large image: {file_size} B on disk -> preview in {elapsed:?}; base64 {} B (+{overhead:.1}%); working set {:.1} -> {:.1} MiB",
                    data_base64.len(),
                    working_set_before.unwrap_or(0.0),
                    working_set_after.unwrap_or(0.0),
                );
            }
            other => panic!("unexpected preview: {other:?}"),
        }
    }
}

#[cfg(test)]
mod media_tests {
    use super::*;
    use crate::models::scan::{FileScanStatus, NewFileEntry, ScanConfig};
    use media::MediaKind;
    use tauri::http::StatusCode;
    use tempfile::tempdir;

    fn insert_file(database: &Database, path: &Path, extension: &str, size: u64) -> i64 {
        let connection = database.connection().expect("lock database");
        let repository = Repository::new(&connection);
        let session = repository
            .create_scan_session(&ScanConfig::default(), 1)
            .expect("session");
        repository
            .insert_file(
                session.id,
                &NewFileEntry {
                    path: path.display().to_string(),
                    name: path
                        .file_name()
                        .map(|name| name.to_string_lossy().to_string())
                        .unwrap_or_default(),
                    extension: Some(extension.to_string()),
                    size,
                    modified_at: None,
                    created_at: None,
                    blake3_hash: None,
                    file_identity: crate::scanner::identity::file_identity(path),
                    scan_status: FileScanStatus::Pending,
                },
            )
            .expect("insert")
    }

    #[test]
    fn media_files_are_classified_and_streamed_with_ranges() {
        let directory = tempdir().expect("temp dir");
        let database = Database::open(directory.path().join("media.sqlite3")).expect("open");
        let path = directory.path().join("song.mp3");
        let mut content: Vec<u8> = b"ID3".to_vec();
        content.extend((0..100_000u32).map(|value| (value % 251) as u8));
        fs::write(&path, &content).expect("write");
        let file_id = insert_file(&database, &path, "mp3", content.len() as u64);

        // Classification goes through the database row.
        let preview = preview_file(&database, file_id).expect("preview");
        match preview.content {
            PreviewContent::Media {
                media_kind,
                ref url,
                ..
            } => {
                assert_eq!(media_kind, MediaKind::Audio);
                assert!(url.ends_with(&file_id.to_string()));
            }
            other => panic!("unexpected: {other:?}"),
        }

        // Full body for small files, with the container MIME type.
        let response = media::serve_media(&database, file_id, None, true).expect("serve");
        assert_eq!(response.status(), StatusCode::OK);
        assert_eq!(response.body().len(), content.len());
        assert_eq!(
            response
                .headers()
                .get("content-type")
                .and_then(|value| value.to_str().ok()),
            Some("audio/mpeg")
        );

        // Range request returns exactly the requested bytes.
        let response =
            media::serve_media(&database, file_id, Some("bytes=10-19"), true).expect("serve");
        assert_eq!(response.status(), StatusCode::PARTIAL_CONTENT);
        assert_eq!(response.body(), &content[10..20]);
        let expected_range = format!("bytes 10-19/{}", content.len());
        assert_eq!(
            response
                .headers()
                .get("content-range")
                .and_then(|value| value.to_str().ok()),
            Some(expected_range.as_str())
        );

        // Open-ended range is capped, not read fully.
        let response =
            media::serve_media(&database, file_id, Some("bytes=0-"), true).expect("serve");
        assert_eq!(response.status(), StatusCode::PARTIAL_CONTENT);
        assert_eq!(response.body().len(), content.len());

        // Unsatisfiable range.
        let response =
            media::serve_media(&database, file_id, Some("bytes=999999-"), true).expect("serve");
        assert_eq!(response.status(), StatusCode::RANGE_NOT_SATISFIABLE);

        // Unknown id never reveals anything.
        let response = media::serve_media(&database, 999, None, true).expect("serve");
        assert_eq!(response.status(), StatusCode::NOT_FOUND);
    }

    #[test]
    fn media_serving_enforces_allowlist_and_limits() {
        let directory = tempdir().expect("temp dir");
        let database = Database::open(directory.path().join("limits.sqlite3")).expect("open");

        // A non-media extension is refused even if the file exists.
        let executable = directory.path().join("tool.exe");
        fs::write(&executable, b"MZ").expect("write");
        let executable_id = insert_file(&database, &executable, "exe", 2);
        let response = media::serve_media(&database, executable_id, None, true).expect("serve");
        assert_eq!(response.status(), StatusCode::FORBIDDEN);

        // A row whose file no longer exists.
        let missing = directory.path().join("gone.mp3");
        let missing_id = insert_file(&database, &missing, "mp3", 10);
        let response = media::serve_media(&database, missing_id, None, true).expect("serve");
        assert_eq!(response.status(), StatusCode::NOT_FOUND);

        // A sparse file above the audio limit is refused without reading it.
        let huge = directory.path().join("huge.mp3");
        let file = fs::File::create(&huge).expect("create");
        file.set_len(media::MAX_AUDIO_BYTES + 1)
            .expect("set length");
        drop(file);
        let huge_id = insert_file(&database, &huge, "mp3", media::MAX_AUDIO_BYTES + 1);
        let response = media::serve_media(&database, huge_id, None, true).expect("serve");
        assert_eq!(response.status(), StatusCode::PAYLOAD_TOO_LARGE);
    }
}

#[cfg(test)]
mod audit_tests {
    use super::*;
    use crate::models::scan::{FileScanStatus, NewFileEntry, ScanConfig};
    use tauri::http::StatusCode;
    use tempfile::tempdir;

    fn insert_file(database: &Database, path: &Path, extension: &str, size: u64) -> i64 {
        let connection = database.connection().expect("lock database");
        let repository = Repository::new(&connection);
        let session = repository
            .create_scan_session(&ScanConfig::default(), 1)
            .expect("session");
        repository
            .insert_file(
                session.id,
                &NewFileEntry {
                    path: path.display().to_string(),
                    name: path
                        .file_name()
                        .map(|name| name.to_string_lossy().to_string())
                        .unwrap_or_default(),
                    extension: Some(extension.to_string()),
                    size,
                    modified_at: None,
                    created_at: None,
                    blake3_hash: None,
                    file_identity: crate::scanner::identity::file_identity(path),
                    scan_status: FileScanStatus::Pending,
                },
            )
            .expect("insert")
    }

    fn setup(name: &str, content: &[u8]) -> (tempfile::TempDir, Database, std::path::PathBuf, i64) {
        let directory = tempdir().expect("temp dir");
        let database = Database::open(directory.path().join("audit.sqlite3")).expect("open");
        let path = directory.path().join(name);
        fs::write(&path, content).expect("write");
        let file_id = insert_file(&database, &path, "mp3", content.len() as u64);
        (directory, database, path, file_id)
    }

    fn header(response: &tauri::http::Response<Vec<u8>>, name: &str) -> Option<String> {
        response
            .headers()
            .get(name)
            .and_then(|value| value.to_str().ok())
            .map(str::to_string)
    }

    fn record_identity(database: &Database, path: &Path, file_id: i64) {
        let recorded = crate::scanner::identity::file_identity(path).expect("identity");
        let connection = database.connection().expect("lock database");
        connection
            .execute(
                "UPDATE files SET file_identity = ?1 WHERE id = ?2",
                rusqlite::params![recorded, file_id],
            )
            .expect("record identity");
    }

    #[test]
    fn range_request_matrix() {
        let mut content: Vec<u8> = b"ID3".to_vec();
        content.extend((0..10_000u32).map(|value| (value % 251) as u8));
        let (_directory, database, _path, file_id) = setup("matrix.mp3", &content);
        let size = content.len() as u64;

        // Initial request (no Range): whole body for a small file.
        let response = media::serve_media(&database, file_id, None, true).expect("serve");
        assert_eq!(response.status(), StatusCode::OK);
        assert_eq!(response.body().as_slice(), content.as_slice());

        // bytes=0- : full range with correct headers.
        let response =
            media::serve_media(&database, file_id, Some("bytes=0-"), true).expect("serve");
        assert_eq!(response.status(), StatusCode::PARTIAL_CONTENT);
        assert_eq!(response.body().as_slice(), content.as_slice());
        assert_eq!(
            header(&response, "content-range"),
            Some(format!("bytes 0-{}/{}", size - 1, size))
        );
        assert_eq!(header(&response, "content-length"), Some(size.to_string()));
        assert_eq!(
            header(&response, "accept-ranges"),
            Some("bytes".to_string())
        );
        assert_eq!(
            header(&response, "content-type"),
            Some("audio/mpeg".to_string())
        );

        // bytes=0-1023
        let response =
            media::serve_media(&database, file_id, Some("bytes=0-1023"), true).expect("serve");
        assert_eq!(response.status(), StatusCode::PARTIAL_CONTENT);
        assert_eq!(response.body().as_slice(), &content[..1024]);

        // Suffix range.
        let response =
            media::serve_media(&database, file_id, Some("bytes=-100"), true).expect("serve");
        assert_eq!(response.body().as_slice(), &content[content.len() - 100..]);

        // Open-ended range.
        let response =
            media::serve_media(&database, file_id, Some("bytes=5000-"), true).expect("serve");
        assert_eq!(response.body().as_slice(), &content[5000..]);

        // Out-of-bounds range.
        let response =
            media::serve_media(&database, file_id, Some(&format!("bytes={size}-")), true)
                .expect("serve");
        assert_eq!(response.status(), StatusCode::RANGE_NOT_SATISFIABLE);
        assert_eq!(
            header(&response, "content-range"),
            Some(format!("bytes */{size}"))
        );

        // Malformed range.
        let response =
            media::serve_media(&database, file_id, Some("bytes=abc"), true).expect("serve");
        assert_eq!(response.status(), StatusCode::RANGE_NOT_SATISFIABLE);

        // Multiple ranges are refused explicitly.
        let response =
            media::serve_media(&database, file_id, Some("bytes=0-10,20-30"), true).expect("serve");
        assert_eq!(response.status(), StatusCode::RANGE_NOT_SATISFIABLE);
    }

    #[test]
    fn empty_file_is_served_without_content() {
        let (_directory, database, _path, file_id) = setup("empty.mp3", b"");

        let response = media::serve_media(&database, file_id, None, true).expect("serve");
        assert_eq!(response.status(), StatusCode::OK);
        assert!(response.body().is_empty());

        let response =
            media::serve_media(&database, file_id, Some("bytes=0-"), true).expect("serve");
        assert_eq!(response.status(), StatusCode::RANGE_NOT_SATISFIABLE);
    }

    #[test]
    fn concurrent_range_requests_are_independent() {
        let mut content: Vec<u8> = b"ID3".to_vec();
        content.extend((0..100_000u32).map(|value| (value % 251) as u8));
        let (_directory, database, _path, file_id) = setup("concurrent.mp3", &content);

        std::thread::scope(|scope| {
            for worker in 0..8u64 {
                let database = &database;
                let content = &content;
                scope.spawn(move || {
                    for iteration in 0..25u64 {
                        let start = ((worker * 25 + iteration) * 37) % 90_000;
                        let range = format!("bytes={start}-{}", start + 99);
                        let response = media::serve_media(database, file_id, Some(&range), true)
                            .expect("serve");
                        assert_eq!(response.status(), StatusCode::PARTIAL_CONTENT);
                        assert_eq!(
                            response.body().as_slice(),
                            &content[start as usize..start as usize + 100]
                        );
                    }
                });
            }
        });
    }

    #[test]
    fn replaced_file_is_refused() {
        let (_directory, database, path, file_id) = setup("original.mp3", &vec![1u8; 1000]);
        record_identity(&database, &path, file_id);

        // Replace the file: a new file object gets a new identity.
        fs::remove_file(&path).expect("remove");
        fs::write(&path, vec![2u8; 1000]).expect("recreate");

        let response = media::serve_media(&database, file_id, None, true).expect("serve");
        assert_eq!(response.status(), StatusCode::FORBIDDEN);
    }

    #[cfg(windows)]
    #[test]
    fn symlink_replacement_is_refused() {
        let (_directory, database, path, file_id) = setup("link-target.mp3", &vec![3u8; 500]);
        record_identity(&database, &path, file_id);

        let elsewhere = path.with_file_name("elsewhere.bin");
        fs::write(&elsewhere, b"other content").expect("elsewhere");
        fs::remove_file(&path).expect("remove");
        if std::os::windows::fs::symlink_file(&elsewhere, &path).is_err() {
            println!("symlink creation not permitted; test skipped");
            return;
        }

        let response = media::serve_media(&database, file_id, None, true).expect("serve");
        assert_eq!(response.status(), StatusCode::FORBIDDEN);
    }
}

#[cfg(test)]
mod fixture_tests {
    use super::*;
    use crate::models::scan::{FileScanStatus, NewFileEntry, ScanConfig};
    use tauri::http::StatusCode;
    use tempfile::tempdir;

    fn contains(haystack: &[u8], needle: &[u8]) -> bool {
        haystack
            .windows(needle.len())
            .any(|window| window == needle)
    }

    /// Best-effort container identification from magic bytes only.
    fn identify_container(bytes: &[u8]) -> &'static str {
        if bytes.starts_with(b"RIFF") {
            return match bytes.get(8..12) {
                Some(b"WAVE") => "WAV (RIFF/WAVE)",
                Some(b"AVI ") => "AVI (RIFF/AVI)",
                _ => "RIFF (unknown)",
            };
        }
        if bytes.starts_with(&[0x1A, 0x45, 0xDF, 0xA3]) {
            if contains(bytes, b"webm") {
                return "WebM (EBML DocType webm)";
            }
            if contains(bytes, b"matroska") {
                return "Matroska (EBML)";
            }
            return "EBML (unknown)";
        }
        if bytes.get(4..8) == Some(b"ftyp") {
            return "ISO-BMFF (ftyp)";
        }
        if bytes.starts_with(b"ID3")
            || (bytes.len() > 1 && bytes[0] == 0xFF && (bytes[1] & 0xE0) == 0xE0)
        {
            return "MPEG audio (MP3)";
        }
        "unknown"
    }

    fn insert_file(database: &Database, path: &Path, extension: &str, size: u64) -> i64 {
        let connection = database.connection().expect("lock database");
        let repository = Repository::new(&connection);
        let session = repository
            .create_scan_session(&ScanConfig::default(), 1)
            .expect("session");
        repository
            .insert_file(
                session.id,
                &NewFileEntry {
                    path: path.display().to_string(),
                    name: path
                        .file_name()
                        .map(|name| name.to_string_lossy().to_string())
                        .unwrap_or_default(),
                    extension: Some(extension.to_string()),
                    size,
                    modified_at: None,
                    created_at: None,
                    blake3_hash: None,
                    file_identity: crate::scanner::identity::file_identity(path),
                    scan_status: FileScanStatus::Pending,
                },
            )
            .expect("insert")
    }

    /// Run with:
    /// `cargo test --lib audit_real_media_fixtures -- --ignored --nocapture`
    ///
    /// Fixtures are real files produced locally by VLC from the Windows Media
    /// WAV (not committed to the repository). Levels reported separately:
    /// protocol tested / container identified / codec identified / WebView2 verified.
    #[test]
    #[ignore = "acceptance audit: needs the generated media fixtures"]
    fn audit_real_media_fixtures() {
        let fixtures = std::env::var("DHP_MEDIA_FIXTURES").unwrap_or_else(|_| {
            r"C:\DHP-Test-Data\AppData\Local\Temp\opencode\phaseb-fixtures".to_string()
        });
        let directory = tempdir().expect("temp dir");
        let database = Database::open(directory.path().join("fixtures.sqlite3")).expect("open");

        for name in [
            "sample.wav",
            "sample.mp3",
            "sample.mp4",
            "sample.webm",
            "sample.avi",
            "sample.mkv",
            "sample.mov",
        ] {
            let path = Path::new(&fixtures).join(name);
            if !path.exists() {
                println!("{name}: NOT AVAILABLE (no licensed fixture)");
                continue;
            }
            let bytes = std::fs::read(&path).expect("read fixture");
            let container = identify_container(&bytes);
            let extension = path
                .extension()
                .and_then(|value| value.to_str())
                .unwrap_or("");
            let file_id = insert_file(&database, &path, extension, bytes.len() as u64);

            let response =
                media::serve_media(&database, file_id, Some("bytes=0-1023"), true).expect("serve");
            assert_eq!(response.status(), StatusCode::PARTIAL_CONTENT, "{name}");
            assert_eq!(
                response.body().as_slice(),
                &bytes[..1024.min(bytes.len())],
                "{name}"
            );

            println!(
                "{name}: protocol tested = YES (206, {} bytes); container identified = {}; codec identified = NO; WebView2 playback verified = NO",
                response.body().len(),
                container
            );
        }
    }
}

#[cfg(test)]
mod hardening_tests {
    use super::*;
    use crate::models::scan::{FileScanStatus, NewFileEntry, ScanConfig};
    use tauri::http::StatusCode;
    use tempfile::tempdir;

    fn setup(name: &str, content: &[u8]) -> (tempfile::TempDir, Database, std::path::PathBuf, i64) {
        let directory = tempdir().expect("temp dir");
        let database = Database::open(directory.path().join("hardening.sqlite3")).expect("open");
        let path = directory.path().join(name);
        fs::write(&path, content).expect("write");
        let connection = database.connection().expect("lock database");
        let repository = Repository::new(&connection);
        let session = repository
            .create_scan_session(&ScanConfig::default(), 1)
            .expect("session");
        let file_id = repository
            .insert_file(
                session.id,
                &NewFileEntry {
                    path: path.display().to_string(),
                    name: name.to_string(),
                    extension: path
                        .extension()
                        .and_then(|value| value.to_str())
                        .map(str::to_string),
                    size: content.len() as u64,
                    modified_at: None,
                    created_at: None,
                    blake3_hash: None,
                    file_identity: crate::scanner::identity::file_identity(&path),
                    scan_status: FileScanStatus::Pending,
                },
            )
            .expect("insert");
        drop(connection);
        (directory, database, path, file_id)
    }

    #[test]
    fn head_requests_keep_headers_and_drop_the_body() {
        let mut content: Vec<u8> = b"ID3".to_vec();
        content.extend((0..5000u32).map(|value| (value % 251) as u8));
        let (_directory, database, _path, file_id) = setup("head.mp3", &content);

        for range in [None, Some("bytes=0-1023")] {
            let get = media::serve_media(&database, file_id, range, true).expect("get");
            let head = media::serve_media(&database, file_id, range, false).expect("head");
            assert_eq!(head.status(), get.status());
            assert_eq!(
                head.headers().get("content-type"),
                get.headers().get("content-type")
            );
            assert_eq!(
                head.headers().get("content-length"),
                get.headers().get("content-length")
            );
            assert_eq!(
                head.headers().get("content-range"),
                get.headers().get("content-range")
            );
            assert!(head.body().is_empty(), "HEAD has no body");
            assert!(!get.body().is_empty(), "GET has a body");
        }

        // Empty file: headers only, no body.
        let (_dir, database, _path, empty_id) = setup("empty.mp3", b"");
        let head = media::serve_media(&database, empty_id, None, false).expect("head");
        assert_eq!(head.status(), StatusCode::OK);
        assert!(head.body().is_empty());
        assert!(head.headers().get("content-type").is_some());
    }

    #[test]
    fn files_without_a_recorded_identity_are_refused() {
        let directory = tempdir().expect("temp dir");
        let database = Database::open(directory.path().join("no-identity.sqlite3")).expect("open");
        let path = directory.path().join("no-identity.mp3");
        fs::write(&path, b"ID3\x03\x00\x00\x00").expect("write");

        let file_id = {
            let connection = database.connection().expect("lock database");
            let repository = Repository::new(&connection);
            let session = repository
                .create_scan_session(&ScanConfig::default(), 1)
                .expect("session");
            repository
                .insert_file(
                    session.id,
                    &NewFileEntry {
                        path: path.display().to_string(),
                        name: "no-identity.mp3".to_string(),
                        extension: Some("mp3".to_string()),
                        size: 7,
                        modified_at: None,
                        created_at: None,
                        blake3_hash: None,
                        file_identity: None, // legacy / unverifiable row
                        scan_status: FileScanStatus::Pending,
                    },
                )
                .expect("insert")
        };

        let response = media::serve_media(&database, file_id, None, true).expect("serve");
        assert_eq!(
            response.status(),
            StatusCode::FORBIDDEN,
            "fail closed when identity cannot be proven"
        );
    }

    #[test]
    fn misleading_extensions_are_refused() {
        let directory = tempdir().expect("temp dir");
        let database = Database::open(directory.path().join("mismatch.sqlite3")).expect("open");

        // A WAV file named .mp4.
        let mut wav: Vec<u8> = b"RIFF".to_vec();
        wav.extend_from_slice(&[0, 0, 0, 0]);
        wav.extend_from_slice(b"WAVEfmt ");
        wav.extend_from_slice(&[0u8; 100]);
        let wav_path = directory.path().join("fake.mp4");
        fs::write(&wav_path, &wav).expect("write");

        // Plain text named .mp3.
        let text_path = directory.path().join("fake.mp3");
        fs::write(&text_path, b"this is not audio").expect("write");

        for (path, extension, size) in [
            (&wav_path, "mp4", wav.len() as u64),
            (&text_path, "mp3", 17),
        ] {
            let file_id = {
                let connection = database.connection().expect("lock database");
                let repository = Repository::new(&connection);
                let session = repository
                    .create_scan_session(&ScanConfig::default(), 1)
                    .expect("session");
                repository
                    .insert_file(
                        session.id,
                        &NewFileEntry {
                            path: path.display().to_string(),
                            name: path
                                .file_name()
                                .map(|value| value.to_string_lossy().to_string())
                                .unwrap_or_default(),
                            extension: Some(extension.to_string()),
                            size,
                            modified_at: None,
                            created_at: None,
                            blake3_hash: None,
                            file_identity: crate::scanner::identity::file_identity(path),
                            scan_status: FileScanStatus::Pending,
                        },
                    )
                    .expect("insert")
            };
            let response = media::serve_media(&database, file_id, None, true).expect("serve");
            assert_eq!(
                response.status(),
                StatusCode::UNSUPPORTED_MEDIA_TYPE,
                "{} mislabeled as .{extension}",
                path.display()
            );
        }
    }
}

#[cfg(test)]
mod pdf_tests {
    use super::*;
    use crate::models::scan::{FileScanStatus, NewFileEntry, ScanConfig};
    use tauri::http::StatusCode;
    use tempfile::tempdir;

    const MINIMAL_PDF: &[u8] = b"%PDF-1.4\n1 0 obj<<>>endobj\ntrailer<<>>\n%%EOF";

    fn setup(name: &str, content: &[u8]) -> (tempfile::TempDir, Database, std::path::PathBuf, i64) {
        let directory = tempdir().expect("temp dir");
        let database = Database::open(directory.path().join("pdf.sqlite3")).expect("open");
        let path = directory.path().join(name);
        fs::write(&path, content).expect("write");
        let connection = database.connection().expect("lock database");
        let repository = Repository::new(&connection);
        let session = repository
            .create_scan_session(&ScanConfig::default(), 1)
            .expect("session");
        let file_id = repository
            .insert_file(
                session.id,
                &NewFileEntry {
                    path: path.display().to_string(),
                    name: name.to_string(),
                    extension: path
                        .extension()
                        .and_then(|value| value.to_str())
                        .map(str::to_string),
                    size: content.len() as u64,
                    modified_at: None,
                    created_at: None,
                    blake3_hash: None,
                    file_identity: crate::scanner::identity::file_identity(&path),
                    scan_status: FileScanStatus::Pending,
                },
            )
            .expect("insert");
        drop(connection);
        (directory, database, path, file_id)
    }

    #[test]
    fn pdf_is_classified_and_streamed_with_ranges() {
        let (_directory, database, _path, file_id) = setup("document.pdf", MINIMAL_PDF);

        let preview = preview_file(&database, file_id).expect("preview");
        match preview.content {
            PreviewContent::Pdf { ref url, size } => {
                assert!(url.ends_with(&file_id.to_string()));
                assert_eq!(size, MINIMAL_PDF.len() as u64);
            }
            other => panic!("unexpected: {other:?}"),
        }

        let response =
            media::serve_media(&database, file_id, Some("bytes=0-7"), true).expect("serve");
        assert_eq!(response.status(), StatusCode::PARTIAL_CONTENT);
        assert_eq!(
            response
                .headers()
                .get("content-type")
                .and_then(|v| v.to_str().ok()),
            Some("application/pdf")
        );
        assert_eq!(response.body().as_slice(), b"%PDF-1.4");
    }

    #[test]
    fn pdf_signature_mismatch_is_refused() {
        let (_directory, database, _path, file_id) = setup("fake.pdf", b"this is not a pdf");
        let response = media::serve_media(&database, file_id, None, true).expect("serve");
        assert_eq!(response.status(), StatusCode::UNSUPPORTED_MEDIA_TYPE);
    }

    #[test]
    fn pdf_named_as_media_is_refused() {
        let (_directory, database, _path, file_id) = setup("fake.mp3", MINIMAL_PDF);
        let response = media::serve_media(&database, file_id, None, true).expect("serve");
        assert_eq!(response.status(), StatusCode::UNSUPPORTED_MEDIA_TYPE);
    }

    #[test]
    fn oversized_pdf_is_refused_without_reading() {
        let directory = tempdir().expect("temp dir");
        let database = Database::open(directory.path().join("large.sqlite3")).expect("open");
        let path = directory.path().join("huge.pdf");
        let file = fs::File::create(&path).expect("create");
        file.set_len(media::MAX_PDF_BYTES + 1).expect("length");
        drop(file);

        let connection = database.connection().expect("lock database");
        let repository = Repository::new(&connection);
        let session = repository
            .create_scan_session(&ScanConfig::default(), 1)
            .expect("session");
        let file_id = repository
            .insert_file(
                session.id,
                &NewFileEntry {
                    path: path.display().to_string(),
                    name: "huge.pdf".to_string(),
                    extension: Some("pdf".to_string()),
                    size: media::MAX_PDF_BYTES + 1,
                    modified_at: None,
                    created_at: None,
                    blake3_hash: None,
                    file_identity: crate::scanner::identity::file_identity(&path),
                    scan_status: FileScanStatus::Pending,
                },
            )
            .expect("insert");
        drop(connection);

        let response = media::serve_media(&database, file_id, None, true).expect("serve");
        assert_eq!(response.status(), StatusCode::PAYLOAD_TOO_LARGE);

        let preview = preview_file(&database, file_id).expect("preview");
        assert!(matches!(preview.content, PreviewContent::TooLarge { .. }));
    }
}
