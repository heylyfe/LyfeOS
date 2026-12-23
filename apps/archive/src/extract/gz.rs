//! A single file packed with gzip, such as `log.txt.gz`.

use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::Path;

use flate2::read::MultiGzDecoder;

use super::{plan_entries, Extractor, PlannedEntry, RawEntry};
use crate::error::ArchiveError;
use crate::options::ExtractionOptions;
use crate::times::from_unix;

const FORMAT: &str = "gz";

/// Whether gzip data holds one plain file instead of a tar.
pub(crate) fn is_single_file(path: &Path) -> Result<bool, ArchiveError> {
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    let name = name.to_lowercase();
    if name.ends_with(".tgz") || name.ends_with(".tar.gz") {
        return Ok(false);
    }
    let mut head = Vec::new();
    let read = MultiGzDecoder::new(File::open(path)?)
        .take(512)
        .read_to_end(&mut head);
    Ok(read.is_ok() && head.get(257..262) != Some(b"ustar"))
}

pub(crate) fn plan(
    path: &Path,
    options: &ExtractionOptions,
) -> Result<Vec<PlannedEntry>, ArchiveError> {
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    let name = match name.len().checked_sub(3) {
        Some(end) if end > 0 && name.to_lowercase().ends_with(".gz") => name[..end].to_owned(),
        _ => format!("{name} (unpacked)"),
    };
    // The last four bytes hold the size, wrapped at 4 GiB: good enough for a
    // list and a percentage. The real limits count what is written.
    let mut file = File::open(path)?;
    let mut size = [0; 4];
    file.seek(SeekFrom::End(-4))?;
    file.read_exact(&mut size)?;
    let made = MultiGzDecoder::new(File::open(path)?).header().map(|header| header.mtime());
    let entry = RawEntry {
        name,
        is_dir: false,
        is_link: false,
        is_special: false,
        is_anti_item: false,
        declared_size: u64::from(u32::from_le_bytes(size)),
        compressed_size: None,
        modified: made.filter(|made| *made != 0).and_then(|made| from_unix(made.into())),
    };
    plan_entries([entry], options)
}

pub(crate) fn extract(
    path: &Path,
    options: &ExtractionOptions,
    extractor: &mut Extractor<'_>,
) -> Result<(), ArchiveError> {
    let plan = plan(path, options)?;
    extractor.start(&plan)?;
    let mut reader = MultiGzDecoder::new(File::open(path)?);
    let map_error = |error: std::io::Error, _: &str| match error.kind() {
        std::io::ErrorKind::InvalidData
        | std::io::ErrorKind::InvalidInput
        | std::io::ErrorKind::UnexpectedEof => ArchiveError::corrupt(FORMAT, error.to_string()),
        _ => ArchiveError::Io(error),
    };
    extractor.apply(&plan[0], &mut reader, &map_error)
}
