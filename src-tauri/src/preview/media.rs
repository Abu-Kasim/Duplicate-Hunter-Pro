//! Streaming media for previews over a Tauri URI scheme.
//!
//! Security model:
//!   * a request only carries a database `file_id`; the path is resolved from
//!     the database, never from the request;
//!   * only allowlisted media extensions are served;
//!   * every response is bounded (`MAX_CHUNK_BYTES`), so an 8 GiB video is
//!     never loaded into memory, even when the player asks for the whole file;
//!   * HTTP Range is honored for seeking, and the file handle is dropped when
//!     the response is built.
//!
//! Codec support is decided by the WebView2 media element, not by the
//! extension: a recognized container with an unsupported codec produces an
//! element error that the UI reports.

use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::Path;

use tauri::http::{Response, StatusCode, header};

use crate::database::repository::Repository;
use crate::database::{Database, DatabaseError};

/// Largest slice served by one response (16 MiB).
pub const MAX_CHUNK_BYTES: u64 = 16 * 1024 * 1024;
/// Largest streamable video, in bytes (8 GiB).
pub const MAX_VIDEO_BYTES: u64 = 8 * 1024 * 1024 * 1024;
/// Largest streamable audio, in bytes (1 GiB).
pub const MAX_AUDIO_BYTES: u64 = 1024 * 1024 * 1024;

use serde::{Deserialize, Serialize};

/// Media kind for a preview.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MediaKind {
    Video,
    Audio,
}

const VIDEO_EXTENSIONS: &[&str] = &["mp4", "webm", "mov", "avi", "mkv"];
const AUDIO_EXTENSIONS: &[&str] = &["mp3", "wav", "flac", "ogg", "m4a"];

/// Classifies a media extension.
pub fn media_kind(extension: &str) -> Option<MediaKind> {
    let extension = extension.to_ascii_lowercase();
    if VIDEO_EXTENSIONS.contains(&extension.as_str()) {
        Some(MediaKind::Video)
    } else if AUDIO_EXTENSIONS.contains(&extension.as_str()) {
        Some(MediaKind::Audio)
    } else {
        None
    }
}

/// MIME type used for the served bytes. The media element decides whether the
/// codec actually plays.
pub fn mime_for_extension(extension: &str) -> &'static str {
    match extension.to_ascii_lowercase().as_str() {
        "mp4" | "m4v" => "video/mp4",
        "webm" => "video/webm",
        "mov" => "video/quicktime",
        "avi" => "video/x-msvideo",
        "mkv" => "video/x-matroska",
        "mp3" => "audio/mpeg",
        "wav" => "audio/wav",
        "flac" => "audio/flac",
        "ogg" => "audio/ogg",
        "m4a" => "audio/mp4",
        _ => "application/octet-stream",
    }
}

fn byte_limit(kind: MediaKind) -> u64 {
    match kind {
        MediaKind::Video => MAX_VIDEO_BYTES,
        MediaKind::Audio => MAX_AUDIO_BYTES,
    }
}

/// Range parsing error.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RangeError {
    Malformed,
    MultipleRanges,
    Unsatisfiable,
}

/// Parses a single `Range: bytes=...` header into an inclusive byte interval,
/// clamped to `max_chunk` bytes.
pub fn parse_range(
    header_value: &str,
    file_size: u64,
    max_chunk: u64,
) -> Result<(u64, u64), RangeError> {
    if file_size == 0 || max_chunk == 0 {
        return Err(RangeError::Unsatisfiable);
    }
    let spec = header_value
        .trim()
        .strip_prefix("bytes=")
        .ok_or(RangeError::Malformed)?;
    if spec.contains(',') {
        return Err(RangeError::MultipleRanges);
    }
    let (start_text, end_text) = spec.split_once('-').ok_or(RangeError::Malformed)?;

    let (start, requested_end) = if start_text.is_empty() {
        // Suffix range: the last N bytes.
        let suffix: u64 = end_text.parse().map_err(|_| RangeError::Malformed)?;
        if suffix == 0 {
            return Err(RangeError::Unsatisfiable);
        }
        (file_size.saturating_sub(suffix), file_size - 1)
    } else {
        let start: u64 = start_text.parse().map_err(|_| RangeError::Malformed)?;
        let end = if end_text.is_empty() {
            file_size - 1
        } else {
            end_text
                .parse::<u64>()
                .map_err(|_| RangeError::Malformed)?
                .min(file_size - 1)
        };
        (start, end)
    };

    if start >= file_size || start > requested_end {
        return Err(RangeError::Unsatisfiable);
    }
    let end = requested_end.min(start.saturating_add(max_chunk - 1));
    Ok((start, end))
}

fn empty_response(status: StatusCode, detail: &str) -> Response<Vec<u8>> {
    Response::builder()
        .status(status)
        .header(header::CONTENT_TYPE, "text/plain; charset=utf-8")
        .body(detail.as_bytes().to_vec())
        .expect("static response")
}

/// Serves the media bytes of one authorized database file.
pub fn serve_media(
    database: &Database,
    file_id: i64,
    range_header: Option<&str>,
) -> Result<Response<Vec<u8>>, DatabaseError> {
    let file = {
        let connection = database.connection()?;
        let repository = Repository::new(&connection);
        repository.get_file(file_id)?
    };
    let Some(file) = file else {
        return Ok(empty_response(StatusCode::NOT_FOUND, "file not found"));
    };

    let extension = file
        .extension
        .as_deref()
        .map(str::to_ascii_lowercase)
        .unwrap_or_default();
    let Some(kind) = media_kind(&extension) else {
        return Ok(empty_response(
            StatusCode::FORBIDDEN,
            "format not allowed for streaming",
        ));
    };

    let path = Path::new(&file.path);
    let metadata = match std::fs::metadata(path) {
        Ok(metadata) => metadata,
        Err(_) => return Ok(empty_response(StatusCode::NOT_FOUND, "file is missing")),
    };
    if !metadata.is_file() {
        return Ok(empty_response(StatusCode::FORBIDDEN, "not a regular file"));
    }
    let file_size = metadata.len();
    if file_size > byte_limit(kind) {
        return Ok(empty_response(
            StatusCode::PAYLOAD_TOO_LARGE,
            "file exceeds the streaming limit",
        ));
    }

    let mut handle = match File::open(path) {
        Ok(handle) => handle,
        Err(_) => return Ok(empty_response(StatusCode::NOT_FOUND, "file is missing")),
    };

    // The opened file must still be the file recorded by the scan: a file
    // replaced (or turned into a symlink) after scanning is refused.
    match (
        file.file_identity.as_deref(),
        crate::scanner::identity::identity_from_handle(&handle).as_deref(),
    ) {
        (Some(recorded), Some(actual)) if recorded != actual => {
            return Ok(empty_response(
                StatusCode::FORBIDDEN,
                "file identity changed since the scan",
            ));
        }
        _ => {}
    }

    let mime = mime_for_extension(&extension);
    if file_size == 0 {
        // No bytes exist: a plain request succeeds with an empty body, any
        // Range request is unsatisfiable.
        return Ok(match range_header {
            Some(_) => Response::builder()
                .status(StatusCode::RANGE_NOT_SATISFIABLE)
                .header(header::CONTENT_RANGE, "bytes */0")
                .body(Vec::new())
                .expect("static response"),
            None => Response::builder()
                .status(StatusCode::OK)
                .header(header::CONTENT_TYPE, mime)
                .header(header::ACCEPT_RANGES, "bytes")
                .body(Vec::new())
                .expect("static response"),
        });
    }
    let (start, end, status) = match range_header {
        Some(value) => match parse_range(value, file_size, MAX_CHUNK_BYTES) {
            Ok((start, end)) => (start, end, StatusCode::PARTIAL_CONTENT),
            Err(_) => {
                return Ok(Response::builder()
                    .status(StatusCode::RANGE_NOT_SATISFIABLE)
                    .header(header::CONTENT_RANGE, format!("bytes */{file_size}"))
                    .body(Vec::new())
                    .expect("static response"));
            }
        },
        None if file_size <= MAX_CHUNK_BYTES => (0, file_size.saturating_sub(1), StatusCode::OK),
        // Large file without a Range request: serve the first bounded chunk.
        None => (
            0,
            MAX_CHUNK_BYTES.min(file_size) - 1,
            StatusCode::PARTIAL_CONTENT,
        ),
    };

    let length = end - start + 1;
    if length == 0 {
        return Ok(empty_response(
            StatusCode::RANGE_NOT_SATISFIABLE,
            "empty range",
        ));
    }

    let mut bytes = vec![0u8; usize::try_from(length).unwrap_or(0)];
    if handle.seek(SeekFrom::Start(start)).is_err() {
        return Ok(empty_response(
            StatusCode::INTERNAL_SERVER_ERROR,
            "cannot seek",
        ));
    }
    let mut read_total = 0usize;
    while read_total < bytes.len() {
        match handle.read(&mut bytes[read_total..]) {
            Ok(0) => break,
            Ok(read) => read_total += read,
            Err(_) => {
                return Ok(empty_response(
                    StatusCode::INTERNAL_SERVER_ERROR,
                    "read failed",
                ));
            }
        }
    }
    if read_total < bytes.len() {
        // The file shrank while streaming: never send a body shorter than the
        // range promised in the headers.
        return Ok(empty_response(
            StatusCode::INTERNAL_SERVER_ERROR,
            "file changed while streaming",
        ));
    }
    // The handle is dropped here: no resource survives the response.

    let mut builder = Response::builder()
        .status(status)
        .header(header::CONTENT_TYPE, mime)
        .header(header::ACCEPT_RANGES, "bytes")
        .header(header::CONTENT_LENGTH, bytes.len());
    if status == StatusCode::PARTIAL_CONTENT {
        builder = builder.header(
            header::CONTENT_RANGE,
            format!("bytes {start}-{end}/{file_size}"),
        );
    }
    Ok(builder.body(bytes).expect("static response"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn range_parsing_is_clamped_and_validated() {
        // Full range bounded by the chunk size.
        assert_eq!(parse_range("bytes=0-", 1000, 100), Ok((0, 99)));
        // Explicit small range.
        assert_eq!(parse_range("bytes=10-19", 1000, 100), Ok((10, 19)));
        // End clamped to the file size and the chunk size.
        assert_eq!(parse_range("bytes=990-5000", 1000, 100), Ok((990, 999)));
        // Suffix range.
        assert_eq!(parse_range("bytes=-30", 1000, 100), Ok((970, 999)));
        // Errors.
        assert_eq!(
            parse_range("bytes=1000-", 1000, 100),
            Err(RangeError::Unsatisfiable)
        );
        assert_eq!(
            parse_range("bytes=0-10,20-30", 1000, 100),
            Err(RangeError::MultipleRanges)
        );
        assert_eq!(
            parse_range("items=0-10", 1000, 100),
            Err(RangeError::Malformed)
        );
        assert_eq!(
            parse_range("bytes=-0", 1000, 100),
            Err(RangeError::Unsatisfiable)
        );
        assert_eq!(
            parse_range("bytes=0-", 0, 100),
            Err(RangeError::Unsatisfiable)
        );
    }

    #[test]
    fn media_allowlist_is_explicit() {
        assert_eq!(media_kind("MP4"), Some(MediaKind::Video));
        assert_eq!(media_kind("mkv"), Some(MediaKind::Video));
        assert_eq!(media_kind("mp3"), Some(MediaKind::Audio));
        assert_eq!(media_kind("exe"), None);
        assert_eq!(media_kind("pdf"), None, "pdf is not a media stream");
    }
}
