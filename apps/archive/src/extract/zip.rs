//! Zip backend (stored and deflate entries, plain or encrypted).

use std::fs::File;
use std::io::Read;
use std::path::Path;

use zip::result::ZipError;
use zip::{CompressionMethod, ZipArchive};

use super::{map_zip_read_error, plan_entries, Extractor, PlannedEntry, RawEntry};
use crate::error::ArchiveError;
use crate::options::ExtractionOptions;

const FORMAT: &str = "zip";

fn map_zip_error(e: ZipError) -> ArchiveError {
    match e {
        ZipError::Io(io) => ArchiveError::Io(io),
        ZipError::InvalidArchive(msg) => ArchiveError::corrupt(FORMAT, msg.into_owned()),
        ZipError::UnsupportedArchive(msg) => {
            let lower = msg.to_ascii_lowercase();
            if lower.contains("password") || lower.contains("encrypt") {
                ArchiveError::Encrypted { format: FORMAT }
            } else {
                ArchiveError::UnsupportedFeature {
                    format: FORMAT,
                    detail: msg.to_string(),
                }
            }
        }
        ZipError::FileNotFound => ArchiveError::corrupt(FORMAT, "entry not found"),
        ZipError::InvalidPassword => ArchiveError::WrongPassword { format: FORMAT },
        #[allow(unreachable_patterns)]
        other => ArchiveError::UnsupportedFeature {
            format: FORMAT,
            detail: other.to_string(),
        },
    }
}

fn raw_entry<R: Read>(
    entry: &zip::read::ZipFile<'_, R>,
    options: &ExtractionOptions,
) -> Result<RawEntry, ArchiveError> {
    if entry.encrypted() && options.password.is_none() {
        return Err(ArchiveError::Encrypted { format: FORMAT });
    }
    match entry.compression() {
        CompressionMethod::Stored | CompressionMethod::Deflated => {}
        other => {
            return Err(ArchiveError::UnsupportedCompression {
                format: FORMAT,
                method: format!("{other:?}"),
            })
        }
    }
    // Unix mode file-type bits: reject anything that is not a regular file,
    // directory, or symlink (devices, fifos, sockets...).
    let is_special = match entry.unix_mode() {
        Some(mode) => {
            let file_type = mode & 0o170000;
            !matches!(file_type, 0 | 0o100000 | 0o040000 | 0o120000)
        }
        None => false,
    };
    Ok(RawEntry {
        name: entry.name().map_err(map_zip_error)?.into_owned(),
        is_dir: entry.is_dir(),
        is_link: entry.is_symlink(),
        is_special,
        is_anti_item: false,
        declared_size: entry.size(),
        compressed_size: Some(entry.compressed_size()),
        modified: crate::times::of_zip(entry),
    })
}

pub(crate) fn plan(
    path: &Path,
    options: &ExtractionOptions,
) -> Result<Vec<PlannedEntry>, ArchiveError> {
    let mut archive = ZipArchive::new(File::open(path)?).map_err(map_zip_error)?;
    let mut raw = Vec::with_capacity(archive.len());
    for i in 0..archive.len() {
        let entry = archive.by_index_raw(i).map_err(map_zip_error)?;
        raw.push(raw_entry(&entry, options)?);
    }
    plan_entries(raw, options)
}

pub(crate) fn extract(
    path: &Path,
    options: &ExtractionOptions,
    extractor: &mut Extractor<'_>,
) -> Result<(), ArchiveError> {
    // Pass 1: validate every entry before writing anything.
    let plan = plan(path, options)?;
    extractor.start(&plan)?;

    // Pass 2: stream entries to disk.
    let file = File::open(path)?;
    let mut archive = ZipArchive::new(file).map_err(map_zip_error)?;
    for (i, planned) in plan.iter().enumerate() {
        let encrypted = archive.by_index_raw(i).map_err(map_zip_error)?.encrypted();
        // The zip crate refuses a password for an entry that has none.
        let password = options.password.as_ref().filter(|_| encrypted);
        let mut entry = match password {
            Some(password) => archive.by_index_decrypt(i, password.0.as_bytes()),
            None => archive.by_index(i),
        }
        .map_err(map_zip_error)?;
        // Re-validate the name against the plan so a file swapped between
        // passes cannot smuggle in an unvalidated entry.
        if entry.name().map_err(map_zip_error)?.as_ref() != planned.name.as_str() {
            return Err(ArchiveError::corrupt(
                FORMAT,
                "archive changed between validation and extraction",
            ));
        }
        let result = extractor.apply(planned, &mut entry, &map_zip_read_error);
        // The old zip cipher lets 1 wrong password in 256 through its first
        // check; the garbage then fails to inflate or misses its checksum.
        result.map_err(|error| match error {
            ArchiveError::ChecksumMismatch { .. } | ArchiveError::CorruptArchive { .. }
                if encrypted =>
            {
                ArchiveError::WrongPassword { format: FORMAT }
            }
            error => error,
        })?;
    }
    Ok(())
}
