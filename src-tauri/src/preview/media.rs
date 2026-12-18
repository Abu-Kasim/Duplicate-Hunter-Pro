//! Streaming media for previews over a Tauri URI scheme.
//!
//! Security model:
//!   * a request only carries a database `file_id`; the path is resolved from
//!     the database, never from the request;
//!   * only allowlisted media extensions are served;
//!   * the opened file must prove its identity: if the recorded and actual
//!     file identities cannot be compared, the request is refused
//!     (fail closed) - a replaced file or a symlink swap is never served;
//!   * the container signature must match the extension (an extension alone
//!     is not proof of content), and the MIME type comes from the container;
//!   * every response is bounded (`MAX_CHUNK_BYTES`), so an 8 GiB video is
//!     never loaded into memory, even when the player asks for the whole file;
//!   * HTTP Range is honored for seeking, HEAD returns headers without a
//!     body, and the file handle is dropped when the response is built.
//!
//! Codec support is decided by the WebView2 media element, not by the
//! extension: a recognized container with an unsupported codec produces an
//! element error that the UI reports. Codec identification is not claimed.

use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::Path;

use tauri::http::{Response, StatusCode, header};

use crate::database::repository::Repository;
use crate::database::{Database, DatabaseError};

/// Largest slice served by one response (16 MiB). This is a per-request cap,
/// not a global memory limit: concurrent requests each hold one chunk.
pub const MAX_CHUNK_BYTES: u64 = 16 * 1024 * 1024;
/// Largest streamable video, in bytes (8 GiB).
pub const MAX_VIDEO_BYTES: u64 = 8 * 1024 * 1024 * 1024;
/// Largest streamable audio, in bytes (1 GiB).
pub const MAX_AUDIO_BYTES: u64 = 1024 * 1024 * 1024;
/// Largest streamable PDF, in bytes (200 MiB).
pub const MAX_PDF_BYTES: u64 = 200 * 1024 * 1024;

/// Media kind for a preview.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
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

/// True when the extension is a PDF.
pub fn is_pdf_extension(extension: &str) -> bool {
    extension.eq_ignore_ascii_case("pdf")
}

/// MIME type hint for the UI (the stream uses the container-derived one).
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

/// Container recognized from the file signature.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ContainerKind {
    IsoBmff,
    EbmlWebm,
    EbmlMatroska,
    RiffAvi,
    RiffWave,
    MpegAudio,
    Flac,
    Ogg,
    Unknown,
}

fn contains(haystack: &[u8], needle: &[u8]) -> bool {
    haystack
        .windows(needle.len())
        .any(|window| window == needle)
}

/// Identifies the container from up to a few hundred header bytes.
pub fn identify_container(header: &[u8]) -> ContainerKind {
    if header.starts_with(b"RIFF") {
        return match header.get(8..12) {
            Some(b"WAVE") => ContainerKind::RiffWave,
            Some(b"AVI ") => ContainerKind::RiffAvi,
            _ => ContainerKind::Unknown,
        };
    }
    if header.starts_with(&[0x1A, 0x45, 0xDF, 0xA3]) {
        if contains(header, b"webm") {
            return ContainerKind::EbmlWebm;
        }
        if contains(header, b"matroska") {
            return ContainerKind::EbmlMatroska;
        }
        return ContainerKind::Unknown;
    }
    if header.get(4..8) == Some(b"ftyp") {
        return ContainerKind::IsoBmff;
    }
    if header.starts_with(b"fLaC") {
        return ContainerKind::Flac;
    }
    if header.starts_with(b"OggS") {
        return ContainerKind::Ogg;
    }
    if header.starts_with(b"ID3")
        || (header.len() > 1 && header[0] == 0xFF && (header[1] & 0xE0) == 0xE0)
    {
        return ContainerKind::MpegAudio;
    }
    ContainerKind::Unknown
}

/// Extension/container consistency policy: a recognized extension must match
/// the container found in the bytes.
pub fn container_matches_extension(extension: &str, container: ContainerKind) -> bool {
    match extension.to_ascii_lowercase().as_str() {
        "mp4" | "m4a" | "mov" => container == ContainerKind::IsoBmff,
        // WebM and MKV share the EBML family; the DocType distinguishes them.
        "webm" | "mkv" => matches!(
            container,
            ContainerKind::EbmlWebm | ContainerKind::EbmlMatroska
        ),
        "avi" => container == ContainerKind::RiffAvi,
        "wav" => container == ContainerKind::RiffWave,
        "mp3" => container == ContainerKind::MpegAudio,
        "flac" => container == ContainerKind::Flac,
        "ogg" => container == ContainerKind::Ogg,
        _ => false,
    }
}

/// MIME type derived from the identified container (not the extension).
pub fn mime_for_container(extension: &str, container: ContainerKind) -> &'static str {
    match container {
        ContainerKind::IsoBmff => match extension.to_ascii_lowercase().as_str() {
            "mov" => "video/quicktime",
            "m4a" => "audio/mp4",
            _ => "video/mp4",
        },
        ContainerKind::EbmlWebm => "video/webm",
        ContainerKind::EbmlMatroska => "video/x-matroska",
        ContainerKind::RiffAvi => "video/x-msvideo",
        ContainerKind::RiffWave => "audio/wav",
        ContainerKind::MpegAudio => "audio/mpeg",
        ContainerKind::Flac => "audio/flac",
        ContainerKind::Ogg => "audio/ogg",
        ContainerKind::Unknown => "application/octet-stream",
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

/// Reads exactly `length` bytes. Returns `Ok(None)` when the source ends
/// early (short read): a partial read is never treated as success.
fn read_range(reader: &mut impl Read, length: usize) -> std::io::Result<Option<Vec<u8>>> {
    let mut bytes = vec![0u8; length];
    let mut read_total = 0usize;
    while read_total < bytes.len() {
        match reader.read(&mut bytes[read_total..]) {
            Ok(0) => break,
            Ok(read) => read_total += read,
            Err(error) if error.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(error) => return Err(error),
        }
    }
    if read_total < bytes.len() {
        return Ok(None);
    }
    Ok(Some(bytes))
}

fn empty_response(status: StatusCode, detail: &str) -> Response<Vec<u8>> {
    Response::builder()
        .status(status)
        .header(header::CONTENT_TYPE, "text/plain; charset=utf-8")
        .body(detail.as_bytes().to_vec())
        .expect("static response")
}

fn strip_body(response: Response<Vec<u8>>) -> Response<Vec<u8>> {
    response.map(|_body| Vec::new())
}

/// Serves the media bytes of one authorized database file.
///
/// `include_body` is false for HEAD requests: status and headers are those of
/// the corresponding GET, but no body is sent.
pub fn serve_media(
    database: &Database,
    file_id: i64,
    range_header: Option<&str>,
    include_body: bool,
) -> Result<Response<Vec<u8>>, DatabaseError> {
    let response = serve_media_inner(database, file_id, range_header)?;
    Ok(if include_body {
        response
    } else {
        strip_body(response)
    })
}

fn serve_media_inner(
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

    // Stream class: media (video/audio) or PDF, each with its own limit.
    let limit = if let Some(kind) = media_kind(&extension) {
        byte_limit(kind)
    } else if is_pdf_extension(&extension) {
        MAX_PDF_BYTES
    } else {
        return Ok(empty_response(
            StatusCode::FORBIDDEN,
            "format not allowed for streaming",
        ));
    };

    let metadata = match std::fs::metadata(&file.path) {
        Ok(metadata) => metadata,
        Err(_) => return Ok(empty_response(StatusCode::NOT_FOUND, "file is missing")),
    };
    if !metadata.is_file() {
        return Ok(empty_response(StatusCode::FORBIDDEN, "not a regular file"));
    }
    if metadata.len() > limit {
        return Ok(empty_response(
            StatusCode::PAYLOAD_TOO_LARGE,
            "file exceeds the streaming limit",
        ));
    }

    serve_stream(
        &file.path,
        &extension,
        file.file_identity.as_deref(),
        metadata.len(),
        range_header,
    )
}

/// Shared streaming core: opens the file once, proves its identity, validates
/// its signature and serves one bounded Range.
#[allow(clippy::too_many_arguments)]
fn serve_stream(
    path: &str,
    extension: &str,
    recorded_identity: Option<&str>,
    file_size: u64,
    range_header: Option<&str>,
) -> Result<Response<Vec<u8>>, DatabaseError> {
    let mut handle = match File::open(path) {
        Ok(handle) => handle,
        Err(_) => return Ok(empty_response(StatusCode::NOT_FOUND, "file is missing")),
    };

    // Fail closed on identity: the opened file must be the scanned file.
    let actual = crate::scanner::identity::identity_from_handle(&handle);
    match (recorded_identity, actual.as_deref()) {
        (Some(recorded), Some(actual)) if recorded == actual => {}
        (Some(_), Some(_)) => {
            return Ok(empty_response(
                StatusCode::FORBIDDEN,
                "file identity changed since the scan",
            ));
        }
        _ => {
            return Ok(empty_response(
                StatusCode::FORBIDDEN,
                "file identity cannot be verified",
            ));
        }
    }

    // Empty file: nothing to validate or stream.
    if file_size == 0 {
        return Ok(match range_header {
            Some(_) => Response::builder()
                .status(StatusCode::RANGE_NOT_SATISFIABLE)
                .header(header::CONTENT_RANGE, "bytes */0")
                .body(Vec::new())
                .expect("static response"),
            None => Response::builder()
                .status(StatusCode::OK)
                .header(header::CONTENT_TYPE, mime_for_extension(extension))
                .header(header::ACCEPT_RANGES, "bytes")
                .body(Vec::new())
                .expect("static response"),
        });
    }

    // Content validation: the signature must match the extension.
    let mut header_bytes = [0u8; 256];
    let header_length = handle.read(&mut header_bytes).unwrap_or(0);
    if handle.seek(SeekFrom::Start(0)).is_err() {
        return Ok(empty_response(
            StatusCode::INTERNAL_SERVER_ERROR,
            "cannot seek",
        ));
    }
    let header = &header_bytes[..header_length];

    let mime = if is_pdf_extension(extension) {
        if !header.starts_with(b"%PDF-") {
            return Ok(empty_response(
                StatusCode::UNSUPPORTED_MEDIA_TYPE,
                "the file signature does not match its extension",
            ));
        }
        "application/pdf"
    } else {
        let container = identify_container(header);
        if !container_matches_extension(extension, container) {
            return Ok(empty_response(
                StatusCode::UNSUPPORTED_MEDIA_TYPE,
                "the file signature does not match its extension",
            ));
        }
        mime_for_container(extension, container)
    };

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
        None if file_size <= MAX_CHUNK_BYTES => (0, file_size - 1, StatusCode::OK),
        // Large file without a Range request: serve the first bounded chunk.
        None => (0, MAX_CHUNK_BYTES - 1, StatusCode::PARTIAL_CONTENT),
    };

    let length = end - start + 1;
    if handle.seek(SeekFrom::Start(start)).is_err() {
        return Ok(empty_response(
            StatusCode::INTERNAL_SERVER_ERROR,
            "cannot seek",
        ));
    }
    let bytes = match read_range(&mut handle, usize::try_from(length).unwrap_or(0)) {
        Ok(Some(bytes)) => bytes,
        // The file shrank while streaming: never send a short body.
        Ok(None) => {
            return Ok(empty_response(
                StatusCode::INTERNAL_SERVER_ERROR,
                "file changed while streaming",
            ));
        }
        Err(_) => {
            return Ok(empty_response(
                StatusCode::INTERNAL_SERVER_ERROR,
                "read failed",
            ));
        }
    };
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

    #[test]
    fn containers_are_identified_from_signatures() {
        assert_eq!(
            identify_container(b"RIFF\x00\x00\x00\x00WAVEfmt "),
            ContainerKind::RiffWave
        );
        assert_eq!(
            identify_container(b"RIFF\x00\x00\x00\x00AVI LIST"),
            ContainerKind::RiffAvi
        );
        assert_eq!(
            identify_container(b"\x00\x00\x00\x18ftypisom"),
            ContainerKind::IsoBmff
        );
        assert_eq!(identify_container(b"ID3\x03\x00"), ContainerKind::MpegAudio);
        assert_eq!(identify_container(b"fLaC\x00\x00"), ContainerKind::Flac);
        assert_eq!(identify_container(b"OggS\x00\x02"), ContainerKind::Ogg);
        assert_eq!(
            identify_container(b"not media at all"),
            ContainerKind::Unknown
        );

        // Extension and container must agree.
        assert!(container_matches_extension("wav", ContainerKind::RiffWave));
        assert!(!container_matches_extension("mp4", ContainerKind::RiffWave));
        assert!(!container_matches_extension("mp3", ContainerKind::Unknown));
        assert_eq!(
            mime_for_container("wav", ContainerKind::RiffWave),
            "audio/wav"
        );
        assert_eq!(
            mime_for_container("mp4", ContainerKind::IsoBmff),
            "video/mp4"
        );
    }

    /// A reader that returns at most three bytes per call and then ends.
    struct TrickleReader {
        remaining: usize,
    }

    impl Read for TrickleReader {
        fn read(&mut self, buffer: &mut [u8]) -> std::io::Result<usize> {
            if self.remaining == 0 || buffer.is_empty() {
                return Ok(0);
            }
            let read = buffer.len().min(self.remaining).min(3);
            buffer[..read].fill(7);
            self.remaining -= read;
            Ok(read)
        }
    }

    #[test]
    fn short_reads_are_never_success() {
        // The source ends after 5 of the 10 requested bytes.
        assert_eq!(
            read_range(&mut TrickleReader { remaining: 5 }, 10).unwrap(),
            None
        );
        // Exactly enough bytes: success, filled through many small reads.
        assert_eq!(
            read_range(&mut TrickleReader { remaining: 10 }, 10).unwrap(),
            Some(vec![7u8; 10])
        );
    }
}
