use std::fs;
use std::io::{Cursor, Read, Seek};
use std::path::Path;

use thiserror::Error;
use zip::ZipArchive;

/// Configurable resource guards for offline `.zip` archive extraction.
#[derive(Copy, Clone, Debug, Eq, PartialEq)]
pub struct ArchiveLimits {
    /// Maximum uncompressed bytes allowed for a single entry (default: 64 MiB).
    pub max_entry_bytes: u64,
    /// Maximum total uncompressed bytes across an archive (default: 512 MiB).
    pub max_total_bytes: u64,
    /// Maximum number of files extracted from an archive tree (default: 10,000).
    pub max_files: usize,
    /// Maximum nested `.zip` depth (default: 2).
    pub max_zip_depth: usize,
}

impl Default for ArchiveLimits {
    fn default() -> Self {
        Self {
            max_entry_bytes: 64 * 1024 * 1024,
            max_total_bytes: 512 * 1024 * 1024,
            max_files: 10_000,
            max_zip_depth: 2,
        }
    }
}

/// Errors produced while reading `.txt` or `.zip` hand-history archives.
#[derive(Debug, Error)]
pub enum ArchiveError {
    #[error("I/O error reading '{path}': {source}")]
    Io {
        path: String,
        #[source]
        source: std::io::Error,
    },

    #[error("invalid zip archive '{archive}': {source}")]
    Zip {
        archive: String,
        #[source]
        source: zip::result::ZipError,
    },

    #[error("unsafe zip entry path rejected in '{archive}': {entry}")]
    UnsafePath { archive: String, entry: String },

    #[error("zip entry '{entry}' in '{archive}' exceeds max size limit ({limit} bytes)")]
    EntryTooLarge {
        archive: String,
        entry: String,
        limit: u64,
    },

    #[error("zip archive '{archive}' exceeds total uncompressed size limit ({limit} bytes)")]
    ArchiveTooLarge { archive: String, limit: u64 },

    #[error("zip archive '{archive}' exceeds maximum file count ({limit})")]
    TooManyFiles { archive: String, limit: usize },
}

/// One extracted, UTF-8 normalized text file from an archive.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ExtractedFile {
    pub name: String,
    pub content: String,
    pub had_lossy_utf8: bool,
}

/// Strips a leading UTF-8 BOM (`\u{FEFF}`) and normalizes `\r\n` / `\r` line endings to `\n`.
pub fn normalize_str(input: &str) -> String {
    let without_bom = input.strip_prefix('\u{FEFF}').unwrap_or(input);
    if !without_bom.contains('\r') {
        return without_bom.to_string();
    }
    let mut out = String::with_capacity(without_bom.len());
    let mut chars = without_bom.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\r' {
            if chars.peek() == Some(&'\n') {
                chars.next();
            }
            out.push('\n');
        } else {
            out.push(c);
        }
    }
    out
}

/// Decodes raw bytes as UTF-8 (lossy fallback reported via the boolean flag), strips UTF-8 BOM,
/// and normalizes CRLF / CR line endings to LF.
pub fn normalize_text(bytes: &[u8]) -> (String, bool) {
    let trimmed = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(bytes);
    match std::str::from_utf8(trimmed) {
        Ok(s) => (normalize_str(s), false),
        Err(_) => {
            let lossy = String::from_utf8_lossy(trimmed);
            (normalize_str(&lossy), true)
        }
    }
}

/// Reads a text file from disk with BOM stripping and CRLF normalization.
pub fn read_file_text(path: &Path) -> Result<(String, bool), ArchiveError> {
    let bytes = fs::read(path).map_err(|source| ArchiveError::Io {
        path: path.display().to_string(),
        source,
    })?;
    Ok(normalize_text(&bytes))
}

/// Reads all supported text entries from a `.zip` byte slice.
pub fn read_zip_bytes(
    bytes: &[u8],
    archive_name: Option<&str>,
) -> Result<Vec<ExtractedFile>, ArchiveError> {
    let mut files = Vec::new();
    stream_zip_reader(
        Cursor::new(bytes),
        archive_name,
        ArchiveLimits::default(),
        |file| files.push(file),
    )?;
    Ok(files)
}

/// Streams supported `.txt` / `.log` / `.hh` entries (and nested `.zip` archives up to `limits.max_zip_depth`)
/// out of a `.zip` reader without extracting anything to disk.
pub fn stream_zip_reader<R, F>(
    reader: R,
    archive_name: Option<&str>,
    limits: ArchiveLimits,
    mut on_file: F,
) -> Result<(), ArchiveError>
where
    R: Read + Seek,
    F: FnMut(ExtractedFile),
{
    let mut total_bytes: u64 = 0;
    let mut file_count: usize = 0;
    let label = archive_name.unwrap_or("<memory.zip>");
    stream_zip_inner(
        reader,
        label,
        0,
        limits,
        &mut total_bytes,
        &mut file_count,
        &mut on_file,
    )
}

fn stream_zip_inner<R, F>(
    reader: R,
    archive_label: &str,
    depth: usize,
    limits: ArchiveLimits,
    total_bytes: &mut u64,
    file_count: &mut usize,
    on_file: &mut F,
) -> Result<(), ArchiveError>
where
    R: Read + Seek,
    F: FnMut(ExtractedFile),
{
    let mut archive = ZipArchive::new(reader).map_err(|source| ArchiveError::Zip {
        archive: archive_label.to_string(),
        source,
    })?;

    for idx in 0..archive.len() {
        let mut entry = archive.by_index(idx).map_err(|source| ArchiveError::Zip {
            archive: archive_label.to_string(),
            source,
        })?;

        if entry.is_dir() {
            continue;
        }

        let raw_name = entry
            .name()
            .map_err(|source| ArchiveError::Zip {
                archive: archive_label.to_string(),
                source,
            })?
            .into_owned();
        if !is_safe_entry_name(&raw_name) {
            return Err(ArchiveError::UnsafePath {
                archive: archive_label.to_string(),
                entry: raw_name,
            });
        }
        if raw_name.starts_with("__MACOSX/") || raw_name.contains("/__MACOSX/") {
            continue;
        }

        let lower = raw_name.to_ascii_lowercase();
        let is_nested_zip = lower.ends_with(".zip");
        let is_text_hh =
            lower.ends_with(".txt") || lower.ends_with(".hh") || lower.ends_with(".log");
        if !is_text_hh && !(is_nested_zip && depth < limits.max_zip_depth) {
            continue;
        }

        *file_count += 1;
        if *file_count > limits.max_files {
            return Err(ArchiveError::TooManyFiles {
                archive: archive_label.to_string(),
                limit: limits.max_files,
            });
        }

        let buf = read_bounded(&mut entry, archive_label, &raw_name, limits, total_bytes)?;
        let full_name = format!("{archive_label}!/{raw_name}");

        if is_nested_zip {
            stream_zip_inner(
                Cursor::new(buf),
                &full_name,
                depth + 1,
                limits,
                total_bytes,
                file_count,
                on_file,
            )?;
        } else {
            let (content, had_lossy_utf8) = normalize_text(&buf);
            on_file(ExtractedFile {
                name: full_name,
                content,
                had_lossy_utf8,
            });
        }
    }

    Ok(())
}

fn read_bounded<R: Read>(
    reader: &mut R,
    archive_label: &str,
    entry_name: &str,
    limits: ArchiveLimits,
    total_bytes: &mut u64,
) -> Result<Vec<u8>, ArchiveError> {
    let mut out = Vec::new();
    let mut chunk = [0u8; 8192];
    loop {
        let read = reader.read(&mut chunk).map_err(|source| ArchiveError::Io {
            path: format!("{archive_label}!/{entry_name}"),
            source,
        })?;
        if read == 0 {
            break;
        }
        let next_entry_len = out.len() as u64 + read as u64;
        if next_entry_len > limits.max_entry_bytes {
            return Err(ArchiveError::EntryTooLarge {
                archive: archive_label.to_string(),
                entry: entry_name.to_string(),
                limit: limits.max_entry_bytes,
            });
        }
        *total_bytes = total_bytes.saturating_add(read as u64);
        if *total_bytes > limits.max_total_bytes {
            return Err(ArchiveError::ArchiveTooLarge {
                archive: archive_label.to_string(),
                limit: limits.max_total_bytes,
            });
        }
        out.extend_from_slice(&chunk[..read]);
    }
    Ok(out)
}

fn is_safe_entry_name(name: &str) -> bool {
    if name.starts_with('/') || name.starts_with('\\') || name.contains('\0') {
        return false;
    }
    // Reject Windows drive prefixes like "C:\..."
    let bytes = name.as_bytes();
    if bytes.len() >= 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':' {
        return false;
    }
    !name.split(['/', '\\']).any(|component| component == "..")
}
