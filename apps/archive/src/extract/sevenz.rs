//! 7z backend (LZMA/LZMA2 and copy codecs, via the pure-Rust sevenz-rust2
//! crate, the maintained fork of sevenz-rust). BCJ2 and
//! other unsupported codecs are rejected with clear errors.

use std::collections::HashMap;
use std::fs::File;
use std::path::Path;

use sevenz_rust2::{ArchiveEntry, ArchiveReader, Password};

use super::{plan_entries, Extractor, PlannedEntry, RawEntry};
use crate::error::ArchiveError;
use crate::options::ExtractionOptions;
use crate::times::from_unix;

const FORMAT: &str = "7z";

/// Windows FILE_ATTRIBUTE_REPARSE_POINT: symlinks and other reparse points.
const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x400;

fn map_sevenz_error(e: sevenz_rust2::Error, entry: &str) -> ArchiveError {
    use sevenz_rust2::Error as E;
    match e {
        E::ChecksumVerificationFailed => ArchiveError::ChecksumMismatch {
            entry: entry.to_string(),
        },
        E::UnsupportedCompressionMethod(method) => ArchiveError::UnsupportedCompression {
            format: FORMAT,
            method,
        },
        E::PasswordRequired => ArchiveError::Encrypted { format: FORMAT },
        E::MaybeBadPassword(_) => ArchiveError::WrongPassword { format: FORMAT },
        E::Io(io, msg) => match io.kind() {
            std::io::ErrorKind::InvalidData | std::io::ErrorKind::UnexpectedEof => {
                ArchiveError::corrupt(FORMAT, format!("{msg}: {io}"))
            }
            _ => ArchiveError::Io(io),
        },
        E::MaxMemLimited { max_kb, actaul_kb } => ArchiveError::LimitExceeded {
            limit: "7z decoder memory (KiB)",
            limit_value: max_kb as u64,
            actual: actaul_kb as u64,
        },
        E::EntryLimitExceeded { max, actual } => ArchiveError::LimitExceeded {
            limit: "7z entry count",
            limit_value: max as u64,
            actual: actual as u64,
        },
        E::TotalSizeLimitExceeded { max, actual } => ArchiveError::LimitExceeded {
            limit: "7z total size (bytes)",
            limit_value: max,
            actual,
        },
        E::Unsupported(msg) | E::Other(msg) => {
            let lower = msg.to_ascii_lowercase();
            if lower.contains("encrypt") || lower.contains("password") || lower.contains("aes") {
                ArchiveError::Encrypted { format: FORMAT }
            } else {
                ArchiveError::UnsupportedFeature {
                    format: FORMAT,
                    detail: msg.into_owned(),
                }
            }
        }
        other => ArchiveError::corrupt(FORMAT, other.to_string()),
    }
}

/// Maps a streaming read failure, unwrapping sevenz-rust2's CRC error which is
/// carried inside an `io::Error`.
fn map_sevenz_read_error(e: std::io::Error, entry: &str) -> ArchiveError {
    if let Some(inner) = e.get_ref() {
        if let Some(sevenz_err) = inner.downcast_ref::<sevenz_rust2::Error>() {
            if matches!(sevenz_err, sevenz_rust2::Error::ChecksumVerificationFailed) {
                return ArchiveError::ChecksumMismatch {
                    entry: entry.to_string(),
                };
            }
        }
    }
    match e.kind() {
        std::io::ErrorKind::InvalidData | std::io::ErrorKind::UnexpectedEof => {
            ArchiveError::corrupt(FORMAT, e.to_string())
        }
        _ => ArchiveError::Io(e),
    }
}

fn raw_entry(entry: &ArchiveEntry) -> RawEntry {
    let is_link = entry.has_windows_attributes
        && entry.windows_attributes & FILE_ATTRIBUTE_REPARSE_POINT != 0;
    RawEntry {
        name: entry.name.clone(),
        is_dir: entry.is_directory,
        is_link,
        is_special: false,
        is_anti_item: entry.is_anti_item,
        declared_size: if entry.is_directory { 0 } else { entry.size },
        compressed_size: Some(entry.compressed_size),
        // Counted from 1601 in steps of 100 ns.
        modified: entry
            .has_last_modified_date
            .then(|| u64::from(entry.last_modified_date) / 10_000_000)
            .and_then(|seconds| from_unix(seconds.checked_sub(11_644_473_600)?)),
    }
}

fn open(path: &Path, options: &ExtractionOptions) -> Result<ArchiveReader<File>, ArchiveError> {
    let password = options.password.as_ref();
    let reader = ArchiveReader::new(
        File::open(path)?,
        password.map_or_else(Password::empty, |password| Password::new(&password.0)),
    );
    reader.map_err(|e| match map_sevenz_error(e, "") {
        // Encrypted file names: without a password nothing can be listed.
        ArchiveError::WrongPassword { format } if password.is_none() => {
            ArchiveError::Encrypted { format }
        }
        error => error,
    })
}

fn has_encrypted_files(reader: &ArchiveReader<File>) -> bool {
    let archive = reader.archive();
    (0..archive.files.len()).any(|index| archive.is_file_encrypted(index))
}

pub(crate) fn plan(
    path: &Path,
    options: &ExtractionOptions,
) -> Result<Vec<PlannedEntry>, ArchiveError> {
    let reader = open(path, options)?;
    if options.password.is_none() && has_encrypted_files(&reader) {
        return Err(ArchiveError::Encrypted { format: FORMAT });
    }
    plan_entries(reader.archive().files.iter().map(raw_entry), options)
}

pub(crate) fn extract(
    path: &Path,
    options: &ExtractionOptions,
    extractor: &mut Extractor<'_>,
) -> Result<(), ArchiveError> {
    // Pass 1: validate every entry name before writing anything.
    let plan = plan(path, options)?;
    extractor.start(&plan)?;

    // Pass 2: decode and stream. Entries are matched to the validated plan by
    // name; solid blocks are decoded sequentially by the library.
    let plan_by_name: HashMap<&str, &PlannedEntry> =
        plan.iter().map(|p| (p.name.as_str(), p)).collect();
    let mut reader = open(path, options)?;
    let encrypted = has_encrypted_files(&reader);
    // 7z has no password check of its own: a wrong one only shows as bad data.
    let blame_password = |error| match error {
        ArchiveError::ChecksumMismatch { .. } | ArchiveError::CorruptArchive { .. }
            if encrypted =>
        {
            ArchiveError::WrongPassword { format: FORMAT }
        }
        error => error,
    };

    let mut failure: Option<ArchiveError> = None;
    let mut current_entry = String::new();
    let decode_result = reader.for_each_entries(|entry, data| {
        current_entry = entry.name.clone();
        let planned = match plan_by_name.get(entry.name.as_str()) {
            Some(p) => *p,
            None => {
                failure = Some(ArchiveError::corrupt(
                    FORMAT,
                    "archive changed between validation and extraction",
                ));
                return Ok(false);
            }
        };
        match extractor.apply(planned, data, &map_sevenz_read_error) {
            Ok(()) => Ok(true),
            Err(e) => {
                failure = Some(e);
                Ok(false)
            }
        }
    });
    if let Err(e) = decode_result {
        return Err(blame_password(map_sevenz_error(e, &current_entry)));
    }
    if let Some(e) = failure {
        return Err(blame_password(e));
    }
    Ok(())
}
