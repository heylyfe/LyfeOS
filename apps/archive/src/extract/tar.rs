//! Tar and tar.gz backends.
//!
//! Special files (devices, fifos, sockets, sparse entries, PAX global
//! headers) are never created; they are reported as skipped.

use std::fs::File;
use std::io::Read;
use std::path::Path;

use flate2::read::MultiGzDecoder;
use tar::{Archive, EntryType};

use super::{plan_entries, Extractor, PlannedEntry, RawEntry};
use crate::error::ArchiveError;
use crate::options::ExtractionOptions;
use crate::path::name_from_bytes;
use crate::times::from_unix;

const FORMAT_TAR: &str = "tar";
const FORMAT_TAR_GZ: &str = "tar.gz";

fn map_tar_io(e: std::io::Error, format: &'static str) -> ArchiveError {
    match e.kind() {
        std::io::ErrorKind::InvalidData | std::io::ErrorKind::UnexpectedEof => {
            ArchiveError::corrupt(format, e.to_string())
        }
        _ => ArchiveError::Io(e),
    }
}

fn raw_entry<R: Read>(entry: &tar::Entry<'_, R>) -> Result<RawEntry, ArchiveError> {
    let name = name_from_bytes(&entry.path_bytes())?;
    let entry_type = entry.header().entry_type();
    let (is_dir, is_link, is_special) = match entry_type {
        EntryType::Directory => (true, false, false),
        EntryType::Regular | EntryType::Continuous => (false, false, false),
        EntryType::Symlink | EntryType::Link => (false, true, false),
        // Devices, fifos, sockets, sparse files, PAX global headers and any
        // future types are never materialised.
        _ => (false, false, true),
    };
    let declared_size = if is_dir || is_link || is_special {
        0
    } else {
        entry.size()
    };
    Ok(RawEntry {
        name,
        is_dir,
        is_link,
        is_special,
        is_anti_item: false,
        declared_size,
        // Ratio is unknown for (possibly compressed) tar streams; the
        // streaming byte caps still apply.
        compressed_size: None,
        modified: entry.header().mtime().ok().and_then(from_unix),
    })
}

fn plan_reader<R: Read>(
    reader: R,
    format: &'static str,
    options: &ExtractionOptions,
) -> Result<Vec<PlannedEntry>, ArchiveError> {
    let mut archive = Archive::new(reader);
    let entries = archive.entries().map_err(|e| map_tar_io(e, format))?;
    let mut raw = Vec::new();
    for entry in entries {
        let entry = entry.map_err(|e| map_tar_io(e, format))?;
        raw.push(raw_entry(&entry)?);
    }
    plan_entries(raw, options)
}

fn extract_with_reader<R: Read>(
    reader: R,
    format: &'static str,
    plan: &[PlannedEntry],
    extractor: &mut Extractor<'_>,
) -> Result<(), ArchiveError> {
    extractor.start(plan)?;
    let mut archive = Archive::new(reader);
    let entries = archive.entries().map_err(|e| map_tar_io(e, format))?;
    let map_err = move |e: std::io::Error, _entry: &str| map_tar_io(e, format);
    for (i, entry) in entries.enumerate() {
        let mut entry = entry.map_err(|e| map_tar_io(e, format))?;
        let planned = plan.get(i).ok_or_else(|| {
            ArchiveError::corrupt(format, "archive changed between validation and extraction")
        })?;
        // Re-validate the name against the plan so a file swapped between
        // passes cannot smuggle in an unvalidated entry.
        let current_name = name_from_bytes(&entry.path_bytes())?;
        if current_name != planned.name {
            return Err(ArchiveError::corrupt(
                format,
                "archive changed between validation and extraction",
            ));
        }
        extractor.apply(planned, &mut entry, &map_err)?;
    }
    Ok(())
}

pub(crate) fn plan(
    path: &Path,
    gzip: bool,
    options: &ExtractionOptions,
) -> Result<Vec<PlannedEntry>, ArchiveError> {
    let file = File::open(path)?;
    if gzip {
        plan_reader(MultiGzDecoder::new(file), FORMAT_TAR_GZ, options)
    } else {
        plan_reader(file, FORMAT_TAR, options)
    }
}

pub(crate) fn extract_tar(
    path: &Path,
    options: &ExtractionOptions,
    extractor: &mut Extractor<'_>,
) -> Result<(), ArchiveError> {
    let plan = plan(path, false, options)?;
    extract_with_reader(File::open(path)?, FORMAT_TAR, &plan, extractor)
}

pub(crate) fn extract_tar_gz(
    path: &Path,
    options: &ExtractionOptions,
    extractor: &mut Extractor<'_>,
) -> Result<(), ArchiveError> {
    let plan = plan(path, true, options)?;
    extract_with_reader(
        MultiGzDecoder::new(File::open(path)?),
        FORMAT_TAR_GZ,
        &plan,
        extractor,
    )
}
