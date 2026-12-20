use crate::budget::Deadline;
use crate::{
    ArchiveEntry, ArchiveEntryKind, ArchiveFormat, ArchivePreview, PreviewError, PreviewOptions,
};
use flate2::read::GzDecoder;
use sevenz_rust::{Password, SevenZReader};
use std::cell::Cell;
use std::io::{Cursor, Read};
use std::rc::Rc;
use zip::ZipArchive;

pub(crate) fn zip(
    bytes: &[u8],
    options: &PreviewOptions,
    deadline: &Deadline,
) -> Result<ArchivePreview, PreviewError> {
    deadline.check()?;
    let mut archive = ZipArchive::new(Cursor::new(bytes))
        .map_err(|error| PreviewError::InvalidData(format!("invalid ZIP archive: {error}")))?;
    let total = archive.len() as u64;
    let mut entries = Vec::new();

    for index in 0..archive.len() {
        if entries.len() >= options.max_archive_entries {
            break;
        }
        deadline.check()?;
        let entry = archive.by_index_raw(index).map_err(|error| {
            PreviewError::InvalidData(format!("invalid ZIP entry {index}: {error}"))
        })?;
        let file_type = entry.unix_mode().map(|mode| mode & 0o170000);
        let kind = if entry.is_dir() || file_type == Some(0o040000) {
            ArchiveEntryKind::Directory
        } else if entry.is_symlink() || file_type == Some(0o120000) {
            ArchiveEntryKind::Link
        } else if file_type.is_some_and(|kind| kind != 0 && kind != 0o100000) {
            ArchiveEntryKind::Other
        } else {
            ArchiveEntryKind::File
        };
        entries.push(make_entry(
            entry.name_raw(),
            kind,
            entry.size(),
            Some(entry.compressed_size()),
            Some(entry.encrypted()),
            options.max_archive_entry_name_bytes,
        ));
    }

    deadline.check()?;
    let truncated = total > entries.len() as u64;
    Ok(ArchivePreview {
        format: ArchiveFormat::Zip,
        entries,
        total_entries: Some(total),
        truncated,
    })
}

pub(crate) fn tar(
    bytes: &[u8],
    options: &PreviewOptions,
    deadline: &Deadline,
) -> Result<ArchivePreview, PreviewError> {
    list_tar(Cursor::new(bytes), ArchiveFormat::Tar, options, deadline)
}

pub(crate) fn tar_gz(
    bytes: &[u8],
    options: &PreviewOptions,
    deadline: &Deadline,
) -> Result<ArchivePreview, PreviewError> {
    let state = Rc::new(ReadState::default());
    let reader = BudgetReader {
        inner: GzDecoder::new(Cursor::new(bytes)),
        deadline: deadline.clone(),
        limit: options.max_archive_uncompressed_bytes,
        state: Rc::clone(&state),
    };
    let result = list_tar(reader, ArchiveFormat::TarGz, options, deadline);
    deadline.check()?;
    if state.exceeded.get() {
        return Err(PreviewError::LimitExceeded("archive uncompressed byte cap"));
    }
    result
}

fn list_tar(
    reader: impl Read,
    format: ArchiveFormat,
    options: &PreviewOptions,
    deadline: &Deadline,
) -> Result<ArchivePreview, PreviewError> {
    deadline.check()?;
    let mut archive = tar::Archive::new(reader);
    let items = archive
        .entries()
        .map_err(|error| PreviewError::InvalidData(format!("invalid TAR archive: {error}")))?;
    let mut entries = Vec::new();
    let mut truncated = false;

    for item in items {
        deadline.check()?;
        if entries.len() >= options.max_archive_entries {
            truncated = true;
            break;
        }
        let entry =
            item.map_err(|error| PreviewError::InvalidData(format!("invalid TAR entry: {error}")))?;
        let entry_type = entry.header().entry_type();
        let kind = if entry_type.is_dir() {
            ArchiveEntryKind::Directory
        } else if entry_type.is_symlink() || entry_type.is_hard_link() {
            ArchiveEntryKind::Link
        } else if entry_type.is_file() {
            ArchiveEntryKind::File
        } else {
            ArchiveEntryKind::Other
        };
        let size = entry.header().size().map_err(|error| {
            PreviewError::InvalidData(format!("invalid TAR entry size: {error}"))
        })?;
        entries.push(make_entry(
            &entry.path_bytes(),
            kind,
            size,
            None,
            Some(false),
            options.max_archive_entry_name_bytes,
        ));
    }

    deadline.check()?;
    Ok(ArchivePreview {
        format,
        entries,
        total_entries: None,
        truncated,
    })
}

pub(crate) fn seven_zip(
    bytes: &[u8],
    options: &PreviewOptions,
    deadline: &Deadline,
) -> Result<ArchivePreview, PreviewError> {
    deadline.check()?;
    let reader = SevenZReader::new(Cursor::new(bytes), bytes.len() as u64, Password::empty())
        .map_err(|error| {
            PreviewError::InvalidData(format!("invalid or encrypted 7z archive: {error}"))
        })?;
    deadline.check()?;
    let archive = reader.archive();
    let total = archive.files.len() as u64;
    let mut entries = Vec::new();

    for entry in archive.files.iter() {
        if entries.len() >= options.max_archive_entries {
            break;
        }
        deadline.check()?;
        let kind = if entry.is_anti_item {
            ArchiveEntryKind::Other
        } else if entry.is_directory {
            ArchiveEntryKind::Directory
        } else if entry.has_windows_attributes && entry.windows_attributes & 0x400 != 0 {
            ArchiveEntryKind::Link
        } else if entry.has_stream {
            ArchiveEntryKind::File
        } else {
            ArchiveEntryKind::Other
        };
        entries.push(make_entry(
            entry.name().as_bytes(),
            kind,
            entry.size,
            Some(entry.compressed_size),
            None,
            options.max_archive_entry_name_bytes,
        ));
    }

    deadline.check()?;
    let truncated = total > entries.len() as u64;
    Ok(ArchivePreview {
        format: ArchiveFormat::SevenZip,
        entries,
        total_entries: Some(total),
        truncated,
    })
}

fn make_entry(
    raw_name: &[u8],
    kind: ArchiveEntryKind,
    size: u64,
    compressed_size: Option<u64>,
    encrypted: Option<bool>,
    max_name_bytes: usize,
) -> ArchiveEntry {
    let unsafe_path = is_unsafe_path(raw_name);
    let prefix_length = raw_name.len().min(max_name_bytes);
    let decoded = String::from_utf8_lossy(&raw_name[..prefix_length]);
    let mut name = String::new();
    let mut name_truncated = prefix_length != raw_name.len();

    for character in decoded.chars() {
        let mapped = if character.is_control() {
            '\u{fffd}'
        } else {
            character
        };
        let mut encoded = [0_u8; 4];
        let encoded = mapped.encode_utf8(&mut encoded);
        if name.len() + encoded.len() > max_name_bytes {
            name_truncated = true;
            break;
        }
        name.push(mapped);
    }

    ArchiveEntry {
        name,
        kind,
        size,
        compressed_size,
        encrypted,
        unsafe_path,
        name_truncated,
    }
}

fn is_unsafe_path(name: &[u8]) -> bool {
    if name.is_empty()
        || name.contains(&0)
        || name.contains(&b':')
        || matches!(name.first(), Some(b'/') | Some(b'\\'))
    {
        return true;
    }
    name.split(|byte| matches!(byte, b'/' | b'\\'))
        .any(|component| component == b"..")
}

#[derive(Default)]
struct ReadState {
    read: Cell<u64>,
    exceeded: Cell<bool>,
}

struct BudgetReader<R> {
    inner: R,
    deadline: Deadline,
    limit: u64,
    state: Rc<ReadState>,
}

impl<R: Read> Read for BudgetReader<R> {
    fn read(&mut self, buffer: &mut [u8]) -> std::io::Result<usize> {
        if buffer.is_empty() {
            return Ok(0);
        }
        self.deadline.check().map_err(timeout_io)?;
        let already_read = self.state.read.get();
        if already_read >= self.limit {
            let mut extra = [0_u8; 1];
            let count = self.inner.read(&mut extra)?;
            self.deadline.check().map_err(timeout_io)?;
            if count == 0 {
                return Ok(0);
            }
            self.state.exceeded.set(true);
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidData,
                "archive uncompressed byte cap exceeded",
            ));
        }

        let remaining = self.limit - already_read;
        let requested = buffer.len().min(remaining.min(usize::MAX as u64) as usize);
        let count = self.inner.read(&mut buffer[..requested])?;
        self.state.read.set(already_read + count as u64);
        self.deadline.check().map_err(timeout_io)?;
        Ok(count)
    }
}

fn timeout_io(error: PreviewError) -> std::io::Error {
    match error {
        PreviewError::Timeout => {
            std::io::Error::new(std::io::ErrorKind::TimedOut, "preview deadline exceeded")
        }
        _ => std::io::Error::new(std::io::ErrorKind::InvalidData, "preview budget error"),
    }
}
