//! Safe archive extraction and integrity checking.
//!
//! Reads zip (stored/deflate), tar, tar.gz, gz, and 7z, including
//! password-protected zip and 7z, and creates zip. The security model:
//!
//! * **Path traversal**: every entry name is validated before anything is
//!   written. Absolute paths, `..` components, drive/UNC syntax, `:` (NTFS
//!   alternate data streams), and NUL bytes are rejected.
//! * **Symlink escape**: link entries (symlinks, hardlinks, reparse points)
//!   are never created. Pre-existing symlinks inside the destination are
//!   refused, and canonical paths are checked to stay inside the destination.
//! * **Destination validation**: the destination must be a directory and must
//!   not itself be a symlink.
//! * **Safe overwrite**: existing files cause an error by default; `Skip` and
//!   `Replace` are opt-in. `Replace` requires explicit confirmation, refuses
//!   symlinks and non-regular files, and commits a temporary file only after
//!   the replacement is complete.
//! * **Zip bombs**: configurable caps on entry count, per-entry size, total
//!   size, and compression ratio are enforced while streaming.
//! * **Corrupt archives**: malformed input maps to clear
//!   [`ArchiveError`] variants; CRC/checksum failures are detected.
//! * **Never execute**: this crate only writes file *data*. On Unix,
//!   extracted files are created with mode 0644 (directories 0755),
//!   regardless of archived permissions, so nothing extracted is executable.
//!   There is no API that runs extracted content.
//! * **Streaming**: entries are copied in 64 KiB chunks; whole archives and
//!   entries are never buffered in memory.

mod control;
mod create;
mod dest;
mod error;
mod extract;
mod integrity;
mod options;
mod path;
mod times;

use std::fs::File;
use std::io::Read;
use std::path::Path;

use control::NoopControl;
pub use control::{ExtractionControl, ExtractionPhase, ExtractionProgress, OverwriteDecision};
pub use create::create_zip;
pub use error::ArchiveError;
use integrity::sha256_file_with_progress;
pub use integrity::{sha256_file, verify_archive_digest};
pub use options::{
    EntryReport, ExtractionLimits, ExtractionOptions, ExtractionReport, OverwriteBehavior,
    Password, SkipReason, SkippedEntry, SymlinkPolicy,
};

use dest::Destination;
use extract::Extractor;

/// Recognised archive formats.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ArchiveFormat {
    Zip,
    Tar,
    TarGz,
    /// One file packed with gzip, without a tar inside.
    Gz,
    SevenZ,
}

impl ArchiveFormat {
    pub fn name(self) -> &'static str {
        match self {
            ArchiveFormat::Zip => "zip",
            ArchiveFormat::Tar => "tar",
            ArchiveFormat::TarGz => "tar.gz",
            ArchiveFormat::Gz => "gz",
            ArchiveFormat::SevenZ => "7z",
        }
    }
}

/// Detects the archive format from magic bytes (not the file extension).
pub fn detect_format(path: &Path) -> Result<ArchiveFormat, ArchiveError> {
    let mut file = File::open(path)?;
    let mut buf = [0u8; 512];
    let mut read = 0usize;
    while read < buf.len() {
        match file.read(&mut buf[read..]) {
            Ok(0) => break,
            Ok(n) => read += n,
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(e) => return Err(ArchiveError::Io(e)),
        }
    }
    let head = &buf[..read];
    if head.starts_with(b"PK\x03\x04") || head.starts_with(b"PK\x05\x06") || head.starts_with(b"PK\x07\x08") {
        return Ok(ArchiveFormat::Zip);
    }
    if head.starts_with(&[0x37, 0x7A, 0xBC, 0xAF, 0x27, 0x1C]) {
        return Ok(ArchiveFormat::SevenZ);
    }
    if head.starts_with(&[0x1F, 0x8B]) {
        return Ok(if extract::gz::is_single_file(path)? {
            ArchiveFormat::Gz
        } else {
            ArchiveFormat::TarGz
        });
    }
    if head.len() >= 262 && &head[257..262] == b"ustar" {
        return Ok(ArchiveFormat::Tar);
    }
    Err(ArchiveError::UnknownFormat(path.to_path_buf()))
}

/// One line of an archive's contents.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ListedEntry {
    pub name: String,
    pub size: u64,
}

/// Lists an archive without writing anything, after the same checks as
/// extraction: a listed archive has no unsafe names. An encrypted archive
/// fails with [`ArchiveError::Encrypted`] until a password is given.
pub fn list_archive(
    path: &Path,
    options: &ExtractionOptions,
) -> Result<Vec<ListedEntry>, ArchiveError> {
    let plan = match detect_format(path)? {
        ArchiveFormat::Zip => extract::zip::plan(path, options)?,
        ArchiveFormat::Tar => extract::tar::plan(path, false, options)?,
        ArchiveFormat::TarGz => extract::tar::plan(path, true, options)?,
        ArchiveFormat::Gz => extract::gz::plan(path, options)?,
        ArchiveFormat::SevenZ => extract::sevenz::plan(path, options)?,
    };
    Ok(plan
        .into_iter()
        .map(|entry| ListedEntry {
            name: entry.name,
            size: entry.declared_size,
        })
        .collect())
}

/// Extracts an archive into `dest_dir` according to `options`.
///
/// The whole archive is validated before the first byte is written, so a
/// hostile entry name aborts with nothing extracted. On success, returns a
/// report with the archive SHA-256 and per-entry SHA-256 digests.
pub fn extract_archive(
    archive_path: &Path,
    dest_dir: &Path,
    options: &ExtractionOptions,
) -> Result<ExtractionReport, ArchiveError> {
    let mut control = NoopControl;
    extract_archive_impl(archive_path, dest_dir, options, &mut control)
}

pub fn extract_archive_with_control(
    archive_path: &Path,
    dest_dir: &Path,
    options: &ExtractionOptions,
    control: &mut dyn ExtractionControl,
) -> Result<ExtractionReport, ArchiveError> {
    extract_archive_impl(archive_path, dest_dir, options, control)
}

fn extract_archive_impl(
    archive_path: &Path,
    dest_dir: &Path,
    options: &ExtractionOptions,
    control: &mut dyn ExtractionControl,
) -> Result<ExtractionReport, ArchiveError> {
    let format = detect_format(archive_path)?;
    let archive_sha256 = sha256_file_with_progress(archive_path, |completed, total| {
        control.progress(ExtractionProgress::hashing(completed, total))
    })?;
    control.progress(ExtractionProgress::planning(0, 0))?;
    let dest = Destination::new(dest_dir)?;
    let mut extractor = Extractor::new(&dest, options, control);
    match format {
        ArchiveFormat::Zip => extract::zip::extract(archive_path, options, &mut extractor)?,
        ArchiveFormat::Tar => extract::tar::extract_tar(archive_path, options, &mut extractor)?,
        ArchiveFormat::TarGz => {
            extract::tar::extract_tar_gz(archive_path, options, &mut extractor)?
        }
        ArchiveFormat::Gz => extract::gz::extract(archive_path, options, &mut extractor)?,
        ArchiveFormat::SevenZ => extract::sevenz::extract(archive_path, options, &mut extractor)?,
    }
    extractor.finish()?;
    Ok(ExtractionReport {
        archive_sha256,
        entries: std::mem::take(&mut extractor.entries),
        skipped: std::mem::take(&mut extractor.skipped),
        total_bytes_written: extractor.total_bytes,
    })
}
